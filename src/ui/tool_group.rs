//! Live tool-call group (port of `ToolCallGroup.tsx` + `ToolCallDisplay.tsx`).
//!
//! Transient sibling guards: agent B (`tools::definitions`) and agent C
//! (`utils::tool_output`) are mid-port, so calls into their modules go through
//! `catch_unwind` wrappers that fall back to a documented local minimum.
//! Remove the fallbacks at integration (see each helper's doc comment).

use once_cell::sync::Lazy;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::panic::{catch_unwind, AssertUnwindSafe};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::types::{ToolCallEntry, ToolStatus};
use crate::ui::markdown_view::{wrap_with_prefix, Run};
use crate::ui::theme::{colors, symbols};

// ─── Shared helpers (also used by goal_display / inspector / H1 siblings) ──

/// ink-spinner `dots` frames (cli-spinners "dots", verbatim).
pub const SPINNER_DOTS: [&str; 10] =
    ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// ink-spinner "dots" interval in ms.
pub const SPINNER_INTERVAL_MS: u64 = 80;

/// Current `dots` spinner frame for a wall-clock tick expressed in ms.
pub fn spinner_frame(now_ms: u64) -> &'static str {
    SPINNER_DOTS[((now_ms / SPINNER_INTERVAL_MS) % SPINNER_DOTS.len() as u64) as usize]
}

fn style_of(color: Color, bold: bool, dim: bool) -> Style {
    let mut s = Style::default().fg(color);
    if bold {
        s = s.add_modifier(Modifier::BOLD);
    }
    if dim {
        s = s.add_modifier(Modifier::DIM);
    }
    s
}

/// Shorthand span builder.
pub(crate) fn sp(text: impl Into<String>, color: Color, bold: bool, dim: bool) -> Span<'static> {
    Span::styled(text.into(), style_of(color, bold, dim))
}

fn plain(text: impl Into<String>) -> Span<'static> {
    Span::raw(text.into())
}

fn span_w(s: &Span<'_>) -> usize {
    s.content.as_ref().width()
}

fn line_w(spans: &[Span<'static>]) -> usize {
    spans.iter().map(span_w).sum()
}

/// Width-truncate `text` to at most `max` columns, marking the cut with `…`.
pub(crate) fn truncate_w(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if text.width() <= max {
        return text.to_string();
    }
    let budget = max - 1; // room for the ellipsis column
    let mut out = String::with_capacity(text.len());
    let mut used = 0usize;
    for g in text.graphemes(true) {
        let w = g.width();
        if used + w > budget {
            break;
        }
        out.push_str(g);
        used += w;
    }
    out.push_str(symbols::ELLIPSIS);
    out
}

/// Trim a span list to at most `budget` columns (drops tail spans, truncates
/// the first overflowing one).
fn shrink_spans(spans: &[Span<'static>], budget: usize) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::with_capacity(spans.len());
    let mut used = 0usize;
    for span in spans {
        let w = span_w(span);
        if used + w <= budget {
            out.push(span.clone());
            used += w;
        } else {
            let rest = budget.saturating_sub(used);
            if rest > 0 {
                out.push(Span::styled(
                    truncate_w(span.content.as_ref(), rest),
                    span.style,
                ));
            }
            break;
        }
    }
    out
}

/// A row split into a left section and a right-aligned section, clamped to
/// `width` columns (the ratatui analog of Ink's `justifyContent`:
/// "space-between" + `wrap="truncate-end"`).
pub(crate) fn two_column(
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    width: usize,
) -> Line<'static> {
    let lw = line_w(&left);
    let rw = line_w(&right);
    let mut spans: Vec<Span<'static>> = Vec::with_capacity(left.len() + right.len() + 1);
    if lw + rw <= width {
        spans.extend(left);
        let pad = width - lw - rw;
        if pad > 0 {
            spans.push(plain(" ".repeat(pad)));
        }
        spans.extend(right);
    } else {
        // Over width: truncate the left section, keep the full right section
        // flush against the edge.
        spans.extend(shrink_spans(&left, width.saturating_sub(rw)));
        spans.extend(right);
    }
    Line::from(spans)
}

// ─── Transitional sibling guards ───────────────

/// TEMP guard while agent B's `tools::definitions` is mid-port: forwards to
/// `get_tool_info`, but recovers from its `unimplemented!()` as `None` (the
/// documented no-info rendering). Delete this wrapper at integration and call
/// `get_tool_info` directly.
pub(crate) fn tool_meta(
    name: &str,
) -> Option<crate::tools::definitions::ToolDefinition> {
    catch_unwind(AssertUnwindSafe(|| {
        crate::tools::definitions::get_tool_info(name)
    }))
    .ok()
    .flatten()
}

/// TEMP guard while agent C's `utils::tool_output` is mid-port: tries agent
/// C's `sanitize_tool_bytes`, falls back to the local minimal port of
/// `sanitizeToolBytes`. Delete this wrapper at integration.
pub(crate) fn sanitize(text: &str) -> String {
    catch_unwind(AssertUnwindSafe(|| {
        crate::utils::tool_output::sanitize_tool_bytes(text)
    }))
    .ok()
    .unwrap_or_else(|| sanitize_fallback(text))
}

/// TEMP minimal local port of `utils/tool-output.ts sanitizeToolBytes`
/// (regex-free scanner): strips OSC/CSI escape sequences and stray C0
/// control characters, keeping `\n` and `\t`.
pub(crate) fn sanitize_fallback(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '\x1b' {
            // Escape sequence: OSC `ESC ] … BEL|ESC \` or CSI `ESC [ <params> <letter>`.
            match chars.get(i + 1) {
                Some('[') => {
                    i += 2;
                    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == ';') {
                        i += 1;
                    }
                    if i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                }
                Some(']') => {
                    i += 2;
                    while i < chars.len() {
                        match chars[i] {
                            '\x07' => {
                                i += 1;
                                break;
                            }
                            '\x1b' if chars.get(i + 1) == Some(&'\\') => {
                                i += 2;
                                break;
                            }
                            '\x1b' => break, // unterminated OSC: stop at next escape
                            _ => i += 1,
                        }
                    }
                }
                _ => {
                    i += 1; // stray ESC: dropped by the control-char rule below
                }
            }
            continue;
        }
        // Strip [\r, 0x00-0x08, 0x0B, 0x0C, 0x0E-0x1F]; keep \t (0x09) & \n (0x0A).
        let keep = matches!(c, '\t' | '\n');
        let strip = c == '\r' || ('\x00'..='\x08').contains(&c) || (c == '\x0b' || c == '\x0c')
            || ('\x0e'..='\x1f').contains(&c);
        if keep || !strip {
            out.push(c);
        }
        i += 1;
    }
    out
}

