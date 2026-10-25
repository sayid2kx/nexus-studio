//! Ctrl+O output inspector (port of `OutputInspector.tsx`).
//!
//! Pure helpers exported for reuse/testing: [`prepare_output_lines`],
//! [`resolve_scroll_top`], [`compute_list_window`].
//!
//! Structural note: Ink 8 powers the scroll viewport with `overflow="hidden"`
//! + `contentOffsetY` and measures the content with `useBoxMetrics`; here the
//! viewport is a slice over the prepared content rows and the height data the
//! TS hooks feed is supplied by the caller (`render_lines(width, height)`).
//!
//! Interaction mapping (read from the TS `useInput`):
//!   · Tab / Ctrl+O → cycle to the next tool call (resets scroll to tail)
//!   · ↑ / ↓        → scroll the output line by line
//!   · PgUp / PgDn  → page scroll (step = viewport − 1)
//!   · q / Esc      → close (plus plain `o` — per the Rust stub contract)
//! Deviation from the stub comment: there is no pane focus toggle in the TS
//! source — Tab cycles the selected call, and ↑/↓ scroll the output (not the
//! call list; that window is derived from the selection via
//! [`compute_list_window`]).

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use std::cell::{Cell, RefCell};

use crate::types::ToolCallEntry;
use crate::ui::tool_group::{sanitize, sp, truncate_w};
use crate::ui::theme::{colors, symbols};

// ─── Pure helper data ────────────────────────

/// Tail-clip cap for very long outputs so the inspector only renders a
/// bounded number of rows in the dynamic region (TS `MAX_OUTPUT_LINES`).
pub const MAX_OUTPUT_LINES: usize = 400;

/// Recent-call cap fed by the app (TS collects at most 20, newest first).
pub const MAX_RECENT_CALLS: usize = 20;

/// Per-line width clamp applied by [`prepare_output_lines`] (the TS caps
/// preview rows at `MAX_PREVIEW_LINE_WIDTH` = 160 chars in
/// `utils/tool-output.ts`; the agent contract adds the same clamp here).
pub const MAX_INSPECTOR_LINE_WIDTH: usize = 160;

/// `prepareOutputLines` result: display lines plus the truncation flag.
pub struct PreparedOutput {
    pub lines: Vec<String>,
    pub is_truncated: bool,
}

/// Full port of TS `prepareOutputLines`: sanitize bytes, clamp each row to
/// [`MAX_INSPECTOR_LINE_WIDTH`] columns, split into lines and tail-clip to
/// [`MAX_OUTPUT_LINES`]. (The agent contract adds sanitize + the row clamp;
/// the TS split/tail-clip semantics are identical — empty input → `[""]`.)
pub fn prepare_output(text: &str) -> PreparedOutput {
    let clean = sanitize(text);
    let all: Vec<String> = clean
        .split('\n')
        .map(|l| {
            let mut s = l.to_string();
            if s.chars().count() > MAX_INSPECTOR_LINE_WIDTH {
                let cut: String = s.chars().take(MAX_INSPECTOR_LINE_WIDTH - 1).collect();
                s = format!("{cut}{}", symbols::ELLIPSIS);
            }
            s
        })
        .collect();
    if all.len() > MAX_OUTPUT_LINES {
        PreparedOutput { lines: all[all.len() - MAX_OUTPUT_LINES..].to_vec(), is_truncated: true }
    } else {
        PreparedOutput { lines: all, is_truncated: false }
    }
}

/// Prepare raw tool output for display: sanitize bytes & clamp each line.
/// (Stub signature kept: lines only, without the truncation flag — use
/// [`prepare_output`] when the flag is needed.)
pub fn prepare_output_lines(raw: &str) -> Vec<String> {
    prepare_output(raw).lines
}

/// Clamp a scroll offset into valid bounds for `content_total` rows shown in
/// a `viewport`-row window (port of `resolveScrollTop`; `None` = pin to tail).
pub fn resolve_scroll_top(
    requested: Option<usize>,
    content_total: usize,
    viewport: usize,
) -> usize {
    let max_scroll_top = content_total.saturating_sub(viewport);
    requested.unwrap_or(max_scroll_top).min(max_scroll_top)
}

