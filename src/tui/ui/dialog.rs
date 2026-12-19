//! Centered dialogs: the permission gate (raw command, cwd, risk,
//! Once / Always / Deny) and the `^K` command palette.

use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::tui::app::{truncate, App, PERMISSION_DECISIONS};
use crate::tui::ui::widgets::{chip, framed_lines, inset, keycap, text_width};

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
    let w = ((area.width as u32 * 3 / 5) as u16).clamp(48, 86).min(area.width.saturating_sub(4).max(20));
    let inner_w = (w.saturating_sub(6)) as usize; // borders + padding

    // ── Command box rows (exact argv + cwd, verbatim) ──
    // Box outer width = dialog inner width; content budget leaves room
    // for the two border glyphs and the "│ " row prefix.
    let box_w = inner_w.max(10);
    let content_w = box_w.saturating_sub(4);
    let mut box_rows: Vec<Line<'static>> = Vec::new();
    let is_command = matches!(front.tool.as_str(), "run_command" | "manage_process");
    let cmd_line = if is_command {
        format!("$ {}", front.target)
    } else {
        front.target.clone()
    };
    box_rows.push(Line::from(Span::styled(
        truncate(&cmd_line, content_w),
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
    )));
    box_rows.push(Line::from(vec![
        Span::styled("cwd", Style::new().fg(t.mute)),
        Span::styled(
            format!("  {}", truncate(&app.cwd, content_w.saturating_sub(5))),
            Style::new().fg(t.text),
        ),
    ]));
    if let Some(preview) = &front.preview {
        let clean = crate::utils::tool_output::sanitize_tool_bytes(preview);
        for line in clean.lines().take(4) {
            if line.trim().is_empty() {
                continue;
            }
            box_rows.push(Line::from(Span::styled(
                truncate(line, content_w),
                Style::new().fg(t.mute),
            )));
        }
    }
    let box_lines = framed_lines(
        box_rows,
        box_w,
        Style::new().fg(t.line),
        Style::new().bg(t.bg),
    );

    // ── Risk row ──
    let (risk_label, risk_color, risk_note) = match front.tool.as_str() {
        "run_command" | "manage_process" => {
            ("EXECUTE", t.amber, "runs locally · shell command")
        }
        "write_file" => ("WRITE FILE", t.rose, "modifies workspace files"),
        "edit_file" => ("EDIT FILE", t.amber, "modifies workspace files"),
        _ => ("EXECUTE", t.amber, "runs locally"),
    };

    // ── Choice row ──
    let labels = ["Allow once", "Allow for session", "Deny"];
    let choice_colors = [t.violet, t.amber, t.rose];
    let mut choice_spans: Vec<Span<'static>> = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        if i == app.perm_choice {
            choice_spans.push(chip(t, label, choice_colors[i]));
        } else if i == 2 {
            choice_spans.push(Span::styled(
                format!(" {label} "),
                Style::new().fg(t.rose),
            ));
        } else {
            choice_spans.push(Span::styled(
                format!(" {label} "),
                Style::new().fg(t.mute),
            ));
        }
        if i < 2 {
            choice_spans.push(Span::raw("  "));
        }
    }

    // ── Assemble ──
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        chip(t, "PERMISSION", t.amber),
        Span::raw(" "),
        Span::styled(
            format!("{} wants to {}", front.tool_short(), front.action),
            Style::new().fg(t.mute),
        ),
    ]));
    lines.push(Line::raw(""));
    lines.extend(box_lines);
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("risk", Style::new().fg(t.mute)),
        Span::raw("  "),
        chip(t, risk_label, risk_color),
        Span::raw("  "),
        Span::styled(risk_note.to_string(), Style::new().fg(t.mute)),
    ]));
    lines.push(Line::raw(""));
    lines.push(Line::from(choice_spans));
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        keycap(t, "←/→"),
        Span::styled(" select   ", Style::new().fg(t.mute)),
        keycap(t, "enter"),
        Span::styled(" confirm   ", Style::new().fg(t.mute)),
        keycap(t, "esc"),
        Span::styled(" deny", Style::new().fg(t.mute)),
    ]));
    let _ = PERMISSION_DECISIONS;
    let _ = text_width("x");

    let h = (lines.len() as u16 + 4).min(area.height);
    let rect = centered(area, w, h);
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.amber))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    f.render_widget(Paragraph::new(lines), inset(inner, 2, 1));
}

pub fn draw_palette(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let w = ((area.width as u32 * 2 / 5) as u16).clamp(44, 72).min(area.width.saturating_sub(4).max(20));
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
            spans.push(Span::styled(
                format!("  {}", truncate(&item.description, inner_w.saturating_sub(item.id.len() + 4))),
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
