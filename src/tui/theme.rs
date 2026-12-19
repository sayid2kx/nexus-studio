//! Aurora theme tokens + terminal capability detection.
//!
//! Truecolor when `COLORTERM` advertises it; an indexed-color fallback
//! otherwise (with `bg`/`panel` as `Reset` so the terminal's own
//! background shows through). `NO_COLOR` forces a monochrome theme.

use ratatui::style::Color;

const fn rgb(h: u32) -> Color {
    Color::Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

/// Design tokens shared by every screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: Color,
    pub panel: Color,
    pub line: Color,
    pub text: Color,
    pub mute: Color,
    pub violet: Color,
    pub cyan: Color,
    pub mint: Color,
    pub amber: Color,
    pub rose: Color,
    pub add_bg: Color,
    pub del_bg: Color,
}

/// Truecolor Aurora palette (the design-system source of truth).
pub const AURORA: Theme = Theme {
    bg: rgb(0x07090d),
    panel: rgb(0x0d1117),
    line: rgb(0x1b222c),
    text: rgb(0xdfe4ec),
    mute: rgb(0x7f889b),
    violet: rgb(0xa78bfa),
    cyan: rgb(0x5ee0ff),
    mint: rgb(0x5ff0b5),
    amber: rgb(0xffc66b),
    rose: rgb(0xff7a8a),
    add_bg: rgb(0x0e2a22),
    del_bg: rgb(0x2f1219),
};

/// 256-color fallback: same hues, quantized; surfaces stay `Reset`.
pub const AURORA_256: Theme = Theme {
    bg: Color::Reset,
    panel: Color::Reset,
    line: Color::Indexed(59),
    text: Color::Indexed(255),
    mute: Color::Indexed(245),
    violet: Color::Indexed(141),
    cyan: Color::Indexed(87),
    mint: Color::Indexed(85),
    amber: Color::Indexed(221),
    rose: Color::Indexed(210),
    add_bg: Color::Indexed(235),
    del_bg: Color::Indexed(235),
};

/// `NO_COLOR` theme: everything inherits the terminal.
pub const MONO: Theme = Theme {
    bg: Color::Reset,
    panel: Color::Reset,
    line: Color::Reset,
    text: Color::Reset,
    mute: Color::DarkGray,
    violet: Color::Reset,
    cyan: Color::Reset,
    mint: Color::Reset,
    amber: Color::Reset,
    rose: Color::Reset,
    add_bg: Color::Reset,
    del_bg: Color::Reset,
};

/// Pick the theme the current terminal can actually show.
pub fn theme_for_env() -> Theme {
    if std::env::var_os("NO_COLOR").is_some() {
        return MONO;
    }
    match std::env::var("COLORTERM") {
        Ok(v) if v == "truecolor" || v == "24bit" => AURORA,
        _ => AURORA_256,
    }
}

/// Glyph set with an ASCII fallback for terminals without the fonts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyphs {
    pub hex: &'static str,
    pub branch: &'static str,
    pub folder: &'static str,
    pub shield: &'static str,
    pub check: &'static str,
    pub cross: &'static str,
    pub circle: &'static str,
    pub dot: &'static str,
    pub cursor: &'static str,
    pub bar: &'static str,
    pub meter_full: &'static str,
    pub meter_empty: &'static str,
    pub waiting: &'static str,
    pub modified: &'static str,
    pub spinners: [&'static str; 10],
}

pub const GLYPHS_UNICODE: Glyphs = Glyphs {
    hex: "⬡",
    branch: "⎇",
    folder: "▢",
    shield: "⛨",
    check: "✓",
    cross: "✕",
    circle: "○",
    dot: "●",
    cursor: "▌",
    bar: "┃",
    meter_full: "▰",
    meter_empty: "▱",
    waiting: "⁚",
    modified: "~",
    spinners: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"],
};

pub const GLYPHS_ASCII: Glyphs = Glyphs {
    hex: "*",
    branch: "b",
    folder: "o",
    shield: "S",
    check: "+",
    cross: "x",
    circle: "o",
    dot: "*",
    cursor: "|",
    bar: "|",
    meter_full: "#",
    meter_empty: "-",
    waiting: ":",
    modified: "~",
    spinners: ["|", "/", "-", "\\", "|", "/", "-", "\\", "|", "/"],
};

/// Unicode glyphs when the locale is UTF-8 (and `NO_COLOR` is unset —
/// monochrome terminals keep the readable set), ASCII otherwise.
pub fn glyphs_for_env() -> Glyphs {
    if std::env::var_os("NO_COLOR").is_some() {
        return GLYPHS_UNICODE;
    }
    for var in ["LC_ALL", "LC_CTYPE", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            let v = v.to_ascii_uppercase();
            if v.contains("UTF-8") || v.contains("UTF8") {
                return GLYPHS_UNICODE;
            }
            return GLYPHS_ASCII;
        }
    }
    GLYPHS_UNICODE
}

impl Glyphs {
    pub fn spinner(&self, frame: usize) -> &'static str {
        self.spinners[frame % self.spinners.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_rgb_values_match_the_design_tokens() {
        assert_eq!(AURORA.bg, rgb(0x07090d));
        assert_eq!(AURORA.violet, rgb(0xa78bfa));
        assert_eq!(AURORA.del_bg, rgb(0x2f1219));
    }

    #[test]
    fn indexed_fallback_keeps_surfaces_reset() {
        assert_eq!(AURORA_256.bg, Color::Reset);
        assert_eq!(AURORA_256.panel, Color::Reset);
        assert_eq!(AURORA_256.violet, Color::Indexed(141));
    }
}
