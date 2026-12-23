//! Tool execution engine (port of `tools/executor.ts`).
//!
//! Implements all 8 tools 1:1 with the TypeScript executor, the detached
//! process-group runner with SIGTERM→SIGKILL escalation, and the interactive
//! permission gate for mutating tools (`write_file`, `edit_file`, destructive
//! `run_command`).
//!
//! Permission interplay (mirrors TS module-level `findPermissionRequest` /
//! `hasGrant`): a module-singleton [`PermissionService`] decides whether a
//! call needs prompting and holds existing grants. `Always` decisions granted
//! here persist through the same grants file the (locked) permission service
//! uses — the chat layer's own service instance and this one stay in sync via
//! `permission_service()`.

use crate::services::permission::PermissionService;
use crate::types::{ToolCall, ToolContext, ToolResult};
use once_cell::sync::Lazy;
use serde_json::Value;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::future::pending;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

pub const EXECUTE_TOOL_TIMEOUT_MS: u64 = 30000;
pub const MAX_BUSY_WAIT_MS: u64 = 120000;

// ─────────────────────────────────────────────
// Shared process runner with hard timeout
// (port of `runProcessWithTimeout`).
//
// Fixes the "hang forever" class of bugs:
// 1. Killing only the shell leaves grandchildren (backgrounded jobs) holding
//    the stdout/stderr write ends, so awaiting the pipes never reaches EOF.
//    We spawn detached (own process group) and kill the whole group instead
//    (SIGTERM escalation to SIGKILL, delivered shell-free via the `kill`
//    binary on the negative pgid).
// 2. Even if a signal is ignored, a hard deadline resolves the run with
//    whatever output arrived so callers can never deadlock.
// ─────────────────────────────────────────────

/// Result of a spawned run (port of TS `ProcessRunResult`).
#[derive(Debug, Clone, Default)]
pub struct ProcessRunResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i64,
    /// true when the run was killed because it exceeded its timeout
    pub timed_out: bool,
    /// true when the run was killed because of an external cancellation
    pub aborted: bool,
}

/// Per-run controls (port of the TS options object).
#[derive(Debug, Clone)]
pub struct ProcessOpts {
    pub cwd: Option<PathBuf>,
    pub timeout_ms: u64,
    /// default 50_000, hard cap 100_000
    pub max_stdout: usize,
    /// default 10_000, hard cap 50_000
    pub max_stderr: usize,
    /// when false, timeout kill is skipped (internal quick checks only)
    pub enforce_timeout: bool,
    /// External cancellation (e.g. goal-engine Esc).
    pub cancel: Option<CancellationToken>,
    /// Optional standard input passed to the child process before closing stdin.
    pub stdin: Option<String>,
}

impl Default for ProcessOpts {
    fn default() -> Self {
        Self {
            cwd: None,
            timeout_ms: EXECUTE_TOOL_TIMEOUT_MS,
            max_stdout: 50_000,
            max_stderr: 10_000,
            enforce_timeout: true,
            cancel: None,
            stdin: None,
        }
    }
}

/// Permission service singleton used by `execute_tool` (mirrors the TS
/// module-level permission functions). The chat layer can share this via
/// [`permission_service`].
pub static PERMISSIONS: Lazy<PermissionService> = Lazy::new(PermissionService::new);

/// Shared handle to the executor's permission service singleton.
pub fn permission_service() -> &'static PermissionService {
    &PERMISSIONS
}

/// Kill the whole process group of `pgid` with the given signal, shell-free
/// (`kill -TERM -- -<pgid>` / `kill -KILL -- -<pgid>`). No-op on error — the
/// group may already be reaped. The bare `--` is required: without it
/// procps' `/bin/kill` parses the negative pgid as an option and exits 0
/// without sending anything.
async fn kill_process_group(pgid: i32, signal: &'static str) {
    if pgid > 0 {
        let arg = format!("-{pgid}");
        let _ = tokio::process::Command::new("kill")
            .args([signal, "--", arg.as_str()])
            .status()
            .await;
    }
}

/// Append `bytes` to the bounded tail ring, keeping only the last
/// `tail_cap` bytes overall. Chunk-wise: a slice extend plus one front
/// drain per chunk replaces per-byte `pop_front`/`push_back` churn when a
/// command spews megabytes — the retained bytes are identical.
fn push_tail(tail: &mut VecDeque<u8>, tail_cap: usize, bytes: &[u8]) {
    if tail_cap == 0 || bytes.is_empty() {
        return;
    }
    if bytes.len() >= tail_cap {
        tail.clear();
        tail.extend(bytes[bytes.len() - tail_cap..].iter().copied());
        return;
    }
    tail.extend(bytes.iter().copied());
    let excess = tail.len().saturating_sub(tail_cap);
    if excess > 0 {
        tail.drain(..excess);
    }
}

/// One stream → dual-boundary capped buffer (preserves head + tail).
/// When output exceeds cap_bytes, retains command start and failure/exit tail
/// so diagnostics, compiler errors, and test failure summaries are never lost.
async fn read_stream_to_cap<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    cap_bytes: usize,
) -> (String, bool) {
    let mut truncated = false;
    let mut received = 0usize;
    let head_cap = (cap_bytes / 3).max(8 * 1024).min(cap_bytes);
    let tail_cap = cap_bytes.saturating_sub(head_cap);

    let mut head: Vec<u8> = Vec::with_capacity(head_cap);
    let mut tail: VecDeque<u8> = VecDeque::with_capacity(tail_cap);
    let mut chunk = vec![0u8; 16 * 1024];
    let max_drain = cap_bytes.saturating_mul(10).max(1024 * 1024);

    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                received += n;
                let mut rest = &chunk[..n];
                if head.len() < head_cap {
                    let take_head = n.min(head_cap - head.len());
                    head.extend_from_slice(&rest[..take_head]);
                    rest = &rest[take_head..];
                }
                push_tail(&mut tail, tail_cap, rest);

                if received > cap_bytes {
                    truncated = true;
                }
                if received >= max_drain {
                    truncated = true;
                    break;
                }
            }
            Err(_) => break, // stream may error on kill — keep what we have
        }
    }

    if !truncated {
        let mut full = head;
        let (t1, t2) = tail.as_slices();
        full.extend_from_slice(t1);
        full.extend_from_slice(t2);
        (String::from_utf8_lossy(&full).into_owned(), false)
    } else {
        let head_str = String::from_utf8_lossy(&head);
        let (t1, t2) = tail.as_slices();
        let mut tail_vec = Vec::with_capacity(t1.len() + t2.len());
        tail_vec.extend_from_slice(t1);
        tail_vec.extend_from_slice(t2);
        let tail_str = String::from_utf8_lossy(&tail_vec);
        let omitted = received.saturating_sub(head.len() + tail.len());
        let output = format!(
            "{head_str}\n\n[... {omitted} bytes truncated to preserve compiler/test diagnostics ...]\n\n{tail_str}"
        );
        (output, true)
    }
}

/// Re-poll-safe, multi-waiter result slot backed by a `tokio::sync::watch`
/// channel. Spawned tasks `set` their result exactly once; any number of
/// waiters can `wait` concurrently or repeatedly — unlike a pinned
/// `JoinHandle`, which panics when polled again after completion.
#[derive(Clone)]
struct Slot<T> {
    sender: tokio::sync::watch::Sender<Option<T>>,
}

impl<T: Clone + Send + Sync> Slot<T> {
    fn new() -> Self {
        Self {
            sender: tokio::sync::watch::channel(None).0,
        }
    }

    fn set(&self, value: T) {
        self.sender.send_replace(Some(value));
    }

    /// Resolves as soon as the slot is set. Safe to drop mid-wait (e.g. in a
    /// racing select arm) and safe to await again afterwards.
    async fn wait(&self) -> T {
        let mut rx = self.sender.subscribe();
        while rx.borrow().is_none() {
            let _ = rx.changed().await;
        }
        rx.borrow().clone().expect("slot was just set")
    }

    /// Like [`Slot::wait`] but resolves without cloning the payload — for
    /// waiters that only need the completion signal (the full output strings
    /// are cloned once, by the final reader, not per racer).
    async fn wait_ready(&self) {
        let mut rx = self.sender.subscribe();
        while rx.borrow().is_none() {
            let _ = rx.changed().await;
        }
    }
}

/// Wait until all three spawned tasks of a run finished (their slots set).
async fn wait_all(
    wait_slot: &Slot<Option<std::process::ExitStatus>>,
    out_slot: &Slot<(String, bool)>,
    err_slot: &Slot<(String, bool)>,
) {
    out_slot.wait_ready().await;
    err_slot.wait_ready().await;
    wait_slot.wait_ready().await;
}

/// Scrub sensitive credentials and tokens from the child process environment.
fn scrub_sensitive_env(cmd: &mut tokio::process::Command) {
    let sensitive_exact = [
        "GEMINI_API_KEY",
        "MONGODB_URI",
        "NEXUS_AUTH_TOKEN",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "AWS_SESSION_TOKEN",
        "GITHUB_TOKEN",
        "GH_TOKEN",
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
    ];
    for key in sensitive_exact {
        cmd.env_remove(key);
    }
    for (k, _) in std::env::vars() {
        let upper = k.to_ascii_uppercase();
        if upper.contains("SECRET")
            || upper.contains("PASSWORD")
            || upper.ends_with("_TOKEN")
            || upper.ends_with("_KEY")
            || upper.starts_with("NEXUS_")
        {
            cmd.env_remove(&k);
        }
    }
}

/// Spawn `argv` detached (own process group), collect capped stdout/stderr,
/// and enforce a hard timeout with SIGTERM→SIGKILL escalation.
pub async fn run_process(argv: &[&str], opts: &ProcessOpts) -> anyhow::Result<ProcessRunResult> {
    let timeout_ms = if opts.timeout_ms < 1000 {
        1000
    } else {
        opts.timeout_ms.min(MAX_BUSY_WAIT_MS)
    };
    let max_stdout = opts.max_stdout.min(100_000);
    let max_stderr = opts.max_stderr.min(50_000);

    // Pre-cancelled signal: terminate immediately — nothing was run.
    if opts
        .cancel
        .as_ref()
        .map(|c| c.is_cancelled())
        .unwrap_or(false)
    {
        return Ok(ProcessRunResult {
            exit_code: -1,
            aborted: true,
            ..Default::default()
        });
    }

    let mut cmd = tokio::process::Command::new(argv[0]);
    cmd.args(&argv[1..]);
    if let Some(cwd) = &opts.cwd
        && !cwd.as_os_str().is_empty()
    {
        cmd.current_dir(cwd);
    }
    use std::process::Stdio;
    cmd.stdin(if opts.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .env("FORCE_COLOR", "0") // tools must not emit ANSI styling
    .env("PYTHONUNBUFFERED", "1")
    .env("PYTHONIOENCODING", "utf-8");
    scrub_sensitive_env(&mut cmd);
    #[cfg(unix)]
    cmd.process_group(0); // detached → group-wide kill is possible

    let mut child = cmd.spawn().map_err(|e| anyhow::anyhow!("{e}"))?;
    let pgid = child.id().unwrap_or(0) as i32;

    if let (Some(mut stdin_pipe), Some(stdin_data)) = (child.stdin.take(), opts.stdin.clone()) {
        tokio::spawn(async move {
            let _ = stdin_pipe.write_all(stdin_data.as_bytes()).await;
            let _ = stdin_pipe.shutdown().await;
        });
    }

    let stdout_pipe = child.stdout.take().expect("stdout piped");
    let stderr_pipe = child.stderr.take().expect("stderr piped");
    // Results are shared through watch-backed `Slot`s instead of pinned
    // `JoinHandle`s: slots can be awaited any number of times, from any
    // number of racers, without the "JoinHandle polled after completion"
    // panic that makes re-racing the same pinned future unsound.
    let out_slot = Slot::<(String, bool)>::new();
    let err_slot = Slot::<(String, bool)>::new();
    let wait_slot = Slot::<Option<std::process::ExitStatus>>::new();
    tokio::spawn({
        let slot = out_slot.clone();
        async move {
            let result = read_stream_to_cap(stdout_pipe, max_stdout).await;
            slot.set(result);
        }
    });
    tokio::spawn({
        let slot = err_slot.clone();
        async move {
            let result = read_stream_to_cap(stderr_pipe, max_stderr).await;
            slot.set(result);
        }
    });
    tokio::spawn({
        let slot = wait_slot.clone();
        async move {
            let status = child.wait().await.ok();
            slot.set(status);
        }
    });

    let mut timed_out = false;
    let mut aborted = false;
    let mut status: Option<std::process::ExitStatus> = None;

    let mut timer: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> =
        if opts.enforce_timeout {
            Box::pin(tokio::time::sleep(Duration::from_millis(timeout_ms)))
        } else {
            Box::pin(pending())
        };
    let cancel = opts.cancel.clone();

    {
        // Phase 1: race exit / timeout / external cancel.
        enum Phase {
            Exit(Option<std::process::ExitStatus>),
            TimedOut,
            Cancelled,
        }
        let phase = tokio::select! {
            st = wait_slot.wait() => Phase::Exit(st),
            _ = timer.as_mut() => Phase::TimedOut,
            _ = async {
                match cancel {
                    Some(t) => t.cancelled().await,
                    None => std::future::pending().await,
                }
            } => Phase::Cancelled,
        };

        match phase {
            Phase::Exit(st) => {
                status = st;
                // Pipes may still stream (grandchildren hold write ends).
                // Race the readers against the still-armed timer — if the
                // timer wins, the whole group is killed exactly like TS.
                let mut timer_won = false;
                tokio::select! {
                    _ = wait_all(&wait_slot, &out_slot, &err_slot) => {}
                    _ = timer.as_mut() => { timer_won = true; }
                }
                if timer_won {
                    timed_out = true;
                    kill_process_group(pgid, "-TERM").await;
                    if tokio::time::timeout(
                        Duration::from_secs(2),
                        wait_all(&wait_slot, &out_slot, &err_slot),
                    )
                    .await
                    .is_err()
                    {
                        kill_process_group(pgid, "-KILL").await;
                        let _ = tokio::time::timeout(
                            Duration::from_secs(5),
                            wait_all(&wait_slot, &out_slot, &err_slot),
                        )
                        .await;
                    }
                }
            }
            Phase::TimedOut => {
                timed_out = true;
                kill_process_group(pgid, "-TERM").await;
                if tokio::time::timeout(
                    Duration::from_secs(2),
                    wait_all(&wait_slot, &out_slot, &err_slot),
                )
                .await
                .is_err()
                {
                    // Escalate if the group ignores SIGTERM.
                    kill_process_group(pgid, "-KILL").await;
                    let _ = tokio::time::timeout(
                        Duration::from_secs(5),
                        wait_all(&wait_slot, &out_slot, &err_slot),
                    )
                    .await;
                }
            }
            Phase::Cancelled => {
                aborted = true;
                kill_process_group(pgid, "-KILL").await;
                let _ = tokio::time::timeout(
                    Duration::from_secs(30),
                    wait_all(&wait_slot, &out_slot, &err_slot),
                )
                .await;
            }
        }
    }

    // Bounded final status collection (callers can never deadlock).
    if status.is_none() {
        status = tokio::time::timeout(Duration::from_secs(10), wait_slot.wait())
            .await
            .ok() // channel never closes — the slot lives in the spawned task
            .flatten();
    }

    let (out, _) = tokio::time::timeout(Duration::from_secs(10), out_slot.wait())
        .await
        .ok() // bounded — a stuck reader is abandoned, never blocks the caller
        .unwrap_or_default();
    let (err, _) = tokio::time::timeout(Duration::from_secs(10), err_slot.wait())
        .await
        .ok()
        .unwrap_or_default();

    Ok(ProcessRunResult {
        stdout: out,
        stderr: err,
        exit_code: status.map(|s| s.code().map_or(-1, i64::from)).unwrap_or(-1),
        timed_out,
        aborted: aborted && !timed_out,
    })
}

/// Simplified runner (kept stub signature): run a shell command in `cwd`
/// with `timeout_ms` and get `(exit_code, stdout)` — used by the goal engine.
pub async fn run_process_with_timeout(
    command: String,
    cwd: PathBuf,
    timeout_ms: u64,
) -> anyhow::Result<(i64, String)> {
    let argv = ["bash", "-c", command.as_str()];
    let cwd_opt = if cwd.as_os_str().is_empty() {
        None
    } else {
        Some(cwd)
    };
    let opts = ProcessOpts {
        cwd: cwd_opt,
        timeout_ms,
        ..ProcessOpts::default()
    };
    let result = run_process(&argv, &opts).await?;
    Ok((result.exit_code, result.stdout))
}

// ─────────────────────────────────────────────
// Small shared helpers (TS `String()` / `Number()` coercions, paths)
// ─────────────────────────────────────────────

/// Lexical normalize dropping `.` and resolving `..` without touching symlinks.
fn normalize_lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let root_abs = p.is_absolute();
    for comp in p.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() && !root_abs {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// Resolve a user/model-supplied path string relative to `cwd`, expanding
/// leading `~` / `~/` to the user's home directory (matching `PermissionService`).
pub fn resolve_path_in(cwd: &Path, p: &str) -> PathBuf {
    let trimmed = p.trim();
    if trimmed.is_empty() {
        return normalize_lexical(cwd);
    }
    if trimmed == "~"
        && let Some(home) = dirs::home_dir()
    {
        return normalize_lexical(&home);
    }
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return normalize_lexical(&home.join(rest));
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return normalize_lexical(path);
    }
    normalize_lexical(&cwd.join(path))
}

/// Port of `path.resolve` for single string paths (relative to `current_dir`).
pub fn resolve_path(p: &str) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    resolve_path_in(&cwd, p)
}

