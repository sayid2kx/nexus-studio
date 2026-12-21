//! Home screen: a short build brief and a two-column starter card grid.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

use crate::tui::app::{App, STARTERS};
use crate::tui::ui::widgets::{inset, wrap_plain};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let margin = (area.width / 12).clamp(2, 8);
    let width = area.width.saturating_sub(margin.saturating_mul(2)).min(150);
    let left = area.x + (area.width.saturating_sub(width)) / 2;
    let content = Rect {
        x: left,
        width,
        ..area
    };

    let cards_height = 13.min(area.height.saturating_sub(8));
    let [top, intro, gap, cards, bottom] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(4),
        Constraint::Length(1),
        Constraint::Length(cards_height),
        Constraint::Fill(1),
    ])
    .areas(content);
    let _ = top;
    let _ = bottom;

    let intro_lines = vec![
        Line::from(Span::styled(
            "What are we building?",
            Style::new().fg(t.text).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled("━━━━━━━━", Style::new().fg(t.violet))),
        Line::from(Span::styled(
            "Plan, build, review and verify code with local safety gates.",
            Style::new().fg(t.mute),
        )),
    ];
    f.render_widget(Paragraph::new(intro_lines), intro);

    let card_rows = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .split(cards);
    for row in 0..2 {
        let row_rects = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(2),
            Constraint::Fill(1),
        ])
        .split(card_rows[row * 2]);
        draw_card(f, row_rects[0], app, row * 2);
        draw_card(f, row_rects[2], app, row * 2 + 1);
    }
    let _ = gap;
}

fn draw_card(f: &mut Frame, area: Rect, app: &App, index: usize) {
    let t = &app.theme;
    let Some((label, description, _)) = STARTERS.get(index) else {
        return;
    };
    let selected = app.home_index == index;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(if selected {
            BorderType::Double
        } else {
            BorderType::Plain
        })
        .border_style(Style::new().fg(if selected { t.violet } else { t.line }))
        .style(Style::new().bg(t.panel));
    let inner = inset(block.inner(area), 1, 0);
    f.render_widget(block, area);

    let title = Line::from(vec![
        Span::styled(
            format!("[{}]  ", index + 1),
            Style::new()
                .fg(if selected { t.violet } else { t.mute })
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(*label, Style::new().fg(t.text).add_modifier(Modifier::BOLD)),
    ]);
    let desc_lines = wrap_plain(description, Style::new().fg(t.mute), inner.width as usize);
    let lines = vec![title, Line::raw("")]
        .into_iter()
        .chain(desc_lines)
        .collect::<Vec<_>>();
    f.render_widget(Paragraph::new(lines), inner);
}
