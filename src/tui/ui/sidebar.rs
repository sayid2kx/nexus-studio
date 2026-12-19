//! Right sidebar: session, context meter, modified files, git, checks.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::tui::app::{fmt_tokens, truncate, App};
use crate::tui::ui::widgets::{inset, meter};
use crate::types::ToolStatus;

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .borders(Borders::LEFT)
        .border_style(Style::new().fg(t.line))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let inner = inset(inner, 2, 1);
    let width = inner.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    let header = |text: &str| {
        Line::from(Span::styled(
            text.to_string(),
            Style::new().fg(t.mute),
        ))
    };

    lines.push(header("SESSION"));
    for l in crate::tui::ui::widgets::wrap_plain(
        &app.display_title(),
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
        width.max(1),
    ) {
        lines.push(l);
    }
    lines.push(Line::raw(""));

    lines.push(header("CONTEXT"));
    let pct = app.context_pct();
    let mut meter_line = meter(
        t,
        app.glyphs.meter_full,
        app.glyphs.meter_empty,
        pct as f64 / 100.0,
        10,
    );
    meter_line.push(Span::styled(
        format!(" {pct}%"),
        Style::new().fg(t.text),
    ));
    lines.push(Line::from(meter_line));
    lines.push(Line::from(Span::styled(
        format!(
            "{} / {} tokens",
            fmt_tokens(app.tokens_used),
            fmt_tokens(app.context_window)
        ),
        Style::new().fg(t.mute),
    )));
    lines.push(Line::raw(""));

    let modified = app.modified_files();
    if !modified.is_empty() {
        lines.push(header("MODIFIED"));
        for name in modified.iter().take(4) {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{} ", app.glyphs.modified),
                    Style::new().fg(t.amber),
                ),
                Span::styled(truncate(name, width.saturating_sub(2)), Style::new().fg(t.text)),
            ]));
        }
        lines.push(Line::raw(""));
    }

    lines.push(header("GIT"));
    let branch = app.branch.clone().unwrap_or_else(|| "—".into());
    let mut git_spans: Vec<Span> = vec![
        Span::styled(app.glyphs.branch.to_string(), Style::new().fg(t.violet)),
        Span::styled(format!(" {branch}"), Style::new().fg(t.text)),
    ];
    if !modified.is_empty() {
        git_spans.push(Span::styled(
            format!(" ±{}", modified.len()),
            Style::new().fg(t.amber),
        ));
    }
    lines.push(Line::from(git_spans));
    lines.push(Line::raw(""));

    let checks = app.checks();
    if !checks.is_empty() {
        lines.push(header("CHECKS"));
        for (label, status) in &checks {
            let (glyph, color) = match status {
                ToolStatus::Done => (app.glyphs.check.to_string(), t.mint),
                ToolStatus::Running => (app.glyphs.spinner(app.spinner).to_string(), t.amber),
                ToolStatus::Error => (app.glyphs.cross.to_string(), t.rose),
                _ => (app.glyphs.circle.to_string(), t.mute),
            };
            lines.push(Line::from(vec![
                Span::styled(glyph, Style::new().fg(color)),
                Span::styled(format!(" {label}"), Style::new().fg(t.text)),
            ]));
        }
    }

    f.render_widget(Paragraph::new(lines), inner);
}
