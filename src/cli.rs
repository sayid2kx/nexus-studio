//! Headless CLI client for the Nexus Studio workspace (`nexus`).
//!
//! The CLI is a *client* of the running `nexus-server`, not a second engine:
//! the browser and the terminal share one session, one transcript and one
//! busy latch, so a single person can use both surfaces at the same time
//! (every surface renders the same streamed turn through the SSE bus).
//!
//! ```bash
//! nexus -p "explain what this repo does" | head -20
//! echo "summarize README.md" | nexus -p -
//! nexus --mode architect "review the auth flow"
//! ```

use anyhow::{Context, Result, anyhow};
use futures_util::{Stream, StreamExt as _};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::gemini::client::SseParser;

/// Backend the CLI talks to when `NEXUS_BACKEND_URL` is unset.
pub const DEFAULT_BACKEND_URL: &str = "http://127.0.0.1:7421";

/// Options for one prompt turn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PromptOptions {
    /// Inline prompt text; `None` reads the prompt from stdin.
    pub inline: Option<String>,
    /// Optional model override for this turn (`flash-lite`, `hydrogen`, …).
    pub model: Option<String>,
    /// Optional task-mode override for this turn (`code`, `architect`, …).
    pub mode: Option<String>,
    /// Emit raw SSE envelopes as JSONL to stdout instead of plain answer
    /// text (Codex `exec --json` style) for scripting/consumption.
    pub json: bool,
}

/// Options for `nexus eval <suite.json>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalOptions {
    /// Path to the JSON eval suite.
    pub suite_path: String,
    /// Optional path to write the JSON report to.
    pub json_out: Option<String>,
}

/// Parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Prompt(PromptOptions),
    Eval(EvalOptions),
    /// Bare `nexus` on a terminal: open the interactive TUI.
    Tui,
    Help,
    Version,
}

/// Parse CLI args (`argv[1..]`). `stdin_is_tty` decides what bare `nexus`
/// means: the interactive TUI on a terminal, "read the prompt from the
/// pipe" otherwise.
pub fn parse_cli(args: &[String], stdin_is_tty: bool) -> CliAction {
    // `nexus eval <suite.json> [--json <report.json>]` — golden-suite runner.
    if args.first().map(String::as_str) == Some("eval") {
        let mut suite_path: Option<String> = None;
        let mut json_out: Option<String> = None;
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "-h" | "--help" => return CliAction::Help,
                "--json" => match args.get(i + 1) {
                    Some(v) => {
                        json_out = Some(v.clone());
                        i += 1;
                    }
                    None => return CliAction::Help,
                },
                other if !other.starts_with('-') && suite_path.is_none() => {
                    suite_path = Some(other.to_string());
                }
                _ => return CliAction::Help,
            }
            i += 1;
        }
        return match suite_path {
            Some(p) => CliAction::Eval(EvalOptions { suite_path: p, json_out }),
            None => CliAction::Help,
        };
    }
    let mut opts = PromptOptions::default();
    let mut prompt_flag = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return CliAction::Help,
            "-V" | "--version" => return CliAction::Version,
            "-p" | "--prompt" => {
                prompt_flag = true;
                // Inline value when present and not `-`/another flag;
                // anything else reads the prompt from stdin.
                match args.get(i + 1).map(String::as_str) {
                    Some("-") => i += 1, // explicit stdin marker
                    Some(v) if !v.is_empty() && !v.starts_with('-') => {
                        opts.inline = Some(v.to_string());
                        i += 1;
                    }
                    _ => {}
                }
            }
            // `nexus -` reads the prompt from stdin too.
            "-" => prompt_flag = true,
            "-m" | "--model" => match args.get(i + 1) {
                Some(v) => {
                    opts.model = Some(v.clone());
                    i += 1;
                }
                None => return CliAction::Help,
            },
            "--mode" => match args.get(i + 1) {
                Some(v) => {
                    opts.mode = Some(v.clone());
                    i += 1;
                }
                None => return CliAction::Help,
            },
            "--json" => opts.json = true,
            // A bare first word is the prompt: `nexus "explain this file"`.
            other if !other.starts_with('-') && opts.inline.is_none() && !prompt_flag => {
                opts.inline = Some(other.to_string());
            }
            _ => return CliAction::Help,
        }
        i += 1;
    }
    if prompt_flag || opts.inline.is_some() || (!stdin_is_tty && args.is_empty()) {
        CliAction::Prompt(opts)
    } else if args.is_empty() {
        // Bare `nexus` in a terminal is the interactive keyword: hand the
        // terminal over to `nexus-tui` (same backend/session as the web UI).
        CliAction::Tui
    } else {
        CliAction::Help
    }
}