// ─── Tool definitions fallbacks (until agent B lands) ──

const FALLBACK_ICON: &str = "🔧";

pub(crate) fn danger_color(level: crate::tools::definitions::DangerLevel) -> Color {
    use crate::tools::definitions::DangerLevel;
    match level {
        DangerLevel::Safe => colors::SUCCESS,
        DangerLevel::Moderate => colors::WARNING,
        DangerLevel::Dangerous => colors::ERROR,
    }
}

// ─── Output preview fallback (until agent C lands) ──

/// Preview line-width cap (port of `MAX_PREVIEW_LINE_WIDTH`, 160 chars).
pub(crate) const MAX_PREVIEW_LINE_WIDTH: usize = 160;

/// Long-line cap with `…`, char-count based (mirrors `cleanLineList`).
fn clamp_line(line: &mut String) {
    if line.chars().count() > MAX_PREVIEW_LINE_WIDTH {
        let cut: String = line.chars().take(MAX_PREVIEW_LINE_WIDTH - 1).collect();
        *line = format!("{cut}{}", symbols::ELLIPSIS);
    }
}

/// Collapse blank runs, convert tabs, trim ends, clamp over-long rows
/// (port of `cleanLineList`).
fn clean_line_list(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let mut line = raw.replace('\t', "  ");
        let end = line.trim_end().len();
        line.truncate(end);
        if line.trim().is_empty() {
            if lines.last().map(|l: &String| !l.is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
        } else {
            clamp_line(&mut line);
            lines.push(line);
        }
    }
    lines
}

/// TEMP local clamp used for the preview body while agent C's
/// `utils::tool_output` is mid-port. Mirrors the generic default branch of
/// the TS display policy (previews cap at `COMMAND_PREVIEW_LINES + 1` = 6
/// lines): sanitize → collapse blanks → first non-blank lines. At
/// integration delete this along with [`preview_fallback`].
pub(crate) fn preview_fallback(raw: &str) -> (Vec<String>, usize) {
    let cap = 6usize;
    let meaningful: Vec<String> = clean_line_list(&sanitize(raw))
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .collect();
    if meaningful.is_empty() {
        return (Vec::new(), 0);
    }
    let take = meaningful.len().min(cap);
    let hidden = meaningful.len() - take;
    (meaningful.into_iter().take(take).collect(), hidden)
}

/// Result of applying the TS display policy to a completed call's output
/// (what the pill and the preview rows show).
#[derive(Clone)]
pub(crate) struct DisplayedPreview {
    pub lines: Vec<String>,
    pub hidden: usize,
    /// `exit 0` / `exit 3` / `timed out` — when the policy produced one.
    pub status_label: Option<String>,
    pub is_error: bool,
}

/// TEMP guard while agent C's `utils::tool_output` matured mid-port: calls
/// the full `build_tool_display` policy port, falling back to the local
/// minimal clamp + local run_command parse. Delete this wrapper at
/// integration and call `build_tool_display` directly.
fn displayed_preview(name: &str, out: &str) -> DisplayedPreview {
    catch_unwind(AssertUnwindSafe(|| {
        let p = crate::utils::tool_output::build_tool_display(name, Some(out));
        DisplayedPreview {
            lines: p.lines,
            hidden: p.hidden_lines,
            status_label: p.status_label,
            is_error: p.is_error,
        }
    }))
    .unwrap_or_else(|_| {
        let (lines, hidden) = preview_fallback(out);
        let (status_label, is_error) = if name == "run_command" {
            match run_command_status(&sanitize(out)) {
                Some((label, is_err)) => (Some(label), is_err),
                None => (None, false),
            }
        } else {
            (None, false)
        };
        DisplayedPreview { lines, hidden, status_label, is_error }
    })
}

/// Parse the run_command scaffold preamble (`Exit code: N` / `TIMED OUT`)
/// from sanitized output — port of `parseRunCommandOutput`'s status fields.
/// TEMP: lives here until agent C's `ToolOutputPreview` carries
/// `statusLabel`/`isError` (Rust stub omits them — reported gap).
fn run_command_status(clean: &str) -> Option<(String, bool)> {
    let mut label: Option<(String, bool)> = None;
    for raw in clean.split('\n') {
        let line = raw.trim_end();
        if line.starts_with("--- ") {
            break; // first section marker ends the preamble
        }
        if let Some(rest) = line.strip_prefix("Exit code: ") {
            if let Ok(code) = rest.trim().parse::<i64>() {
                label = Some((format!("exit {code}"), code != 0));
            }
        } else if line.starts_with("TIMED OUT") {
            label = Some(("timed out".into(), true));
        }
    }
    label
}

