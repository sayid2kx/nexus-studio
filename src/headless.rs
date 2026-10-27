//! Headless (scripting) mode — `nexus -p "prompt"`.
//!
//! SOTA agent CLIs are scriptable: Claude Code has `-p`, Gemini CLI has
//! non-interactive runs. Nexus prints one turn's streamed answer to stdout
//! (raw markdown, no ANSI), routes notices/errors to stderr, and exits 0
//! only when the turn produced no error — pipe-friendly and composable:
//!
//! ```bash
//! nexus -p "explain what this repo does" | head -20
//! echo "summarize README.md" | nexus -p -
//! ```

use crate::chat::{ChatEngine, ChatEvent, SendMessageOptions};
use crate::types::{HistoryItem, Role};
use std::io::Write;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Run one prompt headlessly. Returns the process exit code (0 = success).
pub async fn run_headless(
    engine: Arc<ChatEngine>,
    mut rx: mpsc::UnboundedReceiver<ChatEvent>,
    prompt: String,
) -> anyhow::Result<i32> {
    // No UI to answer permission prompts — auto-approve each gated call as
    // a one-shot `Once` (checkpoints still snapshot every touched file).
    engine.set_auto_approve(true);
    // Drive the turn on its own task (identical to the interactive spawn).
    let turn_engine = engine.clone();
    tokio::spawn(async move {
        turn_engine.send_message(prompt, SendMessageOptions::default()).await;
    });

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    let mut errored = false;
    let mut wrote_output = false;

    while let Some(ev) = rx.recv().await {
        match ev {
            ChatEvent::StreamDelta(delta) => {
                // Raw streamed markdown straight to stdout (no repaint, no
                // spinner — script consumers want the bytes in order).
                let _ = out.write_all(delta.as_bytes());
                let _ = out.flush();
                wrote_output = true;
            }
            ChatEvent::HistoryCommitted(HistoryItem::Message(m)) if m.role == Role::System => {
                // System notices surface on stderr so stdout stays pure
                // answer bytes; "Error:" notices flip the exit code.
                let content = m.content.trim();
                if content.is_empty() {
                    continue;
                }
                if content.contains("**Error:**") || content.contains("not found") {
                    errored = true;
                }
                let _ = writeln!(err, "nexus: {}", content);
            }
            ChatEvent::TurnFinished => break,
            _ => {}
        }
    }
    if wrote_output {
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }
    Ok(if errored { 1 } else { 0 })
}

// ─────────────────────────────────────────────
// CLI surface (hand-rolled — no arg-parse dependency)
// ─────────────────────────────────────────────

/// Parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    /// Interactive TUI (no flags).
    Interactive,
    /// `-p/--prompt [text]` — `None` text means "read the prompt from stdin".
    Headless(Option<String>),
    /// `--help/-h`.
    Help,
    /// `--version/-V`.
    Version,
}

/// Parse CLI args (`argv[1..]`). Only the first argument is ever examined:
/// every recognized flag returns immediately, so no looping occurs.
pub fn parse_cli(args: &[String]) -> CliAction {
    let mut iter = args.iter();
    let Some(first) = iter.next() else {
        return CliAction::Interactive;
    };
    match first.as_str() {
        "-h" | "--help" => CliAction::Help,
        "-V" | "--version" => CliAction::Version,
        "-p" | "--prompt" => {
            // Inline value when present, non-empty and not another flag
            // or `-`; anything else reads the prompt from stdin.
            match iter.next() {
                Some(v) if !v.is_empty() && v != "-" && !v.starts_with('-') => {
                    CliAction::Headless(Some(v.clone()))
                }
                _ => CliAction::Headless(None), // read stdin
            }
        }
        _ => CliAction::Help, // unknown flag → help, not a silent TUI
    }
}

pub const HELP_TEXT: &str = "◆ nexus — AI coding assistant & task harness (Gemini)\n\n\
Usage: nexus [OPTIONS]\n\n\
  (no args)            Launch the interactive TUI\n\
  -p, --prompt [TEXT]  Run one prompt headlessly and print the response\n\
                       (no TEXT or `-`: read the prompt from stdin)\n\
  -V, --version        Print the version\n\
  -h, --help           Show this help\n\n\
Environment: GEMINI_API_KEY (or `.env`), MONGODB_URI, MONGODB_DB\n\
Headless example: nexus -p \"what does this repo do?\" | head -40";

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_args_is_interactive() {
        assert_eq!(parse_cli(&[]), CliAction::Interactive);
    }

    #[test]
    fn inline_prompt() {
        assert_eq!(
            parse_cli(&args(&["-p", "hello world"])),
            CliAction::Headless(Some("hello world".into()))
        );
        assert_eq!(
            parse_cli(&args(&["--prompt", "x"])),
            CliAction::Headless(Some("x".into()))
        );
    }

    #[test]
    fn bare_prompt_and_dash_read_stdin() {
        assert_eq!(parse_cli(&args(&["-p"])), CliAction::Headless(None));
        assert_eq!(parse_cli(&args(&["-p", "-"])), CliAction::Headless(None));
        assert_eq!(parse_cli(&args(&["--prompt"])), CliAction::Headless(None));
    }

    #[test]
    fn prompt_with_empty_inline_value_reads_stdin() {
        // `-p ""` — an empty inline value is useless headlessly; stdin wins.
        assert_eq!(parse_cli(&args(&["-p", ""])), CliAction::Headless(None));
    }

    #[test]
    fn help_and_version_flags() {
        assert_eq!(parse_cli(&args(&["--help"])), CliAction::Help);
        assert_eq!(parse_cli(&args(&["-h"])), CliAction::Help);
        assert_eq!(parse_cli(&args(&["--version"])), CliAction::Version);
        assert_eq!(parse_cli(&args(&["-V"])), CliAction::Version);
    }

    #[test]
    fn unknown_flag_falls_back_to_help() {
        assert_eq!(parse_cli(&args(&["--wat"])), CliAction::Help);
        assert_eq!(parse_cli(&args(&["positional"])), CliAction::Help);
    }

    #[test]
    fn prompt_value_starting_with_dash_reads_stdin() {
        // `-p --version` — the value slot is taken by a flag-looking token;
        // treat it as "read stdin" rather than silently eating the flag.
        assert_eq!(parse_cli(&args(&["-p", "--version"])), CliAction::Headless(None));
    }
}
