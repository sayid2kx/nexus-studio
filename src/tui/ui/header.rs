//! Top bar: gradient wordmark, session context, run status, the
//! `Security` chip, and the `^K` palette keycap.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::tui::app::{App, truncate};
use crate::tui::ui::widgets::{chip, gradient, keycap, text_width, WORDMARK_STOPS};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(Style::new().fg(t.line));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // Right cluster width: status + Security chip + ^K keycap.
    let status_text = status_label(app);
    let status_w = text_width(&status_text) + 2;
    let chip_w = text_width(&format!("{} Security", app.glyphs.shield)) + 2;
    let right_w =
        ((status_w + chip_w + 8).min(inner.width.saturating_sub(24) as usize)) as u16;

    let [left, right] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_w)])
        .areas(inner);

    let context = if app.is_home() {
        let base = app
            .cwd
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        let branch = app.branch.clone().unwrap_or_default();
        if base.is_empty() && branch.is_empty() {
            String::new()
        } else if branch.is_empty() {
            base
        } else if base.is_empty() {
            branch
        } else {
            format!("{base} · {branch}")
        }
    } else {
        truncate(app.display_title().as_str(), 56)
    };

    let mut spans: Vec<Span> = vec![
        Span::styled(
            app.glyphs.hex.to_string(),
            Style::new().fg(t.violet),
        ),
        Span::raw(" "),
    ];
    spans.extend(gradient("NEXUS", &WORDMARK_STOPS));
    if !context.is_empty() {
        spans.push(Span::styled("  ·  ", Style::new().fg(t.mute)));
        spans.push(Span::styled(context, Style::new().fg(t.mute)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), left);

    let status = status_spans(app);
    let mut right_spans: Vec<Span> = status;
    right_spans.push(Span::raw("  "));
    right_spans.push(chip(t, &format!("{} Security", app.glyphs.shield), t.cyan));
    right_spans.push(Span::raw("  "));
    right_spans.push(keycap(t, "^K"));
    f.render_widget(
        Paragraph::new(Line::from(right_spans)).alignment(ratatui::layout::Alignment::Right),
        right,
    );
}

fn status_label(app: &App) -> String {
    if app.permissions.front().is_some() {
        format!("{} waiting for approval", app.glyphs.waiting)
    } else if app.busy {
        let elapsed = app.turn_elapsed();
        format!("{} running {}:{:02}", app.glyphs.spinner(app.spinner), elapsed.as_secs() / 60, elapsed.as_secs() % 60)
    } else {
        format!("{} idle", app.glyphs.dot)
    }
}

fn status_spans(app: &App) -> Vec<Span<'static>> {
    let t = &app.theme;
    if app.permissions.front().is_some() {
        vec![
            Span::styled(app.glyphs.waiting.to_string(), Style::new().fg(t.amber)),
            Span::styled(" waiting for approval", Style::new().fg(t.text)),
        ]
    } else if app.busy {
        let elapsed = app.turn_elapsed();
        vec![
            Span::styled(
                app.glyphs.spinner(app.spinner).to_string(),
                Style::new().fg(t.amber),
            ),
            Span::styled(
                format!(" running {}:{:02}", elapsed.as_secs() / 60, elapsed.as_secs() % 60),
                Style::new().fg(t.text),
            ),
        ]
    } else {
        vec![
            Span::styled(app.glyphs.dot.to_string(), Style::new().fg(t.mint)),
            Span::styled(" idle", Style::new().fg(t.text)),
        ]
    }
}
