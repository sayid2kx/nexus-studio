//! Gemini model catalog & API key (port of `config/gemini.ts`).
//!
//! The TS module also hosts the cached `@google/genai` SDK client and the
//! `createChat` factory; their behavior lives in `gemini/client.rs` (REST
//! port). This file ports the model catalog, per-model marketing details
//! (shown in the `/model` picker & welcome card), the legacy system prompt
//! and the `GEMINI_API_KEY` accessor.

use crate::types::GeminiModel;

/// Reads `GEMINI_API_KEY` from the process environment (TS `getApiKey`).
pub fn get_api_key() -> Option<String> {
    std::env::var("GEMINI_API_KEY").ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDetail {
    pub id: GeminiModel,
    pub name: &'static str,
    pub description: &'static str,
    pub badge: Option<&'static str>,
}

/// Per-model marketing details shown in the `/model` picker & welcome card.
/// Wording, descriptions and badges are verbatim from TS `MODEL_DETAILS`.
pub const MODEL_DETAILS: [ModelDetail; 2] = [
    ModelDetail {
        id: GeminiModel::FlashLiteLatest,
        name: "Gemini Flash Lite Latest",
        description: "Ultra-lightweight, lowest latency & maximum throughput",
        badge: Some("Default"),
    },
    ModelDetail {
        id: GeminiModel::FlashLatest,
        name: "Gemini Flash Latest",
        description: "High-speed, intelligent multimodal model for coding & complex tasks",
        badge: Some("Standard"),
    },
];

/// Default model id (TS `DEFAULT_MODEL: 'gemini-flash-lite-latest'`).
pub const DEFAULT_MODEL: GeminiModel = GeminiModel::FlashLiteLatest;

/// Catalog lookup (TS `MODEL_DETAILS[modelId]`).
pub fn get_model_detail(model: GeminiModel) -> &'static ModelDetail {
    MODEL_DETAILS
        .iter()
        .find(|d| d.id == model)
        .expect("MODEL_DETAILS covers every GeminiModel variant")
}

/// Default generation config values used when a mode doesn't override them
/// (TS `createChat` fallbacks).
pub const DEFAULT_TEMPERATURE: f32 = 0.2;
pub const DEFAULT_TOP_P: f32 = 0.95;
pub const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 65536;

/// Legacy system prompt kept for reference (TS `SYSTEM_PROMPT`, verbatim).
pub const LEGACY_SYSTEM_PROMPT: &str = r#"You are Nexus, an expert AI coding assistant in a browser app backed by a Rust service.

Guidelines:
- Be concise, technical, and actionable
- Always use English for responses and explanations. If the user asks for multiple languages, multilingual text is permitted inside files (code, JSON, translations, docs), but conversation and explanation must remain strictly in English.
- Always use markdown fenced code blocks with the language identifier when showing code
- When suggesting code changes, show the complete modified function or block
- Use **bold** for emphasis and `inline code` for identifiers, file names, and commands
- Structure longer responses with headings (##) and bullet lists
- If you're unsure about something, say so honestly
- Default to TypeScript/JavaScript unless the user specifies otherwise
- When explaining concepts, include short runnable examples"#;

// ─────────────────────────────────────────────
// Tests (port of `config/gemini.test.ts`)
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Port of TS `should only contain gemini-flash-latest and gemini-flash-lite-latest`.
    #[test]
    fn only_contains_the_two_supported_models() {
        let ids: Vec<&str> = GeminiModel::ALL.iter().map(|m| m.as_str()).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&"gemini-flash-latest"));
        assert!(ids.contains(&"gemini-flash-lite-latest"));
    }

    /// Port of TS `should define display names for both models in GEMINI_MODELS`.
    #[test]
    fn display_names_for_both_models() {
        assert_eq!(
            GeminiModel::FlashLatest.display_name(),
            "Gemini Flash Latest"
        );
        assert_eq!(
            GeminiModel::FlashLiteLatest.display_name(),
            "Gemini Flash Lite Latest"
        );
        let names: Vec<&str> = GeminiModel::ALL.iter().map(|m| m.display_name()).collect();
        assert_eq!(names.len(), 2);
    }

    /// Port of TS `should default to gemini-flash-lite-latest`.
    #[test]
    fn defaults_to_flash_lite_latest() {
        assert_eq!(DEFAULT_MODEL, GeminiModel::FlashLiteLatest);
        assert_eq!(GeminiModel::default(), GeminiModel::FlashLiteLatest);
    }

    /// Port of TS `should have model details for both models`.
    #[test]
    fn has_model_details_for_both_models() {
        let flash = get_model_detail(GeminiModel::FlashLatest);
        assert_eq!(flash.name, "Gemini Flash Latest");
        assert!(flash.description.contains("multimodal"));
        assert_eq!(flash.badge, Some("Standard"));

        let lite = get_model_detail(GeminiModel::FlashLiteLatest);
        assert_eq!(lite.name, "Gemini Flash Lite Latest");
        assert!(lite.description.contains("lightweight"));
        assert_eq!(lite.badge, Some("Default"));
    }

    /// Port parity: the legacy prompt must match TS `SYSTEM_PROMPT` verbatim.
    #[test]
    fn legacy_system_prompt_is_verbatim() {
        assert!(
            LEGACY_SYSTEM_PROMPT.starts_with(
                "You are Nexus, an expert AI coding assistant in a browser app backed by a Rust service.\n\nGuidelines:"
            )
        );
        assert!(LEGACY_SYSTEM_PROMPT
            .contains("- Always use markdown fenced code blocks with the language identifier when showing code\n"));
        assert!(LEGACY_SYSTEM_PROMPT.contains(
            "Use **bold** for emphasis and `inline code` for identifiers, file names, and commands"
        ));
        assert!(
            LEGACY_SYSTEM_PROMPT
                .ends_with("- When explaining concepts, include short runnable examples")
        );
        assert_eq!(
            LEGACY_SYSTEM_PROMPT.lines().count(),
            12,
            "line count pins the exact TS structure"
        );
    }

    /// `get_api_key` reads `GEMINI_API_KEY` from the process environment.
    /// Env-dependent: sets the var in-process with `std::env`, then restores
    /// the previous state.
    #[test]
    fn get_api_key_reads_and_clears_env_var() {
        // Env-var access here is single-threaded test usage; no other test
        // in this module touches `GEMINI_API_KEY` concurrently. Only the
        // mutating calls below need `unsafe` (edition 2024).
        let saved = std::env::var("GEMINI_API_KEY").ok();

        // SAFETY: see above — serialized test usage of this variable.
        unsafe {
            std::env::set_var("GEMINI_API_KEY", "test-key-123");
        }
        assert_eq!(get_api_key().as_deref(), Some("test-key-123"));

        // Restore the previous state and verify the env result afterwards.
        // SAFETY: see above — serialized test usage of this variable.
        unsafe {
            match &saved {
                Some(prev) => std::env::set_var("GEMINI_API_KEY", prev),
                None => std::env::remove_var("GEMINI_API_KEY"),
            }
        }
        assert_eq!(get_api_key(), saved);
    }
}
