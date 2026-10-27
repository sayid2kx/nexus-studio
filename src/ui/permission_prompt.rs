//! Permission prompt (port of `PermissionPrompt.tsx`).
//!
//! Rendered (below `<Static>`) whenever a mutating tool call pauses for a
//! decision. Three choices, Claude-style UX:
//!   [1] For this now → allow exactly once
//!   [2] Always       → remember the grant for this exact path/command
//!   [3] No           → deny (also chosen via Esc, like other pickers)
//!
//! Selection state: the TS component tracks `selectedIndex` internally. The
//! Rust stub keeps the struct stateless, so the arrow/Enter/digit interaction
//! is exposed through [`PermissionPrompt::handle_key_with`] (which mutates the
//! caller-owned selection cursor) plus the pure [`cycle_selection`] /
//! [`choice_id`] helpers; the stateless [`PermissionPrompt::handle_key`]
//! covers the direct-decision keys y/a/n/q/Esc per the stub contract.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::text::Line;

use crate::ui::tool_group::{danger_color, sp, tool_meta, truncate_w, two_column};
use crate::ui::theme::{colors, symbols};
use crate::types::PermissionRequest;

/// The three choices in display order (TS `CHOICES`).
pub const CHOICE_COUNT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Once,
    Always,
    No,
}

impl From<Decision> for crate::types::PermissionDecision {
    fn from(d: Decision) -> Self {
        match d {
            Decision::Once => crate::types::PermissionDecision::Once,
            Decision::Always => crate::types::PermissionDecision::Always,
            Decision::No => crate::types::PermissionDecision::No,
        }
    }
}

pub struct PermissionPrompt {
    pub request: PermissionRequest,
}

/// Choice metadata (TS `CHOICES` icon/label/hint).
pub struct Choice {
    pub id: Decision,
    pub icon: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const CHOICES: [Choice; CHOICE_COUNT] = [
    Choice {
        id: Decision::Once,
        icon: "➡️",
        label: "For this now",
        hint: "allow this single call — ask again next time",
    },
    Choice {
        id: Decision::Always,
        icon: "🔓",
        label: "Always",
        hint: "remember this grant for this exact path/command",
    },
    Choice {
        id: Decision::No,
        icon: "⛔",
        label: "No",
        hint: "deny — the tool will not run",
    },
];

/// Wrap an index into the choice range (TS `wrap`).
pub fn cycle_selection(current: usize, delta: isize) -> usize {
    let len = CHOICE_COUNT as isize;
    ((current as isize + delta).rem_euclid(len)) as usize
}

/// Decision for a choice index (`CHOICES[idx]`).
pub fn choice_id(idx: usize) -> Decision {
    CHOICES[idx.min(CHOICE_COUNT - 1)].id
}

/// Ignore synthetic release/repeat edge cases and non-terminal input.
fn key_acceptable(key: &KeyEvent) -> bool {
    key.kind != KeyEventKind::Release
}

impl PermissionPrompt {
    /// y → Once · a → Always · n/Esc → No · other keys → None.
    pub fn handle_key(&self, key: KeyEvent) -> Option<Decision> {
        if !key_acceptable(&key) {
            return None;
        }
        match key.code {
            KeyCode::Esc => Some(Decision::No),
            KeyCode::Char(c) => match c.to_ascii_lowercase() {
                'y' => Some(Decision::Once),
                'a' => Some(Decision::Always),
                'n' | 'q' => Some(Decision::No), // TS treats q like Esc
                _ => None,
            },
            _ => None,
        }
    }