/// Lexical `path.relative(from, to)` (both are expected absolute, same root).
fn relative_path(from: &Path, to: &Path) -> String {
    let f: Vec<_> = from.components().collect();
    let t: Vec<_> = to.components().collect();
    let mut common = 0usize;
    while common < f.len() && common < t.len() && f[common] == t[common] {
        common += 1;
    }
    if common == f.len() && common == t.len() {
        return String::new(); // same path → '' (TS relative → '', callers keep the absolute)
    }
    let mut rel = PathBuf::new();
    for _ in common..f.len() {
        rel.push("..");
    }
    for comp in &t[common..] {
        rel.push(comp.as_os_str());
    }
    rel.to_string_lossy().into_owned()
}

fn str_arg(args: &Value, key: &str) -> String {
    match args.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// JS-like `Number(x)` coercion (NaN for non-numeric strings).
fn num_arg(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}

/// JS-like `Number(x) || default` (NaN/0 → default).
fn num_or(v: Option<&Value>, default: f64) -> f64 {
    let n = num_arg(v);
    if n.is_nan() || n == 0.0 { default } else { n }
}

/// JS-like `Math.max(1, Math.floor(Number(x) || 0))`.
fn floored_min_1(v: Option<&Value>) -> i64 {
    let n = num_arg(v);
    let floored = if n.is_nan() { 0.0 } else { n.floor() };
    floored.max(1.0) as i64
}

/// JS-like `Boolean(x)`.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(_)) => true,
    }
}

fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn tail_chars(s: &str, n: usize) -> String {
    let total = s.chars().count();
    s.chars().skip(total.saturating_sub(n)).collect()
}

fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    la.cmp(&lb).then_with(|| a.cmp(b))
}

fn line_count_text(s: &str) -> usize {
    s.split('\n').count()
}

fn count_occurrences(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0usize;
    let mut search_from = 0usize;
    while let Some(idx) = haystack[search_from..].find(needle) {
        count += 1;
        search_from += idx + needle.len();
        if search_from >= haystack.len() {
            break;
        }
    }
    count
}

fn normalize_line_breaks(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn strip_trailing(s: &str) -> String {
    s.split('\n')
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

fn uniqueness_error(file_path: &str, matches: usize, replace_all: bool) -> String {
    if replace_all {
        return format!(
            "replace_all was requested but the target text is missing from {file_path}."
        );
    }
    format!(
        "Target text appears {} times in {}. Provide a larger `old_text` with surrounding lines to make it UNAMBIGUOUS, or set `replace_all: true` if every occurrence is intentional.",
        matches, file_path
    )
}

// ─────────────────────────────────────────────
// Output sanitization — delegates to `crate::utils::tool_output::sanitize_tool_bytes`.
// ─────────────────────────────────────────────

fn sanitize_tool_bytes(text: &str) -> String {
    crate::utils::tool_output::sanitize_tool_bytes(text)
}

// ─────────────────────────────────────────────
// Tool implementations
// ─────────────────────────────────────────────

pub(crate) async fn exec_read_file(args: &Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let file_path = resolve_path_in(cwd, &str_arg(args, "path"));
    let path_str = file_path.to_string_lossy().into_owned();

    let stat = match tokio::fs::metadata(&file_path).await {
        Ok(s) => s,
        Err(_) => return ToolResult::err(format!("File not found: {path_str}"), dur()),
    };
    if stat.is_dir() {
        return ToolResult::err(
            format!("Path is a directory, not a file: {path_str}"),
            dur(),
        );
    }
    // Limit file size to 512KB on read
    if stat.len() > 512_000 {
        return ToolResult::err(
            format!(
                "File too large ({:.1}KB). Max: 500KB",
                stat.len() as f64 / 1024.0
            ),
            dur(),
        );
    }
    let bytes = match tokio::fs::read(&file_path).await {
        Ok(b) => b,
        Err(e) => return ToolResult::err(format!("Failed to read file: {e}"), dur()),
    };
    // Reject binary files instead of sending mojibake to the model.
    let content = match String::from_utf8(bytes) {
        Ok(c) => c,
        Err(_) => {
            return ToolResult::err(
                format!("File appears to be binary or non-UTF-8: {path_str}"),
                dur(),
            );
        }
    };

    let lines: Vec<&str> = content.split('\n').collect();
    let total_lines = lines.len() as i64;
    let has_offset = args.get("offset").map(|v| !v.is_null()).unwrap_or(false);
    let has_limit = args.get("limit").map(|v| !v.is_null()).unwrap_or(false);
    let offset_line = if has_offset {
        floored_min_1(args.get("offset"))
    } else {
        1
    };
    if has_offset && offset_line > total_lines {
        return ToolResult::err(
            format!("Offset {offset_line} is past the end of the file ({total_lines} lines)."),
            dur(),
        );
    }
    let limit_lines: i64 = if has_limit {
        floored_min_1(args.get("limit")).min(2000)
    } else {
        total_lines - offset_line + 1
    };

    let start0 = offset_line - 1; // 0-based index (may exceed EOF — see note)
    let end_line: i64 = total_lines.min(start0 + limit_lines); // exclusive
    let from = start0.clamp(0, total_lines) as usize;
    let to = end_line.clamp(from as i64, total_lines) as usize;
    let slice = &lines[from..to];
    let displayed_start = start0 + 1;

    // `cat -n` style numbering — anchors edits to exact stable line numbers.
    // Width matches JS `String(endLine).padStart(3).length`.
    let number_width = (end_line.to_string().len()).max(3);
    let mut range_text = String::with_capacity(16 * 1024);
    for (i, line) in slice.iter().enumerate() {
        let _ = writeln!(
            range_text,
            "{:>width$}\t{}",
            displayed_start + i as i64,
            line,
            width = number_width
        );
    }
    if !range_text.is_empty() {
        range_text.pop(); // drop the trailing newline (TS `.join('\n')`)
    }

    // Cap the returned text so one read cannot blow the model context window
    const RETURN_CAP: usize = 64_000;
    let mut output_content = range_text;
    let mut was_capped = false;
    if output_content.chars().count() > RETURN_CAP {
        was_capped = true;
        let head = take_chars(&output_content, RETURN_CAP / 2);
        let tail = tail_chars(&output_content, RETURN_CAP.div_ceil(4));
        let total = output_content.chars().count();
        output_content = format!(
            "{head}\n... [file truncated — showing first {} and last {} characters of {total}; use read_file with offset and limit to inspect specific line ranges] ...\n{tail}",
            RETURN_CAP / 2,
            RETURN_CAP.div_ceil(4),
        );
    }

    let range_note = if has_offset || has_limit {
        let shown_to = end_line.min(displayed_start + slice.len() as i64 - 1);
        format!(" (showing {displayed_start}–{shown_to} of {total_lines})")
    } else if was_capped {
        " (truncated; use offset/limit for targeted line ranges)".to_string()
    } else {
        String::new()
    };
    ToolResult::ok(
        format!(
            "File: {path_str} ({total_lines} lines, {} bytes){range_note}\n\n{output_content}",
            stat.len()
        ),
        dur(),
    )
}

pub(crate) async fn exec_write_file(args: &Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let file_path = resolve_path_in(cwd, &str_arg(args, "path"));
    let path_str = file_path.to_string_lossy().into_owned();
    let content = match args.get("content") {
        Some(Value::String(s)) => s.clone(),
        _ => {
            return ToolResult::err("write_file requires a string `content` argument.", dur());
        }
    };

    // Create parent directories if needed
    if let Some(dir) = file_path.parent()
        && !dir.as_os_str().is_empty()
        && let Err(e) = tokio::fs::create_dir_all(dir).await
    {
        return ToolResult::err(format!("Failed to write file: {e}"), dur());
    }

    if let Err(e) = tokio::fs::write(&file_path, &content).await {
        return ToolResult::err(format!("Failed to write file: {e}"), dur());
    }
    ToolResult::ok(
        format!(
            "Written {} lines ({} bytes) to {path_str}",
            line_count_text(&content),
            content.chars().count()
        ),
        dur(),
    )
}

fn list_dir_walk<'a>(
    current: &'a Path,
    depth: u8,
    prefix: &'a str,
    recursive: bool,
    entries: &'a mut Vec<String>,
    truncated: &'a mut bool,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        if depth > 3 {
            return;
        }
        if entries.len() >= 300 {
            *truncated = true;
            return;
        }
        let mut rd = match tokio::fs::read_dir(current).await {
            Ok(rd) => rd,
            // Unreadable directory (permissions etc.) — note it, keep going
            Err(_) => {
                entries.push(format!("{prefix}⚠ [unreadable: {}]", current.display()));
                return;
            }
        };
        let mut items: Vec<(String, bool)> = Vec::new();
        while let Ok(Some(item)) = rd.next_entry().await {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let is_dir = item.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
            items.push((name, is_dir));
        }
        items.sort_by(|a, b| {
            // Directories first, then files
            match (a.1, b.1) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                _ => locale_cmp(&a.0, &b.0),
            }
        });

        for (name, is_dir) in items {
            if entries.len() >= 300 {
                *truncated = true;
                break;
            }
            let full_path = current.join(&name);
            if is_dir {
                entries.push(format!("{prefix}📁 {name}/"));
                if recursive {
                    list_dir_walk(
                        &full_path,
                        depth + 1,
                        &format!("{prefix}  "),
                        recursive,
                        entries,
                        truncated,
                    )
                    .await;
                }
            } else {
                match tokio::fs::metadata(&full_path).await {
                    Ok(stat) => {
                        let size = stat.len();
                        let size_text = if size < 1024 {
                            format!("{size}B")
                        } else {
                            format!("{:.1}KB", size as f64 / 1024.0)
                        };
                        entries.push(format!("{prefix}📄 {name} ({size_text})"));
                    }
                    // Broken symlink / permission error on this entry only.
                    Err(_) => entries.push(format!("{prefix}⚠ {name} [inaccessible]")),
                }
            }
        }
    })
}

pub(crate) async fn exec_list_directory(args: &Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let path_arg = str_arg(args, "path");
    let dir_path = resolve_path_in(
        cwd,
        if path_arg.trim().is_empty() {
            "."
        } else {
            path_arg.as_str()
        },
    );
    let dir_str = dir_path.to_string_lossy().into_owned();
    let recursive = truthy(args.get("recursive"));

    if tokio::fs::metadata(&dir_path).await.is_err() {
        return ToolResult::err(format!("Directory not found: {dir_str}"), dur());
    }

    let mut entries: Vec<String> = Vec::new();
    let mut truncated = false;
    list_dir_walk(&dir_path, 0, "", recursive, &mut entries, &mut truncated).await;
    let cap_note = if truncated {
        "\n... [listing truncated at 300 entries]"
    } else {
        ""
    };
    ToolResult::ok(
        format!("Directory: {dir_str}\n\n{}{cap_note}", entries.join("\n")),
        dur(),
    )
}