pub const HELP_TEXT: &str = "\
◆ nexus — CLI for the Nexus Studio workspace (shares the session with the web UI)

Usage: nexus [OPTIONS] [PROMPT]

  (no arguments)       In a terminal, open the interactive TUI (nexus-tui);
                       when piped, read the prompt from stdin
  PROMPT               Run one prompt through the workspace
  -p, --prompt [TEXT]  Same; without TEXT (or with `-`) the prompt is read
                       from stdin
  -m, --model <ID>     Model for this turn (flash-lite, hydrogen, helium)
      --mode <ID>      Task mode (code, architect, debug, general, creative,
                       medical, tutor)
  eval <SUITE.json>    Run a golden eval suite against the workspace
      --json <PATH>    (with eval) also write the JSON report to PATH
      --json           (with a prompt) emit raw event envelopes as JSONL
  -V, --version        Print the version
  -h, --help           Show this help

Talks to the running backend (NEXUS_BACKEND_URL, default
http://127.0.0.1:7421). The web UI and the CLI share one session, so both can
be used at the same time by one person. Start everything detached with
`bun run services`, then browse the web UI and type `nexus` for the TUI.
Bare `nexus` needs a `nexus-tui` binary next to `nexus`, on PATH, or in
./target/{debug,release} — build one with `cargo build --bin nexus-tui` or
install all three with `cargo install --path . --force`.

Auth: NEXUS_AUTH_TOKEN or ~/.nexus-cli/auth_token.

Examples:
  nexus -p \"explain this repo\"
  echo \"summarize README.md\" | nexus -p -
  nexus --mode architect \"review the auth flow\"
  nexus eval evals/golden.json --json report.json
";

/// Backend base URL from `NEXUS_BACKEND_URL` (trailing slash trimmed).
pub fn backend_url() -> String {
    std::env::var("NEXUS_BACKEND_URL")
        .ok()
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_BACKEND_URL.to_string())
}

/// Bearer token from `NEXUS_AUTH_TOKEN`, else `~/.nexus-cli/auth_token`
/// (the file the server writes and the web UI reads).
pub fn resolve_auth_token() -> Option<String> {
    if let Ok(tok) = std::env::var("NEXUS_AUTH_TOKEN") {
        let tok = tok.trim().to_string();
        if !tok.is_empty() {
            return Some(tok);
        }
    }
    let path = dirs::home_dir()?.join(".nexus-cli").join("auth_token");
    let tok = std::fs::read_to_string(path).ok()?.trim().to_string();
    (!tok.is_empty()).then_some(tok)
}

/// Where a bare `nexus` looks for the interactive TUI, in priority order:
/// next to the `nexus` executable (the `cargo install` layout), then on
/// PATH, then a workspace build under the current directory.
pub fn tui_candidates(exe_dir: Option<&Path>, path_var: Option<&OsStr>, cwd: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe_dir {
        out.push(dir.join("nexus-tui"));
    }
    if let Some(path_var) = path_var {
        out.extend(
            std::env::split_paths(path_var)
                .map(|dir| dir.join("nexus-tui")),
        );
    }
    out.push(cwd.join("target").join("debug").join("nexus-tui"));
    out.push(cwd.join("target").join("release").join("nexus-tui"));
    out
}

