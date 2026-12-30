//! Welcome screen: `◆ nexus`, the day's question, the workspace
//! context line, the composer, ask/plan/build pills, and the three
//! quick commands — the design's home layout, top-aligned under a
//! spacer so the block sits high on tall terminals.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::app::{App, SuggestionItem, mode_pill};
use crate::tui::ui::composer;
use crate::tui::ui::widgets::chip;

const QUICK: [(&str, &str); 3] = [
    ("resume", "continue last session"),
    ("init", "teach nexus this project"),
    ("help", "all commands"),
];

pub fn draw(f: &mut Frame, area: Rect, app: &App, suggestions: &[SuggestionItem]) {
    let t = &app.theme;
    let comp_h = composer::composer_height(app, area.width);

    // Very short terminals still need a usable input. Drop secondary
    // welcome copy first, then cap suggestions to the rows that remain.
    if area.height <= 7 {
        draw_tiny(f, area, app, suggestions, comp_h);
        return;
    }

    let compact = area.height < 18;
    let fixed_rows = if compact {
        comp_h.saturating_add(4)
    } else {
        comp_h.saturating_add(10)
    };
    let sugg_h = if suggestions.is_empty() || app.busy {
        0
    } else {
        (suggestions.len().min(8) as u16).min(area.height.saturating_sub(fixed_rows))
    };

    if compact {
        draw_compact(f, area, app, suggestions, comp_h, sugg_h);
        return;
    }

    let [
        _spacer,
        title,
        subtitle,
        _gap1,
        context,
        _gap2,
        comp,
        sugg,
        modes,
        _gap3,
        quick,
        _rest,
    ] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(comp_h),
        Constraint::Length(sugg_h),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Fill(2),
    ])
    .areas(area);

    draw_title(f, title, app);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "What are we building today?",
            Style::new().fg(t.mute),
        ))),
        subtitle,
    );

    draw_context(f, context, app);

    composer::draw(f, comp, app);
    draw_suggestions_if_visible(f, sugg, app, suggestions, sugg_h);

    draw_modes(f, modes, app);

    let mut quick_lines: Vec<Line> = Vec::new();
    for (id, fallback) in QUICK {
        let desc = app
            .commands
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.description.as_str())
            .unwrap_or(fallback);
        let label = format!("/{id}");
        let pad = 10usize.saturating_sub(label.len()).max(2);
        quick_lines.push(Line::from(vec![
            Span::styled(label, Style::new().fg(t.violet)),
            Span::raw(" ".repeat(pad)),
            Span::styled(desc.to_string(), Style::new().fg(t.text)),
        ]));
    }
    f.render_widget(Paragraph::new(quick_lines), quick);
}

fn draw_compact(
    f: &mut Frame,
    area: Rect,
    app: &App,
    suggestions: &[SuggestionItem],
    comp_h: u16,
    sugg_h: u16,
) {
    let t = &app.theme;
    let [_, title, context, comp, sugg, modes, quick_area, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(comp_h),
        Constraint::Length(sugg_h),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);

    draw_title(f, title, app);
    draw_context(f, context, app);
    composer::draw(f, comp, app);
    draw_suggestions_if_visible(f, sugg, app, suggestions, sugg_h);
    draw_modes(f, modes, app);

    let quick = Line::from(vec![
        Span::styled("/resume", Style::new().fg(t.violet)),
        Span::styled("  ·  ", Style::new().fg(t.mute)),
        Span::styled("/init", Style::new().fg(t.violet)),
        Span::styled("  ·  ", Style::new().fg(t.mute)),
        Span::styled("/help", Style::new().fg(t.violet)),
    ]);
    f.render_widget(Paragraph::new(quick), quick_area);
}

fn draw_tiny(f: &mut Frame, area: Rect, app: &App, suggestions: &[SuggestionItem], comp_h: u16) {
    let title_h = u16::from(area.height >= 5);
    let title_text = if title_h > 0 { 1 } else { 0 };
    let comp_h = comp_h
        .min(area.height.saturating_sub(title_text))
        .max(u16::from(area.height > title_text));
    let sugg_h = if suggestions.is_empty() || app.busy {
        0
    } else {
        (suggestions.len().min(8) as u16).min(
            area.height
                .saturating_sub(title_text.saturating_add(comp_h)),
        )
    };
    let [_spacer, title, comp, sugg] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(title_h),
        Constraint::Length(comp_h),
        Constraint::Length(sugg_h),
    ])
    .areas(area);
    if title_h > 0 {
        draw_title(f, title, app);
    }
    composer::draw(f, comp, app);
    draw_suggestions_if_visible(f, sugg, app, suggestions, sugg_h);
}

fn draw_title(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("◆ ".to_string(), Style::new().fg(t.violet)),
            Span::styled(
                "nexus",
                Style::new().fg(t.text).add_modifier(Modifier::BOLD),
            ),
        ])),
        area,
    );
}

fn draw_context(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let cwd = if app.cwd.is_empty() {
        "~"
    } else {
        app.cwd.as_str()
    };
    let mut context_spans: Vec<Span> = vec![
        Span::styled("○   ".to_string(), Style::new().fg(t.violet)),
        Span::styled(cwd.to_string(), Style::new().fg(t.text)),
    ];
    if let Some(branch) = &app.branch {
        context_spans.push(Span::styled(
            format!("   {branch}"),
            Style::new().fg(t.mint),
        ));
    }
    let model = if app.auto_mode {
        "auto".to_string()
    } else {
        app.model_short().to_ascii_lowercase()
    };
    context_spans.push(Span::styled(
        format!("   model: {model}"),
        Style::new().fg(t.mute),
    ));
    f.render_widget(Paragraph::new(Line::from(context_spans)), area);
}

fn draw_modes(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let active = mode_pill(app.effective_mode());
    let mut mode_spans: Vec<Span> = Vec::new();
    for (i, label) in ["ask", "plan", "build"].iter().enumerate() {
        if i == active {
            mode_spans.push(chip(t, label, t.violet));
        } else {
            mode_spans.push(Span::styled(format!(" {label} "), Style::new().fg(t.mute)));
        }
        if i < 2 {
            mode_spans.push(Span::raw("  ".to_string()));
        }
    }
    f.render_widget(Paragraph::new(Line::from(mode_spans)), area);
}

fn draw_suggestions_if_visible(
    f: &mut Frame,
    area: Rect,
    app: &App,
    suggestions: &[SuggestionItem],
    height: u16,
) {
    if height > 0 {
        composer::draw_suggestions(f, area, app, suggestions);
    }
}
