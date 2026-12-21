//! Bottom bar: contextual key hints on the left, sidecar connection
//! state on the right.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::tui::app::App;
use crate::tui::ui::widgets::{keycap, text_width};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let panel_label = if app.is_build_mode() && !app.is_home() {
        "workbench"
    } else {
        "sidebar"
    };
    let block = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::new().fg(t.line));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // Idle footer also carries the palette/workbench hints (Home mockup);
    // busy/permission footers keep the narrower status-only cluster.
    let idle_hints =
        !app.busy && app.permissions.front().is_none() && !app.palette_open;
    let right_w = if idle_hints {
        48u16.min(inner.width * 2 / 5)
    } else {
        24u16.min(inner.width)
    };
    let [left, right] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_w)])
        .areas(inner);

    let mut spans: Vec<Span> = Vec::new();
    if app.permissions.front().is_some() {
        spans.push(Span::styled(
            "Every command is shown exactly as it will run",
            Style::new().fg(t.mute),
        ));
    } else if app.palette_open {
        spans.push(keycap(t, "↑↓"));
        spans.push(Span::styled(" navigate  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "enter"));
        spans.push(Span::styled(" select  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "esc"));
        spans.push(Span::styled(" close", Style::new().fg(t.mute)));
    } else if app.busy {
        spans.push(keycap(t, "tab"));
        spans.push(Span::styled(" mode  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "esc"));
        spans.push(Span::styled(" interrupt  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "^K"));
        spans.push(Span::styled(" palette  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "^B"));
        spans.push(Span::styled(format!(" {panel_label}"), Style::new().fg(t.mute)));
    } else {
        spans.push(keycap(t, "enter"));
        spans.push(Span::styled(" send  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "shift+enter"));
        spans.push(Span::styled(" newline  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "/"));
        spans.push(Span::styled(" commands  ", Style::new().fg(t.mute)));
        spans.push(keycap(t, "tab"));
        spans.push(Span::styled(" mode", Style::new().fg(t.mute)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), left);

    let (dot_color, label) = if app.connected {
        (t.mint, "sidecar connected")
    } else if app.busy {
        (t.amber, "reconnecting…")
    } else {
        (t.rose, "sidecar disconnected")
    };
    let _ = text_width(label);
    let mut right_spans: Vec<Span> = Vec::new();
    if idle_hints {
        right_spans.push(keycap(t, "^K"));
        right_spans.push(Span::styled(" palette  ", Style::new().fg(t.mute)));
        right_spans.push(keycap(t, "^B"));
        right_spans.push(Span::styled(format!(" {panel_label}   "), Style::new().fg(t.mute)));
    }
    right_spans.push(Span::styled(
        app.glyphs.dot.to_string(),
        Style::new().fg(dot_color),
    ));
    right_spans.push(Span::styled(format!(" {label}"), Style::new().fg(t.mute)));
    f.render_widget(
        Paragraph::new(Line::from(right_spans)).alignment(Alignment::Right),
        right,
    );
}