    /// Full TS `useInput` port with an external selection cursor
    /// (`selectedIndex` in the TS component). Escape/q/n → deny, letters map
    /// as in [`PermissionPrompt::handle_key`], Enter confirms the highlighted
    /// choice, ↑/↓ cycle it, digits 1-3 jump directly.
    pub fn handle_key_with(&self, key: KeyEvent, selection: &mut usize) -> Option<Decision> {
        if !key_acceptable(&key) {
            return None;
        }
        match key.code {
            KeyCode::Enter => Some(choice_id(*selection)),
            KeyCode::Up => {
                *selection = cycle_selection(*selection, -1);
                None
            }
            KeyCode::Down => {
                *selection = cycle_selection(*selection, 1);
                None
            }
            KeyCode::Char(c) => {
                let lower = c.to_ascii_lowercase();
                match lower {
                    'y' => Some(Decision::Once),
                    'a' => Some(Decision::Always),
                    'n' | 'q' => Some(Decision::No),
                    '1'..='3' => Some(choice_id(c as usize - '1' as usize)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// `request.tool === 'run_command'` prefix rule.
    fn is_command(&self) -> bool {
        self.request.tool == "run_command"
    }

    /// Modal block: header `⚠ Permission required — write file`, dimmed
    /// target path (or `$ cmd`), optional content preview, choice list
    /// (selection cursor at `selection`), y/n/a help footer.
    /// Default [`PermissionPrompt::render_lines`] pins the cursor on choice 0.
    pub fn render_lines(&self, width: usize) -> Vec<Line<'static>> {
        self.render_lines_with(width, 0)
    }

    /// Same render with the caller-owned selection cursor highlighted.
    pub fn render_lines_with(&self, width: usize, selection: usize) -> Vec<Line<'static>> {
        let mut out: Vec<Line<'static>> = Vec::with_capacity(2 + CHOICE_COUNT + 4);
        let pad = 1; // TS paddingX 1
        let row_width = width.saturating_sub(pad);
        // Risk tint: the whole frame (divider + tool chip) takes the tool's
        // danger color so the severity is readable at a glance.
        let danger = tool_meta(&self.request.tool)
            .map(|m| danger_color(m.danger_level))
            .unwrap_or(colors::WARNING);

        // ── Header ── `⚠ Permission required — {action}` | `{tool}`
        let header = format!("⚠ Permission required — {}", self.request.action);
        out.push(two_column(
            vec![sp(header, colors::WARNING, true, false)],
            vec![sp(self.request.tool.clone(), danger, true, false)],
            row_width,
        ));

        // ── Divider (no title): `─` × max(20, terminalWidth - 2) ── risk-tinted
        let div_len = width.saturating_sub(2).max(20);
        out.push(Line::from(vec![
            sp(" ".repeat(pad), colors::BORDER_DIM, false, false),
            sp(symbols::DASH.repeat(div_len), danger, false, false),
        ]));

        // ── Target ── `path: ` | `$ ` + bold target
        let prefix = if self.is_command() { "$ " } else { "path: " };
        out.push(Line::from(vec![
            sp(" ".repeat(pad), colors::TEXT_MUTED, false, false),
            sp(format!("{prefix}"), colors::TEXT_MUTED, false, false),
            sp(
                truncate_w(&self.request.target, row_width.saturating_sub(pad + prefix.chars().count())),
                colors::TEXT,
                true,
                false,
            ),
        ]));

        // ── Preview (marginLeft 2, textDim) ──
        if let Some(preview) = &self.request.preview {
            for line in preview.split('\n') {
                out.push(Line::from(vec![
                    sp(" ".repeat(pad + 2), colors::TEXT_DIM, false, false),
                    sp(truncate_w(line, row_width.saturating_sub(pad + 2)), colors::TEXT_DIM, false, false),
                ]));
            }
        }

        // ── Choices ── selected row pops (bold label + readable hint),
        // unselected rows sit dimmed back.
        out.push(Line::from(Vec::new())); // marginTop 1
        for (idx, choice) in CHOICES.iter().enumerate() {
            let selected = idx == selection.min(CHOICE_COUNT - 1);
            let (fg_label, fg_hint) = if selected {
                (colors::TEXT, colors::TEXT_DIM)
            } else {
                (colors::TEXT_DIM, colors::TEXT_DIM)
            };
            let mut spans: Vec<ratatui::text::Span<'static>> = Vec::with_capacity(6);
            spans.push(sp(" ".repeat(pad), colors::TEXT_MUTED, false, false));
            spans.push(sp(
                if selected {
                    format!("{} ", symbols::ARROW)
                } else {
                    "  ".to_string()
                },
                if selected { colors::WARNING } else { colors::TEXT_MUTED },
                selected,
                false,
            ));
            spans.push(sp(
                format!("[{}]", idx + 1),
                if selected { colors::ACCENT_BRIGHT } else { colors::TEXT_DIM },
                true,
                false,
            ));
            // ` {icon}` — with a plain reset-colored span before it
            spans.push(sp(format!(" {}", choice.icon), colors::TEXT, false, false));
            spans.push(sp(
                format!(" {}", choice.label),
                fg_label,
                selected,
                !selected, // unselected rows recede
            ));
            spans.push(sp(
                format!(" — {}", choice.hint),
                fg_hint,
                false,
                true,
            ));
            out.push(Line::from(spans));
        }

        // ── Help footer ──
        out.push(Line::from(Vec::new())); // marginTop 1
        let mut footer: Vec<ratatui::text::Span<'static>> = Vec::with_capacity(18);
        footer.push(sp(" ".repeat(pad), colors::TEXT_MUTED, false, true));
        push_hint(&mut footer, "[↑/↓]", " Navigate", false);
        push_hint(&mut footer, "[1-3]", " Select", false);
        push_hint(&mut footer, "[Enter]", " Confirm", false);
        push_hint(&mut footer, "[y]", " Allow", false);
        push_hint(&mut footer, "[a]", " Always", false);
        push_hint(&mut footer, "[Esc/n]", " Deny", true);
        out.push(Line::from(footer));
        out
    }
}

/// One `[key] Label` segment plus its leading `· ` separator. The bracketed
/// key renders in `colors.accent` (or `colors.textDim` per TS for `[Esc/n]`);
/// the remainder is textMuted/dim like the surrounding line.
fn push_hint(
    out: &mut Vec<ratatui::text::Span<'static>>,
    key: &str,
    label: &str,
    dim_key: bool,
) {
    if out.len() > 1 {
        out.push(sp(" · ", colors::TEXT_MUTED, false, true));
    }
    out.push(sp(
        key.to_string(),
        if dim_key { colors::TEXT_DIM } else { colors::ACCENT },
        false,
        true,
    ));
    out.push(sp(label, colors::TEXT_MUTED, false, true));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEventState, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent { code, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: KeyEventState::NONE }
    }

    fn req(tool: &str, action: &str, target: &str, preview: Option<&str>) -> PermissionRequest {
        PermissionRequest {
            id: "p1".into(),
            tool: tool.into(),
            action: action.into(),
            target: target.into(),
            preview: preview.map(Into::into),
        }
    }

    #[test]
    fn direct_keys_map_to_decisions() {
        let p = PermissionPrompt { request: req("write_file", "write file", "/tmp/a", None) };
        assert_eq!(p.handle_key(key(KeyCode::Char('y'))), Some(Decision::Once));
        assert_eq!(p.handle_key(key(KeyCode::Char('a'))), Some(Decision::Always));
        assert_eq!(p.handle_key(key(KeyCode::Char('n'))), Some(Decision::No));
        assert_eq!(p.handle_key(key(KeyCode::Char('q'))), Some(Decision::No));
        assert_eq!(p.handle_key(key(KeyCode::Esc)), Some(Decision::No));
        // uppercase is case-insensitive in TS (`input?.toLowerCase()`)
        assert_eq!(p.handle_key(key(KeyCode::Char('Y'))), Some(Decision::Once));
        assert_eq!(p.handle_key(key(KeyCode::Char('x'))), None);
        assert_eq!(p.handle_key(key(KeyCode::Left)), None);
    }

    #[test]
    fn selection_keys_with_cursor() {
        let p = PermissionPrompt { request: req("write_file", "write file", "/tmp/a", None) };
        let mut sel = 0usize;
        assert_eq!(p.handle_key_with(key(KeyCode::Down), &mut sel), None);
        assert_eq!(sel, 1);
        assert_eq!(p.handle_key_with(key(KeyCode::Up), &mut sel), None);
        assert_eq!(sel, 0); // wraps up
        assert_eq!(p.handle_key_with(key(KeyCode::Up), &mut sel), None);
        assert_eq!(sel, 2); // wraps from 0 → 2
        assert_eq!(p.handle_key_with(key(KeyCode::Char('2')), &mut sel), Some(Decision::Always));
        assert_eq!(choice_id(sel), Decision::No);
        // Enter confirms the highlighted choice
        let mut sel2 = 1;
        assert_eq!(p.handle_key_with(key(KeyCode::Enter), &mut sel2), Some(Decision::Always));
        assert_eq!(cycle_selection(2, 1), 0);
    }

    #[test]
    fn render_contains_header_target_choices_footer() {
        let p = PermissionPrompt { request: req(
            "write_file",
            "write file",
            "/home/user/proj/src/main.rs",
            Some("fn main() {\n    println!(\"hi\");\n}"),
        )};
        let lines = p.render_lines(80);
        let all: String = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect();
        assert!(all.contains("⚠ Permission required — write file"), "{all}");
        assert!(all.contains("write_file"), "{all}");
        assert!(all.contains("path: "), "{all}");
        assert!(all.contains("/home/user/proj/src/main.rs"), "{all}");
        assert!(all.contains("fn main() {"), "{all}");
        assert!(all.contains("[1]"), "{all}");
        assert!(all.contains("For this now"), "{all}");
        assert!(all.contains("Always"), "{all}");
        assert!(all.contains("deny — the tool will not run"), "{all}");
        assert!(all.contains("[↑/↓] Navigate"), "{all}");
        assert!(all.contains("[a] Always"), "{all}");
        assert!(all.contains("[Esc/n] Deny"), "{all}");
        // Selected row 0 shows the ▸ arrow on its choice line
        let first_choice = lines
            .iter()
            .find(|l| {
                let t: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
                t.contains("[1]")
            })
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .unwrap_or_default();
        assert!(first_choice.contains('▸'), "{first_choice}");
    }

    #[test]
    fn render_command_prompt_uses_dollar_prefix() {
        let p = PermissionPrompt { request: req("run_command", "run command", "rm -rf build", None) };
        let all: String = p.render_lines(80).iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect();
        assert!(all.contains("$ rm -rf build"), "{all}");
        assert!(!all.contains("path: "), "{all}");
    }

    #[test]
    fn decision_maps_to_types_permission_decision() {
        assert_eq!(<crate::types::PermissionDecision as std::convert::From<Decision>>::from(Decision::Once), crate::types::PermissionDecision::Once);
        assert_eq!(<crate::types::PermissionDecision as std::convert::From<Decision>>::from(Decision::Always), crate::types::PermissionDecision::Always);
        assert_eq!(<crate::types::PermissionDecision as std::convert::From<Decision>>::from(Decision::No), crate::types::PermissionDecision::No);
    }
}
