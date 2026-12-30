//! Sidecar transport: auth, REST actions, and the SSE event stream.
//!
//! Auth reads `NEXUS_AUTH_TOKEN` or `~/.nexus-cli/auth_token`, verifies
//! the file is mode `0600`, and sends the token as a Bearer header —
//! never printed, never placed in a URL, and `/api/auth-token` (the web
//! UI's token-disclosure route) is never called. SSE payloads are parsed
//! with the crate's existing [`SseParser`] and pushed into a **bounded**
//! channel; the network task stamps a monotonic sequence on every frame
//! so the reducer can drop stale snapshots after a reconnect.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt as _;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::cli::backend_url;
use crate::gemini::client::SseParser;

use super::app::CommandItem;

/// Bounded hand-off between the SSE task and the event loop. A slow UI
/// backpressures the stream instead of growing memory without bound.
pub const SSE_CHANNEL_CAPACITY: usize = 256;

/// Total deadline for finite REST calls (state snapshot, commands, message
/// POST, permission/question replies). Applied **per request**, never to
/// the SSE stream and never on the shared client builder: reqwest's total
/// timeout spans the entire body download, so on the endless
/// `/api/events` stream it fired mid-body every 30s and surfaced as
/// `error decoding response body` (Decode ← Body ← TimedOut), tearing the
/// stream down on a 30s cycle no matter what the user was doing.
const REST_TIMEOUT: Duration = Duration::from_secs(30);

/// Deadline for the unauthenticated liveness probe, polled while a
/// spawned backend is still booting.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);

/// One stamped envelope frame.
#[derive(Debug, Clone)]
pub struct Frame {
    pub seq: u64,
    pub env: Value,
}

/// Resolve the bearer token and its (optional) hygiene warning.
///
/// The token file must be `0600`; anything looser still works but the
/// warning is surfaced in the UI so the operator can fix it.
pub async fn resolve_token() -> (Option<String>, Option<String>) {
    if let Ok(tok) = std::env::var("NEXUS_AUTH_TOKEN") {
        let tok = tok.trim().to_string();
        if !tok.is_empty() {
            return (Some(tok), None);
        }
    }
    let Some(path) = token_path() else {
        return (None, None);
    };
    let mut warning = None;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = tokio::fs::metadata(&path).await {
            let mode = meta.permissions().mode() & 0o777;
            if mode != 0o600 {
                warning = Some(format!(
                    "auth token file is {mode:04o}, expected 0600 — run: chmod 600 {}",
                    path.display()
                ));
            }
        }
    }
    match tokio::fs::read_to_string(&path).await {
        Ok(raw) => {
            let tok = raw.trim().to_string();
            (Some(tok).filter(|t| !t.is_empty()), warning)
        }
        Err(_) => (None, warning),
    }
}

fn token_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".nexus-cli").join("auth_token"))
}

/// HTTP client for the sidecar REST surface.
///
/// The shared `reqwest::Client` deliberately carries **no** total
/// timeout: reqwest applies a total timeout from connect until the
/// response body finishes, which on the endless SSE stream is a death
/// sentence at the deadline (`error decoding response body`). Finite
/// REST calls opt into [`Client::REST_TIMEOUT`] per request instead
/// (see `rest()`); only the connect phase is bounded client-wide.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
    token: Option<String>,
    rest_timeout: Duration,
}

impl Client {
    pub fn new(token: Option<String>) -> Result<Self> {
        Self::build(token, backend_url(), REST_TIMEOUT)
    }

