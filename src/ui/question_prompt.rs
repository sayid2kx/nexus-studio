//! User-question prompt (AskUserQuestion-style interactive prompt).
//!
//! Rendered in the dynamic zone whenever the model pauses for structured
//! clarifying questions (the `ask_user` control tool). One question at a
//! time: header chip, wrapped question text, option rows with descriptions
//! plus an implicit free-text "Other" row (Claude parity), and a help footer.
//!
//! Keys — single select: `↑/↓` move · `Enter` confirm · `1-4` pick directly ·
//! `Esc` skip. Multi select: additionally `Space`/`1-4` toggle checkboxes and
//! `Enter` submits every checked option (free text appends). Choosing
//! "Other" drops into a one-line text buffer (`Enter` submits, `Esc` back to
//! selection).
//!
//! [`QuestionUi::handle_key`] advances question-by-question and returns the
//! full answer set once every question is resolved; `Esc` skips *remaining*
//! questions (answers already collected stay), never silently discarding
//! them.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use once_cell::sync::Lazy;
use ratatui::text::{Line, Span};

use crate::types::{QuestionRequest, UserQuestion};
use crate::ui::tool_group::{sp, truncate_w, two_column};
use crate::ui::theme::{colors, symbols};

/// How many questions the model may ask in one call (Claude parity: 1–4).
pub const MAX_QUESTIONS: usize = 4;
/// Option cap per question before the implicit "Other" row (2–4 + Other).
pub const MAX_OPTIONS: usize = 4;

/// Implicit free-text row appended to every question.
pub static OTHER_LABEL: Lazy<String> = Lazy::new(|| "Other".to_string());
static OTHER_DESC: Lazy<Option<String>> =
    Lazy::new(|| Some("type your own answer".to_string()));

pub struct QuestionUi {
    pub req: QuestionRequest,
    /// Current question index being rendered.
    q: usize,
    /// Selection cursor: `0..=options.len()` — the last row is "Other".
    sel: usize,
    /// Multi-select check state for the current question's rows.
    checked: Vec<bool>,
    /// `Some(buffer)` while typing a free-text "Other" answer.
    buffer: Option<String>,
    /// Answers already committed for questions `0..q`.
    answers: Vec<String>,
}

impl QuestionUi {
    pub fn new(req: QuestionRequest) -> Self {
        let rows = first_rows(&req);
        Self {
            req,
            q: 0,
            sel: 0,
            checked: vec![false; rows],
            buffer: None,
            answers: Vec::with_capacity(4),
        }
    }

    pub fn current_question(&self) -> &UserQuestion {
        &self.req.questions[self.q.min(self.req.questions.len() - 1)]
    }

    /// Row count of the current question: model options + 1 "Other" row.
    fn rows(&self) -> usize {
        self.current_question().options.len() + 1
    }

    fn reset_row_state(&mut self) {
        self.sel = 0;
        self.checked = vec![false; self.rows()];
        self.buffer = None;
    }

    /// Commit the current question's answer and move to the next one.
    /// Resolves the whole prompt when this was the last question.
    fn advance(&mut self) -> Option<Vec<String>> {
        self.answers.push(self.pending_answer());
        if self.q + 1 >= self.req.questions.len() {
            return Some(std::mem::take(&mut self.answers));
        }
        self.q += 1;
        self.reset_row_state();
        None
    }

    /// Current question's committed answer: the free-text buffer (the
    /// "Other" row) or the selected/checked option labels.
    fn pending_answer(&self) -> String {
        if let Some(text) = &self.buffer {
            return text.trim().to_string();
        }
        let q = self.current_question();
        let picked: Vec<String> = q
            .options
            .iter()
            .zip(self.checked.iter())
            .filter(|(_, c)| **c)
            .map(|(o, _)| o.label.clone())
            .collect();
        if q.multi_select {
            picked.join(", ")
        } else {
            picked.first().cloned().unwrap_or_default()
        }
    }

    /// `Esc` — skip the rest of the prompt, keeping answers already given
    /// (unanswered questions get `""`).
    fn skip_all(&mut self) -> Vec<String> {
        while self.q + 1 < self.req.questions.len() {
            self.answers.push(self.pending_answer());
            self.q += 1;
            self.reset_row_state();
        }
        self.answers.push(self.pending_answer());
        std::mem::take(&mut self.answers)
    }

