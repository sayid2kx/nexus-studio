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
    pub selected: usize,
}

impl OptionPicker {
    pub fn new(
        title: &'static str,
        icon: &'static str,
        options: Vec<PickerOption>,
        initial_index: usize,
    ) -> Self {
        // Ensure a valid initial index (port of the TS safeInitial).
        let selected = if initial_index < options.len() { initial_index } else { 0 };
        Self { title, icon, options, selected }
    }

    /// Clamp so a stale selection can never read past the end of the list.
    fn clamped(&self) -> usize {
        self.options
            .len()
            .checked_sub(1)
            .map(|max| self.selected.min(max))
            .unwrap_or(0)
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
                Some(self.options.get(self.selected).cloned())
            }
            KeyCode::Up => {
                let idx = self.clamped();
                self.selected = if idx > 0 { idx - 1 } else { count - 1 };
                None
            }
            KeyCode::Down => {
                let idx = self.clamped();
                self.selected = if idx < count - 1 { idx + 1 } else { 0 };
                None
            }
            KeyCode::PageUp => {
                self.selected = 0;
                None
            }
            KeyCode::PageDown => {
                self.selected = count - 1;
                None
            }
            // Number keys (1..9) for direct selection.
            KeyCode::Char(c) if plain_char(c) && c.is_ascii_digit() && c != '0' => {
                let num = (c as u8 - b'0') as usize;
                if num <= count {
                    Some(Some(self.options[num - 1].clone()))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Rendered modal block within `width` columns and at most `height` rows.
    /// When the list exceeds `height`, the option rows scroll to keep the
    /// selected option visible (header/dividers/footer stay fixed).
    pub fn render_lines(&self, width: usize, height: usize) -> Vec<Line<'static>> {
        let is_narrow = width < 70;
        let idx = self.clamped();
        let count = self.options.len();

        let mut lines: Vec<Line<'static>> = Vec::new();

        // ── Header ──────────────────────────────────────────────
        {
            let left = format!("{} {}", self.icon, self.title);
            let mut spans = vec![
                Span::raw("  "), // leading padding
                Span::styled(left.clone(), fg_bold(colors::PRIMARY_BRIGHT)),
            ];
            if !is_narrow {
                let right = format!("{} options available", count);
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

        // ── Options list ─────────────────────────────────────────
        let mut option_lines: Vec<PickerRow> = Vec::new();
        for (opt_i, opt) in self.options.iter().enumerate() {
            let is_selected = opt_i == idx;
            let num_key = opt_i + 1;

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

        // Window the middle section if the whole block exceeds `height`.
        // Fixed chrome: header(1) + divider(1) + divider(1) + footer(1) = 4.
        let fixed = 4usize;
        let avail = height.saturating_sub(fixed);
        let mid_len = option_lines.len();
        if avail == 0 {
            // Degenerate viewport: just the chrome.
            let mut tail = vec![
                Line::from(Span::styled(divider, fg(colors::BORDER_DIM))),
                self.footer_line(idx),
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
            let desired = start_of(idx, &option_lines)
                .saturating_sub(avail.saturating_sub(1) / 2);
            let first = desired.min(mid_len - avail);
            for row in &option_lines[first..first + avail] {
                lines.push(Line::from(row.spans.clone()));
            }
        }

        lines.push(Line::from(Span::styled(divider, fg(colors::BORDER_DIM))));
        lines.push(self.footer_line(idx));
        lines
    }

    fn footer_line(&self, idx: usize) -> Line<'static> {
        let max_key = self.options.len().min(9);
        let _ = idx;
        Line::from(vec![
            Span::raw("  "),
            Span::styled("[↑/↓]", fg(colors::ACCENT)),
            Span::styled(" Navigate ", fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)),
            Span::styled(format!("{} ", symbols::BULLET_SM), fg(colors::TEXT_MUTED)),
            Span::styled(format!("[1-{max_key}]"), fg(colors::ACCENT)),
            Span::styled(" Select ", fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)),
            Span::styled(format!("{} ", symbols::BULLET_SM), fg(colors::TEXT_MUTED)),
            Span::styled("[Enter]", fg(colors::ACCENT)),
            Span::styled(" Choose ", fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM)),
            Span::styled(format!("{} ", symbols::BULLET_SM), fg(colors::TEXT_MUTED)),
            Span::styled("[Esc]", fg(colors::TEXT_DIM)),
            Span::styled(" Cancel", fg(colors::TEXT_MUTED)),
        ])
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