fn format_dual_boundary(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let head_chars = (max_chars / 3).max(2000).min(max_chars);
    let tail_chars = max_chars.saturating_sub(head_chars);
    let head: String = text.chars().take(head_chars).collect();
    let tail: String = text.chars().skip(count.saturating_sub(tail_chars)).collect();
    let omitted = count.saturating_sub(head_chars + tail_chars);
    format!("{head}\n\n[... {omitted} characters omitted to preserve failure diagnostics ...]\n\n{tail}")
}

fn looks_like_server_command(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    [
        " dev",
        ":dev",
        " serve",
        " server",
        "watch",
        "nodemon",
        "http.server",
        "uvicorn",
        "next start",
        "vite",
        "cargo run",
        "nexus-server",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub(crate) async fn exec_run_command(
    args: &Value,
    default_cwd: &Path,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let command = str_arg(args, "command");
    if command.is_empty() || command.trim() == "" {
        return ToolResult::err(
            "run_command requires a non-empty `command` string argument.",
            dur(),
        );
    }

    let cwd_arg = str_arg(args, "cwd");
    let cwd = if cwd_arg.trim().is_empty() {
        default_cwd.exists().then(|| default_cwd.to_path_buf())
    } else {
        Some(resolve_path_in(default_cwd, &cwd_arg))
    };
    let timeout = num_or(args.get("timeout"), 30_000.0) as u64;
    let argv = ["bash", "-c", command.as_str()];
    let result = run_process(
        &argv,
        &ProcessOpts {
            cwd,
            timeout_ms: timeout,
            cancel,
            ..ProcessOpts::default()
        },
    )
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => return ToolResult::err(format!("Failed to run command: {e}"), dur()),
    };

    // Commands frequently emit ANSI styling even with FORCE_COLOR=0 —
    // sanitize escape fragments at the source.
    let stdout = sanitize_tool_bytes(&result.stdout);
    let stderr = sanitize_tool_bytes(&result.stderr);

    let server_hint = result.timed_out && looks_like_server_command(&command);
    let mut sections: Vec<String> = vec![
        format!("$ {command}"),
        if result.timed_out {
            if server_hint {
                "TIMED OUT after timeout limit (process group terminated). Tip: this looks like a long-running server or watcher — use `manage_process` with action=\"start\" to run it in the background and inspect logs with action=\"logs\".".to_string()
            } else {
                "TIMED OUT after timeout limit (process group terminated)".to_string()
            }
        } else {
            format!("Exit code: {}", result.exit_code)
        },
    ];
    if !stdout.is_empty() {
        sections.push(format!("\n--- stdout ---\n{}", format_dual_boundary(&stdout, 50_000)));
    }
    if !stderr.is_empty() {
        sections.push(format!("\n--- stderr ---\n{}", format_dual_boundary(&stderr, 15_000)));
    }

    let success = !result.timed_out && !result.aborted && result.exit_code == 0;
    ToolResult {
        success,
        output: Some(sections.join("\n")),
        error: if result.aborted {
            Some("Command aborted by user".to_string())
        } else if result.timed_out {
            if server_hint {
                Some("Command timed out and was terminated (use `manage_process` with action=\"start\" for persistent servers/watchers)".to_string())
            } else {
                Some("Command timed out and was terminated".to_string())
            }
        } else if result.exit_code != 0 {
            Some(format!("Command exited with code {}", result.exit_code))
        } else {
            None
        },
        duration_ms: dur(),
    }
}

pub(crate) async fn exec_search_files(
    args: &Value,
    cwd: &Path,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let pattern = str_arg(args, "pattern").trim().to_string();
    let path_arg = str_arg(args, "path");
    let search_path = resolve_path_in(
        cwd,
        if path_arg.trim().is_empty() {
            "."
        } else {
            path_arg.as_str()
        },
    );
    let search_str = search_path.to_string_lossy().into_owned();
    let content_search = truthy(args.get("content_search"));

    if content_search {
        // Content search in a SINGLE grep pass: `-r -n -m 3` returns live
        // match lines (file:lineNo:text) for every matching file, which
        // yields both the file list AND line-numbered context at once.
        let argv: Vec<&str> = vec![
            "grep",
            "-r",
            "-n",
            "-I",
            "-m",
            "3",
            "--exclude-dir=node_modules",
            "--exclude-dir=.git",
            "--exclude-dir=target",
            "--exclude-dir=dist",
            "--exclude-dir=build",
            "--exclude-dir=.next",
            "--exclude-dir=.cache",
            "--exclude-dir=coverage",
            "--exclude-dir=venv",
            "--exclude-dir=.venv",
            "--exclude-dir=__pycache__",
            "-e",
            pattern.as_str(),
            "--",
            search_str.as_str(),
        ];
        let result = run_process(
            &argv,
            &ProcessOpts {
                timeout_ms: 60_000,
                max_stdout: 100_000,
                cancel,
                ..ProcessOpts::default()
            },
        )
        .await;

        let result = match result {
            Ok(r) => r,
            Err(e) => return ToolResult::err(format!("Search failed: {e}"), dur()),
        };
        if result.aborted {
            return ToolResult::err("Search aborted by user", dur());
        }
        if result.exit_code > 1 {
            // grep exit code 2 = real error (bad option, unreadable dir...)
            let stderr_head = take_chars(result.stderr.trim(), 300);
            return ToolResult::err(
                format!(
                    "grep failed ({}): {}",
                    if result.stderr.trim().is_empty() {
                        "no stderr".to_string()
                    } else {
                        stderr_head
                    },
                    result.exit_code
                ),
                dur(),
            );
        }

        let match_lines: Vec<&str> = result
            .stdout
            .split('\n')
            .filter(|l| !l.is_empty())
            .collect();
        if match_lines.is_empty() {
            return ToolResult::ok(
                format!("No files containing \"{pattern}\" found in {search_str}"),
                dur(),
            );
        }

        // Group `path:lineNo:text` lines by file. The text portion may itself
        // contain colons, so walk the colon-separated segments until one is
        // purely numeric (the line number).
        let mut matches_by_file: Vec<(String, Vec<String>)> = Vec::new();
        fn lines_for<'a>(
            map: &'a mut Vec<(String, Vec<String>)>,
            file: &str,
        ) -> &'a mut Vec<String> {
            if let Some(pos) = map.iter().position(|(f, _)| f == file) {
                return &mut map[pos].1;
            }
            map.push((file.to_string(), Vec::new()));
            let last = map.len() - 1;
            &mut map[last].1
        }
        for line in match_lines {
            let mut file = line;
            let mut rest = "";
            let mut probe = line.find(':');
            while let Some(sep) = probe {
                let after = &line[sep + 1..];
                let next_colon = after.find(':');
                let segment = match next_colon {
                    Some(n) => &after[..n],
                    None => after,
                };
                if !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit()) {
                    file = &line[..sep];
                    rest = match next_colon {
                        Some(n) => &after[n + 1..],
                        None => "",
                    };
                    break;
                }
                probe = line[sep + 1..].find(':').map(|off| sep + 1 + off);
            }
            let lines_vec = lines_for(&mut matches_by_file, file);
            if lines_vec.len() < 3 {
                lines_vec.push(rest.to_string());
            }
        }

        let all_files: Vec<&(String, Vec<String>)> = matches_by_file.iter().collect();
        let shown_count = all_files.len().min(20);
        let mut results: Vec<String> = Vec::new();
        for entry in all_files.iter().take(20) {
            let rel_path = relative_path(&search_path, Path::new(&entry.0));
            let rel_path = if rel_path.is_empty() {
                entry.0.as_str()
            } else {
                rel_path.as_str()
            };
            results.push(format!("📄 {rel_path}\n{}", entry.1.join("\n")));
        }

        let hidden_count = all_files.len() - shown_count;
        let hidden_note = if hidden_count > 0 {
            format!(
                "\n\n... [{hidden_count} more file(s) omitted — narrow the search path for detail]"
            )
        } else {
            String::new()
        };

        return ToolResult::ok(
            format!(
                "Found {} file(s) containing \"{pattern}\":\n\n{}{hidden_note}",
                all_files.len(),
                results.join("\n\n")
            ),
            dur(),
        );
    }

    // File name search using find
    // Supports glob patterns like "*.ts", "**/*.ts", "src/**/*.tsx", and
    // fuzzy names like "executor"
    let clean_pattern = pattern.strip_prefix("**/").unwrap_or(&pattern);
    let excluded = [
        "*/node_modules/*",
        "*/.git/*",
        "*/target/*",
        "*/dist/*",
        "*/build/*",
        "*/.next/*",
        "*/venv/*",
        "*/.venv/*",
        "*/__pycache__/*",
    ];
    let path_glob = format!("*{}*", clean_pattern.replace("**/", ""));
    let fuzzy = format!("*{clean_pattern}*");
    let mut find_args: Vec<&str> = vec!["find", search_str.as_str()];
    if clean_pattern.contains('/') {
        find_args.extend(["-path", path_glob.as_str()]);
    } else if clean_pattern.contains('*') || clean_pattern.contains('?') {
        find_args.extend(["-name", clean_pattern]);
    } else {
        find_args.extend(["-iname", fuzzy.as_str()]);
    }
    for e in excluded {
        find_args.extend(["-not", "-path", e]);
    }

    let proc_result = run_process(
        &find_args,
        &ProcessOpts {
            timeout_ms: 60_000,
            max_stdout: 100_000,
            cancel,
            ..ProcessOpts::default()
        },
    )
    .await;
    let proc_result = match proc_result {
        Ok(r) => r,
        Err(e) => return ToolResult::err(format!("Search failed: {e}"), dur()),
    };
    if proc_result.aborted {
        return ToolResult::err("Search aborted by user", dur());
    }
    // find exits 0 normally; 1 means error during traversal — still surface
    // what we got if we collected matches.
    let files: Vec<&str> = proc_result
        .stdout
        .trim()
        .split('\n')
        .filter(|l| !l.is_empty())
        .collect();

    if files.is_empty() && proc_result.exit_code != 0 && !proc_result.stderr.is_empty() {
        return ToolResult::err(
            format!(
                "find failed: {}",
                take_chars(proc_result.stderr.trim(), 300)
            ),
            dur(),
        );
    }
    if files.is_empty() {
        return ToolResult::ok(
            format!("No files matching \"{pattern}\" found in {search_str}"),
            dur(),
        );
    }

    let results: Vec<String> = files
        .iter()
        .take(50)
        .map(|f| {
            let rel = relative_path(&search_path, Path::new(*f));
            let rel = if rel.is_empty() { *f } else { rel.as_str() };
            format!("📄 {rel}")
        })
        .collect();

    ToolResult::ok(
        format!(
            "Found {} file(s) matching \"{pattern}\":\n\n{}",
            files.len(),
            results.join("\n")
        ),
        dur(),
    )
}

