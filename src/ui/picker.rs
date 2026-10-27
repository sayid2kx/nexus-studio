//! Interactive OptionPicker (port of `OptionPicker.tsx`).
//!
//! Modal list with number shortcuts, `▸` selection marker, `● Active`
//! indicator, badge column, dimmed descriptions and a help footer.
//! Keys: arrows navigate with Ink wraparound rules, `Enter` confirms the
//! highlighted option, `Esc` / `q` cancel, `1..9` select directly.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::types::PickerOption;
use crate::ui::theme::{colors, symbols};

fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

fn fg_bold(c: Color) -> Style {
    Style::new().fg(c).add_modifier(Modifier::BOLD)
}

/// A single modal list row for rendering (`selected` marks the `▸` marker).
pub struct PickerRow {
    pub spans: Vec<Span<'static>>,
    /// Number of the option this row (or its description) belongs to.
    pub option_index: usize,
    /// Whether this row belongs to the selected option's block (scroll anchor).
    pub selected: bool,
}

pub struct OptionPicker {
    pub title: &'static str,
    pub icon: &'static str,
    pub options: Vec<PickerOption>,
    /// Selection within the current page's menu: real rows first
    /// (`0..page_len`), then the `« Previous 10` / `Next 10 »` nav rows.
    pub selected: usize,
    /// Current page of `PAGE_SIZE` options (long lists render pages with
    /// explicit Previous/Next rows instead of one endless scroll).
    pub page: usize,
}

/// Options shown per page before explicit Previous/Next rows appear.
pub const PAGE_SIZE: usize = 10;

impl OptionPicker {
    pub fn new(
        title: &'static str,
        icon: &'static str,
        options: Vec<PickerOption>,
        initial_index: usize,
    ) -> Self {
        // Ensure a valid initial index (port of the TS safeInitial), mapped
        // onto its page-local menu slot.
        let selected = if initial_index < options.len() { initial_index } else { 0 };
        let page = selected / PAGE_SIZE;
        let selected = selected % PAGE_SIZE;
        Self { title, icon, options, selected, page }
    }

    fn page_count(&self) -> usize {
        self.options.len().div_ceil(PAGE_SIZE)
    }

    fn page_len(&self) -> usize {
        self.options
            .len()
            .saturating_sub(self.page * PAGE_SIZE)
            .min(PAGE_SIZE)
    }

    /// Absolute option index of the first row on the current page.
    fn page_start(&self) -> usize {
        self.page.min(self.page_count().saturating_sub(1)) * PAGE_SIZE
    }

    fn has_prev(&self) -> bool {
        self.page > 0
    }

    fn has_next(&self) -> bool {
        (self.page + 1) * PAGE_SIZE < self.options.len()
    }

    /// Total focusable menu rows on the current page (real options first,
    /// then the Previous/Next navigation rows the focus can sit on).
    fn menu_len(&self) -> usize {
        self.page_len() + self.has_prev() as usize + self.has_next() as usize
    }

    fn go_prev(&mut self) {
        if self.has_prev() {
            self.page -= 1;
            self.selected = 0;
        }
    }

    fn go_next(&mut self) {
        if self.has_next() {
            self.page += 1;
            self.selected = 0;
        }
    }

    /// Clamp so a stale selection can never read past the end of the menu.
    fn clamped(&self) -> usize {
        self.selected.min(self.menu_len().saturating_sub(1))
    }

    /// up/down/page/number keys; Enter → `Some(Some(option.clone()))`,
    /// Esc/q → `Some(None)`. Navigation returns `None` (picker stays open,
    /// no decision yet) so the caller only reacts to real decisions.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Option<PickerOption>> {
        let count = self.options.len();
        if count == 0 {
            // Empty list: nothing to select; Esc still cancels.
            return match key.code {
                KeyCode::Esc => Some(None),
                _ => None,
            };
        }

        let plain_char = |c: char| -> bool {
            // Ink delivers plain input chars only; ctrl-combos carry the
            // CONTROL modifier and never count as 'q' / digit input.
            let _ = c;
            key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT
        };