    fn build(token: Option<String>, base: String, rest_timeout: Duration) -> Result<Self> {
        let _ = crate::crypto::tls::ensure_pqc_crypto_provider();
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            http,
            base,
            token,
            rest_timeout,
        })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(tok) => req.bearer_auth(tok),
            None => req,
        }
    }

    /// Auth + the finite-REST total deadline. Every short-lived call goes
    /// through here; the SSE stream must use `auth()` alone so no total
    /// deadline is ever applied to its endless body.
    fn rest(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        self.auth(req).timeout(self.rest_timeout)
    }

    pub async fn health_ok(&self) -> bool {
        matches!(
            self.http
                .get(format!("{}/api/health", self.base))
                .timeout(HEALTH_TIMEOUT)
                .send()
                .await,
            Ok(res) if res.status().is_success()
        )
    }

    /// Reuse the running workspace or spawn a sibling `nexus-server`
    /// (loopback only), mirroring the headless CLI's behavior. The
    /// returned guard keeps the child alive for the TUI's lifetime.
    pub async fn ensure_backend(&self) -> Result<BackendGuard> {
        if self.health_ok().await {
            return Ok(BackendGuard(None));
        }
        if !is_local_base(&self.base) {
            anyhow::bail!("cannot reach the workspace backend at {}", self.base);
        }
        let exe = std::env::current_exe().context("locating the nexus executable")?;
        let server = exe.with_file_name("nexus-server");
        if !server.exists() {
            anyhow::bail!(
                "cannot reach the workspace backend at {} and {} is missing; \
                 start it with `cargo run --bin nexus-server` or `bun run dev`",
                self.base,
                server.display()
            );
        }
        let child = tokio::process::Command::new(&server)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .with_context(|| format!("starting {}", server.display()))?;
        let guard = BackendGuard(Some(child));
        for _ in 0..40 {
            if self.health_ok().await {
                return Ok(guard);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        anyhow::bail!("the workspace backend did not become healthy");
    }

    pub async fn fetch_state(&self) -> Result<Value> {
        let res = self
            .rest(self.http.get(format!("{}/api/state", self.base)))
            .send()
            .await?;
        check_status(res, "fetching state").await
    }

    pub async fn fetch_commands(&self) -> Result<Vec<CommandItem>> {
        let res = self
            .rest(self.http.get(format!("{}/api/commands", self.base)))
            .send()
            .await?;
        let value = check_status(res, "fetching commands").await?;
        Ok(parse_commands(&value))
    }

    pub async fn send_message(&self, body: &Value) -> Result<()> {
        let res = self
            .rest(
                self.http
                    .post(format!("{}/api/message", self.base))
                    .json(body),
            )
            .send()
            .await?;
        check_status(res, "sending the message").await?;
        Ok(())
    }

    pub async fn cancel(&self) -> Result<()> {
        let res = self
            .rest(self.http.post(format!("{}/api/cancel", self.base)))
            .send()
            .await?;
        check_status(res, "interrupting").await?;
        Ok(())
    }

    pub async fn permission_reply(&self, id: &str, decision: &str) -> Result<()> {
        let res = self
            .rest(
                self.http
                    .post(format!("{}/api/permission", self.base))
                    .json(&json!({ "decision": decision, "id": id })),
            )
            .send()
            .await?;
        check_status(res, "answering the permission prompt").await?;
        Ok(())
    }

    pub async fn question_reply(&self, id: &str, answers: &[String]) -> Result<()> {
        let res = self
            .rest(
                self.http
                    .post(format!("{}/api/question", self.base))
                    .json(&json!({ "answers": answers, "id": id })),
            )
            .send()
            .await?;
        check_status(res, "answering the question").await?;
        Ok(())
    }

    /// Open the SSE stream. The first frame is always the `state`
    /// snapshot (server contract), so a fresh connect renders
    /// immediately with no separate round-trip.
    ///
    /// Deliberately uses `auth()` only — **no total timeout**. The body
    /// is endless; any total deadline kills it mid-stream (reqwest wraps
    /// the resulting `TimedOut` as a `Decode` error: "error decoding
    /// response body"). The connect timeout on the shared client still
    /// bounds establishing the connection.
    pub async fn open_events(&self) -> Result<reqwest::Response> {
        let res = self
            .auth(self.http.get(format!("{}/api/events", self.base)))
            .send()
            .await
            .context("opening the event stream")?;
        if !res.status().is_success() {
            if res.status() == reqwest::StatusCode::UNAUTHORIZED {
                anyhow::bail!(
                    "authentication failed (HTTP 401) — the token in \
                     ~/.nexus-cli/auth_token may be stale; restart the backend"
                );
            }
            anyhow::bail!("event stream rejected with HTTP {}", res.status());
        }
        Ok(res)
    }
}

/// Child `nexus-server` kept alive for the TUI's lifetime.
pub struct BackendGuard(Option<tokio::process::Child>);

impl Drop for BackendGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.start_kill();
        }
    }
}

fn is_local_base(base: &str) -> bool {
    let rest = base
        .strip_prefix("http://")
        .or_else(|| base.strip_prefix("https://"))
        .unwrap_or(base);
    rest.starts_with("127.0.0.1") || rest.starts_with("localhost") || rest.starts_with("[::1]")
}

async fn check_status(res: reqwest::Response, what: &str) -> Result<Value> {
    let status = res.status();
    if status.is_success() {
        return Ok(res.json().await.unwrap_or(Value::Null));
    }
    let detail = res
        .json::<Value>()
        .await
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_owned))
        .unwrap_or_else(|| status.to_string());
    Err(anyhow!("{what}: {detail}"))
}