pub(crate) async fn exec_edit_file(args: &Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let file_path = resolve_path_in(cwd, &str_arg(args, "path"));
    let path_str = file_path.to_string_lossy().into_owned();
    let old_text = str_arg(args, "old_text");
    let new_text = str_arg(args, "new_text");
    let replace_all = truthy(args.get("replace_all"));

    if old_text == new_text {
        return ToolResult::err(
            "`old_text` and `new_text` are identical — no edit needed.",
            dur(),
        );
    }

    if tokio::fs::metadata(&file_path).await.is_err() {
        return ToolResult::err(format!("File not found: {path_str}"), dur());
    }

    let bytes = match tokio::fs::read(&file_path).await {
        Ok(b) => b,
        Err(e) => return ToolResult::err(format!("Failed to edit file: {e}"), dur()),
    };
    let raw_content = String::from_utf8_lossy(&bytes).into_owned();
    let is_crlf = raw_content.contains("\r\n");
    let format_blast = || -> String {
        let rep = crate::utils::symbols::calculate_blast_radius(cwd, &file_path, None);
        if rep.total_callers > 0 {
            format!("\n{}", rep.summary_line())
        } else {
            String::new()
        }
    };

    // 1. Exact match (single-line or multi-line)
    let exact_matches = count_occurrences(&raw_content, &old_text);
    if exact_matches == 1 || (exact_matches > 1 && replace_all) {
        let new_content = raw_content.replace(&old_text, &new_text);
        if let Err(e) = tokio::fs::write(&file_path, &new_content).await {
            return ToolResult::err(format!("Failed to edit file: {e}"), dur());
        }
        let note = if exact_matches > 1 {
            " (replace_all)"
        } else {
            ""
        };
        return ToolResult::ok(
            format!(
                "Edited {path_str}: replaced {exact_matches} occurrence(s){note} ({} line(s) → {} line(s)){}",
                line_count_text(&old_text),
                line_count_text(&new_text),
                format_blast()
            ),
            dur(),
        );
    }
    if exact_matches > 1 {
        return ToolResult::err(
            uniqueness_error(&path_str, exact_matches, replace_all),
            dur(),
        );
    }

    // 2. Line-ending normalized match (CRLF vs LF resilience in multi-line
    //    blocks)
    let norm_content = normalize_line_breaks(&raw_content);
    let norm_old_text = normalize_line_breaks(&old_text);
    let norm_new_text = normalize_line_breaks(&new_text);

    let norm_matches = count_occurrences(&norm_content, &norm_old_text);
    if norm_matches == 1 || (norm_matches > 1 && replace_all) {
        let mut replaced = norm_content.replace(&norm_old_text, &norm_new_text);
        if is_crlf {
            replaced = replaced.replace('\n', "\r\n");
        }
        if let Err(e) = tokio::fs::write(&file_path, &replaced).await {
            return ToolResult::err(format!("Failed to edit file: {e}"), dur());
        }
        let note = if norm_matches > 1 {
            " (replace_all)"
        } else {
            ""
        };
        return ToolResult::ok(
            format!(
                "Edited {path_str}: replaced {norm_matches} occurrence(s){note} (line endings normalized, {} line(s) → {} line(s)){}",
                line_count_text(&old_text),
                line_count_text(&new_text),
                format_blast()
            ),
            dur(),
        );
    }
    if norm_matches > 1 {
        return ToolResult::err(
            uniqueness_error(&path_str, norm_matches, replace_all),
            dur(),
        );
    }

    // 3. Trailing whitespace-tolerant multi-line match
    let stripped_content = strip_trailing(&norm_content);
    let stripped_old_text = strip_trailing(&norm_old_text);
    let stripped_matches = count_occurrences(&stripped_content, &stripped_old_text);

    if stripped_matches == 1 || (stripped_matches > 1 && replace_all) {
        let mut norm_lines: Vec<String> = norm_content.split('\n').map(String::from).collect();
        let new_lines: Vec<&str> = norm_new_text.split('\n').collect();
        let old_line_count = stripped_old_text.split('\n').count();

        // Tolerant replacement works on the stripped form; trimEnd never adds
        // or removes lines, so line indices transfer 1:1 to the real lines.
        // Every anchor is located ONCE on the original stripped text and the
        // splices run back-to-front (later matches first), so earlier byte
        // offsets and line indices stay valid — O(content + matches) instead
        // of re-joining/stripping/scanning the whole joined text per pass.
        // Identical to the sequential first-remaining-occurrence scan except
        // that a replacement can no longer feed the next pass: if `new_text`
        // re-creates the stripped `old_text` (or an anchor shares its first
        // line with a previous match), the sequential re-scan could consume
        // the re-created pattern and skip a later anchor — each original
        // anchor is now replaced exactly once.
        let mut line_starts = Vec::with_capacity(norm_lines.capacity().max(8));
        line_starts.push(0usize);
        for (i, b) in stripped_content.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        let anchors: Vec<usize> = stripped_content
            .match_indices(&stripped_old_text)
            .map(|(start, _)| start)
            .collect();
        let replaced_count = anchors.len();
        let new_owned: Vec<String> = new_lines.iter().map(|s| s.to_string()).collect();
        for &start in anchors.iter().rev() {
            // The anchor's line: last line whose start offset is ≤ `start`.
            let line_idx = line_starts.partition_point(|&ls| ls <= start) - 1;
            if line_idx >= norm_lines.len() {
                continue; // unreachable for matched anchors — belt & braces
            }
            let upper = (line_idx + old_line_count).min(norm_lines.len());
            norm_lines.splice(line_idx..upper, new_owned.iter().cloned());
        }

        let mut replaced_content = norm_lines.join("\n");
        if is_crlf {
            replaced_content = replaced_content.replace('\n', "\r\n");
        }
        if let Err(e) = tokio::fs::write(&file_path, &replaced_content).await {
            return ToolResult::err(format!("Failed to edit file: {e}"), dur());
        }

        let note = if replaced_count > 1 {
            format!(" (replace_all, {replaced_count} occurrence(s))")
        } else {
            String::new()
        };
        return ToolResult::ok(
            format!(
                "Edited {path_str}: replaced {replaced_count} occurrence(s){note} ({old_line_count} line(s) → {} line(s)) with trailing whitespace tolerance{}",
                new_lines.len(),
                format_blast()
            ),
            dur(),
        );
    }
    if stripped_matches > 1 {
        return ToolResult::err(
            uniqueness_error(&path_str, stripped_matches, replace_all),
            dur(),
        );
    }

    // 4. Indentation-flexible multi-line match (tolerates indentation differences across lines)
    let norm_lines_ref: Vec<&str> = norm_content.split('\n').collect();
    let old_lines_ref: Vec<&str> = norm_old_text.split('\n').collect();
    let mut flex_matches = Vec::new();
    if !old_lines_ref.is_empty() && old_lines_ref.len() <= norm_lines_ref.len() {
        let win_size = old_lines_ref.len();
        for w in 0..=(norm_lines_ref.len() - win_size) {
            let mut matched = true;
            for i in 0..win_size {
                if norm_lines_ref[w + i].trim() != old_lines_ref[i].trim() {
                    matched = false;
                    break;
                }
            }
            if matched {
                flex_matches.push(w);
            }
        }
    }

    if flex_matches.len() == 1 || (flex_matches.len() > 1 && replace_all) {
        let mut norm_lines: Vec<String> = norm_lines_ref.iter().map(|s| s.to_string()).collect();
        let new_lines_raw: Vec<&str> = norm_new_text.split('\n').collect();
        let old_line_count = old_lines_ref.len();
        let replaced_count = flex_matches.len();

        for &start_idx in flex_matches.iter().rev() {
            let orig_first = &norm_lines[start_idx];
            let orig_indent: String = orig_first.chars().take_while(|c| c.is_whitespace()).collect();
            let old_first_indent: String = old_lines_ref[0].chars().take_while(|c| c.is_whitespace()).collect();

            let adjusted_new_lines: Vec<String> = new_lines_raw
                .iter()
                .map(|nl| {
                    if nl.trim().is_empty() {
                        return String::new();
                    }
                    if !old_first_indent.is_empty() && nl.starts_with(&old_first_indent) {
                        format!("{}{}", orig_indent, &nl[old_first_indent.len()..])
                    } else if !orig_indent.is_empty() && !nl.starts_with(&orig_indent) {
                        format!("{}{}", orig_indent, nl.trim_start())
                    } else {
                        nl.to_string()
                    }
                })
                .collect();

            let upper = (start_idx + old_line_count).min(norm_lines.len());
            norm_lines.splice(start_idx..upper, adjusted_new_lines);
        }

        let mut replaced_content = norm_lines.join("\n");
        if is_crlf {
            replaced_content = replaced_content.replace('\n', "\r\n");
        }
        if let Err(e) = tokio::fs::write(&file_path, &replaced_content).await {
            return ToolResult::err(format!("Failed to edit file: {e}"), dur());
        }

        let note = if replaced_count > 1 {
            format!(" (replace_all, {replaced_count} occurrence(s))")
        } else {
            String::new()
        };
        return ToolResult::ok(
            format!(
                "Edited {path_str}: replaced {replaced_count} occurrence(s){note} ({old_line_count} line(s) → {} line(s)) with indentation tolerance{}",
                new_lines_raw.len(),
                format_blast()
            ),
            dur(),
        );
    }
    if flex_matches.len() > 1 {
        return ToolResult::err(
            uniqueness_error(&path_str, flex_matches.len(), replace_all),
            dur(),
        );
    }

    // Diagnostic hint: find closest anchor or similar lines for actionable self-healing
    let diagnostic_hint = {
        let first_non_empty = old_lines_ref.iter().find(|l| !l.trim().is_empty()).map(|l| l.trim());
        let mut found_line = None;
        if let Some(target) = first_non_empty {
            for (idx, line) in norm_lines_ref.iter().enumerate() {
                if line.trim() == target {
                    found_line = Some(idx);
                    break;
                }
            }
            if found_line.is_none() {
                for (idx, line) in norm_lines_ref.iter().enumerate() {
                    if line.trim().starts_with(target) || (!target.is_empty() && line.contains(target)) {
                        found_line = Some(idx);
                        break;
                    }
                }
            }
        }

        if let Some(idx) = found_line {
            let start = idx.saturating_sub(1);
            let end = (idx + old_lines_ref.len() + 1).min(norm_lines_ref.len());
            let mut snippet = String::new();
            for (offset, line) in norm_lines_ref[start..end].iter().enumerate() {
                snippet.push_str(&format!("{:4} | {line}\n", start + offset + 1));
            }
            format!(
                "\n\n🔍 Similar lines found at lines {}-{} in {path_str}:\n----------------------------------------\n{}----------------------------------------\nNotice any differences in indentation, quotation marks, or whitespace above. Re-run edit_file using the exact lines from the file.",
                start + 1,
                end,
                snippet
            )
        } else {
            "\nTip: Use read_file to inspect the file's current contents and indentation before editing.".to_string()
        }
    };

    let preview = if old_text.chars().count() > 80 {
        format!("{}...", take_chars(&old_text, 77))
    } else {
        old_text.clone()
    };
    ToolResult::err(
        format!(
            "Could not find the exact text to replace in {path_str}.\nTarget snippet: \"{preview}\"{diagnostic_hint}"
        ),
        dur(),
    )
}

pub(crate) async fn exec_grep(
    args: &Value,
    cwd: &Path,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let pattern = str_arg(args, "pattern").trim().to_string();
    if pattern.is_empty() {
        return ToolResult::err("grep requires a non-empty `pattern` argument.", dur());
    }
    let path_arg = str_arg(args, "path");
    let search_path = resolve_path_in(
        cwd,
        if path_arg.trim().is_empty() {
            "."
        } else {
            path_arg.as_str()
        },
    );
    let search_str = search_path.to_string_lossy().into_owned();
    let output_mode = {
        let m = str_arg(args, "output_mode");
        if m.is_empty() {
            "files_with_matches".to_string()
        } else {
            m
        }
    };
    if !["content", "files_with_matches", "count"].contains(&output_mode.as_str()) {
        return ToolResult::err(
            format!(
                "Invalid `output_mode` \"{output_mode}\". Use: content, files_with_matches, or count."
            ),
            dur(),
        );
    }

    let mut flags: Vec<String> = vec!["-r".into(), "-n".into(), "-I".into()];
    if truthy(args.get("ignore_case")) {
        flags.push("-i".into());
    }
    if output_mode == "files_with_matches" {
        flags.push("-l".into());
    }
    if output_mode == "count" {
        flags.push("-c".into());
    }
    let before = num_or(args.get("before_context"), 0.0) as i64;
    let after = num_or(args.get("after_context"), 0.0) as i64;
    let around = num_or(args.get("context"), 0.0) as i64;
    if output_mode == "content" && before > 0 {
        flags.push("-B".into());
        flags.push(before.to_string());
    }
    if output_mode == "content" && after > 0 {
        flags.push("-A".into());
        flags.push(after.to_string());
    }
    if output_mode == "content" && around > 0 {
        flags.push("-C".into());
        flags.push(around.to_string());
    }
    let includes: Vec<String> = match args.get("glob") {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => s
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(String::from)
            .collect(),
        _ => Vec::new(),
    };
    for inc in &includes {
        flags.push("--include".into());
        flags.push(inc.clone());
    }
    let mut argv: Vec<&str> = vec!["grep"];
    argv.extend(flags.iter().map(String::as_str));
    // Static literals — no per-call `format!` allocations for the exclude set.
    argv.extend([
        "--exclude-dir=node_modules",
        "--exclude-dir=.git",
        "--exclude-dir=target",
        "--exclude-dir=dist",
        "--exclude-dir=build",
        "--exclude-dir=.next",
        "--exclude-dir=.cache",
        "--exclude-dir=coverage",
        "--exclude-dir=venv",
        "--exclude-dir=.venv",
        "--exclude-dir=__pycache__",
        "--exclude-dir=.turbo",
    ]);
    argv.push("-e");
    argv.push(&pattern);
    argv.push("--");
    argv.push(&search_str);

    let result = run_process(
        &argv,
        &ProcessOpts {
            timeout_ms: 60_000,
            max_stdout: 100_000,
            cancel,
            ..ProcessOpts::default()
        },
    )
    .await;
    let result = match result {
        Ok(r) => r,
        Err(e) => return ToolResult::err(format!("grep failed: {e}"), dur()),
    };
    if result.aborted {
        return ToolResult::err("grep aborted by user", dur());
    }

    if result.exit_code > 1 {
        let stderr_head = take_chars(result.stderr.trim(), 300);
        return ToolResult::err(
            format!(
                "grep failed ({}): {}",
                if result.stderr.trim().is_empty() {
                    "no stderr".to_string()
                } else {
                    stderr_head
                },
                result.exit_code
            ),
            dur(),
        );
    }

    let head_limit = (num_or(args.get("head_limit"), 200.0).clamp(1.0, 2000.0) as usize).max(1);
    let raw_lines: Vec<&str> = result
        .stdout
        .split('\n')
        .filter(|l| !l.is_empty())
        .collect();

    if output_mode == "content" {
        if raw_lines.is_empty() {
            return ToolResult::ok(
                format!("No matches for \"{pattern}\" under {search_str}"),
                dur(),
            );
        }
        let shown: String = raw_lines
            .iter()
            .take(head_limit)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        let omitted = raw_lines
            .len()
            .saturating_sub(raw_lines.len().min(head_limit));
        let matched_count = if raw_lines.len() > head_limit {
            format!("{head_limit} of {}", raw_lines.len())
        } else {
            raw_lines.len().to_string()
        };
        let omitted_note = if omitted > 0 {
            format!(
                "\n... [{omitted} more line(s) omitted — raise head_limit or narrow the search]"
            )
        } else {
            String::new()
        };
        return ToolResult::ok(
            format!("matched {matched_count} line(s) for \"{pattern}\"{omitted_note}\n\n{shown}"),
            dur(),
        );
    }

    // files_with_matches / count modes: one path[:count] per line
    let entries: Vec<String> = raw_lines
        .iter()
        .take(head_limit)
        .filter_map(|line| match line.split_once(':') {
            Some((file, rest)) => {
                let rel = relative_path(&search_path, Path::new(file));
                let rel = if rel.is_empty() {
                    file.to_string()
                } else {
                    rel
                };
                if output_mode == "count" {
                    // `grep -c` prints `file:0` for non-matching files — drop them.
                    let count: i64 = rest.trim().parse().unwrap_or(1);
                    if count == 0 {
                        return None;
                    }
                    Some(format!("{rel}: {count}"))
                } else {
                    Some(rel)
                }
            }
            None => {
                let rel = relative_path(&search_path, Path::new(line));
                let rel = if rel.is_empty() {
                    line.to_string()
                } else {
                    rel
                };
                if output_mode == "count" {
                    Some(format!("{rel}: 1"))
                } else {
                    Some(rel)
                }
            }
        })
        .collect();

    if entries.is_empty() {
        return ToolResult::ok(
            format!("No matches for \"{pattern}\" under {search_str}"),
            dur(),
        );
    }
    let total = raw_lines.len();
    let total_note = if total > entries.len() {
        format!(" of {total}")
    } else {
        String::new()
    };
    ToolResult::ok(
        format!(
            "matched {}{total_note} file(s) for \"{pattern}\":\n\n{}",
            entries.len(),
            entries.join("\n")
        ),
        dur(),
    )
}

