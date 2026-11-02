//! Tool output sanitization & preview building (port of `utils/tool-output.ts`).
//!
//! Project files and COMMAND OUTPUT from tools are formatted for the MODEL
//! (context, scaffolding markers like `--- stdout ---`). This module decides
//! what a human sees in the transcript preview; the model-facing history cap
//! lives in [`summarize_for_history`].

use once_cell::sync::Lazy;
use regex::Regex;

/// Strip OSC sequences: `\u001B\][^\u0007\u001B]*(?:\u0007|\u001B\\)`.
static OSC_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap());
/// Strip CSI escapes (colors, cursor…): `\u001B\[[0-9;]*[A-Za-z]`.
static CSI_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").unwrap());
/// Stray C0 control characters (everything except \n and \t):
/// `[\r\u0000-\u0008\u000B\u000C\u000E-\u001F]`.
static CONTROL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\r\x00-\x08\x0B\x0C\x0E-\x1F]").unwrap());

/// Strip ANSI escapes, OSC sequences, and stray C0 control characters
/// (everything except \n). Bun's FORCE_COLOR=0 is not honored by every
/// tool, and escape fragments wrap terribly in a rendered transcript.
pub fn sanitize_tool_bytes(text: &str) -> String {
    let s = OSC_RE.replace_all(text, "");
    let s = CSI_RE.replace_all(&s, "");
    CONTROL_RE.replace_all(&s, "").into_owned()
}

// ── Shared preview helpers ─────────────────────────────────────────────────

/// Long line cap for preview rows; longer rows scroll badly in the static
/// transcript. (TS constant; [`build_tool_output_preview`] takes its own.)
pub const MAX_PREVIEW_LINE_WIDTH: usize = 160;

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// Collapse blank runs and trailing blanks into a clean line list.
/// `width_cap` replaces the TS `MAX_PREVIEW_LINE_WIDTH` when the caller
/// supplies a custom width (0 behaves as "no cap").
fn clean_line_list(text: &str, width_cap: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.replace('\t', "  ");
        let line = line.trim_end();
        if is_blank(line) {
            // Collapse repeated blank lines (and leading blanks) to one.
            if lines.last().is_some_and(|last| !is_blank(last)) {
                lines.push(String::new());
            }
        } else if width_cap > 0 && line.chars().count() > width_cap {
            let cut: String = line.chars().take(width_cap - 1).collect();
            lines.push(format!("{cut}…"));
        } else {
            lines.push(line.to_string());
        }
    }
    lines
}

// ── Core preview (stub-documented signature) ───────────────────────────────

pub struct ToolOutputPreview {
    pub lines: Vec<String>,
    pub total_lines: usize,
    /// True when output was truncated to fit the preview cap.
    pub truncated: bool,
}

/// Build the compact preview shown under an active tool call: sanitize,
/// clean the line list (`width_cap` for long rows, blank runs collapsed)
/// and surface the first `max_lines` rows.
pub fn build_tool_output_preview(
    raw: &str,
    max_lines: usize,
    max_width: usize,
) -> ToolOutputPreview {
    if raw.trim().is_empty() {
        return ToolOutputPreview {
            lines: Vec::new(),
            total_lines: 0,
            truncated: false,
        };
    }
    let clean = sanitize_tool_bytes(raw);
    let all = clean_line_list(&clean, max_width);
    let total = all.len();
    let lines: Vec<String> = all.into_iter().take(max_lines).collect();
    let truncated = total > lines.len();
    ToolOutputPreview {
        lines,
        total_lines: total,
        truncated,
    }
}

// ── Full display policy (port of tool-output.ts `buildToolOutputPreview`) ──

/// Result of applying the display policy to a completed tool call.
#[derive(Debug, Clone, Default)]
pub struct ToolDisplayPreview {
    /// Short status for the header pill when it beats the generic
    /// "completed" (e.g. "exit 0", "exit 3", "timed out").
    pub status_label: Option<String>,
    /// Whether the status above represents a failure (colors the pill).
    pub is_error: bool,
    /// Preview body lines (already sanitized + width-capped).
    pub lines: Vec<String>,
    /// How many further lines exist beyond `lines` (unless capped lists).
    pub hidden_lines: usize,
}

pub const COMMAND_PREVIEW_LINES: usize = 5;
pub const LISTING_PREVIEW_LINES: usize = 4;

