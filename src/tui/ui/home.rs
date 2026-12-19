//! Home screen (empty session): the violet prompt, workspace facts,
//! and the numbered starter list.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::tui::app::{App, STARTERS};
use crate::tui::ui::widgets::{inset, keycap, pad_line, text_width};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let x = (area.width / 8).max(2);
    let w = (area.width.saturating_sub(x * 2)).min(118);
    let mut rect = area;
    rect.x = area.x + x;
    rect.width = w;

    let spacer = (area.height / 5).saturating_sub(1);
    let mut lines: Vec<Line> = Vec::new();
    for _ in 0..spacer {
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(Span::styled(
        "What are we building?",
        Style::new().fg(t.violet).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        "Plan, build, review and verify code with local safety gates.",
        Style::new().fg(t.mute),
    )));
    // Workspace facts: branch + folder.
    let branch = app.branch.clone().unwrap_or_else(|| "main".into());
    let folder = app
        .cwd
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let mut meta: Vec<Span> = vec![
        Span::styled(app.glyphs.branch.to_string(), Style::new().fg(t.violet)),
        Span::styled(format!(" {branch}"), Style::new().fg(t.text)),
    ];
    if !folder.is_empty() {
        meta.push(Span::raw("   "));
        meta.push(Span::styled(
            app.glyphs.folder.to_string(),
            Style::new().fg(t.violet),
        ));
        meta.push(Span::styled(format!(" {folder}"), Style::new().fg(t.text)));
    }
    lines.push(Line::from(meta));
    lines.push(Line::raw(""));
    lines.push(Line::raw(""));

    let row_w = rect.width as usize;
    let label_col = 30usize;
    for (i, (label, desc, _)) in STARTERS.iter().enumerate() {
        let selected = i == app.home_index;
        let mut spans: Vec<Span> = Vec::new();
        if selected {
            spans.push(Span::styled(
                format!("{} ", app.glyphs.dot),
                Style::new().fg(t.violet),
            ));
        } else {
            spans.push(Span::styled(
                format!("{} ", app.glyphs.circle),
                Style::new().fg(t.mute),
            ));
        }
        let label_style = if selected {
            Style::new().fg(t.text).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(t.text)
        };
        spans.push(Span::styled(format!("{label:<label_col$}"), label_style));
        let used: usize = spans.iter().map(|s| text_width(&s.content)).sum();
        let num = (i + 1).to_string();
        let key_w = num.len() + 2;
        let desc_avail = row_w.saturating_sub(used + key_w + 2);
        let desc_text: String = desc.chars().take(desc_avail).collect();
        spans.push(Span::styled(desc_text, Style::new().fg(t.mute)));
        spans.push(Span::raw("  "));
        spans.push(keycap(t, &num));
        let mut line = Line::from(spans);
        if selected {
            line = pad_line(line, row_w, Style::new().bg(t.panel));
            line.style = Style::new().bg(t.panel);
        }
        lines.push(line);
        lines.push(Line::raw(""));
    }

    let para = Paragraph::new(lines);
    f.render_widget(para, inset(rect, 0, 0));
}