pub(crate) async fn exec_glob(args: &Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;
    let pattern = str_arg(args, "pattern").trim().to_string();
    if pattern.is_empty() {
        return ToolResult::err(
            "glob requires a non-empty `pattern` argument (e.g. \"src/**/*.ts\").",
            dur(),
        );
    }
    let path_arg = str_arg(args, "path");
    let search_path = resolve_path_in(
        cwd,
        if path_arg.trim().is_empty() {
            "."
        } else {
            path_arg.as_str()
        },
    );
    let search_str = search_path.to_string_lossy().into_owned();
    if tokio::fs::metadata(&search_path).await.is_err() {
        return ToolResult::err(format!("Directory not found: {search_str}"), dur());
    }

    let matcher = match globset::Glob::new(&pattern) {
        Ok(g) => g.compile_matcher(),
        Err(e) => return ToolResult::err(format!("glob failed: {e}"), dur()),
    };

    // Port of `glob.scanSync({ cwd, dot: false, onlyFiles: true })`:
    // files only, hidden files & build artifact dirs skipped, capped just past MAX_RESULTS.
    // WalkDir is sync I/O — run it on the blocking pool.
    const MAX_RESULTS: usize = 200;
    const IGNORED_DIRS: &[&str] = &[
        "node_modules",
        "target",
        ".git",
        "dist",
        "build",
        ".next",
        ".cache",
        "coverage",
        "venv",
        ".venv",
        "__pycache__",
        ".turbo",
    ];
    let walk_root = search_path.clone();
    let walk_matcher = matcher;
    let mut matched: Vec<String> = tokio::task::spawn_blocking(move || {
        let mut matched: Vec<String> = Vec::new();
        let walker = walkdir::WalkDir::new(&walk_root).into_iter().filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if name.starts_with('.') {
                return false;
            }
            if e.file_type().is_dir() && IGNORED_DIRS.contains(&name.as_ref()) {
                return false;
            }
            true
        });
        for entry in walker {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = match entry.path().strip_prefix(&walk_root) {
                Ok(r) => r,
                Err(_) => continue,
            };
            let rel_text = rel.to_string_lossy().into_owned();
            if walk_matcher.is_match(&rel_text) {
                matched.push(rel_text);
                if matched.len() > MAX_RESULTS {
                    break;
                }
            }
        }
        matched
    })
    .await
    .unwrap_or_default();

    // `.clamp(1.0, MAX_RESULTS as f64)` already bounds the result; the
    // `as usize` cast truncates toward zero and stays inside `[1, MAX_RESULTS]`.
    let head_limit =
        num_or(args.get("head_limit"), MAX_RESULTS as f64).clamp(1.0, MAX_RESULTS as f64) as usize;
    matched.sort_by(|a, b| locale_cmp(a, b));
    let raw_total = matched.len();
    matched.truncate(head_limit);
    if matched.is_empty() {
        return ToolResult::ok(
            format!("No files matching \"{pattern}\" under {search_str}"),
            dur(),
        );
    }
    // TS: `matched.length > sorted.length` → truncated '+' marker.
    let truncated = raw_total > head_limit;
    ToolResult::ok(
        format!(
            "matched {}{} file(s) for \"{pattern}\":\n\n{}",
            matched.len(),
            if truncated { "+" } else { "" },
            matched.join("\n")
        ),
        dur(),
    )
}

// ─────────────────────────────────────────────
// Main executor
// ─────────────────────────────────────────────

/// Execute the tool named `call.name` with `call.args` inside `ctx`.
///
/// Delegates to the extensible `ToolRegistry` which enforces schema validation,
/// permission gates, tool execution, and automated post-edit verification.
pub async fn execute_tool(call: &ToolCall, ctx: &ToolContext) -> ToolResult {
    crate::tools::registry::DEFAULT_REGISTRY.execute(call, ctx).await
}

pub(crate) async fn exec_web_fetch(
    args: &serde_json::Value,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let Some(url) = args.get("url").and_then(|v| v.as_str()) else {
        return ToolResult::err("Missing required argument 'url'", 0);
    };
    if cancel.as_ref().is_some_and(CancellationToken::is_cancelled) {
        return ToolResult::err("Fetch aborted by user", start.elapsed().as_millis() as u64);
    }
    let fetch = crate::services::web_fetch::fetch_url(url);
    let outcome = match cancel {
        Some(tok) => tokio::select! {
            _ = tok.cancelled() => {
                return ToolResult::err("Fetch aborted by user", start.elapsed().as_millis() as u64);
            }
            res = fetch => res,
        },
        None => fetch.await,
    };
    match outcome {
        Ok(res) => ToolResult::ok(
            format!("Fetched {} (HTTP {}):\n\n{}", res.url, res.status, res.content),
            start.elapsed().as_millis() as u64,
        ),
        Err(err) => ToolResult::err(err, start.elapsed().as_millis() as u64),
    }
}

pub(crate) async fn exec_file_tree(args: &serde_json::Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let path_str = str_arg(args, "path");
    let path = resolve_path_in(cwd, if path_str.trim().is_empty() { "." } else { &path_str });
    let max_depth = args
        .get("max_depth")
        .and_then(|v| v.as_u64())
        .map(|d| d.min(5) as usize)
        .unwrap_or(3);

    let opts = crate::utils::tree::TreeOptions {
        max_depth,
        include_hidden: false,
        max_entries_per_dir: 100,
    };

    let build_res = tokio::task::spawn_blocking(move || {
        crate::utils::tree::build_tree(&path, &opts)
    })
    .await;

    match build_res {
        Ok(Ok(tree)) => {
            let rendered = crate::utils::tree::render_ascii_tree(&tree);
            ToolResult::ok(rendered, start.elapsed().as_millis() as u64)
        }
        Ok(Err(err)) => ToolResult::err(
            format!("Failed to build directory tree: {err}"),
            start.elapsed().as_millis() as u64,
        ),
        Err(err) => ToolResult::err(
            format!("Tree task failed: {err}"),
            start.elapsed().as_millis() as u64,
        ),
    }
}

pub(crate) async fn exec_code_symbols(args: &serde_json::Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let Some(path_str) = args.get("path").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
        return ToolResult::err("Missing required argument 'path'", 0);
    };
    let path = resolve_path_in(cwd, path_str);

    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match tokio::fs::read_to_string(&path).await {
        Ok(content) => {
            let symbols = crate::utils::symbols::extract_symbols(&content, ext);
            let md = crate::utils::symbols::format_symbols_markdown(path_str, &symbols);
            ToolResult::ok(md, start.elapsed().as_millis() as u64)
        }
        Err(err) => ToolResult::err(
            format!("Failed reading '{path_str}': {err}"),
            start.elapsed().as_millis() as u64,
        ),
    }
}

pub(crate) async fn exec_web_search(
    args: &serde_json::Value,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let query = str_arg(args, "query");
    if query.trim().is_empty() {
        return ToolResult::err(
            "web_search requires a non-empty string `query`.",
            0,
        );
    }
    let limit = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .map(|n| (n as usize).clamp(1, 20))
        .unwrap_or(8);
    match crate::services::web_search::search(query.trim(), limit, cancel).await {
        Ok((provider, hits)) => ToolResult::ok(
            crate::services::web_search::format_results(&provider, query.trim(), &hits),
            start.elapsed().as_millis() as u64,
        ),
        Err(err) => ToolResult::err(err, start.elapsed().as_millis() as u64),
    }
}

pub(crate) async fn exec_semantic_search(
    args: &serde_json::Value,
    cwd: &Path,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let query = str_arg(args, "query");
    if query.trim().is_empty() {
        return ToolResult::err(
            "semantic_search requires a non-empty string `query` (concepts, identifiers, or error text).",
            0,
        );
    }
    if cancel.as_ref().is_some_and(CancellationToken::is_cancelled) {
        return ToolResult::err("Search aborted by user", start.elapsed().as_millis() as u64);
    }
    let sub = str_arg(args, "path");
    let root = resolve_path_in(cwd, if sub.trim().is_empty() { "." } else { &sub });
    if !root.is_dir() {
        return ToolResult::err(
            format!("semantic_search path is not a directory: {}", root.display()),
            start.elapsed().as_millis() as u64,
        );
    }
    let limit = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .map(|n| (n as usize).clamp(1, 20))
        .unwrap_or(8);
    // Display prefix: hits are root-relative; re-anchor them at the
    // workspace cwd when a subdirectory was searched.
    let prefix = {
        let rel = relative_path(cwd, &root);
        if rel.is_empty() || rel == "." || rel.starts_with("..") {
            String::new()
        } else {
            rel
        }
    };
    let query_owned = query.clone();
    let run = tokio::task::spawn_blocking(move || {
        crate::utils::semantic::search_workspace(&root, &query_owned, limit)
    })
    .await;
    let (mut hits, chunk_count) = match run {
        Ok(v) => v,
        Err(err) => {
            return ToolResult::err(
                format!("semantic_search task failed: {err}"),
                start.elapsed().as_millis() as u64,
            );
        }
    };
    if cancel.as_ref().is_some_and(CancellationToken::is_cancelled) {
        return ToolResult::err("Search aborted by user", start.elapsed().as_millis() as u64);
    }
    if !prefix.is_empty() {
        for hit in hits.iter_mut() {
            hit.path = format!("{prefix}/{}", hit.path);
        }
    }
    let rendered = crate::utils::semantic::format_hits(&query, &hits, chunk_count);
    ToolResult::ok(rendered, start.elapsed().as_millis() as u64)
}

pub(crate) fn exec_calc_eval(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let Some(expr) = args.get("expression").and_then(|v| v.as_str()) else {
        return ToolResult::err("Missing required argument 'expression'", 0);
    };

    match crate::utils::calc::evaluate_expression(expr) {
        Ok(res) => {
            let mut out = format!("Result: **{}**\n", res.formatted);
            if let Some(exp) = res.explanation {
                out.push_str(&format!("\n*Calculation details*: {exp}\n"));
            }
            ToolResult::ok(out, start.elapsed().as_millis() as u64)
        }
        Err(err) => ToolResult::err(
            format!("Calculation error: {err}"),
            start.elapsed().as_millis() as u64,
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeLanguage {
    Python,
}

impl CodeLanguage {
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "python" | "py" | "python3" => Ok(Self::Python),
            "" => Err("run_code requires a non-empty `language` ('python').".to_string()),
            other => Err(format!(
                "Unsupported run_code language '{other}'. Only 'python' is supported."
            )),
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Python => "python",
        }
    }
}

struct TempSandboxDir(PathBuf);

impl TempSandboxDir {
    async fn create() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("nexus-run-code-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempSandboxDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn candidate_search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }

    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".bun").join("bin"));
        dirs.push(home.join(".volta").join("bin"));
        dirs.push(home.join(".local").join("share").join("mise").join("shims"));
        dirs.push(home.join(".asdf").join("shims"));
        dirs.push(home.join(".fnm").join("aliases").join("default").join("bin"));
        dirs.push(home.join(".local").join("bin"));

        let nvm_dir = home.join(".nvm").join("versions").join("node");
        if let Ok(entries) = std::fs::read_dir(nvm_dir) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|entry| entry.path().join("bin")))
                .filter(|p| p.is_dir())
                .collect();
            versions.sort();
            versions.reverse();
            dirs.extend(versions);
        }
    }

    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/home/linuxbrew/.linuxbrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ]);

    dirs
}

