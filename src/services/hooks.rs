//! Lifecycle shell hooks (Claude-Code-style), configured in
//! `.nexus/settings.json` under `hooks`.
//!
//! Each hook is a shell command (`sh -c`) receiving one JSON payload on
//! stdin:
//!
//! | Event | When | Payload extras |
//! |---|---|
//! | `sessionStart` | engine created / session loaded / new session | `source` |
//! | `userPromptSubmit` | before a user turn runs | `prompt` |
//! | `preToolUse` | before a tool executes | `tool_name`, `tool_input` |
//! | `postToolUse` | after a tool executes | `tool_name`, `tool_input`, `tool_response`, `success` |
//! | `stop` | after a turn finalizes | — |
//!
//! Common payload fields: `hook_event_name`, `cwd`, `session_id`.
//!
//! Control protocol (stdout, exit 0): either a JSON object
//! `{"decision":"block","reason":"…"}` / `{"additionalContext":"…"}` /
//! `{"systemMessage":"…"}` (camelCase and snake_case keys accepted), or —
//! for prompt/session/post events — plain text, treated as additional
//! context. Exit code `2` is the classic blocking convention: stderr
//! becomes the block reason. Any other failure (spawn error, timeout,
//! non-zero exit) fails **open**: the studio keeps working and the failure
//! is logged. The first blocking hook wins; later hooks for that event do
//! not run.

use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::services::settings::{HookDef, HooksConfig};

/// Lifecycle events hooks can attach to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    Stop,
}

impl HookEvent {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionStart => "sessionStart",
            Self::UserPromptSubmit => "userPromptSubmit",
            Self::PreToolUse => "preToolUse",
            Self::PostToolUse => "postToolUse",
            Self::Stop => "stop",
        }
    }

    pub fn hooks_for(config: &HooksConfig, event: HookEvent) -> &[HookDef] {
        match event {
            Self::SessionStart => &config.session_start,
            Self::UserPromptSubmit => &config.user_prompt_submit,
            Self::PreToolUse => &config.pre_tool_use,
            Self::PostToolUse => &config.post_tool_use,
            Self::Stop => &config.stop,
        }
    }
}

/// Aggregated outcome of running one event's hook list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookOutcome {
    pub blocked: bool,
    pub reason: String,
    pub additional_context: String,
}

impl HookOutcome {
    pub fn allow() -> Self {
        Self::default()
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked
    }
}

fn base_payload(event: HookEvent, cwd: &Path, session_id: &str) -> Value {
    json!({
        "hook_event_name": event.as_str(),
        "cwd": cwd.to_string_lossy(),
        "session_id": session_id,
    })
}

pub fn session_payload(event: HookEvent, cwd: &Path, session_id: &str, source: &str) -> Value {
    let mut p = base_payload(event, cwd, session_id);
    p["source"] = json!(source);
    p
}

pub fn prompt_payload(cwd: &Path, session_id: &str, prompt: &str) -> Value {
    let mut p = base_payload(HookEvent::UserPromptSubmit, cwd, session_id);
    p["prompt"] = json!(prompt);
    p
}

pub fn pre_tool_payload(cwd: &Path, session_id: &str, tool: &str, args: &Value) -> Value {
    let mut p = base_payload(HookEvent::PreToolUse, cwd, session_id);
    p["tool_name"] = json!(tool);
    p["tool_input"] = args.clone();
    p
}

pub fn post_tool_payload(
    cwd: &Path,
    session_id: &str,
    tool: &str,
    args: &Value,
    success: bool,
    response: &str,
) -> Value {
    let mut p = base_payload(HookEvent::PostToolUse, cwd, session_id);
    p["tool_name"] = json!(tool);
    p["tool_input"] = args.clone();
    p["success"] = json!(success);
    p["tool_response"] = json!(truncate(response, 4_000));
    p
}

pub fn stop_payload(cwd: &Path, session_id: &str) -> Value {
    base_payload(HookEvent::Stop, cwd, session_id)
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let kept: String = text.chars().take(max_chars).collect();
        format!("{kept}…")
    }
}

/// Run every hook for `event` in order. Fail-open except for an explicit
/// block (JSON `decision:"block"` or exit code 2).
pub async fn run_hooks(
    hooks: &[HookDef],
    _event: HookEvent,
    payload: &Value,
    cwd: &Path,
) -> HookOutcome {
    let mut outcome = HookOutcome::allow();
    if hooks.is_empty() {
        return outcome;
    }
    let payload_text = format!("{payload}\n");
    for hook in hooks {
        let one = run_one(hook, &payload_text, cwd).await;
        match one {
            HookVerdict::Block(reason) => {
                outcome.blocked = true;
                outcome.reason = reason;
                return outcome;
            }
            HookVerdict::Context(text) => {
                if !outcome.additional_context.is_empty() {
                    outcome.additional_context.push('\n');
                }
                outcome.additional_context.push_str(&text);
            }
            HookVerdict::Pass => {}
        }
    }
    outcome
}

enum HookVerdict {
    Pass,
    Block(String),
    Context(String),
}

