//! Design system ("Cupertino night" visual language). A graphite field,
//! crisp system blue and restrained violet/yellow accents give the terminal
//! UI a calm, premium hierarchy while keeping semantic states easy to scan.

use ratatui::style::Color;

const fn hex(h: u32) -> Color {
    Color::Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub fn _force_const(h: u32) -> Color { hex(h) }

pub mod colors {
    use super::hex;
    use ratatui::style::Color;

    // Primary — system blue (interactive elements, headers, selects).
    pub const PRIMARY: Color = hex(0x0A84FF);
    pub const PRIMARY_BRIGHT: Color = hex(0x64D2FF);
    pub const SELECTION_BG: Color = hex(0x17263A);

    // Secondary — soft violet (assistant identity, secondary accents).
    pub const SECONDARY: Color = hex(0xBF9BFF);
    pub const SECONDARY_BRIGHT: Color = hex(0xDDC8FF);

    // Accent — warm yellow (keys, hints, timestamps).
    pub const ACCENT: Color = hex(0xFFD60A);
    pub const ACCENT_BRIGHT: Color = hex(0xFFE780);

    // Semantic — familiar green / yellow / red status cues.
    pub const SUCCESS: Color = hex(0x30D158);
    pub const WARNING: Color = hex(0xFFD60A);
    pub const ERROR: Color = hex(0xFF453A);
    pub const INFO: Color = hex(0x64D2FF);

    // Neutral — high-contrast graphite and cool silver.
    pub const TEXT: Color = hex(0xF5F5F7);
    pub const TEXT_DIM: Color = hex(0xA1A1AA);
    pub const TEXT_MUTED: Color = hex(0x71717A);
    pub const BORDER: Color = hex(0x3F3F46);
    pub const BORDER_DIM: Color = hex(0x27272A);

    // Role colors
    pub const USER: Color = hex(0x64D2FF);
    pub const ASSISTANT: Color = hex(0xBF9BFF);
    pub const SYSTEM: Color = hex(0x71717A);

    // Code — quiet graphite panel with cool blue text.
    pub const CODE_BG: Color = hex(0x111318);
    pub const CODE_TEXT: Color = hex(0xC5D9FF);
    pub const CODE_BORDER: Color = hex(0x27272A);
    pub const CODE_LINE_NUM: Color = hex(0x666B75);
}

/// Unicode symbols & box drawing (port verbatim).
pub mod symbols {
    pub const DIAMOND: &str = "◆";
    pub const DIAMOND_SMALL: &str = "◇";
    pub const CIRCLE: &str = "●";
    pub const CIRCLE_SMALL: &str = "○";
    pub const SQUARE: &str = "■";
    pub const SQUARE_SMALL: &str = "□";
    pub const TRIANGLE: &str = "▸";
    pub const ARROW: &str = "▸";
    pub const ARROW_R: &str = "→";
    pub const ARROW_D: &str = "↓";
    pub const CHECK: &str = "✓";
    pub const CROSS: &str = "✗";
    pub const STAR: &str = "★";
    pub const LIGHTNING: &str = "⚡";
    pub const GEAR: &str = "⚙";
    pub const SPARKLE: &str = "✦";
    pub const BULLET: &str = "●";
    pub const BULLET_SM: &str = "•";
    /// Fine mid-weight meta separator (premium texture between chips).
    pub const MIDDOT: &str = "·";
    /// Terminal prompt chevron — the input's identity mark.
    pub const CHEVRON: &str = "❯";
    /// Attachment chip mark (draft @refs & message chips).
    pub const PAPERCLIP: &str = "📎";
    /// Thinking-time chip (real model reasoning time, header & footer).
    pub const HOURGLASS: &str = "⏳";
    /// Thin left rail (selected rows, alerts).
    pub const RAIL: &str = "▎";
    pub const PIPE: &str = "│";
    pub const DASH: &str = "─";
    pub const ELLIPSIS: &str = "…";
    pub const DOT3: &str = "···";
    pub const BOX_TL: &str = "╭";
    pub const BOX_TR: &str = "╮";
    pub const BOX_BL: &str = "╰";
    pub const BOX_BR: &str = "╯";
    pub const BOX_H: &str = "─";
    pub const BOX_V: &str = "│";
}

/// Syntax token → color mapping (matches utils/syntax-highlight.ts tokenStyles).
/// The source palette is retuned here to sit inside the graphite/blue UI.
pub mod token_colors {
    use super::hex;
    use ratatui::style::Color;
    use crate::types::TokenType;

    pub const COMMENT: Color = hex(0x71717A);
    pub const KEYWORD: Color = hex(0xBF9BFF);
    pub const TYPE: Color = hex(0x64D2FF);
    pub const BUILTIN: Color = hex(0x64D2FF);
    pub const STRING: Color = hex(0x30D158);
    pub const NUMBER: Color = hex(0xFFD60A);
    pub const FUNCTION: Color = hex(0x0A84FF);
    pub const PROPERTY: Color = hex(0xA5D5FF);
    pub const OPERATOR: Color = hex(0xA1A1AA);
    pub const DECORATOR: Color = hex(0xDDC8FF);
    pub const FLAG: Color = hex(0xFFD60A);
    pub const VARIABLE: Color = hex(0xA5D5FF);
    pub const COMMAND: Color = hex(0x0A84FF);
    pub const DEFAULT: Color = hex(0xC5D9FF);

    pub fn of(t: TokenType) -> Color {
        match t {
            TokenType::Comment => COMMENT,
            TokenType::Keyword => KEYWORD,
            TokenType::Type | TokenType::Builtin => TYPE,
            TokenType::String => STRING,
            TokenType::Number => NUMBER,
            TokenType::Function | TokenType::Command => FUNCTION,
            TokenType::Property | TokenType::Variable => PROPERTY,
            TokenType::Operator => OPERATOR,
            TokenType::Decorator => DECORATOR,
            TokenType::Flag => FLAG,
            TokenType::Default => DEFAULT,
        }
    }
}

/// Describe an amount of milliseconds as `840ms` / `12.4s` (port of
/// `components/Duration.tsx`: `<1000ms → "{ms}ms"`, otherwise one decimal
/// in float-divided seconds — TS-exact math, no integer division).
pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

#[cfg(test)]
mod duration_tests {
    use super::format_duration;

    #[test]
    fn ports_duration_tsx_examples() {
        assert_eq!(format_duration(840), "840ms");
        assert_eq!(format_duration(12_400), "12.4s");
        assert_eq!(format_duration(1500), "1.5s");
        assert_eq!(format_duration(61_000), "61.0s");
        assert_eq!(format_duration(0), "0ms");
    }
}
