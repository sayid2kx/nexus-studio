//! Night-thread tokens + terminal capability detection.
//!
//! Truecolor when `COLORTERM` advertises it; indexed dark surfaces and
//! quantized accents otherwise. `NO_COLOR` forces a monochrome theme.
//! Palette follows the Nexus thread design: deep blue-slate field,
//! periwinkle-blue accent, mint done, amber attention, soft red failure.

use ratatui::style::Color;

const fn rgb(h: u32) -> Color {
    Color::Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

/// Design tokens shared by every screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
///
/// Field names keep their historical roles: `violet` is the thread's
/// periwinkle-blue accent, `cyan` the inline-code/headings blue, `line`
/// the thread rail.
pub const NIGHT: Theme = Theme {
    bg: rgb(0x141d2b),
    panel: rgb(0x1d283a),
    line: rgb(0x34445d),
    text: rgb(0xe8eef6),
    mute: rgb(0x9fb0c6),
    violet: rgb(0xa8bcff),
    cyan: rgb(0xa8bcff),
    mint: rgb(0x86dcab),
    amber: rgb(0xf5c65a),
    rose: rgb(0xff9d8a),
    add_bg: rgb(0x1d3329),
    del_bg: rgb(0x3a2320),
};

/// 256-color fallback with the same blue-slate surfaces and accent hues.
pub const NIGHT_256: Theme = Theme {
    bg: Color::Indexed(234),
    panel: Color::Indexed(236),
    line: Color::Indexed(240),
    text: Color::Indexed(255),
    mute: Color::Indexed(146),
    violet: Color::Indexed(147),
    cyan: Color::Indexed(147),
    mint: Color::Indexed(115),
    amber: Color::Indexed(221),
    rose: Color::Indexed(210),
    add_bg: Color::Indexed(23),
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
        Ok(v) if v == "truecolor" || v == "24bit" => NIGHT,
        _ => NIGHT_256,
    }
}

/// Glyph set with an ASCII fallback for terminals without the fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    hex: "◆",
    branch: "⎇",
    folder: "▢",
    shield: "⛨",
    check: "✓",
    cross: "✗",
    circle: "○",
    dot: "●",
    cursor: "▌",
    bar: "│",
    meter_full: "▰",
    meter_empty: "▱",
    waiting: "▲",
    modified: "~",
    // Half-circle rotation (the thread design's running glyph), padded
    // out to the fixed 10-frame table by repeating the 4-frame cycle.
    spinners: ["◐", "◓", "◑", "◒", "◐", "◓", "◑", "◒", "◐", "◓"],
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
    pub const fn spinner(&self, frame: usize) -> &'static str {
        self.spinners[frame % self.spinners.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_rgb_values_match_the_design_tokens() {
        assert_eq!(NIGHT.bg, rgb(0x141d2b));
        assert_eq!(NIGHT.panel, rgb(0x1d283a));
        assert_eq!(NIGHT.line, rgb(0x34445d));
        assert_eq!(NIGHT.violet, rgb(0xa8bcff));
        assert_eq!(NIGHT.mint, rgb(0x86dcab));
        assert_eq!(NIGHT.amber, rgb(0xf5c65a));
        assert_eq!(NIGHT.rose, rgb(0xff9d8a));
    }

    #[test]
    fn indexed_fallback_uses_dark_surfaces() {
        assert_eq!(NIGHT_256.bg, Color::Indexed(234));
        assert_eq!(NIGHT_256.panel, Color::Indexed(236));
        assert_eq!(NIGHT_256.violet, Color::Indexed(147));
    }

    #[test]
    fn thread_glyphs_match_the_design() {
        assert_eq!(GLYPHS_UNICODE.hex, "◆");
        assert_eq!(GLYPHS_UNICODE.circle, "○");
        assert_eq!(GLYPHS_UNICODE.cross, "✗");
        assert_eq!(GLYPHS_UNICODE.waiting, "▲");
        assert_eq!(&GLYPHS_UNICODE.spinners[..4], &["◐", "◓", "◑", "◒"]);
    }
}
