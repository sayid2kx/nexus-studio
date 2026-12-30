//! Small shared widgets: inverse chips, keycaps, gradients, meters,
//! and the text-wrapping helpers every screen builds on.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar as _;

use crate::tui::theme::Theme;

/// Inverse chip: dark text on a saturated background, bold (`BUILD`,
/// `PERMISSION`, `Security`).
pub fn chip(theme: &Theme, label: &str, bg: Color) -> Span<'static> {
    Span::styled(
        format!(" {label} "),
        Style::new()
            .fg(theme.bg)
            .bg(bg)
            .add_modifier(Modifier::BOLD),
    )
}

/// Keycap hint: a terminal cannot draw an inline border, so the key
/// rides muted-on-line styling (` enter `, ` esc `, `^K`).
pub fn keycap(theme: &Theme, label: &str) -> Span<'static> {
    Span::styled(
        format!(" {label} "),
        Style::new().fg(theme.text).bg(theme.line),
    )
}

/// One span per character with an interpolated truecolor gradient
/// (the `NEXUS` wordmark).
pub fn gradient(s: &str, stops: &[(u8, u8, u8)]) -> Vec<Span<'static>> {
    if stops.len() < 2 {
        return vec![Span::raw(s.to_string())];
    }
    let n = (s.chars().count().max(2) - 1) as f32;
    s.chars()
        .enumerate()
        .map(|(i, c)| {
            let t = i as f32 / n * (stops.len() - 1) as f32;
            let k = (t as usize).min(stops.len() - 2);
            let f = t - k as f32;
            let (a, b) = (stops[k], stops[k + 1]);
            let l = |x: u8, y: u8| (y as f32 - x as f32).mul_add(f, x as f32).round() as u8;
            Span::styled(
                c.to_string(),
                Style::new()
                    .fg(Color::Rgb(l(a.0, b.0), l(a.1, b.1), l(a.2, b.2)))
                    .add_modifier(Modifier::BOLD),
            )
        })
        .collect()
}

/// Wordmark gradient stops: violet → cyan → mint.
pub const WORDMARK_STOPS: [(u8, u8, u8); 3] = [(167, 139, 250), (94, 224, 255), (95, 240, 181)];

/// Context meter: `cells` glyphs, filled cells take the brand gradient,
/// empty cells stay muted.
pub fn meter(theme: &Theme, full: &str, empty: &str, pct: f64, cells: usize) -> Vec<Span<'static>> {
    let filled = (pct.clamp(0.0, 1.0) * cells as f64).round() as usize;
    (0..cells)
        .map(|i| {
            if i < filled {
                let color = gradient_color(i, cells.max(2), theme);
                Span::styled(full.to_string(), Style::new().fg(color))
            } else {
                Span::styled(empty.to_string(), Style::new().fg(theme.mute))
            }
        })
        .collect()
}

fn gradient_color(i: usize, cells: usize, theme: &Theme) -> Color {
    let lerp = |a: u8, b: u8, f: f32| (b as f32 - a as f32).mul_add(f, a as f32).round() as u8;
    match (theme.violet, theme.cyan, theme.mint) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2), Color::Rgb(r3, g3, b3)) => {
            let t = i as f32 / (cells - 1).max(1) as f32;
            if t < 0.5 {
                let f = t * 2.0;
                Color::Rgb(lerp(r1, r2, f), lerp(g1, g2, f), lerp(b1, b2, f))
            } else {
                let f = (t - 0.5) * 2.0;
                Color::Rgb(lerp(r2, r3, f), lerp(g2, g3, f), lerp(b2, b3, f))
            }
        }
        _ => theme.cyan,
    }
}

/// Shrink `area` by margins (our `Padding` — manual insets keep the
/// layout math explicit and version-proof).
pub const fn inset(area: Rect, x: u16, y: u16) -> Rect {
    Rect {
        x: area.x.saturating_add(x),
        y: area.y.saturating_add(y),
        width: area.width.saturating_sub(x.saturating_mul(2)),
        height: area.height.saturating_sub(y.saturating_mul(2)),
    }
}

/// Visible width of a string according to unicode-width.
pub fn text_width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// Greedy word-wrap of styled segments into physical lines.
///
/// `first_prefix`/`cont_prefix` participate in the width budget (used
/// for list bullets and quote bars). Hard breaks fall back to mid-word
/// splits when a single word exceeds the width.
pub fn wrap_segments(
    segs: &[(String, Style)],
    width: usize,
    first_prefix: &[Span<'static>],
    cont_prefix: &[Span<'static>],
) -> Vec<Line<'static>> {
    let width = width.max(1);
    // Flatten to (char, style).
    let mut flat: Vec<(char, Style)> = Vec::new();
    for (text, style) in segs {
        for c in text.chars() {
            flat.push((c, *style));
        }
    }
    if flat.is_empty() {
        let mut spans = first_prefix.to_vec();
        spans.push(Span::raw(String::new()));
        return vec![Line::from(spans)];
    }
    let first_avail = width.saturating_sub(spans_width(first_prefix));
    let cont_avail = width.saturating_sub(spans_width(cont_prefix));
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut idx = 0usize;
    let mut first = true;
    while idx < flat.len() {
        let avail = if first { first_avail } else { cont_avail }.max(1);
        // Take up to `avail` columns, preferring the last space break.
        let mut end = idx;
        let mut col = 0usize;
        let mut last_space: Option<usize> = None;
        while end < flat.len() {
            let w = flat[end].0.width().unwrap_or(0);
            if col + w > avail && end > idx {
                break;
            }
            if flat[end].0 == ' ' {
                last_space = Some(end);
            }
            col += w;
            end += 1;
            if col >= avail {
                break;
            }
        }
        let break_at = match last_space {
            Some(sp) if sp > idx && end < flat.len() => sp,
            _ => end,
        };
        let mut spans: Vec<Span<'static>> = if first {
            first_prefix.to_vec()
        } else {
            cont_prefix.to_vec()
        };
        spans.extend(merge_runs(&flat[idx..break_at]));
        lines.push(Line::from(spans));
        idx = if break_at == last_space.unwrap_or(usize::MAX) && break_at > idx {
            // Skip the breaking space itself.
            break_at + 1
        } else {
            break_at.max(idx + 1)
        };
        // Leading spaces on continuation lines are dropped.
        while idx < flat.len() && flat[idx].0 == ' ' && !first {
            idx += 1;
        }
        first = false;
        if lines.len() > 512 {
            break; // safety valve for pathological input
        }
    }
    if lines.is_empty() {
        lines.push(Line::from(first_prefix.to_vec()));
    }
    lines
}

