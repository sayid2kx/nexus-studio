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

/// Replacement text for scrubbed secret values.
pub const REDACTED: &str = "[REDACTED]";

/// Scrub credential-shaped material out of tool output/outputs before they
/// reach the model or the transcript (`Error: …`, logs, `cat .env`, …).
///
/// Tool results are the studio's largest exfiltration surface: a model (or a
/// saved session, or an exported transcript) should never carry a live API
/// key just because a command printed one. Patterns are deliberately narrow
/// and precompiled:
///
/// - PEM private-key blocks,
/// - vendor token shapes (`sk-…`, `sk-ant-…`, `AIza…`, `ghp_…`/`github_pat_…`,
///   AWS access-key ids, JWTs),
/// - `Bearer …` credentials,
/// - `key = value` / `"key": "value"` assignments for well-known secret
///   names (`api_key`, `password`, `client_secret`, …) with a value of at
///   least 8 chars — so `token_count = 12345678` and prose like
///   "the password expired" pass through untouched.
///
/// The function is idempotent and fast-paths text with no secret-shaped
/// substring. It is a seatbelt, not a vault: custom formats it does not
/// recognize still pass (the permission gate remains the primary control).
pub fn redact_secrets(text: &str) -> String {
    if !looks_secret_bearing(text) {
        return text.to_string();
    }
    use once_cell::sync::Lazy;
    use regex::Regex;

    static PEM_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----")
            .expect("PEM_RE is valid")
    });
    static TOKEN_RES: Lazy<Vec<Regex>> = Lazy::new(|| {
        [
            r"sk-ant-[A-Za-z0-9_-]{16,}",
            r"\bsk-[A-Za-z0-9_-]{16,}",
            r"\bAIza[A-Za-z0-9_-]{20,}",
            r"\bgh[pousr]_[A-Za-z0-9]{20,}",
            r"\bgithub_pat_[A-Za-z0-9_]{20,}",
            r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
            r"\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\b",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("token regex is valid"))
        .collect()
    });
    static BEARER_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}").expect("BEARER_RE"));
    static ASSIGNMENT_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r#"(?i)(api[_-]?key|access[_-]?token|auth[_-]?token|refresh[_-]?token|client[_-]?secret|secret[_-]?key|password|passwd)\b(\s*["']?\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;]+)"#,
        )
        .expect("ASSIGNMENT_RE is valid")
    });

    let mut out: String = PEM_RE.replace_all(text, "[REDACTED PRIVATE KEY]").into_owned();
    for re in TOKEN_RES.iter() {
        out = re.replace_all(&out, REDACTED).into_owned();
    }
    out = BEARER_RE.replace_all(&out, "Bearer [REDACTED]").into_owned();
    out = ASSIGNMENT_RE
        .replace_all(&out, |caps: &regex::Captures<'_>| {
            let key = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let sep = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let raw = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let (quote, inner) = if let Some(stripped) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                ("\"", stripped)
            } else if let Some(stripped) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
                ("'", stripped)
            } else {
                ("", raw)
            };
            if inner.len() < 8 || inner == REDACTED {
                caps[0].to_string()
            } else if quote.is_empty() {
                format!("{key}{sep}{REDACTED}")
            } else {
                format!("{key}{sep}{quote}{REDACTED}{quote}")
            }
        })
        .into_owned();
    out
}

/// Cheap substring pre-check so clean tool output pays one scan, not nine
/// regex passes.
fn looks_secret_bearing(text: &str) -> bool {
    const NEEDLES: &[&str] = &[
        "sk-", "AIza", "ghp_", "gho_", "github_pat_", "AKIA", "ASIA", "eyJ", "BEGIN",
        "earer", "api_key", "api-key", "apikey", "password", "passwd", "secret", "token",
    ];
    NEEDLES.iter().any(|n| text.contains(n))
        || text.to_ascii_lowercase().contains("bearer")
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

    #[test]
    fn redacts_vendor_token_shapes() {
        let cases = [
            "key sk-ant-api03-abcdefghij1234567890 end",
            "OPENAI=sk-proj1234567890abcdefghij done",
            "GEMINI_API_KEY=AIzaSyD1234567890abcdefghijklmnop",
            "token ghp_1234567890abcdefghij1234 leaked",
            "aws AKIAIOSFODNN7EXAMPLE here",
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.signaturepart123",
            "Authorization: Bearer abcdef1234567890xyz",
        ];
        for case in cases {
            let out = redact_secrets(case);
            assert!(out.contains(REDACTED), "not redacted: {case:?} -> {out:?}");
            assert!(!out.contains("1234567890abcdefgh"), "secret survived: {out:?}");
        }
    }

    #[test]
    fn redacts_key_value_assignments_but_keeps_benign_text() {
        assert_eq!(
            redact_secrets("password: \"hunter2hunter\" ok"),
            "password: \"[REDACTED]\" ok"
        );
        assert_eq!(
            redact_secrets(r#"{"api_key": "supersecretvalue"}"#),
            r#"{"api_key": "[REDACTED]"}"#
        );
        assert_eq!(
            redact_secrets("client_secret = whirlwind99bottles"),
            "client_secret = [REDACTED]"
        );
        // Benign near-misses must pass through byte-identical.
        for benign in [
            "token_count = 12345678",
            "the password expired yesterday",
            "Bearer bonds are financial instruments",
            "secret santa gift ideas for the team",
            "apiary bees and token economies explained",
        ] {
            assert_eq!(redact_secrets(benign), benign, "false positive: {benign:?}");
        }
    }

    #[test]
    fn redacts_pem_private_key_blocks() {
        let text = "before\n-----BEGIN PRIVATE KEY-----\nMIIEvgIBADANBg==\ns3cr3t\n-----END PRIVATE KEY-----\nafter";
        let out = redact_secrets(text);
        assert!(out.contains("[REDACTED PRIVATE KEY]"), "{out:?}");
        assert!(out.contains("before") && out.contains("after"), "{out:?}");
        assert!(!out.contains("s3cr3t"), "{out:?}");
    }

    #[test]
    fn redaction_is_idempotent_and_fast_on_clean_text() {
        let once = redact_secrets("api_key=supersecretvalue and sk-1234567890abcdefghij");
        assert_eq!(redact_secrets(&once), once);
        let clean = "ordinary build output\nwarning: unused variable\n".repeat(64);
        assert_eq!(redact_secrets(&clean), clean);
    }
}
