//! Bottom line: plain muted hints, contextual like the design —
//! `tab: switch mode · ctrl+c: quit` at rest, `build mode  context 18%`
//! with `esc stop` while running, `↑↓ move  enter confirm` /
//! `esc cancel` during permission, and a done-summary after a turn
//! (`done in 14s · 2 files read, 1 edited` / `/undo reverts the edit`).

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::app::{App, mode_chip_label, truncate};
use crate::tui::ui::widgets::text_width;
use crate::types::{HistoryItem, Message, Role};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    if area.height == 0 || area.width == 0 {
        return;
    }
    let (left, right) = footer_text(app);
    let right_w = text_width(&right).min(area.width as usize) as u16;
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_w)]).areas(area);
    let left_text = truncate(&left, left_area.width as usize);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(left_text, Style::new().fg(t.mute)))),
        left_area,
    );
    if right_w > 0 {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(right, Style::new().fg(t.mute))))
                .alignment(Alignment::Right),
            right_area,
        );
    }
}

fn footer_text(app: &App) -> (String, String) {
    if let Some(notice) = &app.notice {
        return (truncate(notice, 110), connection_hint(app));
    }
    if app.permissions.front().is_some() {
        return ("↑↓ move   enter confirm".into(), "esc cancel".into());
    }
    if app.pending_question.is_some() {
        let total = app
            .pending_question
            .as_ref()
            .map_or(0, |q| q.questions.len());
        let right = if total > 1 {
            format!("question {} of {}", app.question_index + 1, total)
        } else {
            String::new()
        };
        return ("enter: answer   esc: skip".into(), right);
    }
    if app.palette_open {
        return ("↑↓ navigate   enter select".into(), "esc close".into());
    }
    if !app.busy && !app.suggestions().is_empty() {
        return ("↑↓ choose   enter complete".into(), "esc hide".into());
    }
    if app.is_scrolled_up() {
        let mode = mode_chip_label(app.effective_mode()).to_ascii_lowercase();
        let right = if app.busy {
            "esc stop".into()
        } else {
            format!(
                "{mode}   {}   context {}%",
                model_label(app),
                app.context_pct()
            )
        };
        return ("↑ scrolled · pgdn/ctrl+end: latest".into(), right);
    }
    if app.busy {
        let mode = mode_chip_label(app.effective_mode()).to_ascii_lowercase();
        return (
            format!(
                "{mode}   {}   context {}%",
                model_label(app),
                app.context_pct()
            ),
            "esc stop".into(),
        );
    }
    if let Some(summary) = done_summary(app) {
        return summary;
    }
    if app.is_home() {
        return ("tab: switch mode".into(), "ctrl+c: quit".into());
    }
    let mode = mode_chip_label(app.effective_mode()).to_ascii_lowercase();
    (
        format!(
            "{mode}   {}   context {}%",
            model_label(app),
            app.context_pct()
        ),
        "tab: switch mode   ctrl+c: quit".into(),
    )
}

fn model_label(app: &App) -> String {
    if app.auto_mode {
        "auto".into()
    } else {
        app.model_short().to_ascii_lowercase()
    }
}

fn connection_hint(app: &App) -> String {
    if app.connected {
        String::new()
    } else if app.busy {
        "reconnecting…".into()
    } else {
        "disconnected".into()
    }
}

/// `done in 14s   2 files read, 1 edited` + `/undo reverts the edit`,
/// shown while the transcript's last entry is the finished assistant
/// turn (any newer user message or running turn supersedes it — those
/// cases are handled by the caller's busy/permission branches first).
fn done_summary(app: &App) -> Option<(String, String)> {
    let msg = match app.history.last()? {
        HistoryItem::Message(m) if m.role == Role::Assistant => m,
        _ => return None,
    };
    if msg.content.trim().is_empty() && msg.tool_calls.is_empty() {
        return None;
    }
    let mut left = String::from("done");
    if let Some(ms) = msg.total_ms {
        left.push_str(&format!(" in {}", fmt_ms(ms)));
    }
    let (reads, edits) = turn_counts(msg);
    let mut parts: Vec<String> = Vec::new();
    if reads > 0 {
        parts.push(if reads == 1 {
            "1 file read".into()
        } else {
            format!("{reads} files read")
        });
    }
    if edits > 0 {
        parts.push(if edits == 1 {
            "1 edited".into()
        } else {
            format!("{edits} edited")
        });
    }
    if !parts.is_empty() {
        left.push_str("   ");
        left.push_str(&parts.join(", "));
    }
    let right = if edits > 0 {
        "/undo reverts the edit".to_string()
    } else {
        String::new()
    };
    Some((left, right))
}

fn turn_counts(msg: &Message) -> (usize, usize) {
    let mut reads = 0usize;
    let mut edits = 0usize;
    for call in &msg.tool_calls {
        match call.name.as_str() {
            "read_file" => reads += 1,
            "edit_file" | "write_file" => edits += 1,
            _ => {}
        }
    }
    (reads, edits)
}

fn fmt_ms(ms: i64) -> String {
    let ms = ms.max(0);
    if ms < 60_000 {
        format!("{}s", (ms as f64 / 1_000.0).round() as i64)
    } else {
        format!("{}m {:02}s", ms / 60_000, (ms % 60_000) / 1_000)
    }
}