        match key.code {
            KeyCode::Esc => Some(None),
            KeyCode::Char('q') if plain_char('q') => Some(None),
            KeyCode::Char('Q') if plain_char('Q') => Some(None),
            KeyCode::Enter if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT => {
                self.selected = self.clamped();
                let page_len = self.page_len();
                // Real row → confirm its option; Previous/Next row → flip
                // the page and keep the picker open (the footer re-renders).
                if self.selected < page_len {
                    let abs = self.page_start() + self.selected;
                    Some(self.options.get(abs).cloned())
                } else {
                    let mut nav = page_len;
                    if self.has_prev() {
                        if self.selected == nav {
                            self.go_prev();
                            return None;
                        }
                        nav += 1;
                    }
                    if self.has_next() && self.selected == nav {
                        self.go_next();
                    }
                    None
                }
            }
            KeyCode::Left if key.modifiers.is_empty() => {
                self.go_prev();
                None
            }
            KeyCode::Right if key.modifiers.is_empty() => {
                self.go_next();
                None
            }
            KeyCode::Up => {
                let menu = self.menu_len().max(1);
                let sel = self.clamped();
                self.selected = if sel > 0 { sel - 1 } else { menu - 1 };
                None
            }
            KeyCode::Down => {
                let menu = self.menu_len().max(1);
                let sel = self.clamped();
                self.selected = if sel + 1 < menu { sel + 1 } else { 0 };
                None
            }
            KeyCode::PageUp => {
                self.page = 0;
                self.selected = 0;
                None
            }
            KeyCode::PageDown => {
                self.page = self.page_count().saturating_sub(1);
                self.selected = 0;
                None
            }
            // Number keys (1..9) select directly within the current page.
            KeyCode::Char(c) if plain_char(c) && c.is_ascii_digit() && c != '0' => {
                let num = (c as u8 - b'0') as usize;
                if num <= self.page_len() {
                    let abs = self.page_start() + num - 1;
                    Some(self.options.get(abs).cloned())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Rendered modal block within `width` columns and at most `height` rows.
    /// Lists longer than [`PAGE_SIZE`] render one page at a time with
    /// explicit `« Previous 10` / `Next 10 »` rows; Enter on those flips the
    /// page (↑/↓ move within the page menu, `←/→` also flip pages). When
    /// everything fits one page, the rows render exactly as before.
    pub fn render_lines(&self, width: usize, height: usize) -> Vec<Line<'static>> {
        let is_narrow = width < 70;
        let count = self.options.len();
        let page_len = self.page_len();
        let focus = self.clamped();

        let mut lines: Vec<Line<'static>> = Vec::new();

        // ── Header ──────────────────────────────────────────────
        {
            let left = format!("{} {}", self.icon, self.title);
            let mut spans = vec![
                Span::raw("  "), // leading padding
                Span::styled(left.clone(), fg_bold(colors::PRIMARY_BRIGHT)),
            ];
            if !is_narrow {
                let right = if self.page_count() > 1 {
                    format!(
                        "{count} options · page {}/{}",
                        self.page + 1,
                        self.page_count()
                    )
                } else {
                    format!("{count} options available")
                };
                let left_w = left.width() + 2;
                let pad = width.saturating_sub(left_w + right.width());
                spans.push(Span::raw(" ".repeat(pad)));
                spans.push(Span::styled(right, fg(colors::TEXT_MUTED)));
            }
            lines.push(Line::from(spans));
        }

        // Divider (borderDim), width max(20, width-2) — Divider.tsx port.
        let divider = symbols::DASH.repeat(20usize.max(width.saturating_sub(2)));
        lines.push(Line::from(Span::styled(divider.clone(), fg(colors::BORDER_DIM))));

        // ── Options list (current page + Previous/Next nav rows) ──
        let mut option_lines: Vec<PickerRow> = Vec::new();
        let page_start = self.page_start();
        for (local, opt) in self.options
            [page_start..page_start + page_len]
            .iter()
            .enumerate()
        {
            let opt_i = page_start + local;
            let is_selected = focus == local;
            let num_key = local + 1;

            let mut spans = Vec::with_capacity(6);
            // Pointer: `transparent` when unselected (Ink) → hidden text here.
            spans.push(Span::styled(
                if is_selected {
                    format!("{} ", symbols::ARROW)
                } else {
                    "  ".to_string()
                },
                if is_selected {
                    fg_bold(colors::PRIMARY_BRIGHT)
                } else {
                    Style::new().add_modifier(Modifier::HIDDEN)
                },
            ));
            // Number shortcut [n]
            spans.push(Span::styled(
                format!("[{num_key}] "),
                if is_selected {
                    fg_bold(colors::ACCENT_BRIGHT)
                } else {
                    fg_bold(colors::TEXT_DIM)
                },
            ));
            if let Some(icon) = &opt.icon {
                spans.push(Span::styled(format!("{icon} "), Style::new()));
            }
            spans.push(Span::styled(
                opt.label.clone(),
                if is_selected {
                    fg_bold(colors::PRIMARY_BRIGHT)
                } else {
                    fg(colors::TEXT)
                },
            ));
            if opt.is_current {
                spans.push(Span::styled(
                    format!(" {} Active", symbols::CIRCLE),
                    fg_bold(colors::SUCCESS),
                ));
            } else if let Some(badge) = &opt.badge {
                spans.push(Span::styled(
                    format!(" [{badge}]"),
                    if is_selected { fg(colors::ACCENT) } else { fg(colors::TEXT_MUTED) },
                ));
            }
            option_lines.push(PickerRow { spans, option_index: opt_i, selected: is_selected });

            if let Some(desc) = &opt.description {
                // paddingLeft={6}, dimmed when selected.
                let mut dspans: Vec<Span<'static>> = Vec::with_capacity(2);
                dspans.push(Span::raw("      "));
                dspans.push(Span::styled(
                    desc.clone(),
                    if is_selected {
                        Style::new().fg(colors::TEXT_DIM).add_modifier(Modifier::DIM)
                    } else {
                        fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)
                    },
                ));
                option_lines.push(PickerRow {
                    spans: dspans,
                    option_index: opt_i,
                    selected: is_selected,
                });
            }
            // Between-option gap (marginY spacing) except after the last row.
            if opt_i + 1 < count {
                option_lines.push(PickerRow {
                    spans: Vec::new(),
                    option_index: opt_i + 1,
                    selected: false,
                });
            }
        }

        // ── Previous / Next navigation rows (bottom of the page) ──
        // Enter on these flips the page (`←/→` work too; see handle_key).
        // Group anchor ids reuse `count` (prev) / `count+1` (next) — both
        // unique absolutes and above every real option's group.
        let prev_menu = page_len; // menu index of the Previous row
        let next_menu = page_len + self.has_prev() as usize;
        if self.has_prev() || self.has_next() {
            option_lines.push(PickerRow {
                spans: Vec::new(),
                option_index: count, // gap above the nav block
                selected: false,
            });
            let nav_row = |focus_menu: usize, label: String, group: usize| PickerRow {
                spans: vec![
                    Span::styled(
                        if focus == focus_menu {
                            format!("{} ", symbols::ARROW)
                        } else {
                            "  ".to_string()
                        },
                        if focus == focus_menu {
                            fg_bold(colors::ACCENT_BRIGHT)
                        } else {
                            Style::new().add_modifier(Modifier::HIDDEN)
                        },
                    ),
                    Span::raw("    "), // nav rows take no number shortcut
                    Span::styled(
                        format!("{label} "),
                        if focus == focus_menu {
                            fg_bold(colors::ACCENT_BRIGHT)
                        } else {
                            fg_bold(colors::ACCENT)
                        },
                    ),
                ],
                option_index: group,
                selected: focus == focus_menu,
            };
            if self.has_prev() {
                let mut row = nav_row(prev_menu, "« Previous 10".to_string(), count);
                row.spans.push(Span::styled(
                    "show the previous page".to_string(),
                    if focus == prev_menu {
                        Style::new().fg(colors::TEXT_DIM).add_modifier(Modifier::DIM)
                    } else {
                        fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)
                    },
                ));
                option_lines.push(row);
            }
            if self.has_next() {
                let mut row = nav_row(next_menu, "Next 10 »".to_string(), count + 1);
                row.spans.push(Span::styled(
                    format!("{} of {} remain", count - (self.page + 1) * PAGE_SIZE, count),
                    if focus == next_menu {
                        Style::new().fg(colors::TEXT_DIM).add_modifier(Modifier::DIM)
                    } else {
                        fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)
                    },
                ));
                option_lines.push(row);
            }
        }

