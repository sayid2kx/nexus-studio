//! Welcome banner (`WelcomeScreen.tsx` header + divider) extended with a
//! SOTA context line: workspace, git branch, model, key state and the
//! auto-loaded project-memory file. The header/divider themselves keep the
//! TS-minimal shape — the extra line sits *below* the divider like a
//! statusline preview, so the original parity tests still describe it.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::borrow::Cow;

use crate::ui::{markdown_view, theme};

pub const DEFAULT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Linear interpolation across the system-blue gradient stops for each glyph
/// (port of `ink-gradient` over the primary→info arc). Shared with the
/// status-bar wordmark so both chrome layers wear the same mark.
pub(crate) fn gradient_spans(text: &str) -> Vec<Span<'static>> {
    let from = theme::colors::PRIMARY; // system blue
    let to = theme::colors::INFO; // cool cyan
    // The two chrome wordmarks are fixed glyphs. Borrow those characters so
    // the cached status-bar spans can be cloned without allocating strings.
    let chars: Vec<Cow<'static, str>> = match text {
        "NEXUS" => vec!["N", "E", "X", "U", "S"]
            .into_iter()
            .map(Cow::Borrowed)
            .collect(),
        "nexus" => vec!["n", "e", "x", "u", "s"]
            .into_iter()
            .map(Cow::Borrowed)
            .collect(),
        _ => text
            .chars()
            .map(|c| Cow::Owned(c.to_string()))
            .collect(),
    };
    if chars.len() < 2 {
        return chars.into_iter().map(|c| Span::styled(c, st(to))).collect();
    }
    let n = chars.len();
    chars
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let t = i as f64 / (n - 1) as f64;
            Span::styled(c, st(lerp(from, to, t)))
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

fn fg(c: Color) -> Style {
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


/// Welcome banner: padded header + divider + the SOTA context line
/// (`❯ workspace · ⚙ model · ⚡ mode · 🔑 key state · 🧠 memory`) + the
/// `marginBottom` blank line. Compact terminals (<60 cols) keep the
/// TS-minimal two-line shape.
pub fn render_welcome(
    model: &str,
    model_id: &str,
    has_api_key: bool,
    mode: &str,
    mode_icon: &str,
    width: usize,
) -> Vec<Line<'static>> {
    let _ = (model, model_id);
    render_welcome_ctx(
        &crate::types::WelcomeInfo {
            model: model.to_string(),
            model_id: String::new(),
            has_api_key,
            mode: mode.to_string(),
            mode_icon: mode_icon.to_string(),
            cwd: None,
            git_branch: None,
            context_file: None,
        },
        width,
    )
}

/// Rich welcome built from the full [`crate::types::WelcomeInfo`].
pub fn render_welcome_ctx(info: &crate::types::WelcomeInfo, width: usize) -> Vec<Line<'static>> {
    let mut out = render_header(DEFAULT_VERSION, width);
    // <Divider color={colors.borderDim} /> — default width max(20, w - 2),
    // inside the paddingX 1 box.
    out.push(Line::from(vec![
        Span::raw(" "), // paddingX = 1
        divider_span(width.saturating_sub(2).max(20)),
    ]));

    // SOTA context line (skipped on ultra-narrow terminals).
    if width >= 60 {
        let mut spans: Vec<Span<'static>> = Vec::with_capacity(12);
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            format!("{} ", theme::symbols::CHEVRON),
            st(theme::colors::PRIMARY).add_modifier(Modifier::BOLD),
        ));
        // `cwd` · `git:branch` · `⚡ mode` · `key state` · `🧠 memory`
        let mut segments: Vec<(String, Color, bool)> = Vec::with_capacity(5);
        if let Some(cwd) = &info.cwd {
            segments.push((cwd.clone(), theme::colors::TEXT_DIM, false));
        }
        if let Some(branch) = &info.git_branch {
            segments.push((format!("⎇ {branch}"), theme::colors::TEXT_MUTED, false));
        }
        segments.push((
            format!(
                "{}{}",
                if info.mode_icon.is_empty() {
                    String::new()
                } else {
                    format!("{} ", info.mode_icon)
                },
                info.mode
            ),
            theme::colors::ACCENT,
            true,
        ));
        segments.push((
            if info.has_api_key {
                "🔑 key ready".into()
            } else {
                "🔑 no API key".into()
            },
            if info.has_api_key {
                theme::colors::SUCCESS
            } else {
                theme::colors::ERROR
            },
            false,
        ));
        if let Some(memory) = &info.context_file {
            segments.push((format!("🧠 {memory}"), theme::colors::SECONDARY, false));
        }
        for (i, (text, color, bold)) in segments.into_iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(
                    format!(" {} ", theme::symbols::MIDDOT),
                    fg(theme::colors::TEXT_MUTED),
                ));
            }
            let style = fg(color);
            spans.push(Span::styled(
                text,
                if bold { style.add_modifier(Modifier::BOLD) } else { style },
            ));
        }
        out.push(Line::from(spans));
    }

    out.push(Line::default()); // marginBottom = 1
    out
}
