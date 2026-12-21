//! Porcelain Workbench tokens + terminal capability detection.
//!
//! Truecolor when `COLORTERM` advertises it; indexed dark surfaces and
//! quantized accents otherwise. `NO_COLOR` forces a monochrome theme.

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

/// Truecolor dark palette (the design-system source of truth).
pub const AURORA: Theme = Theme {
    bg: rgb(0x171611),
    panel: rgb(0x211f1a),
    line: rgb(0x49463e),
    text: rgb(0xf1eee7),
    mute: rgb(0xaaa69b),
    violet: rgb(0xf05216),
    cyan: rgb(0x8caaff),
    mint: rgb(0x68d6a0),
    amber: rgb(0xff8958),
    rose: rgb(0xe77b76),
    add_bg: rgb(0x183428),
    del_bg: rgb(0x3b201b),
};

/// 256-color fallback with the same warm dark surfaces and accent hues.
pub const AURORA_256: Theme = Theme {
    bg: Color::Indexed(234),
    panel: Color::Indexed(235),
    line: Color::Indexed(240),
    text: Color::Indexed(255),
    mute: Color::Indexed(248),
    violet: Color::Indexed(202),
    cyan: Color::Indexed(111),
    mint: Color::Indexed(78),
    amber: Color::Indexed(209),
    rose: Color::Indexed(203),
    add_bg: Color::Indexed(22),
    del_bg: Color::Indexed(52),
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
        assert_eq!(AURORA.bg, rgb(0x171611));
        assert_eq!(AURORA.violet, rgb(0xf05216));
        assert_eq!(AURORA.del_bg, rgb(0x3b201b));
    }

    #[test]
    fn indexed_fallback_uses_dark_surfaces() {
        assert_eq!(AURORA_256.bg, Color::Indexed(234));
        assert_eq!(AURORA_256.panel, Color::Indexed(235));
        assert_eq!(AURORA_256.violet, Color::Indexed(202));
    }
}