/// Resolve the highest-priority candidate binary across `PATH` and standard
/// toolchain directories. Iterating `candidates` in the outer loop ensures
/// preferred runtimes (e.g. `bun` over `node`) win even if `bun` lives in
/// `~/.bun/bin` outside a stripped service `PATH`.
pub(crate) fn resolve_runtime_binary(candidates: &[&str]) -> Option<PathBuf> {
    let dirs = candidate_search_dirs();
    for bin in candidates {
        for dir in &dirs {
            let candidate = dir.join(bin);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Detected local Python code-execution runtime for `run_code` and `/doctor`.
#[derive(Debug, Clone)]
pub struct CodeRuntimeStatus {
    pub python: Option<PathBuf>,
}

pub fn detect_code_runtimes() -> CodeRuntimeStatus {
    CodeRuntimeStatus {
        python: resolve_runtime_binary(&["python3", "python"]),
    }
}

fn format_code_run_report(
    lang: CodeLanguage,
    runtime_name: &str,
    res: &ProcessRunResult,
) -> String {
    let stdout = sanitize_tool_bytes(&res.stdout);
    let stderr = sanitize_tool_bytes(&res.stderr);
    let mut sections: Vec<String> = Vec::with_capacity(4);
    let status_line = if res.aborted {
        "Aborted by user".to_string()
    } else if res.timed_out {
        "TIMED OUT (process group terminated)".to_string()
    } else {
        format!("Exit code: {}", res.exit_code)
    };
    sections.push(format!(
        "Language: {} ({runtime_name})\n{status_line}",
        lang.label()
    ));
    if !stdout.trim().is_empty() {
        sections.push(format!(
            "\n--- stdout ---\n{}",
            format_dual_boundary(stdout.trim_end(), 32_000)
        ));
    }
    if !stderr.trim().is_empty() {
        sections.push(format!(
            "\n--- stderr ---\n{}",
            format_dual_boundary(stderr.trim_end(), 16_000)
        ));
    }
    if !res.timed_out
        && !res.aborted
        && res.exit_code == 0
        && stdout.trim().is_empty()
        && stderr.trim().is_empty()
    {
        sections.push(
            "\n--- note ---\n(program exited 0 with no output — print the computed result to stdout)"
                .to_string(),
        );
    }
    sections.join("\n")
}

/// Execute a self-contained Python verification script inside a dedicated,
/// auto-removed temporary sandbox directory.
pub(crate) async fn exec_run_code(
    args: &serde_json::Value,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    const MAX_CODE_BYTES: usize = 100_000;
    const MAX_STDIN_BYTES: usize = 100_000;

    let start = Instant::now();
    let dur = || start.elapsed().as_millis() as u64;

    let lang = match args.get("language") {
        None | Some(Value::Null) => CodeLanguage::Python,
        Some(Value::String(raw)) => match CodeLanguage::parse(raw) {
            Ok(l) => l,
            Err(msg) => return ToolResult::err(msg, dur()),
        },
        _ => return ToolResult::err("run_code `language` must be 'python'.", dur()),
    };

    let code = match args.get("code").and_then(Value::as_str) {
        Some(c) if !c.trim().is_empty() => c,
        _ => return ToolResult::err("run_code requires a non-empty string `code` argument.", dur()),
    };
    if code.len() > MAX_CODE_BYTES {
        return ToolResult::err(
            format!("Code exceeds {MAX_CODE_BYTES}-byte sandbox limit."),
            dur(),
        );
    }

    let stdin = match args.get("stdin") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            if s.len() > MAX_STDIN_BYTES {
                return ToolResult::err(
                    format!("stdin exceeds {MAX_STDIN_BYTES}-byte sandbox limit."),
                    dur(),
                );
            }
            Some(s.clone())
        }
        _ => return ToolResult::err("`stdin` must be a string when provided.", dur()),
    };

    let timeout_ms = (num_or(args.get("timeout_ms"), 10_000.0) as u64).clamp(1_000, 30_000);
    if cancel.as_ref().is_some_and(CancellationToken::is_cancelled) {
        return ToolResult::err("Code execution aborted by user", dur());
    }

    let sandbox = match TempSandboxDir::create().await {
        Ok(s) => s,
        Err(e) => return ToolResult::err(format!("Failed to create code sandbox: {e}"), dur()),
    };

    let Some(bin) = resolve_runtime_binary(&["python3", "python"]) else {
        return ToolResult::err(
            "Python runtime not found (`python3` or `python` missing from PATH).",
            dur(),
        );
    };
    let script = sandbox.path().join("main.py");
    if let Err(e) = tokio::fs::write(&script, code).await {
        return ToolResult::err(format!("Failed writing Python source: {e}"), dur());
    }
    let bin_str = bin.to_string_lossy().into_owned();
    let script_str = script.to_string_lossy().into_owned();
    let runtime_label = bin
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("python3")
        .to_string();
    let run_res = run_process(
        &[bin_str.as_str(), "-B", "-u", script_str.as_str()],
        &ProcessOpts {
            cwd: Some(sandbox.path().to_path_buf()),
            timeout_ms,
            max_stdout: 40_000,
            max_stderr: 20_000,
            enforce_timeout: true,
            cancel,
            stdin,
        },
    )
    .await;

    let result = match run_res {
        Ok(r) => r,
        Err(e) => return ToolResult::err(format!("Failed to execute {} code: {e}", lang.label()), dur()),
    };

    let report = format_code_run_report(lang, &runtime_label, &result);
    let success = !result.timed_out && !result.aborted && result.exit_code == 0;
    ToolResult {
        success,
        output: Some(report),
        error: if result.aborted {
            Some("Code execution aborted by user".to_string())
        } else if result.timed_out {
            Some("Code execution timed out and was terminated".to_string())
        } else if result.exit_code != 0 {
            Some(format!("Code exited with code {}", result.exit_code))
        } else {
            None
        },
        duration_ms: dur(),
    }
}

pub(crate) fn exec_content_metrics(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let Some(text) = args.get("text").and_then(|v| v.as_str()) else {
        return ToolResult::err("Missing required argument 'text'", 0);
    };
    let metrics = crate::utils::content::analyze_content(text);
    let report = crate::utils::content::format_content_report(&metrics);
    ToolResult::ok(report, start.elapsed().as_millis() as u64)
}

pub(crate) fn exec_clinical_reference(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let mut out = String::with_capacity(1024);

    if let Some(abbr) = args.get("abbreviation").and_then(|v| v.as_str()) {
        if let Some(meaning) = crate::utils::medical::lookup_medical_abbreviation(abbr) {
            out.push_str(&format!("### 🩺 Medical Abbreviation: `{abbr}`\n**Definition**: {meaning}\n\n"));
        } else {
            out.push_str(&format!("No direct match for medical abbreviation `{abbr}`.\n\n"));
        }
    }

    if let Some(lab_query) = args.get("lab_query").and_then(|v| v.as_str()) {
        let refs = crate::utils::medical::search_lab_references(lab_query);
        if !refs.is_empty() {
            out.push_str(&format!("### 🧪 Clinical Laboratory Reference: `{lab_query}`\n\n"));
            for r in refs {
                out.push_str(&format!("#### {} ({})\n", r.name, r.panel));
                out.push_str(&format!("- **Conventional Range**: {}\n", r.conventional_range));
                out.push_str(&format!("- **SI Units**: {}\n", r.si_range));
                if let Some(crit) = r.critical_alert {
                    out.push_str(&format!("- ⚠️ **Critical Alert Threshold**: {}\n", crit));
                }
                out.push_str(&format!("- *Clinical Significance*: {}\n\n", r.clinical_notes));
            }
        } else {
            out.push_str(&format!("No lab reference values found for query `{lab_query}`.\n\n"));
        }
    }

    if let Some(meds_str) = args.get("medications").and_then(|v| v.as_str()) {
        let meds: Vec<&str> = meds_str.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        let alerts = crate::utils::medical::check_drug_interactions(&meds);
        if !alerts.is_empty() {
            out.push_str("### ⚠️ Clinical Drug-Drug Interaction Alerts\n\n");
            for a in alerts {
                out.push_str(&format!("#### [{}] {} + {}\n", a.severity, a.drug_a, a.drug_b));
                out.push_str(&format!("- **Mechanism**: {}\n", a.mechanism));
                out.push_str(&format!("- **Clinical Consequence**: {}\n", a.clinical_effect));
                out.push_str(&format!("- **Management**: {}\n\n", a.management));
            }
        } else {
            out.push_str(&format!("No high-risk contraindications detected in screened medications: `{meds_str}`.\n\n"));
        }
    }

    if out.is_empty() {
        return ToolResult::err("Provide at least one argument: 'lab_query', 'abbreviation', or 'medications'", 0);
    }

    ToolResult::ok(out, start.elapsed().as_millis() as u64)
}

pub(crate) fn exec_quiz_generator(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let Some(topic) = args.get("topic").and_then(|v| v.as_str()) else {
        return ToolResult::err("Missing required argument 'topic'", 0);
    };
    let difficulty = args.get("difficulty").and_then(|v| v.as_str()).unwrap_or("Intermediate");

    let deck = crate::utils::education::QuizDeck {
        title: format!("Interactive Mastery Quiz: {topic}"),
        topic: topic.to_string(),
        questions: vec![
            crate::utils::education::QuizQuestion {
                id: "q1".to_string(),
                question: format!("Which of the following is a primary core principle of {topic}?"),
                question_type: crate::utils::education::QuizQuestionType::MultipleChoice,
                options: vec![
                    format!("First fundamental mechanism of {topic}"),
                    format!("Common antipattern or misconception in {topic}"),
                    "Unrelated historical artifact".to_string(),
                    "Deprecated legacy convention".to_string(),
                ],
                correct_index: 0,
                explanation: format!("Option A describes the canonical standard practice in {topic}."),
                distractor_rationales: vec![
                    "Option B confuses a common pitfall with a core principle.".to_string(),
                    "Option C and D are irrelevant or outdated.".to_string(),
                ],
                difficulty: difficulty.to_string(),
                topic: topic.to_string(),
            }
        ],
    };

    let md = crate::utils::education::format_quiz_markdown(&deck);
    ToolResult::ok(md, start.elapsed().as_millis() as u64)
}

pub(crate) fn exec_flashcard_builder(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let Some(topic) = args.get("topic").and_then(|v| v.as_str()) else {
        return ToolResult::err("Missing required argument 'topic'", 0);
    };
    let Some(content) = args.get("content").and_then(|v| v.as_str()) else {
        return ToolResult::err("Missing required argument 'content'", 0);
    };

    let lines: Vec<&str> = content.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut cards = Vec::new();

    for (i, line) in lines.iter().enumerate() {
        let (front, back) = if let Some((f, b)) = line.split_once(':').or_else(|| line.split_once('-')) {
            (f.trim().to_string(), b.trim().to_string())
        } else {
            (format!("Concept {}", i + 1), line.to_string())
        };
        cards.push(crate::utils::education::Flashcard {
            id: format!("card_{}", i + 1),
            front,
            back,
            hint: None,
            category: topic.to_string(),
            box_level: 1,
        });
    }

    if cards.is_empty() {
        cards.push(crate::utils::education::Flashcard {
            id: "card_1".to_string(),
            front: format!("Overview of {topic}"),
            back: content.to_string(),
            hint: None,
            category: topic.to_string(),
            box_level: 1,
        });
    }

    let deck = crate::utils::education::FlashcardDeck {
        title: format!("Study Deck: {topic}"),
        topic: topic.to_string(),
        cards,
    };

    let md = crate::utils::education::format_flashcards_markdown(&deck);
    ToolResult::ok(md, start.elapsed().as_millis() as u64)
}

pub(crate) fn exec_prompt_templates(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let cat = args.get("category").and_then(|v| v.as_str());
    let query = args.get("query").and_then(|v| v.as_str());

    let results = crate::utils::templates::search_templates(cat, query);
    let mut out = String::with_capacity(2048);
    out.push_str(&format!("### 📑 Prompt Templates Library ({} found)\n\n", results.len()));

    for t in results {
        out.push_str(&format!("#### {} `{}` [{}]\n", t.icon, t.title, t.category));
        out.push_str(&format!("*{desc}*\n\n", desc = t.description));
        out.push_str("<details>\n<summary><b>View Template Prompt</b></summary>\n\n");
        out.push_str(&format!("```\n{}\n```\n", t.template));
        out.push_str("\n</details>\n\n---\n\n");
    }

    ToolResult::ok(out, start.elapsed().as_millis() as u64)
}

pub(crate) fn exec_data_visualize(args: &serde_json::Value) -> ToolResult {
    let start = Instant::now();
    let elapsed = || start.elapsed().as_millis() as u64;
    let chart_type = args
        .get("chart_type")
        .and_then(|v| v.as_str())
        .unwrap_or("bar")
        .trim()
        .to_ascii_lowercase();
    let title = args
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Data Visualization")
        .trim();
    let subtitle = args
        .get("subtitle")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    let raw_data = match args.get("data") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(v @ (serde_json::Value::Object(_) | serde_json::Value::Array(_))) => {
            serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
        }
        _ => return ToolResult::err("Missing required argument 'data'", elapsed()),
    };
    let trimmed_data = raw_data.trim();
    if trimmed_data.is_empty() && !matches!(chart_type.as_str(), "financial" | "scenario" | "finance")
    {
        return ToolResult::err("Argument 'data' cannot be empty.", elapsed());
    }

    let (fence, body) = match chart_type.as_str() {
        "mermaid" => {
            if let Some(kind) = crate::render::find_kind("mermaid")
                && let Err(code) = (kind.validate)(trimmed_data)
            {
                return ToolResult::err(
                    format!(
                        "Invalid Mermaid diagram ({code}). Start with a Mermaid diagram header (e.g. `flowchart TD`, `sequenceDiagram`, `classDiagram`, `stateDiagram-v2`, `erDiagram`, `gantt`, `pie`, `mindmap`, `timeline`)."
                    ),
                    elapsed(),
                );
            }
            ("mermaid", trimmed_data.to_string())
        }
        "kpi" | "metric" => {
            if let Err(code) = crate::render::validate_kpi(trimmed_data) {
                return ToolResult::err(
                    format!(
                        "Invalid KPI scorecard payload ({code}). Provide a JSON array of `{{\"label\":\"...\",\"value\":...}}` items, `{{\"metrics\":[...]}}`, or a flat JSON metric map."
                    ),
                    elapsed(),
                );
            }
            ("kpi", trimmed_data.to_string())
        }
        "financial" | "scenario" | "finance" => {
            if let Err(code) = crate::render::validate_finance(trimmed_data) {
                return ToolResult::err(
                    format!(
                        "Invalid financial scenario payload ({code}). Provide a JSON object with optional numeric fields (`revenue`, `growth`, `margin`, `discount`, `terminal`) or `{{}}`."
                    ),
                    elapsed(),
                );
            }
            let body = if trimmed_data.is_empty() {
                "{}".to_string()
            } else {
                trimmed_data.to_string()
            };
            ("finance", body)
        }
        "bar" | "hbar" | "stacked" | "line" | "area" | "scatter" | "combo" | "pie" | "donut" => {
            let formatted = match crate::render::schema::parse_loose_value(trimmed_data) {
                Ok(serde_json::Value::Object(mut obj)) => {
                    obj.entry("type".to_string())
                        .or_insert_with(|| serde_json::Value::String(chart_type.clone()));
                    if !title.is_empty() {
                        obj.entry("title".to_string())
                            .or_insert_with(|| serde_json::Value::String(title.to_string()));
                    }
                    if !subtitle.is_empty() {
                        obj.entry("subtitle".to_string())
                            .or_insert_with(|| serde_json::Value::String(subtitle.to_string()));
                    }
                    serde_json::to_string_pretty(&serde_json::Value::Object(obj))
                        .unwrap_or_else(|_| trimmed_data.to_string())
                }
                _ => trimmed_data.to_string(),
            };
            if let Err(code) = crate::render::validate_chart(&formatted) {
                let reason = match code {
                    "parse" => "data is not valid JSON",
                    "length_mismatch" => "each series.values array length must equal labels.length",
                    "too_many_points" => "chart exceeds the 500-point UI limit",
                    _ => "provide non-empty `labels` + `series:[{\"name\":\"...\",\"values\":[...]}]` or row-object `data:[{...}]`",
                };
                return ToolResult::err(
                    format!(
                        "Invalid chart payload ({code}): {reason}. Expected JSON shape: {{\"type\":\"{chart_type}\",\"title\":\"...\",\"labels\":[\"A\",\"B\"],\"series\":[{{\"name\":\"Series\",\"values\":[1,2]}}]}}."
                    ),
                    elapsed(),
                );
            }
            ("chart", formatted)
        }
        other => {
            return ToolResult::err(
                format!(
                    "Unsupported chart_type '{other}'. Use one of: bar, hbar, stacked, line, area, scatter, combo, pie, donut, kpi, mermaid, financial."
                ),
                elapsed(),
            );
        }
    };

    let mut out = String::with_capacity(body.len() + 256);
    out.push_str(
        "Validated and formatted. Include the fenced block below verbatim in your final markdown response so the studio UI renders it interactively:\n\n",
    );
    out.push_str("### 📊 ");
    out.push_str(title);
    out.push('\n');
    if !subtitle.is_empty() {
        out.push_str(subtitle);
        out.push_str("\n\n");
    } else {
        out.push('\n');
    }
    out.push_str("```");
    out.push_str(fence);
    out.push('\n');
    out.push_str(&body);
    out.push_str("\n```\n");

    ToolResult::ok(out, elapsed())
}