/// Sliding window over the tool-call list: keeps the selected entry centered.
/// Returns `(start, end)` (port of `computeListWindow`).
pub fn compute_list_window(offset: usize, total: usize, window: usize) -> (usize, usize) {
    let size = window.min(total);
    if size == 0 {
        return (0, 0);
    }
    let last_start = total - size;
    let ideal_start = offset.saturating_sub((size - 1) / 2);
    let start = ideal_start.min(last_start);
    (start, start + size)
}

// ─── Model ─────────────────────────────────

/// Cached rendered rows for the currently selected call.
struct CachedOutput {
    key: usize, // selected index
    lines: Vec<String>,
    is_truncated: bool,
}

/// Viewport height by terminal rows (TS: `Math.max(6, Math.min(16, rows - 12))`).
fn viewport_h(rows: usize) -> usize {
    rows.saturating_sub(12).clamp(6, 16)
}

/// Max list rows in the selector (TS `maxListRows`).
const MAX_LIST_ROWS: usize = 6;

pub struct OutputInspector {
    pub calls: Vec<ToolCallEntry>,
    pub selected: usize,
    pub list_scroll: usize,
    pub output_scroll: Option<usize>,
    /// Rendered content rows for the current selection (cached lazily).
    output_lines_cache: RefCell<Option<CachedOutput>>,
    /// Last-seen terminal rows, so handle_key can size scroll steps before
    /// the next render (updated by [`render_lines`]; default 16).
    last_rows: Cell<usize>,
}

impl OutputInspector {
    pub fn new(calls: Vec<ToolCallEntry>) -> Self {
        // Keep the newest-first cap cheap (TS caps at 20 while collecting).
        let mut calls = calls;
        calls.truncate(MAX_RECENT_CALLS);
        Self {
            calls,
            selected: 0,
            list_scroll: 0,
            output_scroll: None,
            output_lines_cache: RefCell::new(None),
            last_rows: Cell::new(16),
        }
    }

    /// Currently selected call, clamped (`safeIndex`).
    pub fn selected_call(&self) -> Option<&ToolCallEntry> {
        self.calls.get(self.selected.min(self.calls.len().saturating_sub(1)))
    }

    /// Text inspected for the selected call: error for errored calls,
    /// output otherwise (TS: `status === 'error' ? error : output`).
    fn selected_text(&self) -> Option<&str> {
        let call = self.selected_call()?;
        match call.status {
            crate::types::ToolStatus::Error => call.error.as_deref(),
            _ => call.output.as_deref(),
        }
    }

    /// Content rows for the viewport (lazily cached per selection), with the
    /// leading `… N of output shown (tail) …` banner row when tail-clipped.
    fn content_rows(&self) -> (Vec<String>, bool) {
        {
            let cache = self.output_lines_cache.borrow();
            if let Some(c) = cache.as_ref() {
                if c.key == self.selected {
                    return (c.lines.clone(), c.is_truncated);
                }
            }
        }
        let prepared = self
            .selected_text()
            .map(prepare_output)
            .unwrap_or_else(|| PreparedOutput { lines: vec![String::new()], is_truncated: false });
        let (lines, truncated) = (prepared.lines, prepared.is_truncated);
        *self.output_lines_cache.borrow_mut() = Some(CachedOutput {
            key: self.selected,
            lines: lines.clone(),
            is_truncated: truncated,
        });
        (lines, truncated)
    }

    /// Resolved scroll offset for the current content & viewport (Tail-pin
    /// semantics re-clamped on every render, per the swap contract).
    fn current_scroll_top(&self, content_total: usize) -> usize {
        resolve_scroll_top(self.output_scroll, content_total, self.viewport())
    }

    pub(crate) fn viewport(&self) -> usize {
        viewport_h(self.last_rows.get())
    }

    /// up/down move the output scroll; when the selection list moves past the
    /// window edge it scrolls. Tab → pane switch; PgUp/PgDn scroll the
    /// output; Esc/Ctrl+O/o → close. Returns `Some(None)` on close, and
    /// `Some(Some(()))` when state changed (caller re-renders).
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Option<()>> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let list_len = self.calls.len();

        // Cycle to the next tool call (Tab, or Ctrl+O) — resets tail pin.
        let cycle = match key.code {
            KeyCode::Tab => true,
            KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => true,
            _ => false,
        };
        if cycle {
            self.output_scroll = None;
            self.output_lines_cache = RefCell::new(None);
            self.selected = if list_len == 0 {
                0
            } else {
                (self.selected + 1) % list_len
            };
            self.list_scroll = compute_list_window(self.selected, list_len, MAX_LIST_ROWS).0;
            return Some(Some(()));
        }

