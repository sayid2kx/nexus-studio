//! Inline approval strip and centered `^K` command palette.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::tui::app::{App, truncate};
use crate::tui::ui::widgets::{chip, inset, keycap, text_width};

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

pub fn draw_permission(f: &mut Frame, area: Rect, app: &App) {
    let Some(front) = app.permissions.front() else {
        return;
    };
    let t = &app.theme;
    let (risk_label, risk_color) = match front.tool.as_str() {
        "run_command" | "manage_process" => ("EXECUTE", t.amber),
        "write_file" => ("WRITE FILE", t.rose),
        "edit_file" => ("EDIT FILE", t.amber),
        _ => ("EXECUTE", t.amber),
    };
    let labels = ["Allow once", "Allow for session", "Deny"];
    let choice_colors = [t.violet, t.amber, t.rose];
    let mut choice_spans: Vec<Span<'static>> = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        if i == app.perm_choice {
            choice_spans.push(chip(t, label, choice_colors[i]));
        } else if i == 2 {
            choice_spans.push(Span::styled(format!(" {label} "), Style::new().fg(t.rose)));
        } else {
            choice_spans.push(Span::styled(format!(" {label} "), Style::new().fg(t.mute)));
        }
        if i < 2 {
            choice_spans.push(Span::raw("  "));
        }
    }
    choice_spans.push(Span::raw("   "));
    choice_spans.push(keycap(t, "←/→"));
    choice_spans.push(Span::styled(" select  ", Style::new().fg(t.mute)));
    choice_spans.push(keycap(t, "enter"));
    choice_spans.push(Span::styled(" confirm  ", Style::new().fg(t.mute)));
    choice_spans.push(keycap(t, "esc"));
    choice_spans.push(Span::styled(" deny", Style::new().fg(t.mute)));

    let is_command = matches!(front.tool.as_str(), "run_command" | "manage_process");
    let cmd = if is_command {
        format!("$ {}", front.target)
    } else {
        front.target.clone()
    };
    let risk = format!("risk · {}", risk_label.to_ascii_lowercase());
    let command_width = area.width.saturating_sub(text_width(&risk) as u16 + 8) as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "APPROVAL REQUIRED  ",
            Style::new().fg(t.amber).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{} wants to {}", front.tool_short(), front.action),
            Style::new().fg(t.mute),
        ),
        Span::raw("   "),
        Span::styled(risk, Style::new().fg(risk_color)),
    ]));
    lines.push(Line::from(vec![
        Span::styled(
            truncate(&cmd, command_width.max(1)),
            Style::new().fg(t.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                "   cwd {}",
                truncate(
                    &app.cwd,
                    area.width.saturating_sub(command_width as u16 + 10) as usize
                )
            ),
            Style::new().fg(t.mute),
        ),
    ]));
    if let Some(preview) = &front.preview {
        let preview = crate::utils::tool_output::sanitize_tool_bytes(preview);
        let line = preview
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        lines.push(Line::from(Span::styled(
            format!(
                "preview  {}",
                truncate(line, area.width.saturating_sub(12) as usize)
            ),
            Style::new().fg(t.mute),
        )));
    }
    lines.push(Line::from(choice_spans));
    lines.push(Line::from(vec![
        Span::styled("› ", Style::new().fg(t.violet)),
        Span::styled(
            "Prompt locked while an approval is pending",
            Style::new().fg(t.mute),
        ),
        Span::raw("                         "),
        Span::styled(format!("{}%", app.context_pct()), Style::new().fg(t.mute)),
    ]));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::new().fg(t.amber))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let inner = inset(inner, 1, 0);
    f.render_widget(Paragraph::new(lines), inner);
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
                Span::raw("  ")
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