async fn run_one(hook: &HookDef, payload_text: &str, cwd: &Path) -> HookVerdict {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(&hook.command)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(target: "nexus_rs::hooks", command = %hook.command, error = %err, "hook spawn failed; ignoring");
            return HookVerdict::Pass;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload_text.as_bytes()).await;
    }
    let timeout = std::time::Duration::from_secs(hook.timeout_secs());
    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(err)) => {
            tracing::warn!(target: "nexus_rs::hooks", command = %hook.command, error = %err, "hook failed; ignoring");
            return HookVerdict::Pass;
        }
        Err(_) => {
            tracing::warn!(target: "nexus_rs::hooks", command = %hook.command, timeout_secs = hook.timeout_secs(), "hook timed out; ignoring");
            return HookVerdict::Pass;
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(2) {
        let reason = {
            let s = stderr.trim();
            if s.is_empty() { stdout.trim() } else { s }
        };
        return HookVerdict::Block(truncate(reason, 500));
    }
    if !output.status.success() {
        tracing::warn!(
            target: "nexus_rs::hooks",
            command = %hook.command,
            status = %output.status,
            stderr = %truncate(stderr.trim(), 300),
            "hook exited non-zero; ignoring"
        );
        return HookVerdict::Pass;
    }
    interpret_stdout(stdout.trim(), stderr.trim())
}

/// Interpret a successful hook's stdout: JSON control protocol first,
/// then plain-text context.
fn interpret_stdout(stdout: &str, stderr: &str) -> HookVerdict {
    if stdout.is_empty() {
        return HookVerdict::Pass;
    }
    if let Ok(value) = serde_json::from_str::<Value>(stdout) {
        return interpret_json(&value, stderr);
    }
    // Loose JSON (trailing commentary) — try the first {...} span.
    if let Some(start) = stdout.find('{')
        && let Some(end) = stdout.rfind('}')
        && end > start
        && let Ok(value) = serde_json::from_str::<Value>(&stdout[start..=end])
    {
        return interpret_json(&value, stderr);
    }
    // Plain text: additional context (the caller decides per event whether
    // context is meaningful — PreToolUse plain text has no blocking power).
    HookVerdict::Context(truncate(stdout, 2_000))
}

fn interpret_json(value: &Value, stderr: &str) -> HookVerdict {
    let get = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| value.get(*k).and_then(|v| v.as_str()))
            .map(str::to_string)
    };
    let decision = get(&["decision"]);
    let reason = get(&["reason", "message"])
        .unwrap_or_else(|| truncate(stderr, 500));
    if decision.as_deref() == Some("block") || value.get("block").and_then(|v| v.as_bool()) == Some(true) {
        return HookVerdict::Block(reason);
    }
    if let Some(ctx) = get(&["additionalContext", "additional_context", "systemMessage", "system_message"]) {
        let ctx = ctx.trim().to_string();
        if !ctx.is_empty() {
            return HookVerdict::Context(truncate(&ctx, 2_000));
        }
    }
    HookVerdict::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(command: &str) -> HookDef {
        HookDef { command: command.into(), timeout: None }
    }

    fn cwd() -> &'static Path {
        Path::new(".")
    }

    #[tokio::test]
    async fn json_block_decides() {
        let out = run_hooks(
            &[hook("printf '%s' '{\"decision\":\"block\",\"reason\":\"no writes today\"}'")],
            HookEvent::PreToolUse,
            &pre_tool_payload(cwd(), "s1", "write_file", &json!({"path": "a.txt"})),
            cwd(),
        )
        .await;
        assert!(out.is_blocked());
        assert_eq!(out.reason, "no writes today");
    }

    #[tokio::test]
    async fn exit_two_blocks_with_stderr() {
        let out = run_hooks(
            &[hook("echo 'guarded path' >&2; exit 2")],
            HookEvent::PreToolUse,
            &json!({}),
            cwd(),
        )
        .await;
        assert!(out.is_blocked());
        assert!(out.reason.contains("guarded path"), "{out:?}");
    }

    #[tokio::test]
    async fn additional_context_and_plain_text_pass_through() {
        let json_ctx = run_hooks(
            &[hook("printf '%s' '{\"additional_context\":\"be terse\"}'")],
            HookEvent::UserPromptSubmit,
            &prompt_payload(cwd(), "s1", "hi"),
            cwd(),
        )
        .await;
        assert!(!json_ctx.blocked);
        assert_eq!(json_ctx.additional_context, "be terse");

        let plain = run_hooks(
            &[hook("printf 'remember the deploy freeze'")],
            HookEvent::UserPromptSubmit,
            &json!({}),
            cwd(),
        )
        .await;
        assert_eq!(plain.additional_context, "remember the deploy freeze");
    }

    #[tokio::test]
    async fn failures_and_timeouts_fail_open() {
        let out = run_hooks(
            &[
                hook("exit 3"),
                hook("this-command-does-not-exist-nexus-test"),
                HookDef { command: "sleep 5".into(), timeout: Some(1) },
                hook("true"),
            ],
            HookEvent::PreToolUse,
            &json!({}),
            cwd(),
        )
        .await;
        assert!(!out.is_blocked(), "{out:?}");
    }

    #[tokio::test]
    async fn payload_receives_tool_and_prompt_on_stdin() {
        // The hook echoes the tool name it received back as context.
        let script = "read -r line; printf '%s' \"$(printf '%s' \\\"$line\\\" | sed -n 's/.*\\\"tool_name\\\":\\\"\\([^\\\"]*\\).*/\\1/p')\"";
        let out = run_hooks(
            &[hook(script)],
            HookEvent::PreToolUse,
            &pre_tool_payload(cwd(), "s9", "grep", &json!({"pattern": "x"})),
            cwd(),
        )
        .await;
        assert_eq!(out.additional_context, "grep");
    }

    #[test]
    fn payload_shapes() {
        let p = post_tool_payload(cwd(), "s1", "read_file", &json!({"path": "a"}), true, "contents");
        assert_eq!(p["hook_event_name"], "postToolUse");
        assert_eq!(p["tool_name"], "read_file");
        assert_eq!(p["success"], true);
        assert_eq!(p["tool_response"], "contents");
        let s = session_payload(HookEvent::SessionStart, cwd(), "s1", "startup");
        assert_eq!(s["source"], "startup");
    }
}
