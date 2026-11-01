//! Statusline — the restrained "Cupertino night" bottom rail.
//!
//! One calm, information-dense line: `◆ nexus` wordmark, model id, active
//! harness mode chip, token count, all separated by fine middots:
//! - model segment hidden on ultra-narrow terminals (`width < 55`),
//! - mode chip always rendered when a mode is active (invariant #3,
//!   colorized by mode, no `mode:` label — the chip color IS the label),
//! - tokens only shown when `tokenCount > 0 && width >= 80`.
//! - leading `paddingX={1}` padding and a dim divider above.

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use once_cell::sync::Lazy;

use crate::types::{GeminiModel, TaskMode};
use crate::ui::theme::{colors, symbols};

/// Parse a `rrggbb` / `#rrggbb` hex color into a ratatui Rgb color.
pub fn parse_hex_color(hex: &str) -> Option<Color> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Color::Rgb(r, g, b))
}

/// Port of `StatusBar.tsx` `formatTokens`:
/// `>=1M` → `12.3M`, `>=1k` → `4.2k`, else the raw number.
pub fn format_tokens(n: i64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Mode display name (port of `modeConfig.name` from system-prompts.ts).
pub fn mode_display_name(mode: TaskMode) -> &'static str {
    match mode {
        TaskMode::Code => "Coding",
        TaskMode::Architect => "Architect",
        TaskMode::Debug => "Debugger",
        TaskMode::General => "General",
        TaskMode::Creative => "Creative",
    }
}

/// Mode icon (port of `modeConfig.icon`).
pub fn mode_icon(mode: TaskMode) -> &'static str {
    match mode {
        TaskMode::Code => "⚡",
        TaskMode::Architect => "🏗️",
        TaskMode::Debug => "🐛",
        TaskMode::General => "💬",
        TaskMode::Creative => "🎨",
    }
}

/// Mode chip colors use the UI palette directly so the 20 Hz status rail
/// never reparses hex strings while painting. Config data stays TS-verbatim
/// in `config::modes`.
pub fn mode_color(mode: TaskMode) -> Color {
    match mode {
        TaskMode::Code => colors::PRIMARY,
        TaskMode::Architect => colors::SECONDARY,
        TaskMode::Debug => colors::ERROR,
        TaskMode::General => colors::INFO,
        TaskMode::Creative => Color::Rgb(242, 163, 197),
    }
}

const fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

const fn fg_bold(c: Color) -> Style {
    Style::new().fg(c).add_modifier(ratatui::style::Modifier::BOLD)
}

static STATUS_WORDMARK: Lazy<Vec<Span<'static>>> = Lazy::new(|| {
    crate::ui::welcome::gradient_spans("nexus")
        .into_iter()
        .map(|mut span| {
            span.style = span.style.add_modifier(ratatui::style::Modifier::BOLD);
            span
        })
        .collect()
});

/// Respansive bottom row: `◆ nexus` wordmark, model id w/ token count,
/// active harness mode chip `mode: ⚡ Coding` (never hidden on `width >= 55`).
pub fn render_status_bar(
    model: GeminiModel,
    token_count: i64,
    mode: TaskMode,
    mode_icon: &str,
    width: usize,
) -> Line<'static> {
    Line::from(render_status_bar_spans(model, token_count, mode, mode_icon, width))
}

/// Full bottom block (divider row + status row) matching the TS column layout
/// (`<Divider />` above the padded status line). Extra convenience for the
/// app integrating the dynamic zone.
pub fn render_status_bar_block(
    model: GeminiModel,
    token_count: i64,
    mode: TaskMode,
    mode_icon: &str,
    width: usize,
) -> Vec<Line<'static>> {
    // Divider.tsx: effectiveWidth = max(10, max(20, terminalWidth - 2)).
    let divider = symbols::DASH.repeat(20usize.max(width.saturating_sub(2)).max(10));
    vec![
        Line::from(Span::styled(divider, fg(colors::BORDER_DIM))),
        render_status_bar(model, token_count, mode, mode_icon, width),
    ]
}

/// Context-pressure color for a usage percentage: yellow past the 80%
/// warning line and red past 92% (approaching auto-compact).
pub fn context_color(pct: i64) -> Color {
    if pct >= 92 {
        colors::ERROR
    } else if pct >= 80 {
        colors::WARNING
    } else {
        colors::ACCENT_BRIGHT
    }
}

