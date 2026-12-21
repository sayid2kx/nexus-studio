//! Session workbench: live diff, verification history, plan, and changed files.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};
use serde_json::Value;

use crate::tui::app::{App, truncate};
use crate::tui::ui::transcript::tool_display_name;
use crate::tui::ui::widgets::{inset, text_width};
use crate::types::{HistoryItem, ToolCallEntry, ToolStatus};

const TABS: [&str; 4] = ["Diff", "Tests", "Plan", "Files"];

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .borders(Borders::LEFT)
        .border_type(BorderType::Plain)
        .border_style(Style::new().fg(t.line))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width < 8 || inner.height == 0 {
        return;
    }

    let [head, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(inner);
    let mut head_spans = vec![Span::styled(
        " WORKBENCH  ",
        Style::new().fg(t.mute).add_modifier(Modifier::BOLD),
    )];
    for (index, label) in TABS.iter().enumerate() {
        head_spans.push(if index == app.workbench_index {
            Span::styled(
                format!(" {label} "),
                Style::new().fg(t.violet).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!(" {label} "), Style::new().fg(t.mute))
        });
    }
    let head_line = clip_line(Line::from(head_spans), inner.width as usize);
    let selected_label = TABS[app.workbench_index.min(3)];
    let underline_x = " WORKBENCH  ".len()
        + TABS[..app.workbench_index.min(3)]
            .iter()
            .map(|label| label.len() + 2)
            .sum::<usize>();
    let underline = Line::from(vec![
        Span::raw(" ".repeat(underline_x)),
        Span::styled(
            "━".repeat(selected_label.len() + 2),
            Style::new().fg(t.violet),
        ),
    ]);
    f.render_widget(Paragraph::new(vec![head_line, underline]), head);

    let body = inset(body, 2, 1);
    match app.workbench_index.min(3) {
        0 => draw_diff(f, body, app),
        1 => draw_tests(f, body, app),
        2 => draw_plan(f, body, app),
        _ => draw_files(f, body, app),
    }
}

fn draw_diff(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let width = area.width as usize;
    let calls = calls(app);
    let edits: Vec<&ToolCallEntry> = calls
        .into_iter()
        .filter(|call| matches!(call.name.as_str(), "edit_file" | "write_file"))
        .collect();
    let mut lines = vec![Line::from(Span::styled(
        "Changed files",
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
    ))];
    if edits.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "Working tree clean",
            Style::new().fg(t.mute),
        )));
    }
    for call in edits.iter().rev().take(8).rev() {
        let path = call
            .args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("unknown file");
        let (add, del) = diff_counts(call);
        let mut header = vec![Span::styled(
            truncate(path, width.saturating_sub(16)),
            Style::new().fg(t.cyan),
        )];
        if add > 0 || del > 0 {
            header.push(Span::raw(" "));
            if add > 0 {
                header.push(Span::styled(format!("+{add}"), Style::new().fg(t.mint)));
            }
            if del > 0 {
                header.push(Span::styled(format!(" -{del}"), Style::new().fg(t.rose)));
            }
        }
        lines.push(Line::from(header));
        let shown = diff_preview(call);
        for (text, is_add, is_del) in shown.into_iter().take(8) {
            let (fg, bg) = if is_add {
                (t.mint, t.add_bg)
            } else if is_del {
                (t.rose, t.del_bg)
            } else {
                (t.text, t.panel)
            };
            lines.push(Line::from(Span::styled(
                truncate(&text, width.saturating_sub(4)),
                Style::new().fg(fg).bg(bg),
            )));
        }
        lines.push(Line::raw(""));
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_tests(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let calls = calls(app);
    let mut lines = vec![Line::from(Span::styled(
        "Verification",
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
    ))];
    let checks = app.checks();
    if checks.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "No checks run yet",
            Style::new().fg(t.mute),
        )));
    }
    for (label, status) in checks {
        let (glyph, color, status_text) = match status {
            ToolStatus::Done => (app.glyphs.check, t.mint, "passed"),
            ToolStatus::Error => (app.glyphs.cross, t.rose, "failed"),
            ToolStatus::Running => (app.glyphs.spinner(app.spinner), t.amber, "running"),
            ToolStatus::Awaiting => (app.glyphs.waiting, t.amber, "waiting"),
            ToolStatus::Pending => (app.glyphs.circle, t.mute, "pending"),
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{glyph} "), Style::new().fg(color)),
            Span::styled(label.clone(), Style::new().fg(t.text)),
            Span::styled(format!("  {status_text}"), Style::new().fg(color)),
        ]));
        if let Some(call) = calls.iter().rev().find(|call| {
            call.name == "run_command"
                && call
                    .args
                    .get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|cmd| {
                        cmd.contains(label.as_str())
                            || (label == "cargo test" && cmd.contains("cargo test"))
                            || (label == "bun test" && cmd.contains("bun test"))
                    })
        }) {
            if let Some(output) = call.output.as_deref() {
                let clean = crate::utils::tool_output::sanitize_tool_bytes(output);
                for line in clean.lines().filter(|line| !line.trim().is_empty()).take(6) {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "  {}",
                            truncate(line, area.width.saturating_sub(3) as usize)
                        ),
                        Style::new().fg(t.mute),
                    )));
                }
            }
        }
        lines.push(Line::raw(""));
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_plan(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let mut lines = vec![Line::from(Span::styled(
        "Plan",
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
    ))];
    if app.todos.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "No active plan",
            Style::new().fg(t.mute),
        )));
    } else {
        for todo in &app.todos {
            let (glyph, color) = match todo.status.as_str() {
                "completed" => (app.glyphs.check, t.mint),
                "in_progress" => (app.glyphs.spinner(app.spinner), t.amber),
                _ => (app.glyphs.circle, t.mute),
            };
            lines.push(Line::from(vec![
                Span::styled(format!("{glyph} "), Style::new().fg(color)),
                Span::styled(todo.content.clone(), Style::new().fg(t.text)),
            ]));
        }
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_files(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let calls = calls(app);
    let mut files: Vec<(&str, &str)> = Vec::new();
    for call in calls {
        if matches!(call.name.as_str(), "edit_file" | "write_file")
            && let Some(path) = call.args.get("path").and_then(Value::as_str)
            && !files.iter().any(|(known, _)| *known == path)
        {
            files.push((path, tool_display_name(&call.name)));
        }
    }
    let mut lines = vec![Line::from(Span::styled(
        "Session files",
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
    ))];
    if files.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "No files changed",
            Style::new().fg(t.mute),
        )));
    }
    for (path, action) in files.iter().rev() {
        lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", app.glyphs.modified),
                Style::new().fg(t.amber),
            ),
            Span::styled(
                truncate(path, area.width.saturating_sub(15) as usize),
                Style::new().fg(t.text),
            ),
            Span::styled(format!("  {action}"), Style::new().fg(t.mute)),
        ]));
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn calls(app: &App) -> Vec<&ToolCallEntry> {
    app.history
        .iter()
        .filter_map(|item| match item {
            HistoryItem::Message(message) => Some(message.tool_calls.iter()),
            HistoryItem::Welcome(_) => None,
        })
        .flatten()
        .chain(app.tools.iter())
        .collect()
}