/// The first existing `nexus-tui` from [`tui_candidates`].
pub fn find_tui_executable() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    tui_candidates(exe_dir.as_deref(), std::env::var_os("PATH").as_deref(), &cwd)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn read_stdin() -> Result<String> {
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .context("reading the prompt from stdin")?;
    Ok(buf)
}

/// Pull the next SSE payload off the shared event stream.
async fn next_event<S, T>(
    stream: &mut S,
    parser: &mut SseParser,
    scratch: &mut Vec<u8>,
) -> Result<Option<Value>>
where
    S: Stream<Item = Result<T, reqwest::Error>> + Unpin,
    T: AsRef<[u8]>,
{
    loop {
        if parser.next_payload(scratch) {
            // A malformed frame is skipped rather than killing the turn.
            return Ok(Some(
                serde_json::from_slice(scratch).unwrap_or(Value::Null),
            ));
        }
        match stream.next().await {
            Some(Ok(chunk)) => parser.push(chunk.as_ref()),
            Some(Err(err)) => return Err(anyhow!("event stream error: {err}")),
            None => return Ok(None),
        }
    }
}

fn with_auth(
    mut req: reqwest::RequestBuilder,
    token: &Option<String>,
) -> reqwest::RequestBuilder {
    if let Some(tok) = token {
        req = req.header("x-nexus-auth", tok);
    }
    req
}

/// A backend this CLI command started; stopped when the command finishes.
struct SpawnedBackend(Option<std::process::Child>);

