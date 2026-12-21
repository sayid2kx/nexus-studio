//! Porcelain Workbench top bar: mode navigation, workspace, status, security,
//! and command palette shortcut.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::tui::app::{App, truncate};
use crate::tui::ui::widgets::{chip, keycap, text_width};
use crate::types::TaskMode;

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(Style::new().fg(t.line));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let folder = app
        .cwd
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("nexus-rs");
    let branch = app.branch.as_deref().unwrap_or("main");
    let project = if inner.width < 120 {
        folder.to_string()
    } else {
        format!("{} {} {}", folder, app.glyphs.branch, branch)
    };
    let status_text = status_label(app);
    let right_w = (text_width(&project)
        + text_width(&status_text)
        + text_width(&format!("{} Security", app.glyphs.shield))
        + 18)
        .min(inner.width.saturating_sub(25) as usize)
        .min(60) as u16;
    let [left, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_w)]).areas(inner);

    let mut left_spans = vec![
        Span::styled("■", Style::new().fg(t.violet)),
        Span::styled(
            " NEXUS",
            Style::new().fg(t.text).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
    ];
    let active = match app.effective_mode() {
        TaskMode::Architect => 1,
        TaskMode::Code | TaskMode::Debug => 2,
        _ => 0,
    };
    for (index, label) in ["ASK", "PLAN", "BUILD"].iter().enumerate() {
        if index == active {
            left_spans.push(chip(t, label, t.violet));
        } else {
            left_spans.push(Span::styled(
                format!(" {label} "),
                Style::new().fg(t.mute).add_modifier(Modifier::BOLD),
            ));
        }
        if index < 2 {
            left_spans.push(Span::raw(" "));
        }
    }
    f.render_widget(Paragraph::new(Line::from(left_spans)), left);

    let mut right_spans = vec![
        Span::styled(truncate(&project, 24), Style::new().fg(t.text)),
        Span::raw("   "),
    ];
    right_spans.extend(status_spans(app));
    right_spans.push(Span::raw("   "));
    right_spans.push(chip(t, &format!("{} Security", app.glyphs.shield), t.panel));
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
        format!(
            "{} running {}:{:02}",
            app.glyphs.spinner(app.spinner),
            elapsed.as_secs() / 60,
            elapsed.as_secs() % 60
        )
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
                format!(
                    " running {}:{:02}",
                    elapsed.as_secs() / 60,
                    elapsed.as_secs() % 60
                ),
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