fn diff_counts(call: &ToolCallEntry) -> (usize, usize) {
    if let Some(output) = &call.output {
        let clean = crate::utils::tool_output::sanitize_tool_bytes(output);
        let (mut added, mut removed) = (0, 0);
        for line in clean.lines() {
            if line.starts_with('+') && !line.starts_with("+++") {
                added += 1;
            } else if line.starts_with('-') && !line.starts_with("---") {
                removed += 1;
            }
        }
        if added + removed > 0 {
            return (added, removed);
        }
    }
    (
        call.args
            .get("new_text")
            .or_else(|| call.args.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .lines()
            .count(),
        call.args
            .get("old_text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .lines()
            .count(),
    )
}

fn diff_preview(call: &ToolCallEntry) -> Vec<(String, bool, bool)> {
    if let Some(output) = &call.output {
        let clean = crate::utils::tool_output::sanitize_tool_bytes(output);
        let diff_lines: Vec<_> = clean
            .lines()
            .filter(|line| line.starts_with("+") || line.starts_with("-") || line.starts_with("@@"))
            .map(|line| {
                (
                    line.to_string(),
                    line.starts_with('+'),
                    line.starts_with('-'),
                )
            })
            .collect();
        if !diff_lines.is_empty() {
            return diff_lines;
        }
    }
    let old = call
        .args
        .get("old_text")
        .and_then(Value::as_str)
        .unwrap_or("");
    let new = call
        .args
        .get("new_text")
        .or_else(|| call.args.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    old.lines()
        .map(|line| (format!("- {line}"), false, true))
        .chain(new.lines().map(|line| (format!("+ {line}"), true, false)))
        .collect()
}

fn clip_line(line: Line<'static>, width: usize) -> Line<'static> {
    let mut remaining = width;
    let spans: Vec<Span<'static>> = line
        .spans
        .into_iter()
        .filter_map(|mut span| {
            if remaining == 0 {
                return None;
            }
            let span_width = text_width(&span.content);
            if span_width > remaining {
                span.content = truncate(&span.content, remaining).into();
                remaining = 0;
            } else {
                remaining -= span_width;
            }
            Some(span)
        })
        .collect();
    Line::from(spans)
}
