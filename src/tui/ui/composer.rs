//! Composer panel: violet prompt bar, editable input with cursor,
//! mode/model meta row, context meter, and slash suggestions.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};
use ratatui::Frame;

use crate::config::modes::get_mode_config;
use crate::tui::app::{mode_chip_label, App};
use crate::tui::ui::widgets::{chip, inset, meter, text_width, wrap_plain};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.line))
        .style(Style::new().bg(t.panel));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let [bar_area, _gap, text_col] =
        Layout::horizontal([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1)])
            .areas(inner);
    // Violet ┃ prompt bar.
    let bar_lines: Vec<Line> = (0..bar_area.height)
        .map(|_| {
            Line::from(Span::styled(
                app.glyphs.bar.to_string(),
                Style::new().fg(t.violet),
            ))
        })
        .collect();
    f.render_widget(Paragraph::new(bar_lines), bar_area);

    let [input_area, meta_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(text_col);

    draw_input(f, input_area, app);
    draw_meta(f, meta_area, app);
}

fn draw_input(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let width = area.width as usize;
    if app.composer.is_empty() {
        let placeholder = if app.busy {
            "Steer the run, or press esc to interrupt…"
        } else {
            "Write, refactor, debug, or build software…"
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                placeholder.to_string(),
                Style::new().fg(t.mute),
            ))),
            area,
        );
        return;
    }
    let (lines, cur_row, cur_col) =
        layout_input(&app.composer, app.cursor, width, Style::new().fg(t.text));
    let visible = area.height as usize;
    // Scroll so the cursor row stays visible (last page otherwise).
    let start = if visible > 0 && cur_row >= visible {
        cur_row - visible + 1
    } else {
        0
    };
    let slice: Vec<Line> = lines.iter().skip(start).take(visible.max(1)).cloned().collect();
    f.render_widget(Paragraph::new(slice), area);
    let x = area.x.saturating_add(cur_col.min(width.saturating_sub(1)) as u16);
    let y = area.y.saturating_add((cur_row - start) as u16);
    if x < area.x + area.width && y < area.y + area.height {
        f.set_cursor_position((x, y));
    }
}

fn draw_meta(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let mode = app.effective_mode();
    let mode_name = get_mode_config(mode).name;
    let auto_label = if app.auto_mode { "Auto" } else { "Ask" };
    let left: Vec<Span<'static>> = vec![
        chip(t, mode_chip_label(mode), t.violet),
        Span::raw(" "),
        Span::styled(
            app.model_short().to_string(),
            Style::new().fg(t.cyan).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" · ", Style::new().fg(t.mute)),
        Span::styled(mode_name.to_string(), Style::new().fg(t.text)),
        Span::styled(" · ", Style::new().fg(t.mute)),
        Span::styled(auto_label.to_string(), Style::new().fg(t.text)),
    ];
    let pct = app.context_pct();
    let mut right = meter(t, app.glyphs.meter_full, app.glyphs.meter_empty, pct as f64 / 100.0, 8);
    right.push(Span::styled(format!(" {pct}%"), Style::new().fg(t.mute)));

    let left_w: usize = left.iter().map(|s| text_width(&s.content)).sum();
    let right_w: usize = right.iter().map(|s| text_width(&s.content)).sum();
    let width = area.width as usize;
    let mut spans = left;
    if left_w + right_w < width {
        spans.push(Span::raw(" ".repeat(width - left_w - right_w)));
    }
    spans.extend(right);
    f.render_widget(Paragraph::new(Line::from(spans)), area);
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
    let mut lines: Vec<Line> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let selected = i == app.sugg_index;
        let mut spans: Vec<Span<'static>> = Vec::new();
        if selected {
            spans.push(Span::styled("▸ ", Style::new().fg(t.violet)));
        } else {
            spans.push(Span::raw("  "));
        }
        spans.push(if selected {
            Span::styled(
                item.label.clone(),
                Style::new().fg(t.text).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(item.label.clone(), Style::new().fg(t.text))
        });
        if !item.description.is_empty() {
            spans.push(Span::styled(
                format!("  {}", item.description),
                Style::new().fg(t.mute),
            ));
        }
        let mut line = Line::from(spans);
        if selected {
            line.style = Style::new().bg(t.panel);
        }
        lines.push(line);
    }
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Left), area);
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
        let hard_start: usize = text
            .split('\n')
            .take(hard_idx)
            .map(|s| s.len() + 1)
            .sum();
        let hard_lines = wrap_plain(hard, style, width.max(1));
        let hard_count = hard_lines.len().max(1);
        if cursor >= hard_start && cursor <= hard_start + hard.len() {
            let local = cursor - hard_start;
            let prefix_lines = wrap_plain(&hard[..local.min(hard.len())], style, width.max(1));
            cur_row = lines.len() + prefix_lines.len().saturating_sub(1);
            cur_col = prefix_lines
                .last()
                .map(|l| l.spans.iter().map(|s| text_width(&s.content)).sum::<usize>())
                .unwrap_or(0);
            // A cursor exactly at a wrap boundary belongs to the next row.
            if cur_col >= width && width > 0 {
                cur_row += 1;
                cur_col = 0;
            }
        }
        lines.extend(hard_lines);
        let _ = hard_count;
    }
    if lines.is_empty() {
        lines.push(Line::raw(""));
    }
    (lines, cur_row, cur_col)
}

/// Composer panel height: borders + (input rows) + meta row.
pub fn composer_height() -> u16 {
    5
}

/// Inset helper re-export for sibling modules.
pub fn inner_of(area: Rect) -> Rect {
    inset(area, 1, 0)
}