/// The bottom rail: `◆ nexus · ⚙ model · ⚡ Coding · ✦ 5.2k used · 1.0M free`
/// (mode chip never hidden ≥55, context readout only from 80 columns).
/// Context-window readout: what the session already occupies out of the
/// 1M-token model window and the still-free headroom, pressure-colored
/// (blue → yellow ≥80% → red ≥92%).
pub fn render_status_bar_spans(
    model: GeminiModel,
    token_count: i64,
    mode: TaskMode,
    mode_icon: &str,
    width: usize,
) -> Vec<Span<'static>> {
    let is_ultra_narrow = width < 55;
    let show_tokens = width >= 80;

    let mut spans: Vec<Span<'static>> = Vec::with_capacity(12);

    // paddingX={1} — the gradient `nexus` wordmark, same mark as the header.
    spans.push(Span::raw(" "));
    spans.push(Span::styled(
        format!("{} ", symbols::DIAMOND),
        fg_bold(colors::PRIMARY),
    ));
    spans.extend(STATUS_WORDMARK.iter().cloned());

    if !is_ultra_narrow {
        spans.push(Span::styled(
            format!(" {} ", symbols::MIDDOT),
            fg(colors::TEXT_MUTED),
        ));
        spans.push(Span::styled(
            format!("{} {}", symbols::GEAR, model.as_str()),
            fg(colors::TEXT_DIM),
        ));
    }

    // Mode chip: colorized, always shown when a mode is active (≥55).
    spans.push(Span::styled(
        format!(" {} ", symbols::MIDDOT),
        fg(colors::TEXT_MUTED),
    ));
    spans.push(Span::styled(
        format!(
            "{}{}",
            if mode_icon.is_empty() {
                mode_icon.to_string()
            } else {
                format!("{mode_icon} ")
            },
            mode_display_name(mode),
        ),
        fg_bold(mode_color(mode)),
    ));

    if token_count > 0 && show_tokens {
        let pct = crate::chat::context_usage_pct(token_count);
        let free = (crate::chat::CONTEXT_WINDOW_TOKENS - token_count).max(0);
        spans.push(Span::styled(
            format!(" {} ", symbols::MIDDOT),
            fg(colors::TEXT_MUTED),
        ));
        spans.push(Span::styled(
            format!(
                "{} {} used · {} free",
                symbols::SPARKLE,
                format_tokens(token_count),
                format_tokens(free),
            ),
            fg(context_color(pct)),
        ));
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::GeminiModel;

    fn spans_text(line: &Line<'static>) -> String {
        line.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    }

    #[test]
    fn parse_hex_color_roundtrip() {
        assert_eq!(parse_hex_color("#A855F7"), Some(Color::Rgb(0xA8, 0x55, 0xF7)));
        assert_eq!(parse_hex_color("00d4aa"), Some(Color::Rgb(0x00, 0xD4, 0xAA)));
        assert_eq!(parse_hex_color("zzz"), None);
    }

    #[test]
    fn format_tokens_matches_ts() {
        assert_eq!(format_tokens(42), "42");
        assert_eq!(format_tokens(1_000), "1.0k");
        assert_eq!(format_tokens(1_234_567), "1.2M");
        assert_eq!(format_tokens(999), "999");
    }

    #[test]
    fn shows_wordmark_model_mode_at_standard_width() {
        let line = render_status_bar(GeminiModel::FlashLiteLatest, 0, TaskMode::Code, "⚡", 80);
        let text = spans_text(&line);
        assert!(text.contains("◆ nexus"));
        assert!(text.contains("⚙ gemini-flash-lite-latest"));
        assert!(text.contains("⚡ Coding"));
        // Chip color carries the mode; no `mode:` label on the status rail.
        assert!(!text.contains("mode:"));
        // tokenCount == 0 → no token segment
        assert!(!text.contains("ctx"));
    }

    #[test]
    fn ultra_narrow_hides_model_but_keeps_mode() {
        let line = render_status_bar(GeminiModel::FlashLatest, 0, TaskMode::Debug, "🐛", 54);
        let text = spans_text(&line);
        assert!(!text.contains("⚙"));
        assert!(!text.contains("gemini-flash-latest"));
        assert!(text.contains("🐛 Debugger"));
    }

    #[test]
    fn tokens_only_from_80_columns() {
        let narrow = render_status_bar(GeminiModel::FlashLiteLatest, 5_200, TaskMode::Code, "⚡", 60);
        assert!(!spans_text(&narrow).contains("used"));
        let wide = render_status_bar(GeminiModel::FlashLiteLatest, 5_200, TaskMode::Code, "⚡", 80);
        let text = spans_text(&wide);
        // Used + free both spelled out; no percent wording (the pressure
        // color carries the %).
        assert!(text.contains("✦ 5.2k used · 1.0M free"), "{text}");
        assert!(!text.contains("ctx"), "{text}");
    }

    #[test]
    fn context_pressure_changes_color() {
        assert_eq!(context_color(0), colors::ACCENT_BRIGHT);
        assert_eq!(context_color(50), colors::ACCENT_BRIGHT);
        assert_eq!(context_color(85), colors::WARNING);
        assert_eq!(context_color(95), colors::ERROR);
        // Rendered readout switches to the pressure color past the warn line.
        let hot = render_status_bar(GeminiModel::FlashLiteLatest, 900_000, TaskMode::Code, "⚡", 80);
        let text = spans_text(&hot);
        assert!(text.contains("900.0k used · 148.6k free"), "{text}");
        assert!(!text.contains("ctx"), "{text}");
    }

    #[test]
    fn block_includes_divider_row() {
        let block = render_status_bar_block(GeminiModel::FlashLiteLatest, 0, TaskMode::Code, "⚡", 60);
        assert_eq!(block.len(), 2);
        assert!(block[0].spans[0].content.contains('─'));
    }

    #[test]
    fn mode_chip_color_uses_the_ui_palette() {
        assert_eq!(mode_color(TaskMode::Code), parse_hex_color("#0A84FF").unwrap());
        assert_eq!(mode_color(TaskMode::Creative), parse_hex_color("#F2A3C5").unwrap());
    }
}