impl Drop for SpawnedBackend {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

async fn health_ok(client: &reqwest::Client, base: &str) -> bool {
    matches!(
        client.get(format!("{base}/api/health")).send().await,
        Ok(res) if res.status().is_success()
    )
}

/// Only auto-start a backend for a loopback base URL.
fn is_local_backend(base: &str) -> bool {
    let rest = base.trim_start_matches("http://");
    rest.starts_with("127.0.0.1") || rest.starts_with("localhost") || rest.starts_with("[::1]")
}

/// Reuse the running workspace (e.g. the web UI's backend) or spawn
/// `nexus-server` next to this binary for the duration of the command.
async fn ensure_backend(client: &reqwest::Client, base: &str) -> Result<SpawnedBackend> {
    if health_ok(client, base).await {
        return Ok(SpawnedBackend(None));
    }
    if !is_local_backend(base) {
        anyhow::bail!("cannot reach the workspace backend at {base}");
    }
    let exe = std::env::current_exe().context("locating the nexus executable")?;
    let server = exe.with_file_name("nexus-server");
    if !server.exists() {
        anyhow::bail!(
            "cannot reach the workspace backend at {base} and {} is missing; \
             start it with `cargo run --bin nexus-server` or `bun run dev`",
            server.display()
        );
    }
    let child = std::process::Command::new(&server)
        // stdout must stay pure answer bytes; the server's own logs are
        // dropped so they never interleave with the CLI stream.
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("starting {}", server.display()))?;
    let guard = SpawnedBackend(Some(child));
    // Wait for the listener (cold start loads .env and initializes state).
    for _ in 0..40 {
        if health_ok(client, base).await {
            eprintln!("nexus: started a local workspace backend on {base}");
            return Ok(guard);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    anyhow::bail!("the workspace backend at {base} did not become healthy")
}

/// Run one prompt against the shared workspace. Returns the process exit
/// code: 0 answer produced, 1 the turn reported an error, 2 usage/connection.
pub async fn run_prompt(opts: PromptOptions) -> Result<i32> {
    let prompt = match &opts.inline {
        Some(text) => text.clone(),
        None => read_stdin()?,
    };
    if prompt.trim().is_empty() {
        eprintln!("nexus: empty prompt (pass TEXT, or pipe it on stdin)");
        return Ok(2);
    }

    let base = backend_url();
    // reqwest's rustls backend has no default provider compiled in
    // (`rustls-tls-webpki-roots-no-provider`): install the project's
    // aws-lc-rs provider before the first client is built.
    let _ = crate::crypto::tls::ensure_pqc_crypto_provider();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .build()?;

    // Reuse a running workspace (the web UI's backend) or start one for this
    // command and stop it on exit. This is what makes `nexus` usable on its
    // own AND usable at the same time as the browser: both talk to the same
    // server when one is already up.
    let _backend = ensure_backend(&client, &base).await?;
    // Resolve the token AFTER the backend is up: a freshly started server
    // writes ~/.nexus-cli/auth_token on boot.
    let token = resolve_auth_token();

    // Subscribe BEFORE submitting: SSE has no replay, and the web UI and
    // this CLI consume the same bus.
    let sse = with_auth(client.get(format!("{base}/api/events")), &token)
        .send()
        .await
        .context("opening the event stream")?;
    if !sse.status().is_success() {
        if sse.status() == reqwest::StatusCode::UNAUTHORIZED {
            eprintln!(
                "nexus: authentication failed (HTTP 401) — the token in \
                 ~/.nexus-cli/auth_token may be stale; restart the backend."
            );
        } else {
            eprintln!("nexus: event stream rejected with HTTP {}", sse.status());
        }
        return Ok(2);
    }
    let mut stream = sse.bytes_stream();
    let mut parser = SseParser::default();
    let mut scratch: Vec<u8> = Vec::new();

    // First frame is the state snapshot. A busy workspace means the browser
    // is mid-turn and /api/message would reject this prompt anyway.
    if let Some(first) = next_event(&mut stream, &mut parser, &mut scratch).await?
        && first["type"] == "state"
        && (first["busy"] == true || first["planRunning"] == true)
    {
        eprintln!(
            "nexus: the workspace is busy with another turn; wait for it to \
             finish (or press Stop in the web UI)."
        );
        return Ok(2);
    }

    // Submit the turn on the shared engine.
    let mut body = json!({ "content": prompt });
    if let Some(model) = &opts.model {
        body["model"] = json!(model);
    }
    if let Some(mode) = &opts.mode {
        body["mode"] = json!(mode);
    }
    let res = with_auth(client.post(format!("{base}/api/message")).json(&body), &token)
        .send()
        .await
        .context("submitting the prompt")?;
    if !res.status().is_success() {
        let status = res.status();
        let detail = res
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_owned))
            .unwrap_or_else(|| status.to_string());
        eprintln!("nexus: {detail}");
        return Ok(2);
    }