pub(crate) async fn exec_manage_process(args: &serde_json::Value, cwd: &Path) -> ToolResult {
    use crate::services::background_process::{PROCESS_MANAGER, ProcessStatus};

    let start = Instant::now();
    let elapsed = || start.elapsed().as_millis() as u64;
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    match action.as_str() {
        "start" => {
            let Some(command) = args
                .get("command")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return ToolResult::err(
                    "manage_process(action=\"start\") requires a non-empty 'command' argument.",
                    elapsed(),
                );
            };
            let target_cwd = match args
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(raw) => resolve_path_in(cwd, raw),
                None => cwd.to_path_buf(),
            };
            if !target_cwd.is_dir() {
                return ToolResult::err(
                    format!(
                        "Working directory does not exist: {}",
                        target_cwd.display()
                    ),
                    elapsed(),
                );
            }
            match PROCESS_MANAGER.spawn(command, &target_cwd).await {
                Ok(info) => {
                    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                    let initial_logs = PROCESS_MANAGER
                        .get_logs(&info.id, Some(10))
                        .unwrap_or_default();
                    let mut out = format!(
                        "Started background process id={} pid={} cwd={}\nCommand: {}\nNext: use manage_process(action=\"logs\", id=\"{}\") to inspect output or manage_process(action=\"stop\", id=\"{}\") to terminate.",
                        info.id,
                        info.pid,
                        target_cwd.display(),
                        info.command,
                        info.id,
                        info.id
                    );
                    if !initial_logs.is_empty() {
                        out.push_str("\n\nInitial output:\n");
                        out.push_str(&initial_logs.join("\n"));
                    }
                    ToolResult::ok(out, elapsed())
                }
                Err(e) => ToolResult::err(e, elapsed()),
            }
        }
        "logs" => {
            let Some(id) = args
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return ToolResult::err(
                    "manage_process(action=\"logs\") requires an 'id' argument.",
                    elapsed(),
                );
            };
            let tail = args
                .get("tail")
                .and_then(|v| v.as_u64())
                .map(|n| (n as usize).clamp(1, 2000))
                .or(Some(100));
            let Some(lines) = PROCESS_MANAGER.get_logs(id, tail) else {
                return ToolResult::err(
                    format!(
                        "Unknown process id '{id}'. Call manage_process(action=\"list\") to inspect active processes."
                    ),
                    elapsed(),
                );
            };
            let status_label = PROCESS_MANAGER
                .list()
                .into_iter()
                .find(|p| p.id == id)
                .map(|p| match p.status {
                    ProcessStatus::Running => format!("running (pid {})", p.pid),
                    ProcessStatus::Exited(code) => format!("exited ({code})"),
                    ProcessStatus::Killed => "killed".to_string(),
                })
                .unwrap_or_else(|| "unknown".to_string());
            if lines.is_empty() {
                ToolResult::ok(
                    format!("Process {id} [{status_label}]: (no output captured yet)"),
                    elapsed(),
                )
            } else {
                ToolResult::ok(
                    format!(
                        "Process {id} [{status_label}] — last {} line(s):\n{}",
                        lines.len(),
                        lines.join("\n")
                    ),
                    elapsed(),
                )
            }
        }
        "stop" => {
            let Some(id) = args
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return ToolResult::err(
                    "manage_process(action=\"stop\") requires an 'id' argument.",
                    elapsed(),
                );
            };
            match PROCESS_MANAGER.stop(id).await {
                Ok(()) => ToolResult::ok(format!("Stopped process {id}."), elapsed()),
                Err(e) => ToolResult::err(e, elapsed()),
            }
        }
        "list" => {
            let mut procs = PROCESS_MANAGER.list();
            if procs.is_empty() {
                return ToolResult::ok("(no managed background processes)", elapsed());
            }
            procs.sort_by_key(|p| std::cmp::Reverse(p.started_at));
            let lines: Vec<String> = procs
                .into_iter()
                .map(|p| {
                    let st = match p.status {
                        ProcessStatus::Running => "running".to_string(),
                        ProcessStatus::Exited(code) => format!("exited({code})"),
                        ProcessStatus::Killed => "killed".to_string(),
                    };
                    format!(
                        "- id={} | status={} | pid={} | started={} | cmd=`{}`",
                        p.id,
                        st,
                        p.pid,
                        p.started_at.format("%H:%M:%S UTC"),
                        p.command
                    )
                })
                .collect();
            ToolResult::ok(lines.join("\n"), elapsed())
        }
        other => ToolResult::err(
            format!(
                "Invalid manage_process action '{other}'. Use 'start', 'logs', 'stop', or 'list'."
            ),
            elapsed(),
        ),
    }
}

/// `think_again` — self-review control tool: grants the model one more agent
/// round to re-examine its previous answer. No filesystem/system access;
/// this static ack is upgraded to the budget-aware response by the chat
/// engine (`chat::rethink_response`) when the call runs inside a turn, so
/// the model learns how many rethink rounds remain.
pub(crate) async fn exec_task(
    args: &serde_json::Value,
    cwd: &Path,
    cancel: Option<CancellationToken>,
) -> ToolResult {
    let start = Instant::now();
    let prompt = str_arg(args, "prompt");
    if prompt.trim().is_empty() {
        return ToolResult::err(
            "task requires a non-empty string `prompt` (the subagent sees nothing else — make it self-contained).",
            0,
        );
    }
    let agent_name = {
        let raw = str_arg(args, "agent");
        if raw.trim().is_empty() {
            "general".to_string()
        } else {
            raw.trim().to_string()
        }
    };
    let mut agent = match crate::services::agents::resolve_agent(&agent_name, cwd) {
        Some(a) => a,
        None => {
            let available: Vec<String> = crate::services::agents::discover_agents(cwd)
                .iter()
                .map(|a| a.name.clone())
                .collect();
            return ToolResult::err(
                format!(
                    "Unknown agent `{agent_name}`. Available agents: {}.",
                    available.join(", ")
                ),
                start.elapsed().as_millis() as u64,
            );
        }
    };
    if let Some(model_raw) = args.get("model").and_then(|v| v.as_str()) {
        match crate::types::GeminiModel::parse(model_raw) {
            Some(m) => agent.model = Some(m),
            None => {
                return ToolResult::err(
                    format!("Unknown model `{model_raw}` for task (use flash-lite, hydrogen, or helium)."),
                    start.elapsed().as_millis() as u64,
                );
            }
        }
    }
    let description = {
        let raw = str_arg(args, "description");
        if raw.trim().is_empty() {
            prompt.trim().chars().take(80).collect::<String>()
        } else {
            raw.trim().to_string()
        }
    };
    let agent_label = agent.name.clone();
    let opts = crate::services::subagent::SubagentOptions {
        description: description.clone(),
        prompt,
        agent,
        cwd: cwd.to_path_buf(),
        cancel: cancel.unwrap_or_default(),
    };
    match crate::services::subagent::run_subagent(opts).await {
        Ok(text) => ToolResult::ok(
            format!("Subagent report ({agent_label}):\n\n{text}"),
            start.elapsed().as_millis() as u64,
        ),
        Err(err) => ToolResult::err(
            format!("Subagent failed: {err}"),
            start.elapsed().as_millis() as u64,
        ),
    }
}

pub(crate) fn exec_skill(args: &serde_json::Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let name = str_arg(args, "name");
    if name.trim().is_empty() {
        return ToolResult::err("skill requires a non-empty string `name`.", 0);
    }
    match crate::services::skills::load_skill(name.trim(), cwd) {
        Some(skill) => {
            const BODY_CAP: usize = 16_000;
            let body = if skill.body.chars().count() > BODY_CAP {
                let kept: String = skill.body.chars().take(BODY_CAP).collect();
                format!("{kept}\n… [skill body truncated at {BODY_CAP} chars]")
            } else {
                skill.body.clone()
            };
            ToolResult::ok(
                format!("# Skill: {}\n\n{}\n\n---\nFollow the instructions above for the matching part of this task.", skill.name, body),
                start.elapsed().as_millis() as u64,
            )
        }
        None => {
            let available: Vec<String> = crate::services::skills::discover_skills(cwd)
                .iter()
                .map(|s| s.name.clone())
                .collect();
            ToolResult::err(
                format!(
                    "Unknown skill `{name}`. Available skills: {}.",
                    if available.is_empty() { "(none discovered)".to_string() } else { available.join(", ") }
                ),
                start.elapsed().as_millis() as u64,
            )
        }
    }
}

pub(crate) fn exec_think_again() -> ToolResult {
    ToolResult::ok(
        "♻ Rethink round granted. Re-verify your previous answer against the user's \
exact requirements and output the complete corrected solution — or finish plainly \
when everything already holds.",
        0,
    )
}

pub(crate) fn exec_todo_write(args: &serde_json::Value) -> ToolResult {
    match crate::services::todo::parse_todo_args(args) {
        Ok(_) => ToolResult::ok(crate::services::todo::TODO_ACK, 0),
        Err(reason) => ToolResult::err(reason, 0),
    }
}

pub(crate) async fn exec_complete_goal(args: &Value, cwd: &Path) -> ToolResult {
    let start = Instant::now();
    let Some(evidence) = args.get("evidence").and_then(Value::as_str) else {
        return ToolResult::err("Missing required argument 'evidence' for complete_goal", 0);
    };

    if let Some(cmd) = args.get("verification_command").and_then(Value::as_str)
        && !cmd.trim().is_empty() {
            let mut parts = cmd.split_whitespace();
            if let Some(prog) = parts.next() {
                let rest: Vec<&str> = parts.collect();
                let output_res = tokio::process::Command::new(prog)
                    .args(&rest)
                    .current_dir(cwd)
                    .output()
                    .await;
                match output_res {
                    Ok(out) => {
                        let dur = start.elapsed().as_millis() as u64;
                        if !out.status.success() {
                            let stdout = String::from_utf8_lossy(&out.stdout);
                            let stderr = String::from_utf8_lossy(&out.stderr);
                            return ToolResult::err(
                                format!(
                                    "Goal completion rejected: verification command '{}' failed with exit code {:?}.\nSTDOUT:\n{}\nSTDERR:\n{}\nPlease fix the failures before completing.",
                                    cmd,
                                    out.status.code(),
                                    stdout,
                                    stderr
                                ),
                                dur,
                            );
                        }
                    }
                    Err(e) => {
                        let dur = start.elapsed().as_millis() as u64;
                        return ToolResult::err(
                            format!("Goal completion rejected: failed to execute verification command '{}': {e}", cmd),
                            dur,
                        );
                    }
                }
            }
        }

    let dur = start.elapsed().as_millis() as u64;
    ToolResult::ok(
        format!("✅ Goal completed successfully with evidence:\n\n{evidence}"),
        dur,
    )
}