/// Tolerant `/api/commands` parsing: array of `{id|name, description}`.
pub fn parse_commands(value: &Value) -> Vec<CommandItem> {
    let arr = value
        .as_array()
        .cloned()
        .or_else(|| value["commands"].as_array().cloned())
        .unwrap_or_default();
    let mut out: Vec<CommandItem> = Vec::new();
    for item in &arr {
        let id = item["id"]
            .as_str()
            .or_else(|| item["name"].as_str())
            .unwrap_or_default()
            .trim_start_matches('/')
            .to_string();
        if id.is_empty() {
            continue;
        }
        let description = item["description"].as_str().unwrap_or_default().to_string();
        // Server catalog syntax ("/review [commit|last|branch|staged]"):
        // the row hint that teaches a command's arguments. Fall back to
        // the bare command when a payload omits it.
        let syntax = item["syntax"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("/{id}"));
        out.push(CommandItem {
            id,
            description,
            syntax,
        });
    }
    out
}

/// Shared fallback when `/api/commands` is unreachable. Syntax strings
/// mirror the server catalog (`config/commands.rs`) so rows teach each
/// command's arguments even offline.
pub fn fallback_commands() -> Vec<CommandItem> {
    [
        (
            "plan",
            "Research read-only, then propose a plan",
            "/plan <objective>",
        ),
        (
            "go",
            "Execute the approved plan task by task",
            "/go [focus]",
        ),
        ("goal", "Autonomous milestone engine", "/goal <objective>"),
        (
            "review",
            "Code review (commit / branch / staged / tree)",
            "/review [commit|last|branch|staged]",
        ),
        (
            "undo",
            "Restore the last checkpointed file state",
            "/undo [list]",
        ),
        (
            "redo",
            "Re-solve the previous turn with feedback",
            "/redo [what was wrong]",
        ),
        (
            "compact",
            "Summarize history to reclaim context",
            "/compact",
        ),
        ("todo", "Live task checklist", "/todo [clear]"),
        (
            "sessions",
            "Session vault (MongoDB)",
            "/sessions [new|list|load|delete|clear]",
        ),
        (
            "model",
            "Switch model (flash-lite, hydrogen, helium)",
            "/model [lite|hydrogen|helium] [prompt]",
        ),
        (
            "mode",
            "Switch task mode (coding, architect, debug, …)",
            "/mode [code|architect|debug|general|creative] [prompt]",
        ),
        ("new", "Start a fresh session", "/new"),
        ("clear", "Wipe the visible transcript", "/clear"),
        ("doctor", "Environment diagnostics", "/doctor"),
        ("help", "Command help", "/help"),
        (
            "export",
            "Export the conversation",
            "/export [md|html|json]",
        ),
        ("stats", "Session telemetry", "/stats"),
        ("exit", "Quit the terminal UI", "/exit"),
    ]
    .iter()
    .map(|(id, description, syntax)| CommandItem {
        id: (*id).to_string(),
        description: (*description).to_string(),
        syntax: (*syntax).to_string(),
    })
    .collect()
}

/// Spawn the reconnecting SSE reader. Sequences come from the shared
/// counter so HTTP snapshot fetches interleave correctly with frames.
pub fn spawn_sse(
    client: Client,
    seq: Arc<AtomicU64>,
    tx: mpsc::Sender<Frame>,
    connected_tx: mpsc::Sender<bool>,
) {
    tokio::spawn(async move {
        let mut backoff = Duration::from_millis(500);
        loop {
            match run_sse_once(&client, &seq, &tx, &connected_tx).await {
                Ok(()) => {}
                Err(err) => {
                    let _ = connected_tx.try_send(false);
                    eprintln!("nexus-tui: event stream: {err}");
                }
            }
            if tx.is_closed() {
                return;
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(5));
        }
    });
}

