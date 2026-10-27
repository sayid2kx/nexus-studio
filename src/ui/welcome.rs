//! Minimal welcome banner (port of `WelcomeScreen.tsx`: Header + Divider only).
//!
//! INVARIANT (TS AGENTS.md): keep it minimal — no command lists, no
//! model/API-key blocks. The TS `WelcomeScreen` receives model/mode props but
//! renders only `<Header version />` + `<Divider />`; the ports must mirror
//! that (unused parameters kept for the locked signature).

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::ui::{markdown_view, theme};

pub const DEFAULT_VERSION: &str = "0.1.0";

/// Linear interpolation across the frost gradient stops for each glyph
/// (port of `ink-gradient` over the primary→info arc). Shared with the
/// status-bar wordmark so both chrome layers wear the same mark.
pub(crate) fn gradient_spans(text: &str) -> Vec<Span<'static>> {
    let from = theme::colors::PRIMARY; // frost teal
    let to = theme::colors::INFO; // frost blue
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 2 {
        return chars.into_iter().map(|c| Span::styled(c.to_string(), st(to))).collect();
    }
    let n = chars.len();
    chars
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let t = i as f64 / (n - 1) as f64;
            Span::styled(c.to_string(), st(lerp(from, to, t)))
        })
        .collect()
}

fn lerp(a: Color, b: Color, t: f64) -> Color {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (a, b) else {
        return if t < 0.5 { a } else { b };
    };
    let mix = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
}

fn st(c: Color) -> Style {
    Style::new().fg(c)
}

/// Header row: `◆ NEXUS` with the gradientPrimary colors, the tagline on
/// wide terminals, and the dimmed version pinned to the right edge
/// (`justifyContent: space-between`).
pub fn render_header(version: &str, width: usize) -> Vec<Line<'static>> {
    let is_compact = width < 60;

    let mut left: Vec<Span<'static>> = vec![Span::styled(
        format!("{} ", theme::symbols::DIAMOND),
        st(theme::colors::PRIMARY).add_modifier(Modifier::BOLD),
    )];
    left.extend(
        gradient_spans("NEXUS")
            .into_iter()
            .map(|mut s| {
                s.style = s.style.add_modifier(ratatui::style::Modifier::BOLD);
                s
            }),
    );
    if !is_compact {
        left.push(Span::styled(
            format!(" {} AI Coding Assistant", theme::symbols::MIDDOT),
            st(theme::colors::TEXT_DIM),
        ));
    }
    let left_w: usize = left.iter().map(|s| markdown_view::str_width(&s.content)).sum();

    let right = Span::styled(
        format!("v{version}"),
        st(theme::colors::TEXT_MUTED).add_modifier(Modifier::DIM),
    );
    let right_w = markdown_view::str_width(&right.content);

    // WelcomeScreen column box: paddingX 1 → content band of width - 2.
    let content_w = width.saturating_sub(2).max(1);
    let filler = content_w.saturating_sub(left_w + right_w).max(1);

    let mut spans: Vec<Span<'static>> = Vec::with_capacity(left.len() + 3);
    spans.push(Span::raw(" ")); // paddingX = 1
    spans.extend(left);
    spans.push(Span::raw(" ".repeat(filler)));
    spans.push(right);
    vec![Line::from(spans)]
}

/// One divider segment of `width` dashes in the dim border color
/// (effective width ≥ 10, per Divider.tsx).
pub fn divider_span(width: usize) -> Span<'static> {
    Span::styled(
        theme::symbols::DASH.repeat(width.max(10)),
        st(theme::colors::BORDER_DIM),
    )
}

/// Single `─` divider line (`Divider` without a title).
pub fn divider_line(width: usize) -> Line<'static> {
    Line::from(divider_span(width))
}

/// Divider component (no title): `─` × width, dim border color.
pub fn render_divider(width: usize) -> Vec<Line<'static>> {
    vec![divider_line(width)]
}


/// Welcome banner: padded header + divider + the `marginBottom` blank line
/// — exactly what the TS WelcomeScreen renders.
pub fn render_welcome(
    model: &str,
    model_id: &str,
    has_api_key: bool,
    mode: &str,
    mode_icon: &str,
    width: usize,
) -> Vec<Line<'static>> {
    // TS WelcomeScreen destructures only `version`; the rest is unused there.
    let _ = (model, model_id, has_api_key, mode, mode_icon);

    let mut out = render_header(DEFAULT_VERSION, width);
    // <Divider color={colors.borderDim} /> — default width max(20, w - 2),
    // inside the paddingX 1 box.
    out.push(Line::from(vec![
        Span::raw(" "), // paddingX = 1
        divider_span(width.saturating_sub(2).max(20)),
    ]));
    out.push(Line::default()); // marginBottom = 1
    out
}