pub(crate) async fn exec_ask_user(
    args: &serde_json::Value,
    gate: &Option<std::sync::Arc<dyn crate::types::QuestionGate>>,
) -> ToolResult {
    const MAX_QUESTIONS: usize = 4;
    const MAX_OPTIONS: usize = 4;
    // Validation comes BEFORE the gate check: malformed shapes must error
    // even in headless runs (the model learns the correct format there too).
    // Shape errors are returned as tool errors so the model learns the
    // correct format; Claude caps the batch at 4 questions with 2-4 options
    // each.
    let raw = match args.get("questions").and_then(serde_json::Value::as_array) {
        Some(arr) => arr,
        None => {
            return ToolResult::err(
                "ask_user requires a `questions` array argument \
(each item: { header, question, options: [{ label, description }] })",
                0,
            );
        }
    };
    if raw.is_empty() {
        return ToolResult::err(
            "ask_user received an empty `questions` array — ask at least one question",
            0,
        );
    }
    if raw.len() > MAX_QUESTIONS {
        return ToolResult::err(
            format!(
                "ask_user takes at most {} questions per call (got {}) — ask the highest-impact ones first.",
                MAX_QUESTIONS,
                raw.len()
            ),
            0,
        );
    }
    let mut questions: Vec<crate::types::UserQuestion> = Vec::with_capacity(raw.len());
    for (qi, q) in raw.iter().enumerate() {
        let header = sanitized_question_field(q, "header", 12);
        let question = sanitized_question_field(q, "question", 0);
        if question.is_empty() {
            return ToolResult::err(
                format!("ask_user question {qi} has an empty `question` field"),
                0,
            );
        }
        let options_raw = match q.get("options").and_then(serde_json::Value::as_array) {
            Some(o) => o,
            None => {
                return ToolResult::err(
                    format!(
                        "ask_user question {qi} needs 2-4 `options` \
(each: {{ label, description }})"
                    ),
                    0,
                );
            }
        };
        if options_raw.len() < 2 {
            return ToolResult::err(
                format!(
                    "ask_user question {qi} has {} option(s) — provide 2-4 concrete choices \
(exact answers should use `question` instead)",
                    options_raw.len()
                ),
                0,
            );
        }
        if options_raw.len() > MAX_OPTIONS {
            return ToolResult::err(
                format!(
                    "ask_user question {qi} takes at most {} options (got {}). \
Split distinct dimensions into separate questions.",
                    MAX_OPTIONS,
                    options_raw.len()
                ),
                0,
            );
        }
        let mut options: Vec<crate::types::QuestionOption> = Vec::with_capacity(options_raw.len());
        for (oi, o) in options_raw.iter().enumerate() {
            let label = sanitized_question_field(o, "label", 0);
            if label.is_empty() {
                return ToolResult::err(
                    format!("ask_user question {qi} option {oi} has an empty `label`"),
                    0,
                );
            }
            let description = sanitized_question_field(o, "description", 0);
            options.push(crate::types::QuestionOption {
                label,
                description: (!description.is_empty()).then_some(description),
            });
        }
        questions.push(crate::types::UserQuestion {
            header,
            question,
            options,
            multi_select: q
                .get("multiSelect")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        });
    }

    // Validated batch — now the gate. Missing gate (headless / goal engine)
    // degrades gracefully instead of hanging; the model proceeds on
    // stated assumptions.
    let Some(gate) = gate else {
        return ToolResult::ok(
            "Interactive question prompts are not available in this session \
(headless run). State your assumptions explicitly and continue with the \
most reasonable default choice.",
            0,
        );
    };

    // Interactive pause: the UI answers (option labels joined for multi
    // select, "" for skipped questions); `None` means the user dismissed
    // the prompt outright — and both paths let the turn continue.
    let req = crate::types::QuestionRequest {
        id: uuid::Uuid::new_v4().to_string(),
        questions,
    };
    let n = req.questions.len();
    let answered = match gate.ask(req).await {
        Some(answers) => answers,
        None => {
            return ToolResult::ok(
                "The user dismissed the question prompt. Proceed on your stated \
assumptions — do not ask the same questions again.",
                0,
            );
        }
    };

    // Compact answer sheet for the model.
    let answered_count = answered.iter().filter(|a| !a.trim().is_empty()).count();
    let mut sheet = String::with_capacity(256);
    sheet.push_str(&format!(
        "The user answered {answered_n} of {n} question(s):\n",
        answered_n = answered_count
    ));
    let headers: Vec<String> = raw
        .iter()
        .map(|q| sanitized_question_field(q, "header", 12))
        .collect();
    for (i, answer) in answered.iter().enumerate() {
        let shown = if answer.trim().is_empty() {
            "(skipped)"
        } else {
            answer
        };
        let header = headers.get(i).map(String::as_str).unwrap_or("");
        if header.is_empty() {
            sheet.push_str(&format!("- {shown}\n"));
        } else {
            sheet.push_str(&format!("- {header}: {shown}\n"));
        }
    }
    sheet.push_str("Build on these answers immediately — they are decisions; do not re-ask them.");
    ToolResult::ok(sheet, 0)
}

/// Pull a trimmed string field out of a question JSON object, hard-clipping
/// `header`-style fields at `max_chars` (0 = no clip) — never splits a
/// codepoint.
fn sanitized_question_field(obj: &serde_json::Value, key: &str, max_chars: usize) -> String {
    let text = obj
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim();
    if max_chars == 0 || text.chars().count() <= max_chars {
        return text.to_string();
    }
    text.chars().take(max_chars).collect()
}

/// Execute real NIST PQC operations (`status`, `hash`, `keygen`, `encrypt`,
/// `decrypt`, `sign`, `verify`) backed by `crate::crypto`.
pub(crate) fn exec_pqc_crypto(args: &Value) -> ToolResult {
    let start = Instant::now();
    let elapsed = || start.elapsed().as_millis() as u64;

    let Some(action) = args
        .get("action")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
    else {
        return ToolResult::err(
            "pqc_crypto requires an 'action' ('status' | 'hash' | 'keygen' | 'encrypt' | 'decrypt' | 'sign' | 'verify').",
            elapsed(),
        );
    };

    let str_arg = |key: &str| -> Option<String> {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    match action.as_str() {
        "status" => {
            let tls = crate::crypto::tls::tls_posture();
            match crate::crypto::keystore::get_keystore_snapshot() {
                Ok(ks) => {
                    let payload = serde_json::json!({
                        "ok": true,
                        "tls": tls,
                        "keystorePath": ks.keystore_path,
                        "activeSigningKey": ks.identity_bundle.signing_key,
                        "activeHybridKey": ks.identity_bundle.hybrid_encryption_key,
                        "totalKeys": ks.keys.len(),
                        "sealedSecretsCount": ks.secrets.len(),
                    });
                    ToolResult::ok(
                        serde_json::to_string_pretty(&payload).unwrap_or_default(),
                        elapsed(),
                    )
                }
                Err(e) => ToolResult::err(e, elapsed()),
            }
        }
        "hash" => {
            let Some(input) = args.get("input").and_then(Value::as_str) else {
                return ToolResult::err("pqc_crypto(action='hash') requires 'input'.", elapsed());
            };
            let alg = str_arg("algorithm")
                .as_deref()
                .and_then(crate::crypto::pqc::HashAlgorithm::parse)
                .unwrap_or(crate::crypto::pqc::HashAlgorithm::Sha3_256);
            let digest = crate::crypto::pqc::hash_hex(alg, input.as_bytes());
            let out = serde_json::json!({
                "algorithm": alg.as_str(),
                "inputBytes": input.len(),
                "digestHex": digest,
            });
            ToolResult::ok(
                serde_json::to_string_pretty(&out).unwrap_or_default(),
                elapsed(),
            )
        }
        "keygen" => {
            let alg_raw = str_arg("algorithm").unwrap_or_else(|| "hybrid-x25519-mlkem768".into());
            let Some(kind) = crate::crypto::keystore::StoredKeyKind::parse(&alg_raw) else {
                return ToolResult::err(
                    format!("Unsupported PQC algorithm '{alg_raw}'. Use Hybrid-X25519-ML-KEM-768, ML-KEM-512/768/1024, or ML-DSA-44/65/87."),
                    elapsed(),
                );
            };
            if let Some(label) = str_arg("save_label") {
                match crate::crypto::keystore::generate_stored_key(kind, Some(&label), false) {
                    Ok(meta) => ToolResult::ok(
                        serde_json::to_string_pretty(&serde_json::json!({
                            "savedToKeystore": true,
                            "key": meta,
                        }))
                        .unwrap_or_default(),
                        elapsed(),
                    ),
                    Err(e) => ToolResult::err(e, elapsed()),
                }
            } else {
                let res = match kind {
                    crate::crypto::keystore::StoredKeyKind::HybridX25519Mlkem768 => {
                        crate::crypto::pqc::generate_hybrid_keypair()
                            .and_then(|kp| serde_json::to_string_pretty(&kp).map_err(|e| e.to_string()))
                    }
                    crate::crypto::keystore::StoredKeyKind::MlKem512
                    | crate::crypto::keystore::StoredKeyKind::MlKem768
                    | crate::crypto::keystore::StoredKeyKind::MlKem1024 => {
                        let alg = match kind {
                            crate::crypto::keystore::StoredKeyKind::MlKem512 => {
                                crate::crypto::pqc::KemAlgorithm::MlKem512
                            }
                            crate::crypto::keystore::StoredKeyKind::MlKem768 => {
                                crate::crypto::pqc::KemAlgorithm::MlKem768
                            }
                            _ => crate::crypto::pqc::KemAlgorithm::MlKem1024,
                        };
                        crate::crypto::pqc::generate_kem_keypair(alg)
                            .and_then(|kp| serde_json::to_string_pretty(&kp).map_err(|e| e.to_string()))
                    }
                    crate::crypto::keystore::StoredKeyKind::MlDsa44
                    | crate::crypto::keystore::StoredKeyKind::MlDsa65
                    | crate::crypto::keystore::StoredKeyKind::MlDsa87 => {
                        let alg = match kind {
                            crate::crypto::keystore::StoredKeyKind::MlDsa44 => {
                                crate::crypto::pqc::DsaAlgorithm::MlDsa44
                            }
                            crate::crypto::keystore::StoredKeyKind::MlDsa65 => {
                                crate::crypto::pqc::DsaAlgorithm::MlDsa65
                            }
                            _ => crate::crypto::pqc::DsaAlgorithm::MlDsa87,
                        };
                        crate::crypto::pqc::generate_dsa_keypair(alg)
                            .and_then(|kp| serde_json::to_string_pretty(&kp).map_err(|e| e.to_string()))
                    }
                };
                match res {
                    Ok(json_str) => ToolResult::ok(json_str, elapsed()),
                    Err(e) => ToolResult::err(e, elapsed()),
                }
            }
        }
        "encrypt" => {
            let Some(input) = args.get("input").and_then(Value::as_str) else {
                return ToolResult::err("pqc_crypto(action='encrypt') requires 'input'.", elapsed());
            };
            let aad = str_arg("context");
            let env_res = if let Some(bundle) = str_arg("public_key") {
                crate::crypto::pqc::hybrid_encrypt_bundle(&bundle, input.as_bytes(), aad.as_deref())
            } else {
                crate::crypto::keystore::encrypt_with_studio_key(
                    input.as_bytes(),
                    None,
                    aad.as_deref(),
                )
            };
            match env_res {
                Ok(env) => ToolResult::ok(
                    serde_json::to_string_pretty(&env).unwrap_or_default(),
                    elapsed(),
                ),
                Err(e) => ToolResult::err(e, elapsed()),
            }
        }
        "decrypt" => {
            let Some(env_raw) = str_arg("envelope") else {
                return ToolResult::err(
                    "pqc_crypto(action='decrypt') requires 'envelope' JSON.",
                    elapsed(),
                );
            };
            let envelope: crate::crypto::pqc::HybridEnvelopeV1 = match serde_json::from_str(&env_raw)
            {
                Ok(v) => v,
                Err(e) => {
                    return ToolResult::err(format!("Invalid HybridEnvelopeV1 JSON: {e}"), elapsed());
                }
            };
            match crate::crypto::keystore::decrypt_with_studio_key(&envelope) {
                Ok(plain) => {
                    let text = String::from_utf8(plain).unwrap_or_else(|e| {
                        use base64::Engine as _;
                        format!(
                            "<binary:{} bytes, base64={}>",
                            e.as_bytes().len(),
                            base64::engine::general_purpose::STANDARD.encode(e.as_bytes())
                        )
                    });
                    ToolResult::ok(
                        serde_json::to_string_pretty(&serde_json::json!({
                            "ok": true,
                            "recipientFingerprint": envelope.recipient_fingerprint,
                            "aad": envelope.aad,
                            "plaintext": text,
                        }))
                        .unwrap_or_default(),
                        elapsed(),
                    )
                }
                Err(e) => ToolResult::err(e, elapsed()),
            }
        }
        "sign" => {
            let Some(input) = args.get("input").and_then(Value::as_str) else {
                return ToolResult::err("pqc_crypto(action='sign') requires 'input'.", elapsed());
            };
            let ctx = str_arg("context").unwrap_or_else(|| "nexus-studio-v1".to_string());
            match crate::crypto::keystore::sign_with_studio_key(input.as_bytes(), &ctx, None) {
                Ok(env) => ToolResult::ok(
                    serde_json::to_string_pretty(&env).unwrap_or_default(),
                    elapsed(),
                ),
                Err(e) => ToolResult::err(e, elapsed()),
            }
        }
        "verify" => {
            let Some(input) = args.get("input").and_then(Value::as_str) else {
                return ToolResult::err("pqc_crypto(action='verify') requires 'input'.", elapsed());
            };
            if let Some(env_raw) = str_arg("envelope") {
                let envelope: crate::crypto::pqc::SignedEnvelopeV1 =
                    match serde_json::from_str(&env_raw) {
                        Ok(v) => v,
                        Err(e) => {
                            return ToolResult::err(
                                format!("Invalid SignedEnvelopeV1 JSON: {e}"),
                                elapsed(),
                            );
                        }
                    };
                match crate::crypto::pqc::verify_signed_envelope(&envelope, input.as_bytes()) {
                    Ok(valid) => ToolResult::ok(
                        serde_json::to_string_pretty(&serde_json::json!({
                            "valid": valid,
                            "algorithm": envelope.algorithm,
                            "keyFingerprint": envelope.key_fingerprint,
                            "context": envelope.context,
                        }))
                        .unwrap_or_default(),
                        elapsed(),
                    ),
                    Err(e) => ToolResult::err(e, elapsed()),
                }
            } else {
                let Some(sig) = str_arg("signature") else {
                    return ToolResult::err(
                        "pqc_crypto(action='verify') requires either 'envelope' JSON or ('signature' + 'public_key').",
                        elapsed(),
                    );
                };
                let Some(pk) = str_arg("public_key") else {
                    return ToolResult::err(
                        "pqc_crypto(action='verify') with 'signature' also requires 'public_key'.",
                        elapsed(),
                    );
                };
                let alg = str_arg("algorithm")
                    .as_deref()
                    .and_then(crate::crypto::pqc::DsaAlgorithm::parse)
                    .unwrap_or(crate::crypto::pqc::DsaAlgorithm::MlDsa65);
                let ctx = str_arg("context").unwrap_or_else(|| "nexus-studio-v1".to_string());
                match crate::crypto::pqc::dsa_verify(alg, &pk, input.as_bytes(), &sig, &ctx) {
                    Ok(valid) => ToolResult::ok(
                        serde_json::to_string_pretty(&serde_json::json!({
                            "valid": valid,
                            "algorithm": alg.as_str(),
                            "context": ctx,
                        }))
                        .unwrap_or_default(),
                        elapsed(),
                    ),
                    Err(e) => ToolResult::err(e, elapsed()),
                }
            }
        }
        other => ToolResult::err(
            format!("Unknown pqc_crypto action '{other}'."),
            elapsed(),
        ),
    }
}

#[cfg(test)]
#[path = "executor_tests.rs"]
mod tests;