fn spans_width(spans: &[Span<'static>]) -> usize {
    spans.iter().map(|s| text_width(&s.content)).sum()
}

fn merge_runs(flat: &[(char, Style)]) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    for (c, style) in flat {
        match out.last_mut() {
            Some(last) if last.style == *style => {
                last.content.to_mut().push(*c);
            }
            _ => out.push(Span::styled(c.to_string(), *style)),
        }
    }
    out
}

/// Wrap plain single-style text (user/system lines, outputs).
pub fn wrap_plain(text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    wrap_segments(&[(text.to_string(), style)], width, &[], &[])
}

/// Pad a line's spans with trailing spaces (styled) to `width` columns —
/// used so tinted rows (diff additions/deletions) fill the full row.
pub fn pad_line(mut line: Line<'static>, width: usize, style: Style) -> Line<'static> {
    let w: usize = line.spans.iter().map(|s| text_width(&s.content)).sum();
    if w < width {
        line.spans.push(Span::styled(" ".repeat(width - w), style));
    }
    line
}

/// Truncate one display line to `width` columns with an ellipsis.
pub fn truncate_line(line: Line<'static>, width: usize) -> Line<'static> {
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut col = 0usize;
    for span in line.spans {
        let mut kept = String::new();
        for c in span.content.chars() {
            let w = c.width().unwrap_or(0);
            if col + w > width.saturating_sub(1) && width > 1 {
                break;
            }
            col += w;
            kept.push(c);
        }
        if !kept.is_empty() {
            out.push(Span::styled(kept, span.style));
        }
        if col > width.saturating_sub(1) {
            break;
        }
    }
    if width > 0 {
        // Append ellipsis on the last span when truncation happened.
        let total: usize = out.iter().map(|s| text_width(&s.content)).sum();
        if total >= width
            && width >= 1
            && let Some(last) = out.last_mut()
        {
            let mut t = last.content.to_string();
            t.pop();
            t.push('…');
            last.content = t.into();
        }
    }
    Line::from(out)
}

/// Frame content rows in a rounded box drawn from border glyphs
/// (`╭─╮ │ ╰─╯`) — used for diff blocks and the permission command box.
/// `width` is the outer box width; rows are padded to fill it.
pub fn framed_lines(
    rows: Vec<Line<'static>>,
    width: usize,
    border_style: Style,
    row_bg: Style,
) -> Vec<Line<'static>> {
    let width = width.max(4);
    let inner = width.saturating_sub(2);
    let mut out: Vec<Line<'static>> = Vec::with_capacity(rows.len() + 2);
    out.push(Line::from(Span::styled(
        format!("╭{}╮", "─".repeat(width - 2)),
        border_style,
    )));
    for row in rows {
        let mut spans: Vec<Span<'static>> = vec![Span::styled("│ ", border_style)];
        spans.extend(row.spans);
        let mut line = Line::from(spans);
        line = pad_line(line, width - 1, row_bg);
        line.spans.push(Span::styled("│", border_style));
        let _ = inner;
        out.push(line);
    }
    out.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(width - 2)),
        border_style,
    )));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_covers_every_char_once() {
        let spans = gradient("NEXUS", &WORDMARK_STOPS);
        assert_eq!(spans.len(), 5);
        let joined: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(joined, "NEXUS");
    }

    #[test]
    fn meter_fills_proportionally() {
        let t = Theme {
            violet: Color::Rgb(1, 2, 3),
            cyan: Color::Rgb(4, 5, 6),
            mint: Color::Rgb(7, 8, 9),
            ..crate::tui::theme::NIGHT
        };
        let spans = meter(&t, "#", "-", 0.31, 10);
        assert_eq!(spans.len(), 10);
        let full = spans.iter().filter(|s| s.content.as_ref() == "#").count();
        assert_eq!(full, 3);
    }

    #[test]
    fn wrap_breaks_at_spaces() {
        let style = Style::new();
        let lines = wrap_plain("one two three four", style, 7);
        assert!(lines.len() >= 3);
        for line in &lines {
            let w: usize = line.spans.iter().map(|s| text_width(&s.content)).sum();
            assert!(w <= 7, "line {line:?} too wide");
        }
    }
}
