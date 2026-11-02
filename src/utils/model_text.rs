//! Model-response text sanitizer (port of `utils/model-text.ts`).
//!
//! The Gemini API occasionally ships NON-MODEL noise inside the text
//! stream — API plumbing notes (also tracked upstream as gemini-cli#15257)
//! that must never reach the transcript, the browser history, or the session
//! store. `sanitize_model_text` removes them at every ingestion point.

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

/// Scrub known API-infrastructure warnings (non-text-part leak notes)
/// stripped from model text before commit to the permanent transcript.
///
/// Safe to call repeatedly; passes genuine model content through untouched.
pub fn sanitize_model_text(text: &str) -> String {
    let s = LEAK_LINE.replace_all(text, "");
    let s = LEAK_TAIL.replace_all(&s, "");
    let s = BLANK_RUN.replace_all(&s, "\n\n");
    EDGE_BLANKS.replace_all(&s, "").into_owned()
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