const LISTING_TOOLS: [&str; 5] = [
    "list_directory",
    "search_files",
    "grep",
    "glob",
    "read_file",
];

#[derive(Debug, Default)]
struct RunCommandInfo {
    status_label: Option<String>,
    is_error: bool,
    stdout: Vec<String>,
    stderr: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Preamble,
    Stdout,
    Stderr,
}

/// Parse the run_command scaffold the executor sends to the model
/// (`$ cmd`, `Exit code: N`, `--- stdout ---`, `--- stderr ---`).
/// The markers are context for Gemini; humans only want the verdict
/// and the informative tail.
fn parse_run_command_output(output: &str) -> RunCommandInfo {
    let mut info = RunCommandInfo::default();
    let mut section = Section::Preamble;

    for raw in output.split('\n') {
        let line = raw.trim_end();
        if line.starts_with("$ ") {
            continue; // command — args row already shows it
        }
        if line == "--- stdout ---" {
            section = Section::Stdout;
            continue;
        }
        if line == "--- stderr ---" {
            section = Section::Stderr;
            continue;
        }
        match section {
            Section::Preamble => {
                if let Some(rest) = line.strip_prefix("Exit code: ") {
                    let rest = rest.trim();
                    // TS: Number(...) — NaN yields `exit NaN`.
                    match rest.parse::<i64>() {
                        Ok(code) => {
                            info.status_label = Some(format!("exit {code}"));
                            info.is_error = code != 0;
                        }
                        Err(_) => info.status_label = Some(format!("exit {rest}")),
                    }
                } else if line.starts_with("TIMED OUT") {
                    info.status_label = Some("timed out".to_string());
                    info.is_error = true;
                }
            }
            Section::Stdout => info.stdout.push(line.to_string()),
            Section::Stderr => info.stderr.push(line.to_string()),
        }
    }
    info
}

/// Compact run_command preview: status + the stream that matters, tail-first.
fn preview_run_command(info: &RunCommandInfo) -> ToolDisplayPreview {
    // Failed or timed out → the error stream is the news. Succeeded → stdout.
    let mut stream: &Vec<String> = if info.is_error && info.stderr.iter().any(|l| !is_blank(l)) {
        &info.stderr
    } else {
        &info.stdout
    };
    if !stream.iter().any(|l| !is_blank(l)) {
        stream = &info.stderr; // success but reported on stderr (e.g. linters)
    }

    let joined = stream.join("\n");
    let relevant: Vec<String> = clean_line_list(&joined, MAX_PREVIEW_LINE_WIDTH)
        .into_iter()
        .filter(|l| !is_blank(l))
        .collect();
    if relevant.is_empty() {
        return ToolDisplayPreview {
            status_label: info.status_label.clone(),
            is_error: info.is_error,
            lines: Vec::new(),
            hidden_lines: 0,
        };
    }

    // Result summaries usually live at the END of a stream (test reporters,
    // build tools), so tail-bias the window.
    let lines: Vec<String> = relevant
        .iter()
        .rev()
        .take(COMMAND_PREVIEW_LINES)
        .rev()
        .cloned()
        .collect();
    ToolDisplayPreview {
        status_label: info.status_label.clone(),
        is_error: info.is_error,
        lines,
        hidden_lines: relevant.len() - COMMAND_PREVIEW_LINES.min(relevant.len()),
    }
}