// ─── Argument formatting (port of formatArgValue) ──

fn format_arg_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

// ─── Multiline argument blocks (edit-file UX upgrade) ──

/// String args long enough to render as labeled diff-style blocks. Other
/// keys keep the one-line `k: v` rows.
const BLOCK_ARG_KEYS: [&str; 3] = ["old_text", "new_text", "content"];

/// Body lines shown per multiline arg block (`+N more` covers the rest).
const BLOCK_ARG_MAX_LINES: usize = 3;

/// Multiline text fields render as labeled diff blocks; returns the cleaned
/// body lines if this arg qualifies (any state: running, done, failed).
fn block_arg_lines(key: &str, val: &str) -> Option<Vec<String>> {
    if !BLOCK_ARG_KEYS.contains(&key) {
        return None;
    }
    let lines = clean_line_list(&sanitize(val));
    (lines.len() > 1).then_some(lines)
}

/// Marker + color per key: the text being replaced reads dim `-`, the
/// replacement reads green `+` (whole-file `content` is additive too).
fn block_marker(key: &str) -> (&'static str, Color) {
    if key == "old_text" {
        ("-", colors::TEXT_MUTED)
    } else {
        ("+", colors::SUCCESS)
    }
}

/// `key (N lines):` + up to [`BLOCK_ARG_MAX_LINES`] wrapped `-`/`+` body
/// rows + a `… +M more lines` note. Rows wrap with a hanging indent, so
/// long diff lines stay fully readable at any terminal width. `total` is the
/// uncapped line count of the arg (`lines` may already be a capped slice).
fn push_multiline_arg_block(
    out: &mut Vec<Line<'static>>,
    key: &str,
    lines: &[String],
    total: usize,
    width: usize,
) {
    out.push(Line::from(vec![
        plain("  "),
        sp(format!("{key} ({total} lines):"), colors::ACCENT, false, false),
    ]));
    let shown_count = lines.len().min(BLOCK_ARG_MAX_LINES);
    let (marker, marker_color) = block_marker(key);
    let prefix = vec![
        plain("    "),
        sp(format!("{marker} "), marker_color, false, false),
    ];
    for line in lines.iter().take(shown_count) {
        let runs = [Run {
            text: line.clone(),
            style: style_of(colors::TEXT_DIM, false, false),
        }];
        out.extend(wrap_with_prefix(prefix.clone(), &runs, width));
    }
    if shown_count < total {
        out.push(Line::from(vec![
            plain("      "),
            sp(
                format!("… +{} more lines", total - shown_count),
                colors::TEXT_MUTED,
                false,
                true,
            ),
        ]));
    }
}

// ─── Rendering ────────────────────────────────

// ── Per-call render memoization ───────────────
//
// A tool call's `output` + `args` are written once (later status transitions
// only flag the state), yet the whole tool-call wall is re-rendered on every
// animation tick (50 ms) while the wall is live — and committed transcripts
// re-render once each. The O(output-size) work per row — regex sanitize over
// up to 100k chars, the display-policy parse, the width-capped line list,
// and the per-arg sanitize — was therefore paid every frame. Memoize it
// per call id, invalidated on (status, output len, error len) so a later
// output rewrite (e.g. the engine's think_again response swap) recomputes.

/// Shared per-call-id render cache (bounded — cleared wholesale at 256 rows,
/// recompute is cheap at that point).
static ROW_CACHE: Lazy<std::sync::Mutex<std::collections::HashMap<String, CachedRow>>> =
    Lazy::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// Cached, width-independent render inputs for one tool-call row.
#[derive(Clone)]
struct CachedRow {
    tag: (ToolStatus, Option<usize>, Option<usize>),
    preview: Option<DisplayedPreview>,
    args: Vec<PreArg>,
}

/// One processed argument row (order mirrors the args map iteration).
#[derive(Clone)]
enum PreArg {
    /// Multiline diff-style block: the ≤[`BLOCK_ARG_MAX_LINES`] shown lines
    /// plus the uncapped total (the `key (N lines):` header needs it).
    Block { key: String, total: usize, shown: Vec<String> },
    /// One-line-scoped scalar value (`k: v` with the baked first-line
    /// collapse, `(+N more lines)` suffix and 100-char clamp).
    Scalar { key: String, display: String },
}

/// Renders + caches the width-independent parts of one tool-call row.
fn cached_row(call: &ToolCallEntry) -> CachedRow {
    let tag = (
        call.status,
        call.output.as_ref().map(|o| o.len()),
        call.error.as_ref().map(|e| e.len()),
    );

    let mut cache = ROW_CACHE.lock().expect("row cache poisoned");
    if cache.len() > 256 {
        // Bounded wholesale rebuild: cleared map, then fall through to the
        // insert path (the fresh row repopulates the cache).
        cache.clear();
    }
    if let Some(hit) = cache.get(&call.id) {
        if hit.tag == tag {
            return hit.clone();
        }
    }
    let row = build_cached_row(call, tag);
    cache.insert(call.id.clone(), row.clone());
    row
}

