//! Design system (port of `theme/colors.ts`) mapped to ratatui colors.

use ratatui::style::Color;

const fn hex(h: u32) -> Color {
    Color::Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub fn _force_const(h: u32) -> Color { hex(h) }

pub mod colors {
    use super::hex;
    use ratatui::style::Color;

    // Primary
    pub const PRIMARY: Color = hex(0x00D4AA);
    pub const PRIMARY_BRIGHT: Color = hex(0x00FFD0);

    // Secondary
    pub const SECONDARY: Color = hex(0xA855F7);
    pub const SECONDARY_BRIGHT: Color = hex(0xC084FC);

    // Accent
    pub const ACCENT: Color = hex(0xF59E0B);
    pub const ACCENT_BRIGHT: Color = hex(0xFBBF24);

    // Semantic
    pub const SUCCESS: Color = hex(0x22C55E);
    pub const WARNING: Color = hex(0xF59E0B);
    pub const ERROR: Color = hex(0xEF4444);
    pub const INFO: Color = hex(0x3B82F6);

    // Neutral
    pub const TEXT: Color = hex(0xE2E8F0);
    pub const TEXT_DIM: Color = hex(0x94A3B8);
    pub const TEXT_MUTED: Color = hex(0x64748B);
    pub const BORDER: Color = hex(0x334155);
    pub const BORDER_DIM: Color = hex(0x1E293B);

    // Role colors
    pub const USER: Color = hex(0x38BDF8);
    pub const ASSISTANT: Color = hex(0xA855F7);
    pub const SYSTEM: Color = hex(0x64748B);

    // Code
    pub const CODE_BG: Color = hex(0x0F172A);
    pub const CODE_TEXT: Color = hex(0x7DD3FC);
    pub const CODE_BORDER: Color = hex(0x1E293B);
    pub const CODE_LINE_NUM: Color = hex(0x475569);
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
pub mod token_colors {
    use super::hex;
    use ratatui::style::Color;
    use crate::types::TokenType;

    pub const COMMENT: Color = hex(0x64748B);
    pub const KEYWORD: Color = hex(0xC084FC);
    pub const TYPE: Color = hex(0x5EEAD4);
    pub const BUILTIN: Color = hex(0x5EEAD4);
    pub const STRING: Color = hex(0x86EFAC);
    pub const NUMBER: Color = hex(0xFBBF24);
    pub const FUNCTION: Color = hex(0x60A5FA);
    pub const PROPERTY: Color = hex(0x7DD3FC);
    pub const OPERATOR: Color = hex(0x94A3B8);
    pub const DECORATOR: Color = hex(0xC084FC);
    pub const FLAG: Color = hex(0xFBBF24);
    pub const VARIABLE: Color = hex(0x7DD3FC);
    pub const COMMAND: Color = hex(0x60A5FA);
    pub const DEFAULT: Color = hex(0x7DD3FC);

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
