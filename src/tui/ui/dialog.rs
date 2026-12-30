//! Inline permission prompt (thread node lines, rendered by the
//! transcript's rail) and the centered `^K` command palette.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::tui::app::{App, truncate};
use crate::tui::ui::widgets::{inset, keycap, pad_line, text_width};

const PERMISSION_KEYS: [&str; 4] = ["y", "a", "e", "n"];

/// Thread rows for the front permission request (the caller wraps them
/// in the amber `▲` rail node). The selected row is a full amber bar;
/// selection starts on "No" (see `App::on_permission_key`).
pub fn permission_lines(app: &App, cw: usize) -> Option<Vec<Line<'static>>> {
    let t = &app.theme;
    let front = app.permissions.front()?;
    let is_command = matches!(front.tool.as_str(), "run_command" | "manage_process");
    let title_style = Style::new().fg(t.amber).add_modifier(Modifier::BOLD);

    let title = if is_command {
        "nexus needs your OK to run this".to_string()
    } else {
        format!("nexus needs your OK to {}", front.action)
    };
    let panel = Style::new().bg(t.panel);
    let cmd_text = if is_command {
        format!("  $ {}", front.target)
    } else {
        format!("  {}", front.target)
    };
    let cmd_w = text_width(&cmd_text)
        .saturating_add(2)
        .clamp(20, cw.max(20))
        .min(cw.max(1));
    let mut rows: Vec<Line<'static>> = vec![
        Line::from(Span::styled(title, title_style)),
        pad_line(
            Line::from(Span::styled(
                truncate(&cmd_text, cmd_w.saturating_sub(2)),
                Style::new().fg(t.text).bg(t.panel),
            )),
            cmd_w,
            panel,
        ),
    ];
    if let Some(preview) = &front.preview {
        let clean = crate::utils::tool_output::sanitize_tool_bytes(preview);
        if let Some(line) = clean.lines().find(|l| !l.trim().is_empty()) {
            rows.push(Line::from(Span::styled(
                truncate(line.trim_end(), cw),
                Style::new().fg(t.mute),
            )));
        }
    }
    let (risk_label, risk_color) = match front.tool.as_str() {
        "write_file" => ("high", t.rose),
        "run_command" | "manage_process" | "edit_file" => ("medium", t.amber),
        _ => ("low", t.mint),
    };
    rows.push(Line::from(vec![
        Span::styled("Risk: ", Style::new().fg(t.mute)),
        Span::styled(risk_label, Style::new().fg(risk_color)),
    ]));
    rows.push(Line::raw(""));

    let always_label = if is_command {
        "Always allow this exact command here"
    } else {
        "Always allow this exact action here"
    };
    let labels = [
        "Allow once",
        always_label,
        "Edit the command",
        "No, and tell nexus what to do instead",
    ];
    for (i, label) in labels.iter().enumerate() {
        let key = PERMISSION_KEYS[i];
        if i == app.perm_choice {
            let style = Style::new()
                .fg(t.bg)
                .bg(t.amber)
                .add_modifier(Modifier::BOLD);
            let text = format!(" {key} › {label}");
            rows.push(pad_line(
                Line::from(Span::styled(truncate(&text, cw), style)),
                cw,
                style,
            ));
        } else {
            rows.push(Line::from(vec![
                Span::styled(format!(" {key}   "), Style::new().fg(t.mute)),
                Span::styled((*label).to_string(), Style::new().fg(t.text)),
            ]));
        }
    }
    Some(rows)
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    let [v] = Layout::vertical([Constraint::Length(h)])
        .flex(Flex::Center)
        .areas(area);
    let [r] = Layout::horizontal([Constraint::Length(w)])
        .flex(Flex::Center)
        .areas(v);
    r
}

pub fn draw_palette(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let w = ((area.width as u32 * 2 / 5) as u16)
        .clamp(44, 72)
        .min(area.width.saturating_sub(4).max(20));
    let items = app.palette_filtered();
    let shown = items.len().min(8);

    let mut lines: Vec<Line<'static>> = Vec::new();
    let query_label = if app.palette_query.is_empty() {
        "Type to search commands…".to_string()
    } else {
        app.palette_query.clone()
    };
    let query_style = if app.palette_query.is_empty() {
        Style::new().fg(t.mute)
    } else {
        Style::new().fg(t.text)
    };
    lines.push(Line::from(vec![
        keycap(t, "^K"),
        Span::raw("  "),
        Span::styled(query_label, query_style),
        Span::styled(app.glyphs.cursor.to_string(), Style::new().fg(t.violet)),
    ]));
    lines.push(Line::raw(""));
    if shown == 0 {
        lines.push(Line::from(Span::styled(
            "No commands match",
            Style::new().fg(t.mute),
        )));
    }
    let inner_w = w.saturating_sub(6) as usize;
    for (i, item) in items.iter().take(shown).enumerate() {
        let selected = i == app.palette_index;
        let mut spans: Vec<Span<'static>> = vec![
            if selected {
                Span::styled("▸ ", Style::new().fg(t.violet))
            } else {
                Span::raw("  ".to_string())
            },
            Span::styled(
                format!("/{}", item.id),
                if selected {
                    Style::new().fg(t.text).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(t.text)
                },
            ),
        ];
        if !item.description.is_empty() {
            // Description + usage syntax (e.g. "/review [commit|last|…]")
            // so argument-taking commands teach their arguments here too.
            let hint = crate::tui::app::syntax_hint(item);
            spans.push(Span::styled(
                format!(
                    "  {}",
                    truncate(&hint, inner_w.saturating_sub(item.id.len() + 4))
                ),
                Style::new().fg(t.mute),
            ));
        }
        let mut line = Line::from(spans);
        if selected {
            line.style = Style::new().bg(t.panel);
        }
        lines.push(line);
    }

    let h = (lines.len() as u16 + 4).min(area.height);
    let rect = centered(area, w, h);
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.line))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    f.render_widget(Paragraph::new(lines), inset(inner, 2, 1));
}