        // Close: Esc / plain q / plain o (Expands TS `q|Esc` slightly — noted).
        if key.code == KeyCode::Esc {
            return Some(None);
        }
        if key.modifiers.is_empty() {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('o') => return Some(None),
                _ => {}
            }
        }

        // Scroll pages
        if matches!(key.code, KeyCode::PageUp | KeyCode::PageDown) {
            let viewport = self.viewport();
            let step = (viewport - 1).max(1);
            let (rows, truncated) = self.content_rows();
            let current = self.current_scroll_top(rows.len() + usize::from(truncated));
            let next = if key.code == KeyCode::PageUp {
                current.saturating_sub(step)
            } else {
                current.saturating_add(step)
            };
            self.output_scroll = Some(next);
            return Some(Some(()));
        }

        // Scroll line by line
        let up = key.code == KeyCode::Up;
        let down = key.code == KeyCode::Down;
        if up || down {
            let (rows, truncated) = self.content_rows();
            let current = self.current_scroll_top(rows.len() + usize::from(truncated));
            let next = if up {
                current.saturating_sub(1)
            } else {
                current.saturating_add(1)
            };
            self.output_scroll = Some(next);
            return Some(Some(()));
        }

        None
    }

    /// `N recent tool calls` + list pane + selected call header + viewport
    /// with scroll indicator; input bar is hidden while open (Activity swap).
    pub fn render_lines(&self, width: usize, height: usize) -> Vec<Line<'static>> {
        self.last_rows.set(height);
        let list_len = self.calls.len();
        let mut out: Vec<Line<'static>> =
            Vec::with_capacity(MAX_LIST_ROWS + self.viewport() + 5);
        out.push(Line::from(Vec::<Span<'static>>::new())); // marginTop 1

        // ── Header ── `▾ tool output (i/N · name)`
        let safe_index = self.selected.min(list_len.saturating_sub(1));
        let mut header: Vec<Span<'static>> = Vec::new();
        header.push(sp("  ", colors::ACCENT, false, false)); // paddingLeft 2
        header.push(sp(
            format!("▾ tool output"),
            colors::ACCENT,
            true,
            false,
        ));
        header.push(sp(
            format!(" ({}/{}", safe_index + 1, list_len),
            colors::TEXT_MUTED,
            false,
            false,
        ));
        if let Some(call) = self.calls.get(safe_index) {
            header
                .push(sp(format!(" · {}", call.name), colors::TEXT_MUTED, false, false));
        }
        header.push(sp(")", colors::TEXT_MUTED, false, false));
        out.push(Line::from(header));

        // ── Tool call selector list (windowed) ──
        let (list_start, list_end) = compute_list_window(safe_index, list_len, MAX_LIST_ROWS);
        for i in list_start..list_end {
            let call = &self.calls[i];
            let is_selected = i == safe_index;
            let (icon, color): (&str, Color) = if call.status == crate::types::ToolStatus::Error {
                (symbols::CROSS, colors::ERROR)
            } else {
                (symbols::CHECK, colors::SUCCESS)
            };
            let mut row: Vec<Span<'static>> = Vec::with_capacity(4);
            row.push(sp(" ", colors::TEXT_MUTED, false, false)); // paddingLeft 3 → 2 + 1
            row.push(sp("  ", colors::TEXT_MUTED, false, false));
            row.push(sp(
                if is_selected {
                    format!("{} ", symbols::TRIANGLE)
                } else {
                    "   ".to_string()
                },
                if is_selected { colors::PRIMARY_BRIGHT } else { colors::TEXT_MUTED },
                is_selected,
                false,
            ));
            row.push(sp(format!("{icon} "), color, false, false));
            row.push(sp(
                truncate_w(&call.name, width.saturating_sub(12)),
                if is_selected { colors::TEXT } else { colors::TEXT_MUTED },
                is_selected,
                false,
            ));
            row.push(sp(
                format!(" · {}ms", call.duration_ms.unwrap_or(0)),
                colors::TEXT_MUTED,
                false,
                true,
            ));
            out.push(Line::from(row));
        }
        if list_len == 0 {
            out.push(Line::from(vec![sp(
                "   (no recent tool calls)",
                colors::TEXT_MUTED,
                false,
                false,
            )]));
        }

        // ── Scrollable output viewport ──
        let viewport = self.viewport();
        let (lines, truncated) = self.content_rows();
        let content_total = lines.len() + usize::from(truncated);
        let scroll_top = resolve_scroll_top(self.output_scroll, content_total, viewport);
        let max_scroll_top = content_total.saturating_sub(viewport);

        // Scroll indicator above the viewport (not in the TS render — noted):
        if scroll_top > 0 {
            out.push(Line::from(vec![sp(
                format!("  ↑ {scroll_top} more line{} above",
                    if scroll_top != 1 { "s" } else { "" }),
                colors::TEXT_MUTED,
                false,
                true,
            )]));
        }
        for i in scroll_top..(scroll_top + viewport).min(content_total) {
            if truncated && i == 0 {
                out.push(Line::from(vec![sp(
                    format!(
                        "   … {} of output shown (tail) …",
                        lines.len()
                    ),
                    colors::TEXT_MUTED,
                    false,
                    false,
                )]));
                continue;
            }
            // Content rows = [tail banner?] + lines; TS numbers the clipped
            // array 1-based, so the banner eats one content row.
            let line_idx = i - usize::from(truncated);
            let num = line_idx + 1; // TS renders `String(i + 1)`
            let line = lines.get(line_idx).cloned().unwrap_or_default();
            out.push(viewport_row(&line, num, width));
        }
        // Scroll indicator below the viewport (not in the TS render — noted):
        let below = max_scroll_top.saturating_sub(scroll_top);
        if below > 0 {
            out.push(Line::from(vec![sp(
                format!(
                    "  ↓ {below} more line{} below",
                    if below != 1 { "s" } else { "" }
                ),
                colors::TEXT_MUTED,
                false,
                true,
            )]));
        }

        // ── Hints ──
        out.push(Line::from(vec![sp(
            format!(
                "  [↑/↓] scroll {} [PgUp/PgDn] page {} [Tab/Ctrl+O] next call {} [q/Esc] close",
                symbols::BULLET_SM,
                symbols::BULLET_SM,
                symbols::BULLET_SM,
            ),
            colors::TEXT_MUTED,
            false,
            true,
        )]));
        out
    }
}