    // Stream the answer: raw markdown on stdout, notices on stderr.
    // With --json every envelope is echoed as one JSONL line instead.
    let json_mode = opts.json;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut errored = false;
    let mut wrote_output = false;
    while let Some(ev) = next_event(&mut stream, &mut parser, &mut scratch).await? {
        if json_mode {
            println!("{ev}");
        }
        match ev["type"].as_str() {
            Some("streamDelta") => {
                if !json_mode
                    && let Some(text) = ev["text"].as_str() {
                        let _ = out.write_all(text.as_bytes());
                        let _ = out.flush();
                        wrote_output = true;
                    }
            }
            Some("historyCommitted") => {
                // System notices go to stderr so stdout stays pure answer
                // bytes; an "**Error:" notice flips the exit code.
                let item = &ev["item"];
                if item["role"] == "system" {
                    let content = item["content"].as_str().unwrap_or("").trim();
                    if !content.is_empty() {
                        if content.contains("**Error:") {
                            errored = true;
                        }
                        eprintln!("nexus: {content}");
                    }
                }
            }
            Some("permission") => {
                // No interactive gate in a one-shot CLI: approve once
                // (checkpoints still snapshot every touched file), and say
                // so on stderr so the decision is never silent.
                let id = ev["id"].as_str().unwrap_or_default();
                eprintln!(
                    "nexus: auto-approving {} ({})",
                    ev["tool"].as_str().unwrap_or("tool"),
                    ev["target"].as_str().unwrap_or("")
                );
                let _ = with_auth(
                    client
                        .post(format!("{base}/api/permission"))
                        .json(&json!({ "decision": "once", "id": id })),
                    &token,
                )
                .send()
                .await;
            }
            Some("question") => {
                // The question sheet is a browser surface; skip the batch so
                // the turn keeps running, and point the user at the web UI.
                let id = ev["request"]["id"].as_str().unwrap_or_default();
                eprintln!(
                    "nexus: skipping an interactive question (open the web UI \
                     to answer it)"
                );
                let _ = with_auth(
                    client
                        .post(format!("{base}/api/question"))
                        .json(&json!({ "answers": [], "id": id })),
                    &token,
                )
                .send()
                .await;
            }
            Some("lagged") => {
                eprintln!(
                    "nexus: warning: fell behind the event stream; some output \
                     may be missing"
                );
            }
            Some("turnFinished") => break,
            _ => {}
        }
    }
    if wrote_output {
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }
    Ok(if errored { 1 } else { 0 })
}

/// Ask one eval case against the shared workspace and collect the answer
/// text. Each case starts from a fresh session (`POST /api/session/new`) so
/// cases cannot contaminate each other's context, and gated tool calls
/// auto-approve once exactly like the one-shot prompt path.
async fn eval_ask<S, T>(
    client: &reqwest::Client,
    base: &str,
    token: &Option<String>,
    stream: &mut S,
    parser: &mut SseParser,
    scratch: &mut Vec<u8>,
    case: &crate::eval::EvalCase,
) -> Result<(String, u64)>
where
    S: Stream<Item = Result<T, reqwest::Error>> + Unpin,
    T: AsRef<[u8]>,
{
    let _ = with_auth(client.post(format!("{base}/api/session/new")), token)
        .send()
        .await;
    let mut body = json!({ "content": case.prompt });
    if let Some(model) = &case.model {
        body["model"] = json!(model);
    }
    if let Some(mode) = &case.mode {
        body["mode"] = json!(mode);
    }
    let start = std::time::Instant::now();
    let res = with_auth(client.post(format!("{base}/api/message")).json(&body), token)
        .send()
        .await
        .context("submitting the eval prompt")?;
    if !res.status().is_success() {
        let status = res.status();
        let detail = res
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_owned))
            .unwrap_or_else(|| status.to_string());
        anyhow::bail!("eval prompt rejected: {detail}");
    }
    let mut answer = String::new();
    let mut error_note: Option<String> = None;
    while let Some(ev) = next_event(stream, parser, scratch).await? {
        match ev["type"].as_str() {
            Some("streamDelta") => {
                if let Some(text) = ev["text"].as_str() {
                    answer.push_str(text);
                }
            }
            Some("permission") => {
                let id = ev["id"].as_str().unwrap_or_default();
                let _ = with_auth(
                    client
                        .post(format!("{base}/api/permission"))
                        .json(&json!({ "decision": "once", "id": id })),
                    token,
                )
                .send()
                .await;
            }
            Some("question") => {
                let id = ev["request"]["id"].as_str().unwrap_or_default();
                let _ = with_auth(
                    client
                        .post(format!("{base}/api/question"))
                        .json(&json!({ "answers": [], "id": id })),
                    token,
                )
                .send()
                .await;
            }
            Some("historyCommitted") => {
                let item = &ev["item"];
                if item["role"] == "system" {
                    let content = item["content"].as_str().unwrap_or("").trim();
                    if content.contains("**Error:") {
                        error_note = Some(content.to_string());
                    }
                }
            }
            Some("turnFinished") => break,
            _ => {}
        }
    }
    let latency_ms = start.elapsed().as_millis() as u64;
    if answer.trim().is_empty()
        && let Some(note) = error_note
    {
        anyhow::bail!("turn error: {note}");
    }
    Ok((answer, latency_ms))
}