    /// Toggle the current row (multi-select); selecting "Other" starts the
    /// free-text buffer instead.
    fn toggle_current(&mut self) {
        let rows = self.rows();
        if self.sel + 1 == rows {
            self.buffer = Some(String::new());
            return;
        }
        if let Some(flag) = self.checked.get_mut(self.sel) {
            *flag = !*flag;
        }
    }

    /// Start typing (or close an empty) custom answer buffer.
    fn open_buffer_if_other(&mut self, is_other: bool) {
        if is_other {
            self.buffer = Some(String::new());
        }
    }

    /// One key event: `None` → keep the prompt open, `Some(answers)` → the
    /// prompt resolved (answers for every question in order).
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Vec<String>> {
        if key.kind != KeyEventKind::Press {
            return None;
        }
        if let KeyCode::Esc = key.code {
            // Esc while typing returns to selection; otherwise skip remaining.
            if self.buffer.take().is_none() {
                return Some(self.skip_all());
            }
            return None;
        }
        match key.code {
            KeyCode::Up => self.sel = (self.sel + self.rows() - 1) % self.rows(),
            KeyCode::Down | KeyCode::Tab => self.sel = (self.sel + 1) % self.rows(),
            KeyCode::Backspace => {
                if let Some(b) = &mut self.buffer {
                    b.pop();
                }
            }
            KeyCode::Enter => {
                if self.buffer.is_some() {
                    if self.buffer.as_deref().map(str::trim).unwrap_or("").is_empty() {
                        // Empty custom answer → collapse back to selection.
                        self.buffer = None;
                        return None;
                    }
                    return self.advance();
                }
                let rows = self.rows();
                if self.sel + 1 == rows {
                    self.buffer = Some(String::new());
                    return None;
                }
                if self.current_question().multi_select {
                    // Enter submits the checked set (Claude parity: Space
                    // toggles, Enter sends); nothing checked → "" (skipped).
                    return self.advance();
                }
                self.checked = vec![false; rows];
                self.checked[self.sel] = true;
                return self.advance();
            }
            KeyCode::Char(c) => {
                if let Some(b) = &mut self.buffer {
                    if !c.is_control() {
                        b.push(c);
                    }
                    return None;
                }
                if c == ' ' && self.current_question().multi_select {
                    self.toggle_current();
                    return None;
                }
                if ('1'..='9').contains(&c) {
                    let idx = c as usize - '1' as usize;
                    let rows = self.rows();
                    if idx < rows {
                        self.sel = idx;
                        let is_other = idx + 1 == rows;
                        if self.current_question().multi_select {
                            if is_other {
                                self.buffer = Some(String::new());
                            } else if let Some(flag) = self.checked.get_mut(idx) {
                                *flag = !*flag;
                            }
                        } else {
                            self.open_buffer_if_other(is_other);
                            if !is_other {
                                self.checked = vec![false; rows];
                                self.checked[idx] = true;
                                return self.advance();
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        None
    }

    /// Pasted text lands in the "Other" buffer only while it is open.
    pub fn push_text(&mut self, text: &str) {
        if let Some(b) = &mut self.buffer {
            for ch in text.chars() {
                match ch {
                    '\n' => break,
                    c if !c.is_control() => b.push(c),
                    _ => {}
                }
            }
        }
    }

    /// Full modal render: header row + divider, wrapped question, option
    /// rows (checkboxes on multi-select, ▸ cursor, digit shortcuts) with the
    /// implicit Other row, free-text buffer line when typing, footer.
    pub fn render_lines(&self, width: usize) -> Vec<Line<'static>> {
        let q = self.current_question();
        let pad = 1;
        let row_width = width.saturating_sub(pad);
        let total = self.req.questions.len();
        let header_right = format!("{} of {} · {}", self.q + 1, total, q.header);

        let mut out: Vec<Line<'static>> = Vec::with_capacity(12);
        // Header + divider
        out.push(two_column(
            vec![sp("❓ Clarification needed", colors::INFO, true, false)],
            vec![sp(header_right, colors::TEXT_MUTED, false, true)],
            row_width,
        ));
        let div_len = width.saturating_sub(2).max(20);
        out.push(Line::from(vec![
            sp(" ".repeat(pad), colors::BORDER_DIM, false, false),
            sp(symbols::DASH.repeat(div_len), colors::BORDER, false, false),
        ]));

        // Question text (wrapped)
        let budget = row_width.saturating_sub(pad + 1);
        for piece in crate::ui::markdown_view::wrap_text(&q.question, budget) {
            out.push(Line::from(vec![
                sp(" ".repeat(pad), colors::TEXT, false, false),
                sp(piece, colors::TEXT, false, false),
            ]));
        }

        // Option rows (+ the implicit Other row)
        out.push(Line::from(Vec::new()));
        let rows = self.rows();
        for idx in 0..rows {
            let selected = idx == self.sel.min(rows - 1);
            let is_other = idx + 1 == rows;
            let label: String = if is_other {
                OTHER_LABEL.clone()
            } else {
                q.options[idx].label.clone()
            };
            let desc: Option<String> = if is_other {
                OTHER_DESC.clone()
            } else {
                q.options[idx].description.clone().filter(|d| !d.is_empty())
            };
            let marker = if q.multi_select
                && self.checked.get(idx).copied().unwrap_or(false)
            {
                symbols::CHECK
            } else {
                " "
            };
            let mut spans: Vec<Span<'static>> = Vec::with_capacity(7);
            spans.push(sp(" ".repeat(pad), colors::TEXT_MUTED, false, false));
            spans.push(
                sp(
                    if selected {
                        format!("{} ", symbols::ARROW)
                    } else {
                        "  ".to_string()
                    },
                    if selected { colors::INFO } else { colors::TEXT_MUTED },
                    selected,
                    false,
                ),
            );
            spans.push(
                sp(
                    if q.multi_select {
                        format!("[{marker}]")
                    } else {
                        format!("[{}]", idx + 1)
                    },
                    if selected { colors::ACCENT_BRIGHT } else { colors::TEXT_DIM },
                    true,
                    false,
                ),
            );
            spans.push(
                sp(
                    format!(" {label}"),
                    if selected { colors::TEXT } else { colors::TEXT_DIM },
                    selected,
                    !selected,
                ),
            );
            if let Some(desc) = desc {
                spans.push(sp(format!(" — {desc}"), colors::TEXT_MUTED, false, true));
            }
            out.push(Line::from(spans));
        }

        // Free-text buffer line while typing a custom answer.
        if let Some(buffer) = &self.buffer {
            out.push(Line::from(vec![
                sp(" ".repeat(pad + 1), colors::ACCENT, false, false),
                sp("✎ ", colors::ACCENT, true, false),
                sp(
                    truncate_w(&format!("{buffer}▏"), row_width.saturating_sub(pad + 4)),
                    colors::TEXT,
                    false,
                    false,
                ),
            ]));
        }

        // Footer
        out.push(Line::from(Vec::new()));
        let mut footer: Vec<Span<'static>> = Vec::with_capacity(14);
        footer.push(sp(" ".repeat(pad), colors::TEXT_MUTED, false, true));
        push_hint(&mut footer, "[↑/↓]", " Navigate");
        if q.multi_select {
            push_hint(&mut footer, "[Space]", " Check");
        }
        push_hint(&mut footer, "[Enter]", " Send");
        push_hint(&mut footer, "[Esc]", " Skip");
        out.push(Line::from(footer));
        out
    }
}

fn first_rows(req: &QuestionRequest) -> usize {
    req.questions
        .first()
        .map(|q| q.options.len())
        .unwrap_or(0)
        .saturating_add(1)
}

/// One `[key] Label` footer segment with its `· ` separator (hint style used
/// by the permission prompt).
fn push_hint(out: &mut Vec<Span<'static>>, key: &str, label: &str) {
    if out.len() > 1 {
        out.push(sp(" · ", colors::TEXT_MUTED, false, true));
    }
    out.push(sp(key.to_string(), colors::ACCENT, false, true));
    out.push(sp(label, colors::TEXT_MUTED, false, true));
}

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyEventState, KeyModifiers};
    use crate::types::QuestionOption;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    fn question(multi: bool) -> QuestionRequest {
        let options = vec![
            QuestionOption { label: "Fly.io".into(), description: Some("local regions".into()) },
            QuestionOption { label: "Vercel".into(), description: Some("global edge".into()) },
        ];
        QuestionRequest {
            id: "q1".into(),
            questions: vec![UserQuestion {
                header: "Deploy".into(),
                question: "Where should the preview deploy run?".into(),
                options,
                multi_select: multi,
            }],
        }
    }

    #[test]
    fn single_select_digit_picks_and_submits() {
        let mut ui = QuestionUi::new(question(false));
        // digit 2 answers immediately
        let answer = ui.handle_key(press(KeyCode::Char('2'))).expect("last question resolves");
        assert_eq!(answer, vec!["Vercel".to_string()]);
    }

    #[test]
    fn single_select_enter_on_highlight_and_other_flow() {
        let mut ui = QuestionUi::new(question(false));
        assert!(ui.handle_key(press(KeyCode::Down)).is_none());
        let answer = ui.handle_key(press(KeyCode::Enter)).expect("resolved");
        assert_eq!(answer, vec!["Vercel".to_string()]);

        // "Other" opens the text buffer; typing + Enter submits free text.
        let mut ui = QuestionUi::new(question(false));
        assert!(ui.handle_key(press(KeyCode::Down)).is_none());
        assert!(ui.handle_key(press(KeyCode::Down)).is_none()); // row 3 = Other
        assert!(ui.handle_key(press(KeyCode::Enter)).is_none(), "buffer opens");
        ui.push_text("Rendered");
        let answer = ui.handle_key(press(KeyCode::Enter)).expect("resolved");
        assert_eq!(answer, vec!["Rendered".to_string()]);
    }

    #[test]
    fn multi_select_space_toggles_then_enter_submits() {
        let mut ui = QuestionUi::new(question(true));
        assert!(ui.handle_key(press(KeyCode::Char(' '))).is_none(), "toggles row 1");
        assert!(ui.handle_key(press(KeyCode::Down)).is_none());
        assert!(ui.handle_key(press(KeyCode::Char(' '))).is_none(), "toggles row 2");
        let answer = ui.handle_key(press(KeyCode::Enter)).expect("resolved");
        assert_eq!(answer, vec!["Fly.io, Vercel".to_string()]);
    }

    #[test]
    fn esc_skips_with_collected_answers_preserved() {
        // Two questions; answer the first, Esc on the second.
        let req = QuestionRequest {
            id: "q2".into(),
            questions: vec![
                question(false).questions[0].clone(),
                UserQuestion {
                    header: "Scale".into(),
                    question: "How many replicas?".into(),
                    options: question(false).questions[0].options.clone(),
                    multi_select: false,
                },
            ],
        };
        let mut ui = QuestionUi::new(req);
        // Q1 answered — the prompt stays open for Q2.
        assert!(ui.handle_key(press(KeyCode::Char('1'))).is_none());
        // Esc on Q2 → skip remaining; the collected answer stays.
        let answers = ui.handle_key(press(KeyCode::Esc)).expect("skipped rest");
        assert_eq!(answers, vec!["Fly.io".to_string(), String::new()]);
    }

    #[test]
    fn render_contains_rows_and_footer() {
        let ui = QuestionUi::new(question(false));
        let all: String = ui
            .render_lines(80)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.clone()).collect::<String>())
            .collect();
        assert!(all.contains("❓ Clarification needed"), "{all}");
        assert!(all.contains("1 of 1 · Deploy"), "{all}");
        assert!(all.contains("Where should the preview deploy run?"), "{all}");
        assert!(all.contains("[1] Fly.io"), "{all}");
        assert!(all.contains("[2] Vercel"), "{all}");
        assert!(all.contains("[3] Other"), "{all}");
        assert!(all.contains("type your own answer"), "{all}");
        assert!(all.contains("[Enter] Send"), "{all}");
        assert!(all.contains("[Esc] Skip"), "{all}");
        // Single-select rows never render checkboxes.
        assert!(!all.contains("[]"), "{all}");
    }

    #[test]
    fn multi_render_shows_checkboxes_and_space_hint() {
        let ui = QuestionUi::new(question(true));
        let all: String = ui
            .render_lines(80)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.clone()).collect::<String>())
            .collect();
        assert!(all.contains("[ ]"), "{all}");
        assert!(all.contains("[Space] Check"), "{all}");
    }
}