/// One viewport row: `N │ content` (codeLineNum styled number, reset text).
fn viewport_row(line: &str, num: usize, width: usize) -> Line<'static> {
    let num_str = num.to_string();
    let gutter = format!("{num_str} │ ");
    let budget = width.saturating_sub(gutter.chars().count() + 2); // +2 left padding
    let text = if line.is_empty() {
        " ".to_string()
    } else {
        truncate_w(line, budget.max(1))
    };
    Line::from(vec![
        sp("  ", colors::CODE_LINE_NUM, false, false),
        sp(gutter, colors::CODE_LINE_NUM, false, true),
        sp(text, Color::Reset, false, false),
    ])
}

// ─── Tests (port of OutputInspector.test.ts) ─────

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventState;
    use crate::types::ToolStatus;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent { code, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: KeyEventState::NONE }
    }

    fn ctrl_key(code: KeyCode) -> KeyEvent {
        KeyEvent { code, modifiers: KeyModifiers::CONTROL, kind: KeyEventKind::Press, state: KeyEventState::NONE }
    }

    fn call_with(name: &str, output: Option<&str>, error: Option<&str>, status: ToolStatus) -> ToolCallEntry {
        let mut c = ToolCallEntry::call(name, serde_json::json!({}));
        c.status = status;
        c.output = output.map(Into::into);
        c.error = error.map(Into::into);
        c
    }

    // ── prepareOutputLines ──

    #[test]
    fn splits_output_into_lines() {
        let p = prepare_output("a\nb\nc");
        assert_eq!(p.lines, vec!["a", "b", "c"]);
        assert!(!p.is_truncated);
    }

    #[test]
    fn clips_long_outputs_to_the_tail_and_flags_truncation() {
        let long: Vec<String> = (0..500).map(|i| format!("line-{i}")).collect();
        let long = long.join("\n");
        let p = prepare_output(&long);
        assert!(p.is_truncated);
        assert_eq!(p.lines.len(), 400);
        assert_eq!(p.lines[0], "line-100");
        assert_eq!(p.lines[399], "line-499");
    }

    #[test]
    fn handles_empty_output() {
        assert_eq!(prepare_output("").lines, vec![""]);
        assert_eq!(prepare_output_lines("").len(), 1);
    }

    #[test]
    fn sanitizes_ansi_and_control_bytes() {
        let p = prepare_output("\x1b[31mred\x1b[0m\nb\x00c");
        assert_eq!(p.lines, vec!["red", "bc"]);
    }

    #[test]
    fn clamps_overlong_rows_to_160() {
        let long = "x".repeat(200);
        let p = prepare_output(&long);
        assert_eq!(p.lines.len(), 1);
        assert_eq!(p.lines[0].chars().count(), 160);
        assert!(p.lines[0].ends_with('…'));
    }

    // ── resolveScrollTop ──

    #[test]
    fn pins_to_the_bottom_when_nothing_was_requested() {
        // TS test passes maxScrollTop directly (viewport 0)
        assert_eq!(resolve_scroll_top(None, 20, 0), 20);
    }

    #[test]
    fn clamps_into_bounds() {
        assert_eq!(resolve_scroll_top(Some(0), 20, 0), 0); // TS "−5 → 0"
        assert_eq!(resolve_scroll_top(Some(100), 20, 0), 20);
        assert_eq!(resolve_scroll_top(Some(7), 20, 0), 7);
    }

    #[test]
    fn handles_zero_height_content() {
        assert_eq!(resolve_scroll_top(None, 0, 0), 0);
        assert_eq!(resolve_scroll_top(Some(3), 0, 0), 0);
    }

    #[test]
    fn real_viewport_semantics_tail_default() {
        // 30 rows in a 10-row viewport: default = tail (20)
        assert_eq!(resolve_scroll_top(None, 30, 10), 20);
        assert_eq!(resolve_scroll_top(Some(5), 30, 10), 5);
    }

    // ── computeListWindow ──

    #[test]
    fn keeps_the_selection_centered() {
        assert_eq!(compute_list_window(10, 30, 6), (8, 14));
    }

    #[test]
    fn never_slides_past_the_end_of_the_list() {
        assert_eq!(compute_list_window(29, 30, 6), (24, 30));
    }

    #[test]
    fn shrinks_the_window_when_the_list_is_short() {
        assert_eq!(compute_list_window(1, 3, 6), (0, 3));
    }

    #[test]
    fn handles_an_empty_list() {
        assert_eq!(compute_list_window(0, 0, 6), (0, 0));
    }

    // ─── Interaction ───

    #[test]
    fn cycles_selection_with_tab_and_ctrl_o() {
        let mut ins = OutputInspector::new(vec![
            call_with("a", Some("a-out"), None, ToolStatus::Done),
            call_with("b", Some("b-out"), None, ToolStatus::Done),
            call_with("c", Some("c-err"), Some("boom"), ToolStatus::Error),
        ]);
        assert_eq!(ins.handle_key(key(KeyCode::Tab)), Some(Some(())));
        assert_eq!(ins.selected, 1);
        assert_eq!(ins.handle_key(ctrl_key(KeyCode::Char('o'))), Some(Some(())));
        assert_eq!(ins.selected, 2);
        assert_eq!(ins.handle_key(ctrl_key(KeyCode::Char('o'))), Some(Some(())));
        assert_eq!(ins.selected, 0); // wraps
        // Scrolled output resets to tail on cycle
        ins.output_scroll = Some(3);
        ins.handle_key(key(KeyCode::Tab));
        assert!(ins.output_scroll.is_none());
    }

    #[test]
    fn close_keys() {
        let mut ins = OutputInspector::new(vec![call_with("a", Some("x"), None, ToolStatus::Done)]);
        assert_eq!(ins.handle_key(key(KeyCode::Esc)), Some(None));
        assert_eq!(ins.handle_key(key(KeyCode::Char('q'))), Some(None));
        assert_eq!(ins.handle_key(ctrl_key(KeyCode::Char('c'))), None);
    }

    #[test]
    fn scroll_keys_move_and_reset_selection_tail() {
        // 500 lines → content 500 rows, viewport (24-12 → 12? rows default 16
        let outputs: Vec<ToolCallEntry> = vec![call_with(
            "a",
            Some(&(0..100).map(|i| format!("r-{i}")).collect::<Vec<_>>().join("\n")),
            None,
            ToolStatus::Done,
        )];
        let mut ins = OutputInspector::new(outputs);
        ins.last_rows.set(40); // viewport = min(16, 28) = 16
        assert_eq!(ins.handle_key(key(KeyCode::Up)), Some(Some(())));
        let top = ins.output_scroll.expect("scrolled"); // 100 rows, tail = 84 → up = 83
        assert_eq!(top, (100 + 0 - 16) - 1);
        assert_eq!(ins.handle_key(key(KeyCode::Down)), Some(Some(())));
        assert!(ins.output_scroll.unwrap() > top);
        // PgUp pages by viewport-1
        let current = ins.output_scroll.unwrap();
        ins.handle_key(key(KeyCode::PageUp));
        assert_eq!(ins.output_scroll.unwrap(), current.saturating_sub(15));
        // clamped at 0
        for _ in 0..40 {
            ins.handle_key(key(KeyCode::PageUp));
        }
        assert_eq!(ins.output_scroll.unwrap(), 0);
    }

    #[test]
    fn renders_header_list_and_viewport() {
        let mut ins = OutputInspector::new(vec![
            call_with("read_file", Some("line one\nline two"), None, ToolStatus::Done),
            call_with("run_command", Some("out"), Some("fail message"), ToolStatus::Error),
        ]);
        assert_eq!(ins.selected_call().map(|c| c.name.as_str()), Some("read_file"));
        // error selection shows the error text, not the output
        ins.selected = 1;
        let rows = ins.content_rows().0.clone();
        assert_eq!(rows, vec!["fail message".to_string()]);

        ins.selected = 0;
        let lines = ins.render_lines(80, 40);
        let texts: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect();
        let all = texts.join("\n");
        assert!(all.contains("▾ tool output (1/2 · read_file"), "{all}");
        assert!(all.contains("▸ ✓ read_file"), "{all}");
        assert!(all.contains("✗ run_command"), "{all}");
        assert!(all.contains("│"), "{all}"); // line gutters
        assert!(all.contains("line one"), "{all}");
        assert!(all.contains("[Tab/Ctrl+O] next call"), "{all}");
        assert!(all.contains("· 0ms"), "{all}"); // durationMs ?? 0
    }

    #[test]
    fn truncated_banner_row_counted_in_scroll_surfaces_inspector_head() {
        let lines: Vec<String> = (0..500).map(|i| format!("l{i}")).collect();
        let mut ins = OutputInspector::new(vec![call_with(
            "big",
            Some(&lines.join("\n")),
            None,
            ToolStatus::Done,
        )]);
        let rendered = ins.render_lines(80, 40);
        let texts: Vec<String> = rendered
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        // Tail pin (default) shows the LAST page: no banner visible mid-scroll…
        // cycling without scrolling still pins to tail, banner hidden.
        assert!(!texts.iter().any(|t| t.contains("shown (tail)")), "{texts:?}");
        // Scroll to the very top → banner appears
        for _ in 0..80 {
            ins.handle_key(key(KeyCode::PageUp));
        }
        let rendered = ins.render_lines(80, 40);
        let texts: Vec<String> = rendered
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        assert!(texts.iter().any(|t| t.contains("400 of output shown (tail)")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("↑")), "{texts:?}");
    }

    #[test]
    fn keeps_recent_call_cap() {
        // MAX_RECENT_CALLS enforced at construction
        let mut calls: Vec<ToolCallEntry> = Vec::new();
        for i in 0..30 {
            calls.push(call_with(&format!("t{i}"), Some("x"), None, ToolStatus::Done));
        }
        let ins = OutputInspector::new(calls);
        assert_eq!(ins.calls.len(), MAX_RECENT_CALLS);
        assert_eq!(ins.selected_call().map(|c| c.name.as_str()), Some("t0"));
    }

    #[test]
    fn duration_shows_zero_default() {
        let ins = OutputInspector::new(vec![call_with("a", Some("x"), None, ToolStatus::Done)]);
        let rendered = ins.render_lines(80, 40);
        let texts: Vec<String> = rendered
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        assert!(texts.iter().any(|t| t.contains("· 0ms")), "{texts:?}");
    }
}