/// Apply the display policy to any completed tool call. Never panics —
/// a preview is cosmetic, so parse failures degrade to a plain cap.
///
/// (Full port of the TS `buildToolOutputPreview(toolName, output)`; the
/// stub-documented [`build_tool_output_preview`] stays the width/line-cap
/// helper for callers that only want raw capping.)
pub fn build_tool_display(tool_name: &str, output: Option<&str>) -> ToolDisplayPreview {
    let output = output.unwrap_or("");
    if output.trim().is_empty() {
        return ToolDisplayPreview::default();
    }

    let clean = sanitize_tool_bytes(output);

    if tool_name == "run_command" {
        return preview_run_command(&parse_run_command_output(&clean));
    }

    let all = clean_line_list(&clean, MAX_PREVIEW_LINE_WIDTH);

    // read_file: header is `File: <path> (N lines, M bytes)’ (range note?).
    if tool_name == "read_file" && all.first().is_some_and(|l| l.starts_with("File: ")) {
        return ToolDisplayPreview {
            status_label: None,
            is_error: false,
            lines: vec![all[0].clone()],
            hidden_lines: 0,
        };
    }

    // Listings/searches: summary line plus the first few hits. The executor
    // already emits its own `... [N more …]` truncation note, which survives
    // as the last body line so the user always sees an honest total.
    let meaningful: Vec<&String> = all.iter().filter(|l| !is_blank(l)).collect();
    let summary_index = meaningful.iter().position(|l| {
        l.starts_with("Found ") || l.starts_with("matched ") || l.starts_with("Directory: ")
    });
    if LISTING_TOOLS.contains(&tool_name) {
        if let Some(si) = summary_index {
            let summary = meaningful[si].clone();
            // The executor's own `... [N more …]` note is the honest total —
            // always surface it, even when hit rows are capped.
            let note = meaningful
                .iter()
                .find(|l| l.starts_with("... ["))
                .map(|l| l.to_string());
            let mut hits: Vec<String> = Vec::new();
            let mut hidden = 0usize;
            for (offset, line) in meaningful.iter().enumerate().skip(si + 1) {
                let line = (*line).clone();
                if line.starts_with("... [") {
                    hits.push(line);
                    return ToolDisplayPreview {
                        status_label: None,
                        is_error: false,
                        lines: [summary].iter().cloned().chain(hits).collect(),
                        hidden_lines: 0,
                    };
                }
                if hits.len() >= LISTING_PREVIEW_LINES {
                    hidden = meaningful.len() - offset - usize::from(note.is_some());
                    break;
                }
                hits.push(line);
            }
            let mut lines = hits;
            if note.is_some() && hidden > 0 {
                lines.push(note.unwrap());
            }
            return ToolDisplayPreview {
                status_label: None,
                is_error: false,
                lines: [summary].iter().cloned().chain(lines).collect(),
                hidden_lines: hidden,
            };
        }
    }

    // Default: empty lines are cosmetic noise in a preview.
    let lines: Vec<String> = meaningful
        .iter()
        .take(COMMAND_PREVIEW_LINES + 1)
        .map(|l| (*l).clone())
        .collect();
    ToolDisplayPreview {
        status_label: None,
        is_error: false,
        lines,
        hidden_lines: meaningful
            .len()
            .saturating_sub((COMMAND_PREVIEW_LINES + 1).min(meaningful.len())),
    }
}

// ── History summary cap ────────────────────────────────────────────────────

/// Cap used when serializing tool summaries back to Gemini (2_000 chars attest).
pub const SUMMARY_CUT: usize = 2000;

/// `out.slice(0, 2000) + "... [output truncated]"` for history summaries.
/// Only over-long outputs are touched; short outputs pass through verbatim.
pub fn summarize_for_history(out: &str) -> String {
    if out.chars().count() <= SUMMARY_CUT {
        return out.to_string();
    }
    let head = out
        .char_indices()
        .nth(SUMMARY_CUT)
        .map_or(out, |(byte, _)| &out[..byte]);
    format!("{head}... [output truncated]")
}