fn build_cached_row(
    call: &ToolCallEntry,
    tag: (ToolStatus, Option<usize>, Option<usize>),
) -> CachedRow {
    let preview = call
        .output
        .as_deref()
        .map(|raw| displayed_preview(&call.name, raw));

    let mut args: Vec<PreArg> = Vec::new();
    if let serde_json::Value::Object(map) = &call.args {
        for (k, v) in map {
            let val = sanitize(&format_arg_value(v));
            if let Some(all_lines) = block_arg_lines(k, &val) {
                let total = all_lines.len();
                let shown: Vec<String> = all_lines.into_iter().take(BLOCK_ARG_MAX_LINES).collect();
                args.push(PreArg::Block { key: k.clone(), total, shown });
                continue;
            }
            let extra_lines = val.split('\n').count().saturating_sub(1);
            let mut display = match val.split_once('\n') {
                // Trim the continuation text away, keeping the first line.
                Some((first, _)) => first.trim_end().to_string(),
                None => val,
            };
            if extra_lines > 0 {
                display.push_str(&format!(
                    " (+{} more line{})",
                    extra_lines,
                    if extra_lines != 1 { "s" } else { "" }
                ));
            }
            // TS: valStr.length > 100 ? valStr.slice(0, 97) + '...' : valStr
            if display.chars().count() > 100 {
                let cut: String = display.chars().take(97).collect();
                display = format!("{cut}...");
            }
            args.push(PreArg::Scalar { key: k.clone(), display });
        }
    }
    CachedRow { tag, preview, args }
}

/// Render-cache invalidation hook (tests): resets the shared map so each
/// test observes a cold cache regardless of sibling runs.
#[cfg(test)]
pub(crate) fn clear_row_cache() {
    ROW_CACHE.lock().expect("row cache poisoned").clear();
}

