//! Tool output sanitization.
//!
//! Project files and command output from tools are formatted for the MODEL
//! (context, scaffolding markers like `--- stdout ---`). This module holds the
//! one terminal-facing helper the browser backend still needs: stripping ANSI
//! escapes before a payload is committed to a transcript or replayed to a
//! model. The historical preview/rendering helpers were terminal-only and were
//! removed with the terminal UI.

/// Strip ANSI escapes, OSC sequences, and stray C0 control characters
/// (everything except `\n` and `\t`). Tools do not always honor
/// `FORCE_COLOR=0`, and escape fragments wrap terribly in a rendered
/// transcript.
///
/// Single pass over the bytes, no regex engines: plain output without
/// ESC/CR/C0 bytes returns through one scan with no allocation beyond the
/// owned result; escape-laden output is copied run-by-run into one output
/// buffer.
///
/// Semantics are locked to the original regex implementation
/// (`\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)` for OSC, `\x1b\[[0-9;]*[A-Za-z]` for
/// CSI, then C0 filtering) by a differential test in this module.
pub fn sanitize_tool_bytes(text: &str) -> String {
    let bytes = text.as_bytes();

    // Fast path: nothing strippable at all.
    if !bytes
        .iter()
        .any(|b| *b == 0x1b || (*b < 0x20 && *b != b'\n' && *b != b'\t'))
    {
        return text.to_string();
    }

    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut copy_from = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let strippable = b == 0x1b || (b < 0x20 && b != b'\n' && b != b'\t');
        if !strippable {
            i += 1;
            continue;
        }
        // Flush the clean run before this byte.
        out.extend_from_slice(&bytes[copy_from..i]);

        if b == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            // CSI: ESC '[' params [0-9;]* final [A-Za-z]. Without a final
            // letter the regex does not match: drop only the ESC (C0 filter)
            // and keep scanning after it.
            let mut j = i + 2;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b';') {
                j += 1;
            }
            if j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                i = j + 1;
            } else {
                i += 1;
            }
            copy_from = i;
            continue;
        }

        if b == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b']' {
            // OSC: ESC ']' payload terminated by BEL or ESC '\'. An
            // unterminated OSC is left in place by the regex (only the ESC
            // itself is then dropped by the C0 filter).
            let mut j = i + 2;
            let mut end = None;
            while j < bytes.len() {
                match bytes[j] {
                    0x07 => {
                        end = Some(j + 1);
                        break;
                    }
                    0x1b => {
                        if j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                            end = Some(j + 2);
                        }
                        break;
                    }
                    _ => j += 1,
                }
            }
            i = match end {
                Some(end) => end,
                None => i + 1,
            };
            copy_from = i;
            continue;
        }

        // Plain C0/ESC byte: drop it.
        i += 1;
        copy_from = i;
    }
    out.extend_from_slice(&bytes[copy_from..]);

    // Removing ASCII bytes can never invalidate UTF-8; the fallback is
    // defensive only.
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pre-optimization implementation (regex based), kept as the
    /// behavioral oracle: the scanner must match it byte for byte.
    fn reference_sanitize(text: &str) -> String {
        use once_cell::sync::Lazy;
        use regex::Regex;
        static OSC_RE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap());
        static CSI_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").unwrap());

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

    #[test]
    fn matches_the_regex_reference_on_edge_cases() {
        let cases = [
            "",
            "plain",
            "\x1b[31mred\x1b[0m",
            "\x1b[m",
            "\x1b[?25l hidden cursor",
            "\x1b[1;38;5;208mX\x1b[0m",
            "\x1b]0;title\x07body",
            "\x1b]8;;https://x\x1b\\link\x1b]8;;\x1b\\",
            "\x1b]unterminated",
            "\x1b]a\x1b]b\x07rest",
            "\x1b]a\x1b\x07rest",
            "a\rb\u{0}c\x1b",
            "\x1b",
            "\x1b[",
            "\x1b[123",
            "\x1b[12;34",
            "snow ☃ and ☃\r\n\x1b[32m✓ grüen\x1b[0m",
            "\x1b]0;t\x07\x1b[1m\x1b]0;u\x1b\\done",
            "\u{1b}\u{1b}[[[",
            "keep\x7fdel",
        ];
        for case in cases {
            assert_eq!(
                sanitize_tool_bytes(case),
                reference_sanitize(case),
                "diverged on {case:?}"
            );
        }
    }

    #[test]
    fn matches_the_regex_reference_on_generated_inputs() {
        // Deterministic pseudo-random corpus over the alphabet that matters
        // (ESC, bracket, letter, digit, BEL, backslash, controls, UTF-8).
        let alphabet: &[&str] = &[
            "\x1b", "[", "]", "m", "K", "1", ";", "?", "\x07", "\\", "\r", "\n", "\t", "a",
            "Z", "☃", "\u{0}",
        ];
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        for _ in 0..2000 {
            let mut s = String::new();
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let len = (state >> 59) as usize % 12;
            for _ in 0..len {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s.push_str(alphabet[(state >> 59) as usize % alphabet.len()]);
            }
            assert_eq!(
                sanitize_tool_bytes(&s),
                reference_sanitize(&s),
                "diverged on {s:?}"
            );
        }
    }
}