        // Window the middle section if the whole block exceeds `height`.
        // Fixed chrome: header(1) + divider(1) + divider(1) + footer(1) = 4.
        let fixed = 4usize;
        let avail = height.saturating_sub(fixed);
        let mid_len = option_lines.len();
        let anchor = if focus < page_len {
            page_start + focus
        } else if self.has_prev() && focus == prev_menu {
            count
        } else {
            count + 1
        };
        if avail == 0 {
            // Degenerate viewport: just the chrome.
            let mut tail = vec![
                Line::from(Span::styled(divider, fg(colors::BORDER_DIM))),
                self.footer_line(anchor),
            ];
            lines.append(&mut tail);
            return lines;
        }
        if mid_len <= avail {
            for row in &option_lines {
                lines.push(Line::from(row.spans.clone()));
            }
        } else {
            // Anchor: first line of the selected option's row-group, kept
            // centered on the viewport with clamping at the edges.
            let start_of = |target: usize, rows: &[PickerRow]| -> usize {
                rows.iter().position(|r| r.option_index == target).unwrap_or(0)
            };
            let desired = start_of(anchor, &option_lines)
                .saturating_sub(avail.saturating_sub(1) / 2);
            let first = desired.min(mid_len - avail);
            for row in &option_lines[first..first + avail] {
                lines.push(Line::from(row.spans.clone()));
            }
        }