/// Run a golden eval suite (`nexus eval`). Returns the process exit code:
/// 0 every case passed, 1 at least one case failed. The human report goes
/// to stdout; per-case progress and diagnostics go to stderr.
pub async fn run_eval(opts: EvalOptions) -> Result<i32> {
    let suite = crate::eval::EvalSuite::load_file(&opts.suite_path)?;
    let base = backend_url();
    let _ = crate::crypto::tls::ensure_pqc_crypto_provider();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .build()?;
    let _backend = ensure_backend(&client, &base).await?;
    let token = resolve_auth_token();

    let sse = with_auth(client.get(format!("{base}/api/events")), &token)
        .send()
        .await
        .context("opening the event stream")?;
    if !sse.status().is_success() {
        anyhow::bail!("event stream rejected with HTTP {}", sse.status());
    }
    let mut stream = sse.bytes_stream();
    let mut parser = SseParser::default();
    let mut scratch: Vec<u8> = Vec::new();
    if let Some(first) = next_event(&mut stream, &mut parser, &mut scratch).await?
        && first["type"] == "state"
        && (first["busy"] == true || first["planRunning"] == true)
    {
        anyhow::bail!(
            "the workspace is busy with another turn; wait for it to finish \
             (or press Stop in the web UI), then run the eval again"
        );
    }

    eprintln!(
        "nexus eval: running {} case(s) from {:?}",
        suite.cases.len(),
        opts.suite_path
    );
    let mut results = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        eprintln!("nexus eval: {:?} …", case.name);
        let result = match eval_ask(&client, &base, &token, &mut stream, &mut parser, &mut scratch, case)
            .await
        {
            Ok((response, latency_ms)) => crate::eval::score_case(case, &response, latency_ms),
            Err(err) => crate::eval::CaseResult {
                name: case.name.clone(),
                passed: false,
                failures: vec![format!("runner error: {err}")],
                latency_ms: 0,
                response_chars: 0,
            },
        };
        results.push(result);
    }
    let suite_name = if suite.name.is_empty() {
        "unnamed".to_string()
    } else {
        suite.name.clone()
    };
    let report = crate::eval::summarize(&suite_name, results);
    print!("{}", crate::eval::format_report(&report));
    if let Some(out) = &opts.json_out {
        let json = serde_json::to_string_pretty(&report).context("serializing eval report")?;
        std::fs::write(out, json).with_context(|| format!("writing eval report to {out}"))?;
        eprintln!("nexus eval: wrote report to {out}");
    }
    Ok(if report.failed == 0 { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn help_and_version_flags() {
        assert_eq!(parse_cli(&args(&["--help"]), true), CliAction::Help);
        assert_eq!(parse_cli(&args(&["-h"]), true), CliAction::Help);
        assert_eq!(parse_cli(&args(&["-V"]), true), CliAction::Version);
        assert_eq!(parse_cli(&args(&["--version"]), true), CliAction::Version);
    }

    #[test]
    fn prompt_flag_takes_inline_text_or_falls_back_to_stdin() {
        assert_eq!(
            parse_cli(&args(&["-p", "hello"]), true),
            CliAction::Prompt(PromptOptions {
                inline: Some("hello".into()),
                ..Default::default()
            })
        );
        // `-p` alone or `-p -`: read stdin.
        for raw in [&["-p"][..], &["-p", "-"][..]] {
            assert_eq!(
                parse_cli(&args(raw), true),
                CliAction::Prompt(PromptOptions::default()),
                "{raw:?}"
            );
        }
        // `-p` followed by another flag: stdin prompt + the flag applies.
        assert_eq!(
            parse_cli(&args(&["-p", "--mode", "code"]), true),
            CliAction::Prompt(PromptOptions {
                inline: None,
                mode: Some("code".into()),
                ..Default::default()
            })
        );
    }

    #[test]
    fn bare_prompt_and_model_mode_overrides() {
        assert_eq!(
            parse_cli(&args(&["explain this file"]), true),
            CliAction::Prompt(PromptOptions {
                inline: Some("explain this file".into()),
                ..Default::default()
            })
        );
        assert_eq!(
            parse_cli(&args(&["--model", "hydrogen", "--mode", "architect", "-p", "x"]), true),
            CliAction::Prompt(PromptOptions {
                inline: Some("x".into()),
                model: Some("hydrogen".into()),
                mode: Some("architect".into()),
                ..Default::default()
            })
        );
    }

    #[test]
    fn bare_invocation_means_stdin_when_piped_and_tui_on_a_terminal() {
        assert_eq!(
            parse_cli(&[], false),
            CliAction::Prompt(PromptOptions::default())
        );
        assert_eq!(parse_cli(&[], true), CliAction::Tui);
    }

    #[test]
    fn tui_candidates_prefer_sibling_then_path_then_workspace_build() {
        let exe_dir = Path::new("/opt/nexus/bin");
        let path_var =
            std::env::join_paths([Path::new("/usr/bin"), Path::new("/home/u/.cargo/bin")])
                .expect("join test PATH");
        let candidates = tui_candidates(
            Some(exe_dir),
            Some(path_var.as_os_str()),
            Path::new("/repo"),
        );
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/opt/nexus/bin/nexus-tui"),
                PathBuf::from("/usr/bin/nexus-tui"),
                PathBuf::from("/home/u/.cargo/bin/nexus-tui"),
                PathBuf::from("/repo/target/debug/nexus-tui"),
                PathBuf::from("/repo/target/release/nexus-tui"),
            ]
        );
        // No sibling / no PATH: the workspace build is the only fallback.
        let fallback = tui_candidates(None, None, Path::new("/repo"));
        assert_eq!(fallback.len(), 2);
        assert_eq!(fallback[0], PathBuf::from("/repo/target/debug/nexus-tui"));
    }

    #[test]
    fn unknown_flags_and_dangling_values_fall_back_to_help() {
        assert_eq!(parse_cli(&args(&["--nope"]), true), CliAction::Help);
        assert_eq!(parse_cli(&args(&["--model"]), true), CliAction::Help);
        assert_eq!(parse_cli(&args(&["--mode"]), true), CliAction::Help);
    }

    #[test]
    fn eval_subcommand_parses_suite_and_json_out() {
        assert_eq!(
            parse_cli(&args(&["eval", "evals/golden.json"]), true),
            CliAction::Eval(EvalOptions {
                suite_path: "evals/golden.json".into(),
                json_out: None,
            })
        );
        assert_eq!(
            parse_cli(&args(&["eval", "s.json", "--json", "report.json"]), true),
            CliAction::Eval(EvalOptions {
                suite_path: "s.json".into(),
                json_out: Some("report.json".into()),
            })
        );
        // Missing suite or dangling --json falls back to help.
        assert_eq!(parse_cli(&args(&["eval"]), true), CliAction::Help);
        assert_eq!(parse_cli(&args(&["eval", "s.json", "--json"]), true), CliAction::Help);
    }

    #[test]
    fn json_flag_enables_jsonl_prompt_mode() {
        assert_eq!(
            parse_cli(&args(&["--json", "-p", "hello"]), true),
            CliAction::Prompt(PromptOptions {
                inline: Some("hello".into()),
                json: true,
                ..Default::default()
            })
        );
        // Default prompts stay plain-text mode.
        assert_eq!(
            parse_cli(&args(&["-p", "hello"]), true),
            CliAction::Prompt(PromptOptions {
                inline: Some("hello".into()),
                ..Default::default()
            })
        );
    }
}
