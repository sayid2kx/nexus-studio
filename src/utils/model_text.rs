//! Model-response text sanitizer (port of `utils/model-text.ts`).
//!
//! The Gemini API occasionally ships NON-MODEL noise inside the text
//! stream — API plumbing notes (also tracked upstream as gemini-cli#15257)
//! that must never reach the transcript, the browser history, or the session
//! store. `sanitize_model_text` removes them at every ingestion point.
//!
//! Returns [`Cow`]: the overwhelmingly common clean chunk is borrowed, so
//! the per-token streaming path does not allocate.

use std::borrow::Cow;

use once_cell::sync::Lazy;
use regex::Regex;

/// Matches the known API warning sentence(s) on their own line(s).
/// Port of `/.*there are non-text parts [^\n]*returning concatenation of all
/// text parts[^\n]*(\r?\n)?/gi`.
static LEAK_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        "(?i).*there are non-text parts [^\n]*returning \
         concatenation of all text parts[^\n]*(?:\r?\n)?",
    )
    .unwrap()
});
/// Sometimes the second sentence arrives on its own line.
/// Port of `/^[^\n]*please refer to the non text parts for a full response
/// from model\.?[^\n]*(\r?\n)?/gim`.
static LEAK_TAIL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        "(?im)^[^\n]*please refer to the non text parts \
         for a full response from model\\.?[^\n]*(?:\r?\n)?",
    )
    .unwrap()
});
/// Blank lines left behind after stripping the warning lines.
static BLANK_RUN: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());
/// Collapse multi-leading/trailing blanks; a single trailing \n survives.
/// Port of `/^\n+|\n{2,}$/g` (string-start/end anchors only).
static EDGE_BLANKS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\n+|\n{2,}$").unwrap());

/// Does the text contain `non-text` / `non text` (ASCII case-insensitive)?
///
/// Dispatches only on `n`/`N` bytes instead of comparing an 8-byte window at
/// every position: prose hits the full comparison a handful of times, not
/// `len` times.
fn contains_non_text_marker(bytes: &[u8]) -> bool {
    const NEEDLE_LEN: usize = 8; // "non-text" / "non text"
    let mut i = 0;
    while i + NEEDLE_LEN <= bytes.len() {
        match bytes[i..].iter().position(|b| *b == b'n' || *b == b'N') {
            Some(rel) => {
                i += rel;
                if i + NEEDLE_LEN > bytes.len() {
                    return false;
                }
                let w = &bytes[i..i + NEEDLE_LEN];
                if w.eq_ignore_ascii_case(b"non-text") || w.eq_ignore_ascii_case(b"non text") {
                    return true;
                }
                i += 1;
            }
            None => return false,
        }
    }
    false
}

/// Scrub known API-infrastructure warnings (non-text-part leak notes)
/// stripped from model text before commit to the permanent transcript.
///
/// Safe to call repeatedly; passes genuine model content through untouched.
/// Clean text is returned borrowed (no allocation).
pub fn sanitize_model_text(text: &str) -> Cow<'_, str> {
    if text.is_empty() {
        return Cow::Borrowed("");
    }

    // Hot-path fast exit: if the text lacks leak keywords, avoid the regex engines.
    // BLANK_RUN only triggers on \n{3,}, and EDGE_BLANKS only trims leading \n or \n{2,}$ at the end.
    let bytes = text.as_bytes();
    if !contains_non_text_marker(bytes) {
        let no_lead = text.trim_start_matches('\n');
        let trimmed = if no_lead.ends_with("\n\n") {
            no_lead.trim_end_matches('\n')
        } else {
            no_lead
        };
        if !trimmed.contains("\n\n\n") {
            return Cow::Borrowed(trimmed);
        }
    }

    let s = LEAK_LINE.replace_all(text, "");
    let s = LEAK_TAIL.replace_all(&s, "");
    let s = BLANK_RUN.replace_all(&s, "\n\n");
    Cow::Owned(EDGE_BLANKS.replace_all(&s, "").into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUNCTION_CALL_LEAK: &str = "there are non-text parts functionCall in the response, returning concatenation of all text parts. Please refer to the non text parts for a full response from model.";
    const THOUGHT_LEAK: &str = "There are non-text parts thoughtSignature in the response, returning concatenation of all text parts. Please refer to the non text parts for a full response from model.";

    #[test]
    fn removes_function_call_leak_when_whole_chunk() {
        assert_eq!(sanitize_model_text(FUNCTION_CALL_LEAK), "");
    }

    #[test]
    fn removes_thought_part_variants_case_insensitive() {
        assert_eq!(sanitize_model_text(THOUGHT_LEAK), "");
    }

    #[test]
    fn keeps_genuine_model_content_untouched() {
        let real = "## Review\n\n- **Decision**: ready to merge.\n";
        assert_eq!(sanitize_model_text(real), real);
    }

    #[test]
    fn strips_leak_lines_mixed_into_surrounding_content() {
        let mixed = format!("Hello summary.\n{FUNCTION_CALL_LEAK}\nMore detail here.");
        assert_eq!(
            sanitize_model_text(&mixed),
            "Hello summary.\nMore detail here."
        );
    }

    #[test]
    fn is_idempotent() {
        let text = format!("x\n{THOUGHT_LEAK}\ny");
        assert_eq!(
            sanitize_model_text(&sanitize_model_text(&text)),
            sanitize_model_text(&text)
        );
    }

    #[test]
    fn removes_tail_sentence_premature_line() {
        // The second warning sentence can arrive on its own line.
        let text =
            "answer line\nPlease refer to the non text parts for a full response from model.\nmore";
        assert_eq!(sanitize_model_text(text), "answer line\nmore");
    }
}
