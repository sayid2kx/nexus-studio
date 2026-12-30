//! Composer: one rounded blue-bordered panel with a `›` prompt.
//! Height grows with wrapped composer text (1–3 text rows); mode,
//! model, and context live on the welcome screen / footer instead.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

use crate::tui::app::App;
use crate::tui::ui::widgets::{text_width, wrap_plain};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.violet))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let placeholder: Option<&str> = if app.composer.is_empty() {
        Some(if app.pending_question.is_some() {
            "Type your answer…"
        } else if app.busy {
            "Type to steer while nexus works"
        } else {
            "Describe a task, or type / for commands"
        })
    } else {
        None
    };
    if let Some(ph) = placeholder {
        // `›` rides inside the panel, two columns from the border.
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("› ".to_string(), Style::new().fg(t.violet)),
                Span::styled(ph.to_string(), Style::new().fg(t.mute)),
            ])),
            inner,
        );
        return;
    }

    let width = (inner.width as usize).saturating_sub(2).max(1);
    let (lines, cur_row, cur_col) =
        layout_input(&app.composer, app.cursor, width, Style::new().fg(t.text));
    let visible = inner.height as usize;
    let start = if visible > 0 && cur_row >= visible {
        cur_row - visible + 1
    } else {
        0
    };
    let slice: Vec<Line> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            // The `›` rides the first row only; continuations keep the
            // two-column margin the width budget already reserved.
            let mut spans = vec![Span::styled(
                if i == 0 {
                    "› ".to_string()
                } else {
                    "  ".to_string()
                },
                Style::new().fg(t.violet),
            )];
            spans.extend(l.spans.iter().cloned());
            Line::from(spans)
        })
        .skip(start)
        .take(visible.max(1))
        .collect();
    f.render_widget(Paragraph::new(slice), inner);
    let x = inner
        .x
        .saturating_add(2 + cur_col.min(width.saturating_sub(1)) as u16);
    let y = inner.y.saturating_add((cur_row - start) as u16);
    if x < inner.x + inner.width && y < inner.y + inner.height {
        f.set_cursor_position((x, y));
    }
}

/// Wrap the composer text and locate the cursor's visual (row, col).
fn layout_input(
    text: &str,
    cursor: usize,
    width: usize,
    style: Style,
) -> (Vec<Line<'static>>, usize, usize) {
    let cursor = cursor.min(text.len());
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut cur_row = 0usize;
    let mut cur_col = 0usize;
    for (hard_idx, hard) in text.split('\n').enumerate() {
        let hard_start: usize = text.split('\n').take(hard_idx).map(|s| s.len() + 1).sum();
        let hard_lines = wrap_plain(hard, style, width.max(1));
        if cursor >= hard_start && cursor <= hard_start + hard.len() {
            let local = cursor - hard_start;
            let prefix_lines = wrap_plain(&hard[..local.min(hard.len())], style, width.max(1));
            cur_row = lines.len() + prefix_lines.len().saturating_sub(1);
            cur_col = prefix_lines
                .last()
                .map(|l| {
                    l.spans
                        .iter()
                        .map(|s| text_width(&s.content))
                        .sum::<usize>()
                })
                .unwrap_or(0);
            if cur_col >= width && width > 0 {
                cur_row += 1;
                cur_col = 0;
            }
        }
        lines.extend(hard_lines);
    }
    if lines.is_empty() {
        lines.push(Line::raw(""));
    }
    (lines, cur_row, cur_col)
}

/// Text rows the composer needs at `inner_width` (prompt margin taken
/// out), clamped to 1–3.
pub fn composer_rows(app: &App, inner_width: usize) -> usize {
    let width = inner_width.saturating_sub(2).max(1);
    let mut rows = 0usize;
    for hard in app.composer.split('\n') {
        rows += wrap_plain(hard, Style::new(), width).len().max(1);
    }
    rows.clamp(1, 3)
}

/// Composer panel height: borders + text rows, for a given outer width.
pub fn composer_height(app: &App, outer_width: u16) -> u16 {
    let inner = (outer_width as usize).saturating_sub(2);
    composer_rows(app, inner) as u16 + 2
}

/// Slash suggestions rendered above the composer: command names at the
/// first stage, accepted values (`gemini-4-hydrogen`, `architect`,
/// session titles, …) at the second.
pub fn draw_suggestions(
    f: &mut Frame,
    area: Rect,
    app: &App,
    items: &[crate::tui::app::SuggestionItem],
) {
    let t = &app.theme;
    let visible = (area.height as usize).min(items.len());
    if visible == 0 {
        return;
    }
    let selected = app.sugg_index.min(items.len().saturating_sub(1));
    // Keep the active row in view when the terminal cannot show the full
    // command list. The footer explains how to move between suggestions.
    let start = selected
        .saturating_add(1)
        .saturating_sub(visible)
        .min(items.len().saturating_sub(visible));
    let mut lines: Vec<Line> = Vec::new();
    for (i, item) in items.iter().enumerate().skip(start).take(visible) {
        let is_selected = i == selected;
        let mut spans: Vec<Span<'static>> = Vec::new();
        if is_selected {
            spans.push(Span::styled("▸ ".to_string(), Style::new().fg(t.violet)));
        } else {
            spans.push(Span::raw("  ".to_string()));
        }
        spans.push(Span::styled(item.label.clone(), Style::new().fg(t.text)));
        if !item.description.is_empty() {
            spans.push(Span::styled(
                format!("  {}", item.description),
                Style::new().fg(t.mute),
            ));
        }
        let mut line = Line::from(spans);
        if is_selected {
            line.style = Style::new().bg(t.panel);
        }
        lines.push(line);
    }
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Left), area);
}