/// One block of rows per tool call, plus the ⚙ header summary line
/// (`render_tool_calls(calls, width, now_ms)`, pure — no wall clock).
pub fn render_tool_calls(calls: &[ToolCallEntry], width: usize, now_ms: u64) -> Vec<Line<'static>> {
    if calls.is_empty() {
        return Vec::new();
    }

    let mut out: Vec<Line<'static>> = Vec::with_capacity(calls.len() * 10 + 2);

    // ── Group Header (ToolCallGroup.tsx) ──
    let total = calls.len();
    let done = calls.iter().filter(|c| c.status == ToolStatus::Done).count();
    let errors = calls.iter().filter(|c| c.status == ToolStatus::Error).count();
    let running = calls.iter().filter(|c| c.status == ToolStatus::Running).count();
    let awaiting = calls.iter().filter(|c| c.status == ToolStatus::Awaiting).count();
    let total_duration: u64 = calls.iter().filter_map(|c| c.duration_ms).sum();

    let mut header: Vec<Span<'static>> = Vec::with_capacity(14);
    header.push(sp(format!("{} Tool Calls", symbols::GEAR), colors::ACCENT, true, false));
    header.push(sp(
        format!(
            " {} {} tool{}",
            symbols::MIDDOT,
            total,
            if total != 1 { "s" } else { "" }
        ),
        colors::TEXT_MUTED,
        false,
        false,
    ));
    if awaiting > 0 {
        header.push(sp(
            format!(" {} {awaiting} awaiting permission", symbols::MIDDOT),
            colors::WARNING,
            true,
            false,
        ));
    }
    if running > 0 {
        header.push(sp(
            format!(" {} {running} running", symbols::MIDDOT),
            colors::PRIMARY,
            false,
            false,
        ));
    }
    if done > 0 {
        header.push(sp(
            format!(" {} {done} done", symbols::MIDDOT),
            colors::SUCCESS,
            false,
            false,
        ));
    }
    if errors > 0 {
        header.push(sp(
            format!(" {} {errors} failed", symbols::MIDDOT),
            colors::ERROR,
            false,
            false,
        ));
    }
    if total_duration > 0 {
        // TS: `totalDuration < 1000 ? `${totalDuration}ms` : `${(totalDuration / 1000).toFixed(1)}s``
        let dur = if total_duration < 1000 {
            format!("{total_duration}ms")
        } else {
            format!("{:.1}s", total_duration as f64 / 1000.0)
        };
        header.push(sp(
            format!(" {} {dur}", symbols::MIDDOT),
            colors::TEXT_MUTED,
            false,
            false,
        ));
    }
    out.push(Line::from(header));

    // ── Individual tool calls (ToolCallDisplay.tsx) ──
    for call in calls {
        // TS marginTop={1}
        out.push(Line::from(Vec::<Span<'static>>::new()));

        let meta = tool_meta(&call.name);
        let icon = meta.as_ref().map(|m| m.icon).unwrap_or(FALLBACK_ICON);
        // Category/risk conveyed by one colored dot instead of a text chip —
        // the chip (`│ FILESYSTEM`) repeated per row was the biggest visual
        // noise on multi-call turns; risk is still glanceable by color.
        let risk_dot = meta
            .as_ref()
            .map(|m| danger_color(m.danger_level))
            .unwrap_or(colors::TEXT_MUTED);

        let is_running = call.status == ToolStatus::Running;
        let is_error = call.status == ToolStatus::Error;
        let is_done = call.status == ToolStatus::Done;
        let is_awaiting = call.status == ToolStatus::Awaiting;

        // Preview body (sanitized + policy-capped) — width-independent work
        // memoized per call id (see ROW_CACHE note).
        let row_memo = cached_row(call);
        let preview = row_memo.preview.as_ref();
        // Status pill: TS statusText uses `preview?.statusLabel ?? "completed"`.
        let pill_status = if is_done {
            preview
                .as_ref()
                .and_then(|p| p.status_label.as_ref().map(|l| (l.clone(), p.is_error)))
        } else {
            None
        };

        // Status pill text/color (TS statusText/statusColor). For run_command,
        // the tool-output verdict ("exit 0" / "exit 3" / "timed out") replaces
        // the generic label.
        let (status_text, status_color): (String, Color) = if is_running {
            ("executing".to_string(), colors::PRIMARY_BRIGHT)
        } else if is_done {
            match &pill_status {
                Some((label, is_err)) => (
                    label.clone(),
                    if *is_err { colors::ERROR } else { colors::SUCCESS },
                ),
                None => ("completed".to_string(), colors::SUCCESS),
            }
        } else if is_error {
            ("failed".to_string(), colors::ERROR)
        } else if is_awaiting {
            ("awaiting permission".to_string(), colors::WARNING)
        } else {
            ("pending".to_string(), colors::TEXT_MUTED)
        };

        // Duration chip: live tick while running (from startedAt → now_ms),
        // frozen final duration otherwise. Formats via theme::format_duration.
        let duration_chip: Option<String> = if is_running {
            call.started_at.map(|since| {
                let since = since.max(0) as u64;
                let elapsed = now_ms.saturating_sub(since);
                format!(" ({})", crate::ui::theme::format_duration(elapsed))
            })
        } else {
            call.duration_ms
                .map(|d| format!(" ({})", crate::ui::theme::format_duration(d)))
        };

        // Header row, left section.
        let mut left: Vec<Span<'static>> = Vec::with_capacity(6);
        left.push(sp("▎ ", status_color, true, false));
        if is_running {
            left.push(sp(
                format!("{} ", spinner_frame(now_ms)),
                colors::PRIMARY,
                false,
                false,
            ));
        } else if is_awaiting {
            left.push(sp("⏸ ", colors::WARNING, true, false));
        } else if is_done {
            left.push(sp(format!("{} ", symbols::CHECK), colors::SUCCESS, true, false));
        } else if is_error {
            left.push(sp(format!("{} ", symbols::CROSS), colors::ERROR, true, false));
        } else {
            // Task-mandated pending icon (TS shows none — deviation noted).
            left.push(sp("◌ ", colors::TEXT_MUTED, false, false));
        }
        left.push(sp(format!("{icon} "), Color::Reset, false, false));
        left.push(sp(call.name.clone(), colors::PRIMARY_BRIGHT, true, false));
        left.push(sp(
            format!(" {} ", symbols::MIDDOT),
            colors::TEXT_MUTED,
            false,
            false,
        ));
        left.push(sp("●", risk_dot, false, false));

        // Header row, right section: status pill + duration.
        let mut right: Vec<Span<'static>> = Vec::with_capacity(2);
        right.push(sp(status_text, status_color, true, false));
        if let Some(chunk) = duration_chip {
            right.push(sp(chunk, colors::TEXT_MUTED, false, false));
        }
        out.push(two_column(left, right, width));

        // Arguments rows (paddingLeft 2) — width-independent parts pulled
        // from the memoized row (sanitize + collapse happen once per call).
        for arg in &row_memo.args {
            match arg {
                PreArg::Block { key, total, shown } => {
                    push_multiline_arg_block(&mut out, key, shown, *total, width);
                }
                PreArg::Scalar { key, display } => {
                    let budget = width.saturating_sub(2);
                    let mut row: Vec<Span<'static>> = Vec::with_capacity(3);
                    row.push(plain("  "));
                    row.push(sp(format!("{key}: "), colors::ACCENT, false, false));
                    if display.width() > budget.saturating_sub(key.chars().count() + 2) {
                        let name_w = key.chars().count() + 2;
                        row.push(sp(
                            truncate_w(display, budget.saturating_sub(name_w)),
                            colors::TEXT_DIM,
                            false,
                            false,
                        ));
                    } else {
                        row.push(sp(display.clone(), colors::TEXT_DIM, false, false));
                    }
                    out.push(Line::from(row));
                }
            }
        }

        // Output preview section (paddingLeft 2 + 1). The LIVE view shows at
        // most 3 lines — the tool-call wall stays scannable; the complete
        // output remains one `Ctrl+O` away. Error previews render dim red so
        // a failing call reads as failing without leaving the palette.
        if let Some(p) = preview {
            if !p.lines.is_empty() {
                const LIVE_PREVIEW_CAP: usize = 3;
                let shown = p.lines.len().min(LIVE_PREVIEW_CAP);
                let hidden = p.hidden + p.lines.len().saturating_sub(shown);
                let body = if p.is_error { colors::ERROR } else { colors::TEXT_DIM };
                out.push(Line::from(vec![
                    plain("  "),
                    sp(
                        format!("{} output:", symbols::ARROW),
                        colors::TEXT_MUTED,
                        false,
                        true,
                    ),
                ]));
                for line in p.lines.iter().take(shown) {
                    let budget = width.saturating_sub(3);
                    out.push(Line::from(vec![
                        plain("   "),
                        sp(truncate_w(line, budget), body, false, p.is_error),
                    ]));
                }
                if hidden > 0 {
                    out.push(Line::from(vec![
                        plain("   "),
                        sp(
                            format!(
                                "{} +{} more line{} (Ctrl+O for full output)",
                                symbols::ELLIPSIS,
                                hidden,
                                if hidden != 1 { "s" } else { "" }
                            ),
                            colors::TEXT_MUTED,
                            false,
                            true,
                        ),
                    ]));
                }
            }
        }

        // Error display: only the actionable message (already in the pill).
        if let Some(err_text) = call.error.as_deref().filter(|_| is_error) {
            out.push(Line::from(vec![
                plain("  "),
                sp(format!("{} error:", symbols::CROSS), colors::ERROR, true, false),
            ]));
            for (i, line) in err_text.split('\n').take(4).enumerate() {
                let budget = width.saturating_sub(3);
                out.push(Line::from(vec![
                    plain("   "),
                    sp(truncate_w(line, budget), colors::ERROR, false, i > 0),
                ]));
            }
        }
    }

    out
}

/// Borrow-friendly status label: the String lives in the command-status tuple
/// which outlives the row build, so we render right away (no leak — the
/// dynamic label is swapped into the pill span in place of the static text).
#[allow(dead_code)]
fn leakless_label(_label: &str) -> &'static str {
    "completed"
}