// ── Tests (port of tool-output.test.ts) ────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_ansi_colors_and_cursor_codes() {
        assert_eq!(sanitize_tool_bytes("\x1b[32mok\x1b[0m\x1b[2J"), "ok");
    }

    #[test]
    fn sanitizes_osc_hyperlinks_but_keeps_real_text() {
        let out = sanitize_tool_bytes("\x1b]8;;http://x\x1b\\link text\x1b]8;;\x1b\\");
        assert_eq!(out, "link text");
    }

    #[test]
    fn keeps_newlines() {
        assert_eq!(sanitize_tool_bytes("a\nb"), "a\nb");
    }

    #[test]
    fn run_command_preview_drops_scaffolding_keeps_tail() {
        let exit0 = [
            "$ bun test",
            "Exit code: 0",
            "",
            "--- stdout ---",
            "  1 line",
            "  2 line",
            "  3 line",
            "  4 line",
            "  5 line",
            "  6 line",
            "  7 line",
            "  8 line",
        ]
        .join("\n");
        let p = build_tool_display("run_command", Some(&exit0));
        assert_eq!(p.status_label.as_deref(), Some("exit 0"));
        assert!(!p.is_error);
        // Tail-biased window of 5 lines.
        assert_eq!(
            p.lines,
            ["  4 line", "  5 line", "  6 line", "  7 line", "  8 line"]
        );
        assert_eq!(p.hidden_lines, 3);
    }

    #[test]
    fn failed_command_shows_stderr_tail_and_error_status() {
        let out = [
            "$ bun test",
            "Exit code: 3",
            "--- stdout ---",
            "starting tests x",
            "--- stderr ---",
            "error: boom1",
            "error: boom2",
        ]
        .join("\n");
        let p = build_tool_display("run_command", Some(&out));
        assert_eq!(p.status_label.as_deref(), Some("exit 3"));
        assert!(p.is_error);
        let joined = p.lines.join("\n");
        assert!(joined.contains("error: boom"));
        assert!(!joined.contains("starting tests"));
    }

    #[test]
    fn timed_out_commands_surface_the_timeout_label() {
        let out = "$ sleep 60\nTIMED OUT after timeout limit (x)\n--- stderr ---\n";
        let p = build_tool_display("run_command", Some(out));
        assert_eq!(p.status_label.as_deref(), Some("timed out"));
        assert!(p.is_error);
    }

    #[test]
    fn never_shows_ansi_garbage_from_noisy_test_runner() {
        let out = [
            "$ bun test",
            "Exit code: 0",
            "--- stdout ---",
            "\x1b[32m30 pass\x1b[0m",
            "\x1b[0m0 fail",
        ]
        .join("\n");
        let p = build_tool_display("run_command", Some(&out));
        assert_eq!(p.lines.join("\n"), "30 pass\n0 fail");
    }

    #[test]
    fn read_file_shows_header_line_only() {
        let out = "File: /src/x.ts (120 lines, 3400 bytes)\n\n  1\tcode\n  2\tmore";
        let p = build_tool_display("read_file", Some(out));
        assert_eq!(p.lines, ["File: /src/x.ts (120 lines, 3400 bytes)"]);
        assert_eq!(p.hidden_lines, 0);
    }

    #[test]
    fn listing_shows_summary_plus_first_hits_and_executor_note() {
        let out = [
            "Found 12 file(s) containing \"foo\":",
            "",
            "📄 a.ts",
            "line 1",
            "line 2",
            "📄 b.ts",
            "x",
            "y",
            "z",
            "",
            "... [10 more file(s) omitted]",
        ]
        .join("\n");
        let p = build_tool_display("grep", Some(&out));
        assert!(p.lines[0].contains("Found 12"));
        assert_eq!(p.lines.len(), 6); // summary + 4 hits + executor note
        assert!(p.lines[p.lines.len() - 1].contains("[10 more file(s)"));
    }

    #[test]
    fn empty_output_is_empty_preview() {
        assert!(build_tool_display("run_command", Some("")).lines.is_empty());
        assert!(build_tool_display("read_file", None).lines.is_empty());
    }

    #[test]
    fn core_preview_caps_lines_and_width() {
        let raw = "one\ntwo\nthree\nfour";
        let p = build_tool_output_preview(raw, 2, 80);
        assert_eq!(p.lines, ["one", "two"]);
        assert_eq!(p.total_lines, 4);
        assert!(p.truncated);

        let long_line = "x".repeat(300);
        let p = build_tool_output_preview(&long_line, 5, 80);
        assert_eq!(p.lines.len(), 1);
        assert_eq!(p.lines[0].chars().count(), 80); // 79 chars + '…' ellipsis
        assert!(p.lines[0].ends_with('…'));
        assert!(!p.truncated);

        let p = build_tool_output_preview("", 5, 80);
        assert!(p.lines.is_empty() && p.total_lines == 0 && !p.truncated);
    }

    #[test]
    fn summarize_for_history_cuts_at_2000_chars() {
        assert_eq!(summarize_for_history("short"), "short");
        let long = "x".repeat(2000);
        assert_eq!(summarize_for_history(&long), long); // exactly 2000 → untouched

        let long = "y".repeat(2001);
        let out = summarize_for_history(&long);
        assert!(out.starts_with(&"y".repeat(2000)));
        assert!(out.ends_with("... [output truncated]"));
        assert_eq!(
            out.trim_end_matches("... [output truncated]")
                .chars()
                .count(),
            2000
        );
    }
}
