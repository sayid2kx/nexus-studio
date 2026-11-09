//! Tool output sanitization.
//!
//! Project files and command output from tools are formatted for the MODEL
//! (context, scaffolding markers like `--- stdout ---`). This module holds the
//! one terminal-facing helper the browser backend still needs: stripping ANSI
//! escapes before a payload is committed to a transcript or replayed to a
//! model. The historical preview/rendering helpers were terminal-only and were
//! removed with the terminal UI.

use once_cell::sync::Lazy;
use regex::Regex;

/// Strip OSC sequences: `\u001B\][^\u0007\u001B]*(?:\u0007|\u001B\\)`.
static OSC_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap());
/// Strip CSI escapes (colors, cursor…): `\u001B\[[0-9;]*[A-Za-z]`.
static CSI_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").unwrap());

/// Strip ANSI escapes, OSC sequences, and stray C0 control characters
/// (everything except \n). Tools do not always honor `FORCE_COLOR=0`, and
/// escape fragments wrap terribly in a rendered transcript.
///
/// Fast path: plain output without ESC/CR/C0 bytes is returned untouched
/// through a borrowed scan, so the common case costs one byte pass and no
/// allocation.
pub fn sanitize_tool_bytes(text: &str) -> String {
    let bytes = text.as_bytes();
    let has_esc = bytes.contains(&0x1b);
    let has_controls = bytes
        .iter()
        .any(|b| *b == b'\r' || (*b < 0x20 && *b != b'\n' && *b != b'\t'));

    if !has_esc && !has_controls {
        return text.to_string();
    }

    let intermediate: String;
    let mut current: &str = text;
    if has_esc {
        if bytes.windows(2).any(|w| w == b"\x1b]") {
            let mut s = OSC_RE.replace_all(current, "").into_owned();
            if s.as_bytes().windows(2).any(|w| w == b"\x1b[") {
                s = CSI_RE.replace_all(&s, "").into_owned();
            }
            intermediate = s;
            current = &intermediate;
        } else if bytes.windows(2).any(|w| w == b"\x1b[") {
            intermediate = CSI_RE.replace_all(current, "").into_owned();
            current = &intermediate;
        }
    }

    if current
        .as_bytes()
        .iter()
        .any(|b| *b == b'\r' || (*b < 0x20 && *b != b'\n' && *b != b'\t'))
    {
        let mut out = String::with_capacity(current.len());
        for c in current.chars() {
            let b = c as u32;
            if b == 0x0D || (b < 0x20 && b != 0x0A && b != 0x09) {
                continue;
            }
            out.push(c);
        }
        out
    } else {
        current.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_ansi_colors_and_cursor_codes() {
        assert_eq!(
            sanitize_tool_bytes("\x1b[31mred\x1b[0m \x1b[2Kdone"),
            "red done"
        );
        assert_eq!(sanitize_tool_bytes("\x1b[1;32mok\x1b[m"), "ok");
    }

    #[test]
    fn sanitizes_osc_hyperlinks_but_keeps_real_text() {
        assert_eq!(
            sanitize_tool_bytes("\x1b]8;;https://x.test\x07link\x1b]8;;\x07"),
            "link"
        );
    }

    #[test]
    fn keeps_newlines_and_tabs_and_drops_stray_carriage_returns() {
        assert_eq!(sanitize_tool_bytes("a\r\nb\tc\rd"), "a\nb\tcd");
    }

    #[test]
    fn clean_output_is_returned_verbatim() {
        let plain = "hello\nworld\t42";
        assert_eq!(sanitize_tool_bytes(plain), plain);
    }
}