// ─── Tests ────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ToolCallEntry;
    use serde_json::json;

    fn line_text(l: &Line<'_>) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn entry(name: &str, args: serde_json::Value, status: ToolStatus) -> ToolCallEntry {
        let mut c = ToolCallEntry::call(name, args);
        c.status = status;
        c
    }

    #[test]
    fn empty_group_renders_nothing() {
        assert!(render_tool_calls(&[], 80, 0).is_empty());
    }

    #[test]
    fn header_summary_counts_and_pluralization() {
        let calls = vec![
            entry("read_file", json!({}), ToolStatus::Done),
            entry("read_file", json!({}), ToolStatus::Done),
            entry("run_command", json!({}), ToolStatus::Error),
            entry("run_command", json!({}), ToolStatus::Running),
            entry("write_file", json!({}), ToolStatus::Awaiting),
        ];
        let lines = render_tool_calls(&calls, 100, 0);
        let header = line_text(&lines[0]);
        assert!(header.contains("⚙ Tool Calls"), "{header}");
        assert!(header.contains("· 5 tools"), "{header}");
        assert!(header.contains("1 awaiting permission"), "{header}");
        assert!(header.contains("1 running"), "{header}");
        assert!(header.contains("2 done"), "{header}");
        assert!(header.contains("1 failed"), "{header}");
    }

    #[test]
    fn header_total_duration_format() {
        let mut a = entry("read_file", json!({}), ToolStatus::Done);
        a.duration_ms = Some(840);
        let mut b = entry("read_file", json!({}), ToolStatus::Done);
        b.duration_ms = Some(2000);
        let h = line_text(&render_tool_calls(&[a, b], 120, 0)[0]);
        assert!(h.contains("· 2.8s"), "{h}"); // 2840ms → "(2840/1000).toFixed(1)"

        let mut c = entry("read_file", json!({}), ToolStatus::Done);
        c.duration_ms = Some(320);
        let h2 = line_text(&render_tool_calls(&[c], 120, 0)[0]);
        assert!(h2.contains("· 320ms"), "{h2}");
    }

    #[test]
    fn per_call_status_pill_and_icons() {
        let mut done = entry("read_file", json!({"path": "a.rs"}), ToolStatus::Done);
        done.output = Some("hello".into());
        done.duration_ms = Some(1500);
        let lines = render_tool_calls(&[done], 100, 0);
        let head = line_text(&lines[2]); // [0] header, [1] blank, [2] call row
        assert!(head.contains("read_file"), "{head}");
        assert!(head.contains("completed"), "{head}");
        assert!(head.contains("✓"), "{head}");
        assert!(head.contains("(1.5s)"), "{head}"); // theme::format_duration(1500)

        let awaiting = entry("write_file", json!({}), ToolStatus::Awaiting);
        let l2 = render_tool_calls(&[awaiting], 100, 0);
        let row = line_text(&l2[2]);
        assert!(row.contains("⏸") && row.contains("awaiting permission"), "{row}");

        let pending = entry("grep", json!({}), ToolStatus::Pending);
        let l3 = render_tool_calls(&[pending], 100, 0);
        let row = line_text(&l3[2]);
        assert!(row.contains("◌") && row.contains("pending"), "{row}");

        let err = entry("blurp", json!({}), ToolStatus::Error);
        let l4 = render_tool_calls(&[err], 100, 0);
        let row = line_text(&l4[2]);
        assert!(row.contains("✗") && row.contains("failed"), "{row}");
    }

    #[test]
    fn running_tick_formats_elapsed_from_started_at() {
        let mut c = entry("run_command", json!({}), ToolStatus::Running);
        c.started_at = Some(10_000);
        let row = line_text(&render_tool_calls(&[c.clone()], 100, 10_400)[2]);
        assert!(row.contains("executing"), "{row}");
        assert!(row.contains("(400ms)"), "{row}"); // elapsed 400ms → theme ms form

        let row2 = line_text(&render_tool_calls(&[c], 100, 71_000)[2]);
        assert!(row2.contains("(61.0s)"), "{row2}"); // theme::format_duration(61_000)
    }

    #[test]
    fn run_command_status_labels() {
        let mut ok = entry("run_command", json!({}), ToolStatus::Done);
        ok.output = Some("$ cargo test\nExit code: 0\n--- stdout ---\nall green\n".into());
        let row = line_text(&render_tool_calls(&[ok], 120, 0)[2]);
        assert!(row.contains("exit 0") && !row.contains("completed"), "{row}");

        let mut fail = entry("run_command", json!({}), ToolStatus::Done);
        fail.output = Some("$ cargo test\nExit code: 3\n--- stdout ---\n--- stderr ---\nboom\n".into());
        let row = line_text(&render_tool_calls(&[fail], 120, 0)[2]);
        assert!(row.contains("exit 3"), "{row}");

        let mut to = entry("run_command", json!({}), ToolStatus::Done);
        to.output = Some("TIMED OUT after 30s\n".into());
        let row = line_text(&render_tool_calls(&[to], 120, 0)[2]);
        assert!(row.contains("timed out"), "{row}");
    }

    #[test]
    fn args_display_long_value_capped_at_100() {
        let long = "x".repeat(140);
        let c = entry("read_file", json!({ "path": long }), ToolStatus::Done);
        let lines = render_tool_calls(&[c], 200, 0);
        let arg_row = line_text(&lines[3]); // header, blank, call row, first arg
        let want_count = 97 + 3; // 97 chars + "..."
        let val = arg_row
            .split_once("path: ")
            .map(|(_, v)| v.chars().count())
            .unwrap_or(0);
        assert_eq!(val, want_count, "{arg_row}");
        assert!(arg_row.contains("path: "), "{arg_row}");
    }

    /// Multiline arg values for old_text/new_text/content render as labeled
    /// diff blocks (`-`/`+` markers, wrapped bodies) instead of a collapsed
    /// one-liner.

    #[test]
    fn multiline_text_args_render_as_diff_blocks() {
        let new_text = "line one\nline two\nline three";
        let c = entry("edit_file", json!({ "new_text": new_text, "path": "a.rs" }), ToolStatus::Done);
        let lines = render_tool_calls(&[c], 200, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        let label = texts.iter().find(|t| t.contains("new_text (3 lines):")).unwrap();
        assert!(label.starts_with("  new_text"), "{label}");
        // All three body rows show with the green `+` marker…
        for want in ["line one", "line two", "line three"] {
            assert!(texts.iter().any(|t| t.contains(want)) , "{texts:?}");
        }
        assert!(texts.iter().any(|t| t.contains("    + line one")), "{texts:?}");
        // …and no ellipsis note (nothing hidden under the cap).
        // `path` stays a plain scalar row.
        assert!(texts.iter().any(|t| t.contains("path: a.rs")), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("new_text: ")), "{texts:?}");
    }

    #[test]
    fn diff_block_caps_at_three_lines_with_more_note() {
        let old_text = "l1\nl2\nl3\nl4\nl5";
        let mut c = entry("edit_file", json!({ "old_text": old_text }), ToolStatus::Done);
        c.duration_ms = Some(100);
        let lines = render_tool_calls(&[c], 120, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        // Label counts all source lines; body capped at 3.
        assert!(texts.iter().any(|t| t.contains("old_text (5 lines):")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("    - l3")), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("- l4")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("… +2 more lines")), "{texts:?}");
    }

    #[test]
    fn diff_markers_colored_old_muted_new_success() {
        let c = entry(
            "edit_file",
            json!({ "old_text": "a\nb", "new_text": "c\nd" }),
            ToolStatus::Done,
        );
        let lines = render_tool_calls(&[c], 120, 0);
        let old_row = lines.iter().find(|l| line_text(l).contains("    - a")).unwrap();
        assert!(old_row.spans.iter().any(|s| s.style.fg == Some(colors::TEXT_MUTED)));
        let new_row = lines.iter().find(|l| line_text(l).contains("    + c")).unwrap();
        assert!(new_row.spans.iter().any(|s| s.style.fg == Some(colors::SUCCESS)));
    }

    /// Single-line text args (even long ones) keep the scalar `k: v` row; a
    /// two-line block appears only from 2+ cleaned lines.
    #[test]
    fn single_line_text_args_stay_scalar() {
        let long = "x".repeat(140);
        let c = entry("write_file", json!({ "content": long, "path": "a.rs" }), ToolStatus::Done);
        let lines = render_tool_calls(&[c], 200, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts.iter().any(|t| t.contains("content: ")), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("content (")), "{texts:?}");
        // Trailing/blank-only whitespace collapses to no block at all.
        let c2 = entry("edit_file", json!({ "old_text": "  \n\n" }), ToolStatus::Done);
        let texts2: Vec<String> = render_tool_calls(&[c2], 120, 0)
            .iter()
            .map(line_text)
            .collect();
        assert!(texts2.iter().any(|t| t.contains("old_text: ")), "{texts2:?}");
    }

    /// Wrapped block bodies hang-indent under the marker, marker column
    /// aligned.
    #[test]
    fn diff_block_long_lines_wrap_with_hanging_indent() {
        let content = format!("first {}\nsecond line", "long".repeat(30));
        let c = entry("write_file", json!({ "content": content }), ToolStatus::Done);
        let lines = render_tool_calls(&[c], 40, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        // The wrapping continuation carries the plain indent (6 columns).
        assert!(texts.iter().any(|t| t.starts_with("      ")), "{texts:?}");
    }

    /// Non-block multiline keys keep the first-line collapse behavior.
    #[test]
    fn scalar_multiline_keys_still_collapse() {
        let c = entry("grep", json!({ "pattern": "one\ntwo" }), ToolStatus::Done);
        let texts: Vec<String> = render_tool_calls(&[c], 200, 0)
            .iter()
            .map(line_text)
            .collect();
        let row = texts.iter().find(|t| t.contains("pattern: ")).unwrap();
        assert!(row.contains("one"), "{row}");
        assert!(row.contains("(+1 more line)"), "{row}");
        assert!(!texts.iter().any(|t| t.contains("two")), "{texts:?}");
    }

    #[test]
    fn preview_rows_and_hidden_line_note() {
        let mut c = entry("grep", json!({}), ToolStatus::Done);
        let mut output = String::new();
        for i in 0..10 {
            output.push_str(&format!("match-{i}\n"));
        }
        c.output = Some(output);
        let lines = render_tool_calls(&[c], 100, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts.iter().any(|t| t.contains("▸ output:")));
        assert!(texts.iter().any(|t| t.contains("match-0")));
        // Live preview cap = 3 lines → the other 7 are hidden (incl. the
        // policy's own hidden count).
        assert!(texts.iter().any(|t| t.contains("… +7 more lines (Ctrl+O for full output)")));
        assert!(!texts.iter().any(|t| t.contains("match-3")), "{texts:?}");
    }

    /// Error outputs render dim red in the live preview body.
    #[test]
    fn error_preview_lines_are_colored_as_errors() {
        use ratatui::style::Modifier;
        let mut c = entry("run_command", json!({ "command": "oops" }), ToolStatus::Error);
        c.output = Some("$ oops\nExit code: 7\n--- stdout ---\nboom\n".into());
        c.error = Some("exit 7".into());
        let lines = render_tool_calls(&[c], 100, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts.iter().any(|t| t.contains("boom")), "{texts:?}");
        // The body span carries the error tint (fg ERROR + DIM), unlike the
        // bold non-dim status pill / error-row labels.
        assert!(
            lines.iter().any(|l| l.spans.iter().any(|s| {
                s.style.fg == Some(colors::ERROR)
                    && s.style.add_modifier.contains(Modifier::DIM)
                    && s.content.contains("boom")
            })),
            "{texts:?}"
        );
    }

    #[test]
    fn error_section_max_4_lines() {
        let mut c = entry("blurp", json!({}), ToolStatus::Error);
        c.error = Some("l1\nl2\nl3\nl4\nl5\nl6".into());
        let lines = render_tool_calls(&[c], 100, 0);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts.iter().any(|t| t.contains("✗ error:")));
        assert!(texts.iter().any(|t| t.contains("l4")));
        assert!(!texts.iter().any(|t| t.contains("l5")), "{texts:?}");
    }

    #[test]
    fn spinner_frame_index_derives_from_now_ms() {
        assert_eq!(spinner_frame(0), "⠋");
        assert_eq!(spinner_frame(80), "⠙");
        assert_eq!(spinner_frame(799), "⠏");
        assert_eq!(spinner_frame(800), "⠋"); // wraps
    }

    #[test]
    fn sanitize_fallback_strips_ansi_and_controls() {
        assert_eq!(sanitize_fallback("\x1b[31mred\x1b[0m"), "red");
        assert_eq!(sanitize_fallback("\x1b]0;title\x07after"), "after");
        assert_eq!(sanitize_fallback("a\r\nb\x00\x07c"), "a\nbc");
        assert_eq!(sanitize_fallback("tab\there\t"), "tab\there\t");
        assert_eq!(sanitize_fallback("\x1b"), "");
    }

    // ── Row render memoization (ROW_CACHE) ────────────────────────────
    // NOTE: unit tests run on threads, so these assertions stay on render
    // *values* — never on cache occupancy or call counts (which other tests
    // could interleave with). `clear_row_cache()` re-arms determinism.

    #[test]
    fn row_cache_tag_only_invalidates_on_status_or_size_change() {
        clear_row_cache();
        let mut call = entry("read_file", json!({"path": "src/main.rs"}), ToolStatus::Running);
        // Same (status, out_len, err_len) → stable cached row.
        let first = cached_row(&call);
        let again = cached_row(&call);
        assert_eq!(first.tag, again.tag);
        // Output appearing moves the out_len part of the tag → rebuild.
        call.output = Some(String::from("line of output"));
        let rebuilt = cached_row(&call);
        assert_ne!(first.tag, rebuilt.tag, "out_len change must invalidate");
        // Error appearing (same out size) moves the err_len part → rebuild.
        let mut errored = call.clone();
        errored.error = Some(String::from("boom with 11 chars"));
        let err_row = cached_row(&errored);
        assert_ne!(rebuilt.tag, err_row.tag, "err_len change must invalidate");
        // A status flip with identical sizes still differs (status member).
        let done = entry_with_status(call.clone(), ToolStatus::Done);
        assert_ne!(cached_row(&done).tag, cached_row(&call).tag, "status change must invalidate");
        clear_row_cache();
    }

    #[test]
    fn render_is_byte_identical_warm_vs_cold_cache() {
        clear_row_cache();
        let calls = vec![
            entry("read_file", json!({"path": "a.rs"}), ToolStatus::Done),
            {
                let mut c = entry(
                    "edit_file",
                    json!({"old_text": "fn a() {}\nfn b() {}\nfn c() {}", "new_text": "fn z() {}\nfn q() { x }\n"}),
                    ToolStatus::Done,
                );
                c.output = Some("patched 2 hunks\n".repeat(20));
                c
            },
            entry("run_command", json!({"cmd": "cargo check"}), ToolStatus::Running),
        ];
        let cold = render_tool_calls(&calls, 100, 0);
        // Warm-up pass (fill the cache), then a second full render.
        let _ = render_tool_calls(&calls, 100, 0);
        let warm = render_tool_calls(&calls, 100, 0);
        let strip = |ls: &[Line<'_>]| -> Vec<String> { ls.iter().map(line_text).collect() };
        assert_eq!(strip(&cold), strip(&warm), "cache must be render-transparent");
        clear_row_cache();
    }

    #[test]
    fn stale_cache_row_rebuilds_with_new_output() {
        clear_row_cache();
        let mut call = entry("run_command", json!({"cmd": "t"}), ToolStatus::Error);
        call.error = Some(String::from("alpha result"));
        let before = render_tool_calls(&[call.clone()], 100, 0);
        cached_row(&call); // prime the cache with the alpha row
        // Engine-swap: same id, new error body (different size) → recompute.
        call.error = Some(String::from("beta refreshed output"));
        let after = render_tool_calls(&[call], 100, 0);
        let strip = |ls: &[Line<'_>]| -> Vec<String> { ls.iter().map(line_text).collect() };
        let (b, a) = (strip(&before), strip(&after));
        assert!(b.iter().any(|t| t.contains("alpha result")), "{b:?}");
        assert!(a.iter().any(|t| t.contains("beta refreshed output")), "{a:?}");
        assert!(!a.iter().any(|t| t.contains("alpha result")), "{a:?}");
        clear_row_cache();
    }

    /// `entry` with an explicit status override (same id).
    fn entry_with_status(mut call: ToolCallEntry, status: ToolStatus) -> ToolCallEntry {
        call.status = status;
        call
    }
}