        lines.push(Line::from(Span::styled(divider, fg(colors::BORDER_DIM))));
        lines.push(self.footer_line(anchor));
        lines
    }

    fn footer_line(&self, idx: usize) -> Line<'static> {
        let _ = idx;
        let max_key = self.page_len().min(9);
        let mut spans = vec![
            Span::raw("  "),
            Span::styled("[↑/↓]", fg(colors::ACCENT)),
            Span::styled(" Navigate ", fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)),
            Span::styled(format!("{} ", symbols::MIDDOT), fg(colors::TEXT_MUTED)),
            Span::styled(format!("[1-{max_key}]"), fg(colors::ACCENT)),
            Span::styled(" Select ", fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)),
            Span::styled(format!("{} ", symbols::MIDDOT), fg(colors::TEXT_MUTED)),
            Span::styled("[Enter]", fg(colors::ACCENT)),
            Span::styled(" Choose ", fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)),
        ];
        if self.page_count() > 1 {
            spans.push(Span::styled(format!("{} ", symbols::MIDDOT), fg(colors::TEXT_MUTED)));
            spans.push(Span::styled("[←/→]", fg(colors::ACCENT)));
            spans.push(Span::styled(
                " Page ",
                fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM),
            ));
        }
        spans.push(Span::styled(format!("{} ", symbols::MIDDOT), fg(colors::TEXT_MUTED)));
        spans.push(Span::styled("[Esc]", fg(colors::TEXT_DIM)));
        spans.push(Span::styled(" Cancel", fg(colors::TEXT_MUTED)));
        Line::from(spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn opt(id: &str, label: &str, current: bool) -> PickerOption {
        PickerOption {
            id: id.to_string(),
            label: label.to_string(),
            description: Some(format!("{label} description")),
            badge: (id == "old").then(|| "2 days ago".to_string()),
            icon: Some("⚙️".to_string()),
            is_current: current,
        }
    }

    fn picker() -> OptionPicker {
        OptionPicker::new(
            "Choose model",
            "◆",
            vec![opt("lite", "Lite", false), opt("flash", "Flash", true), opt("old", "Old", false)],
            0,
        )
    }

    /// A 24-option list → 3 pages of 10/10/4 with Previous/Next rows.
    fn multi_page_picker() -> OptionPicker {
        let options: Vec<PickerOption> = (0..24)
            .map(|i| opt(&format!("s{i}"), &format!("session-{i:02}"), false))
            .collect();
        OptionPicker::new("Choose session", "🗂️", options, 0)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }


    #[test]
    fn initial_index_is_safely_clamped() {
        let p = OptionPicker::new("t", "◆", vec![opt("a", "A", false)], 0);
        assert_eq!(p.selected, 0);
        let p2 = OptionPicker::new("t", "◆", vec![opt("a", "A", false), opt("b", "B", false)], 7);
        assert_eq!(p2.selected, 0);
    }

    #[test]
    fn enter_returns_selected_option() {
        let mut p = picker();
        p.handle_key(key(KeyCode::Down));
        let decision = p.handle_key(key(KeyCode::Enter));
        assert!(matches!(decision, Some(Some(ref o)) if o.id == "flash"));
    }

    // ───────────────────── page navigation (sessions 10-per-page) ─────────

    #[test]
    fn first_page_shows_ten_sessions_and_next_row() {
        let mut p = multi_page_picker();
        assert_eq!(p.page, 0);
        assert_eq!(p.page_count(), 3);
        let lines = p.render_lines(90, 200);
        let texts: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.clone()).collect::<String>()).collect();
        assert!(texts[0].contains("24 options · page 1/3"), "{texts:?}");
        // The first ten options render, option 11 does not.
        assert!(texts.iter().any(|t| t.contains("[10]") && t.contains("session-09")));
        assert!(!texts.iter().any(|t| t.contains("session-10")));
        // Explicit Previous/Next rows at the bottom — Prev only appears on page > 0.
        assert!(texts.iter().any(|t| t.contains("Next 10 »") && t.contains("14 of 24 remain")));
        assert!(!texts.iter().any(|t| t.contains("« Previous 10")));
        // Footer advertises [←/→] Page.
        assert!(texts.iter().any(|t| t.contains("[←/→] Page")), "{texts:?}");
    }

    #[test]
    fn enter_on_next_row_flips_page_and_keeps_picker_open() {
        let mut p = multi_page_picker();
        // Walk down to the Next row (10 real + no prev + next) on page 0.
        for _ in 0..10 {
            p.handle_key(key(KeyCode::Down));
        }
        let decision = p.handle_key(key(KeyCode::Enter));
        // No option confirmed; the page flipped with the cursor back on top.
        assert!(decision.is_none());
        assert_eq!(p.page, 1);
        assert_eq!(p.selected, 0);
        // Page 2 shows sessions 10..19 and both nav rows.
        let lines = p.render_lines(90, 200);
        let texts: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.clone()).collect::<String>()).collect();
        assert!(texts[0].contains("page 2/3"), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("session-10")));
        assert!(!texts.iter().any(|t| t.contains("session-09")));
        assert!(texts.iter().any(|t| t.contains("« Previous 10")));
        assert!(texts.iter().any(|t| t.contains("Next 10 »") && t.contains("4 of 24 remain")));
    }

    #[test]
    fn arrow_keys_flip_pages_left_right() {
        let mut p = multi_page_picker();
        p.handle_key(key(KeyCode::Right)); // page 1
        assert_eq!(p.page, 1);
        p.handle_key(key(KeyCode::Right)); // page 2 (last)
        assert_eq!(p.page, 2);
        p.handle_key(key(KeyCode::Right)); // clamped: no page after
        assert_eq!(p.page, 2);
        p.handle_key(key(KeyCode::Left)); // back to page 1
        assert_eq!(p.page, 1);
        // Last page exposes a shorter menu: 4 real rows + prev (+ no next).
        p.handle_key(key(KeyCode::PageDown));
        assert_eq!(p.page, 2);
        assert_eq!(p.menu_len(), 5);
        // Enter on the last real row works (absolute index 20..23).
        for _ in 0..3 {
            p.handle_key(key(KeyCode::Down));
        }
        assert_eq!(p.selected, 3);
        let decision = p.handle_key(key(KeyCode::Enter));
        assert!(matches!(decision, Some(Some(ref o)) if o.id == "s23"));
    }

    #[test]
    fn number_keys_map_to_current_page() {
        let mut p = multi_page_picker();
        // [1] on page 0 → session-00.
        let d = p.handle_key(key(KeyCode::Char('1')));
        assert!(matches!(d, Some(Some(ref o)) if o.id == "s0"));
        // [7] on page 1 → 10 + 6 = session-16.
        p.handle_key(key(KeyCode::Right));
        let d = p.handle_key(key(KeyCode::Char('7')));
        assert!(matches!(d, Some(Some(ref o)) if o.id == "s16"));
        // [9] on the last page (4 rows) → out of menu, no decision.
        p.handle_key(key(KeyCode::PageDown));
        assert!(matches!(p.handle_key(key(KeyCode::Char('9'))), None));
    }

    #[test]
    fn small_lists_render_exactly_one_page_no_nav_rows() {
        let mut p = picker();
        assert_eq!(p.page_count(), 1);
        let lines = p.render_lines(90, 60);
        let texts: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.clone()).collect::<String>()).collect();
        assert!(texts[0].contains("3 options available"));
        assert!(texts.iter().any(|t| t.contains("[1-3] Select")));
        assert!(!texts.iter().any(|t| t.contains("Next 10")));
        // Wraparound inside the menu stays the TS math.
        p.handle_key(key(KeyCode::Up));
        assert_eq!(p.selected, 2);
        p.handle_key(key(KeyCode::Down));
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn escape_and_q_both_cancel() {
        let mut p = picker();
        assert!(matches!(p.handle_key(key(KeyCode::Esc)), Some(None)));
        assert!(matches!(p.handle_key(key(KeyCode::Char('q'))), Some(None)));
        // Ctrl+Q is not the cancel key (Ink only sees plain input chars).
        assert!(matches!(p.handle_key(key_ctrl(KeyCode::Char('q'))), None));
    }

    fn key_ctrl(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    #[test]
    fn up_down_wraparound_matches_ts_math() {
        let mut p = picker();
        p.handle_key(key(KeyCode::Up)); // clamped 0 → wraps to last
        assert_eq!(p.selected, 2);
        p.handle_key(key(KeyCode::Down)); // wrap back to first
        assert_eq!(p.selected, 0);
        p.handle_key(key(KeyCode::Down));
        assert_eq!(p.selected, 1);
    }

    #[test]
    fn stale_index_is_clamped_before_wrap() {
        let mut p = OptionPicker::new("t", "◆", vec![opt("a", "A", false)], 0);
        p.selected = 9; // stale from a shrunken options list
        p.handle_key(key(KeyCode::Down));
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn number_keys_select_directly() {
        let mut p = picker();
        let picked = p.handle_key(key(KeyCode::Char('3')));
        assert!(matches!(
            picked,
            Some(Some(ref o)) if o.id == "old"
        ));
        // Out-of-range numbers do nothing (no decision).
        assert!(matches!(p.handle_key(key(KeyCode::Char('5'))), None));
        assert!(matches!(p.handle_key(key(KeyCode::Char('0'))), None));
    }

    #[test]
    fn render_has_header_marker_badges_and_footer() {
        let p = picker();
        let lines = p.render_lines(90, 40);
        let texts: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        assert!(texts[0].contains("◆ Choose model"));
        assert!(texts[0].contains("3 options available"));
        // Selected row carries the ▸ marker; current option shows ● Active.
        assert!(texts.iter().any(|t| t.contains("[2]") && t.contains("⚙️")));
        assert!(texts.iter().any(|t| t.contains("● Active")));
        let footer = texts.last().unwrap();
        assert!(footer.contains("[↑/↓]"));
        assert!(footer.contains("Navigate"));
        assert!(footer.contains("[1-3] Select"));
        assert!(footer.contains("[Enter] Choose"));
        assert!(footer.contains("[Esc] Cancel"));
        assert!(texts.iter().any(|t| t.contains("Flash description")));
    }

    #[test]
    fn render_scrolls_when_height_is_limited() {
        let p = picker();
        // 3 options with descriptions/gaps → 8 middle rows; force a tiny area.
        let lines = p.render_lines(90, 5);
        assert!(lines.len() <= 5);
        // Footer and dividers still present.
        let texts: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        assert!(texts.first().unwrap().contains("Choose model"));
        assert!(texts.last().unwrap().contains("Cancel"));
    }
}