async fn run_sse_once(
    client: &Client,
    seq: &AtomicU64,
    tx: &mpsc::Sender<Frame>,
    connected_tx: &mpsc::Sender<bool>,
) -> Result<()> {
    let res = client.open_events().await?;
    let _ = connected_tx.try_send(true);
    let mut stream = res.bytes_stream();
    let mut parser = SseParser::default();
    let mut scratch: Vec<u8> = Vec::new();
    loop {
        if parser.next_payload(&mut scratch) {
            let env: Value = serde_json::from_slice(&scratch).unwrap_or(Value::Null);
            let n = seq.fetch_add(1, Ordering::Relaxed) + 1;
            if tx.send(Frame { seq: n, env }).await.is_err() {
                return Ok(());
            }
            continue;
        }
        match stream.next().await {
            Some(Ok(chunk)) => parser.push(chunk.as_ref()),
            Some(Err(err)) => return Err(anyhow!("event stream error: {err}")),
            None => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_commands_tolerates_shapes() {
        let v = json!([{"id":"/plan","description":"Plan it"},{"name":"go"}]);
        let out = parse_commands(&v);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].id, "plan");
        assert_eq!(out[1].id, "go");
        let wrapped = json!({"commands":[{"id":"help","description":"H"}]});
        assert_eq!(parse_commands(&wrapped).len(), 1);
    }

    #[test]
    fn local_base_detection() {
        assert!(is_local_base("http://127.0.0.1:7421"));
        assert!(is_local_base("http://localhost:7421"));
        assert!(!is_local_base("http://example.com:7421"));
    }

    /// Read one HTTP request head (up to the blank line) off a test socket.
    async fn read_head(sock: &mut tokio::net::TcpStream) {
        use tokio::io::AsyncReadExt as _;
        let mut buf = [0u8; 2048];
        let mut n = 0;
        while n < buf.len() {
            match sock.read(&mut buf[n..]).await {
                Ok(0) | Err(_) => break,
                Ok(m) => {
                    n += m;
                    if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
    }

    /// Regression: the shared client once carried a 30s **total** timeout.
    /// Reqwest's total timeout spans the whole body download, so the
    /// endless SSE stream died at exactly 30s with
    /// `error decoding response body` (Decode <- Body <- TimedOut) and
    /// reconnected on a 30s cycle. Scaled down here: a 200ms REST deadline
    /// must bound finite calls while the SSE stream sails straight past it.
    #[tokio::test]
    async fn sse_stream_outlives_the_rest_timeout() {
        use futures_util::StreamExt as _;
        use std::time::Instant;
        use tokio::io::AsyncWriteExt as _;

        let rest_timeout = Duration::from_millis(200);

        // Minimal SSE server: one chunked frame every 50ms, forever.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            read_head(&mut sock).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
                      transfer-encoding: chunked\r\n\r\n",
                )
                .await;
            let frame = b"data: {\"type\":\"state\"}\n\n";
            loop {
                let mut chunk = format!("{:x}\r\n", frame.len()).into_bytes();
                chunk.extend_from_slice(frame);
                chunk.extend_from_slice(b"\r\n");
                if sock.write_all(&chunk).await.is_err() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });

        let client = Client::build(None, format!("http://{addr}"), rest_timeout).unwrap();

        // The wiring itself: REST carries the deadline, SSE carries none.
        let rest_req = client
            .rest(client.http.get("http://127.0.0.1/api/state"))
            .build()
            .unwrap();
        assert_eq!(rest_req.timeout(), Some(&rest_timeout));
        let sse_req = client
            .auth(client.http.get("http://127.0.0.1/api/events"))
            .build()
            .unwrap();
        assert_eq!(sse_req.timeout(), None);

        // Behaviour: frames keep arriving far beyond the REST deadline,
        // with no decode error tearing the stream down.
        let res = client.open_events().await.unwrap();
        let mut stream = res.bytes_stream();
        let started = Instant::now();
        let mut chunks = 0usize;
        while started.elapsed() < rest_timeout * 6 {
            match tokio::time::timeout(Duration::from_millis(300), stream.next()).await {
                Ok(Some(Ok(_))) => chunks += 1,
                Ok(Some(Err(err))) => {
                    panic!("SSE died after {:?}: {err}", started.elapsed())
                }
                Ok(None) => panic!("SSE ended after {:?}", started.elapsed()),
                Err(_) => {}
            }
        }
        assert!(
            chunks >= 5,
            "expected repeated frames past the REST deadline, got {chunks} in {:?}",
            started.elapsed()
        );
    }

    /// The per-request REST deadline is real: a stalling endpoint fails
    /// fast instead of hanging the UI.
    #[tokio::test]
    async fn rest_calls_keep_their_total_timeout() {
        use std::time::Instant;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                read_head(&mut sock).await;
                // Stall: accept the request, never respond.
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });

        let client =
            Client::build(None, format!("http://{addr}"), Duration::from_millis(200)).unwrap();
        let started = Instant::now();
        let res = client.fetch_state().await;
        assert!(res.is_err(), "stalled REST call must fail, got {res:?}");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "REST deadline did not fire promptly: {:?}",
            started.elapsed()
        );
    }
}
