//! Gemini model catalog & API key (port of `config/gemini.ts`).
//!
//! The TS module also hosts the cached `@google/genai` SDK client and the
//! `createChat` factory; their behavior lives in `gemini/client.rs` (REST
//! port). This file ports the model catalog, per-model marketing details
//! (shown in the `/model` picker & welcome card), the legacy system prompt
//! and the `GEMINI_API_KEY` accessor.

use crate::types::{GeminiModel, TaskMode, ThinkingConfig, ThinkingLevel};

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

/// Per-model details shown in model pickers & welcome card.
pub const MODEL_DETAILS: [ModelDetail; 3] = [
    ModelDetail {
        id: GeminiModel::FlashLiteLatest,
        name: "Gemini Flash Lite Latest",
        description: "Ultra-lightweight, lowest latency & maximum throughput",
        badge: Some("Default"),
    },
    ModelDetail {
        id: GeminiModel::Hydrogen4,
        name: "Gemini 4 Hydrogen",
        description: "High-efficiency workhorse with adaptive depth (up to xhigh) for coding & agentic tasks",
        badge: Some("Next-Gen"),
    },
    ModelDetail {
        id: GeminiModel::Helium,
        name: "Gemini Helium",
        description: "General-purpose Gemini model for coding & agentic tasks",
        badge: None,
    },
];

/// Default model id (`gemini-flash-lite-latest`).
pub const DEFAULT_MODEL: GeminiModel = GeminiModel::FlashLiteLatest;

/// Catalog lookup (`MODEL_DETAILS`).
pub fn get_model_detail(model: GeminiModel) -> &'static ModelDetail {
    MODEL_DETAILS
        .iter()
        .find(|d| d.id == model)
        .expect("MODEL_DETAILS covers every GeminiModel variant")
}

/// Effective sampling temperature tuned for Gemini thinking models:
/// modern Gemini thinking/reasoning architectures (Gemini 4 Hydrogen and
/// Flash Lite) perform best at `1.0` — lower temperatures can cause
/// repetition loops or degraded reasoning.
pub fn optimal_temperature(model: GeminiModel, mode: TaskMode, mode_temp: Option<f32>) -> f32 {
    let _ = (mode, mode_temp);
    match model {
        GeminiModel::Hydrogen4 | GeminiModel::FlashLiteLatest | GeminiModel::Helium => 1.0,
    }
}

/// Adaptive `thinkingConfig` selector tailored to model capability, mode, router directive, and plan turns.
pub fn thinking_config_for_turn(
    model: GeminiModel,
    mode: TaskMode,
    prompt: &str,
    supply_tools: bool,
    is_plan: bool,
) -> ThinkingConfig {
    let trimmed = prompt.trim_start();
    let fast_route = trimmed.starts_with("[Router: Fast Response]");
    let deep_route = trimmed.starts_with("[Router: Deep Reasoning]") || is_plan;
    let codex_route = trimmed.starts_with("[Router: Codex Canvas]");
    let chart_route = trimmed.starts_with("[Router: Interactive Chart]");

    let level = match model {
        // Helium rides the full Hydrogen thinking ladder (the client already
        // retries without `thinkingConfig` if an endpoint rejects a level).
        GeminiModel::Hydrogen4 | GeminiModel::Helium => {
            if fast_route {
                ThinkingLevel::Low
            } else if deep_route || matches!(mode, TaskMode::Architect | TaskMode::Debug) {
                ThinkingLevel::XHigh
            } else if codex_route {
                ThinkingLevel::High
            } else if chart_route {
                ThinkingLevel::Medium
            } else if !supply_tools && !matches!(mode, TaskMode::Medical) {
                ThinkingLevel::Low
            } else {
                ThinkingLevel::High
            }
        }
        GeminiModel::FlashLiteLatest => {
            if fast_route {
                ThinkingLevel::Low
            } else if deep_route || matches!(mode, TaskMode::Architect | TaskMode::Debug | TaskMode::Medical) {
                ThinkingLevel::High
            } else if codex_route || chart_route {
                ThinkingLevel::Medium
            } else if !supply_tools {
                ThinkingLevel::Low
            } else {
                ThinkingLevel::Medium
            }
        }
    };

    ThinkingConfig {
        thinking_level: Some(level),
        include_thoughts: Some(true),
    }
}

/// Convert a provider-neutral reasoning effort label (`"low"`, `"medium"`,
/// `"high"`, `"xhigh"`) into a model-appropriate Gemini [`ThinkingConfig`].
pub fn thinking_effort_to_config(model: GeminiModel, effort: Option<&str>) -> Option<ThinkingConfig> {
    let effort = effort?.trim().to_ascii_lowercase();
    if effort.is_empty() {
        return None;
    }
    let level = match effort.as_str() {
        "low" | "minimal" => ThinkingLevel::Low,
        "medium" => ThinkingLevel::Medium,
        "high" => ThinkingLevel::High,
        "xhigh" => match model {
            GeminiModel::Hydrogen4 | GeminiModel::Helium => ThinkingLevel::XHigh,
            GeminiModel::FlashLiteLatest => ThinkingLevel::High,
        },
        _ => return None,
    };
    Some(ThinkingConfig {
        thinking_level: Some(level),
        include_thoughts: Some(true),
    })
}

/// True when a Gemini HTTP 400 error indicates the endpoint or model alias
/// rejected `thinkingConfig` / `thinkingLevel` so callers can retry cleanly
/// without `thinkingLevel`.
pub fn is_thinking_config_unsupported_error(err_msg: &str) -> bool {
    let lower = err_msg.to_ascii_lowercase();
    (lower.contains("400") || lower.contains("invalid_argument"))
        && (lower.contains("thinkinglevel")
            || lower.contains("thinking_level")
            || lower.contains("thinkingconfig")
            || lower.contains("thinking_config")
            || lower.contains("includethoughts"))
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

    #[test]
    fn contains_all_supported_models() {
        let ids: Vec<&str> = GeminiModel::ALL.iter().map(|m| m.as_str()).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&"gemini-flash-lite-latest"));
        assert!(ids.contains(&"gemini-4-hydrogen"));
        assert!(ids.contains(&"gemini-helium"));
        assert!(!ids.contains(&"gemini-flash-latest"));
        assert_eq!(GeminiModel::parse("hydrogen"), Some(GeminiModel::Hydrogen4));
        assert_eq!(GeminiModel::parse("gemini-4-hydrogen"), Some(GeminiModel::Hydrogen4));
        assert_eq!(GeminiModel::parse("helium"), Some(GeminiModel::Helium));
        assert_eq!(GeminiModel::parse("gemini-helium"), Some(GeminiModel::Helium));
        assert_eq!(GeminiModel::parse("GEMINI-HELIUM"), Some(GeminiModel::Helium));
        assert_eq!(GeminiModel::parse("flash"), None);
        assert_eq!(GeminiModel::parse("gemini-flash-latest"), None);
    }

    #[test]
    fn display_names_for_all_models() {
        assert_eq!(
            GeminiModel::FlashLiteLatest.display_name(),
            "Gemini Flash Lite Latest"
        );
        assert_eq!(
            GeminiModel::Hydrogen4.display_name(),
            "Gemini 4 Hydrogen"
        );
        assert_eq!(GeminiModel::Helium.display_name(), "Gemini Helium");
        assert_eq!(GeminiModel::Helium.as_str(), "gemini-helium");
        let names: Vec<&str> = GeminiModel::ALL.iter().map(|m| m.display_name()).collect();
        assert_eq!(names.len(), 3);
    }

    /// Port of TS `should default to gemini-flash-lite-latest`.
    #[test]
    fn defaults_to_flash_lite_latest() {
        assert_eq!(DEFAULT_MODEL, GeminiModel::FlashLiteLatest);
        assert_eq!(GeminiModel::default(), GeminiModel::FlashLiteLatest);
    }

    #[test]
    fn has_model_details_for_all_models() {
        let lite = get_model_detail(GeminiModel::FlashLiteLatest);
        assert_eq!(lite.name, "Gemini Flash Lite Latest");
        assert!(lite.description.contains("lightweight"));
        assert_eq!(lite.badge, Some("Default"));

        let hydrogen = get_model_detail(GeminiModel::Hydrogen4);
        assert_eq!(hydrogen.name, "Gemini 4 Hydrogen");
        assert!(hydrogen.description.contains("xhigh"));
        assert_eq!(hydrogen.badge, Some("Next-Gen"));

        let helium = get_model_detail(GeminiModel::Helium);
        assert_eq!(helium.name, "Gemini Helium");
        assert_eq!(helium.id, GeminiModel::Helium);
        // Helium rides the full thinking ladder like Hydrogen.
        let deep = thinking_config_for_turn(
            GeminiModel::Helium,
            TaskMode::Architect,
            "design auth",
            true,
            false,
        );
        assert_eq!(deep.thinking_level, Some(ThinkingLevel::XHigh));
        assert_eq!(
            thinking_effort_to_config(GeminiModel::Helium, Some("xhigh"))
                .unwrap()
                .thinking_level,
            Some(ThinkingLevel::XHigh)
        );
    }

    #[test]
    fn thinking_config_adapts_by_model_and_task() {
        let fast = thinking_config_for_turn(
            GeminiModel::Hydrogen4,
            TaskMode::Code,
            "[Router: Fast Response]\n2+2",
            false,
            false,
        );
        assert_eq!(fast.thinking_level, Some(ThinkingLevel::Low));
        assert_eq!(fast.include_thoughts, Some(true));

        let deep = thinking_config_for_turn(
            GeminiModel::Hydrogen4,
            TaskMode::Architect,
            "design auth",
            true,
            false,
        );
        assert_eq!(deep.thinking_level, Some(ThinkingLevel::XHigh));

        let lite_code = thinking_config_for_turn(
            GeminiModel::FlashLiteLatest,
            TaskMode::Code,
            "fix main.rs",
            true,
            false,
        );
        assert_eq!(lite_code.thinking_level, Some(ThinkingLevel::Medium));

        let codex = thinking_config_for_turn(
            GeminiModel::Hydrogen4,
            TaskMode::Code,
            "[Router: Codex Canvas]\nbuild a dashboard",
            false,
            false,
        );
        assert_eq!(codex.thinking_level, Some(ThinkingLevel::High));

        let chart = thinking_config_for_turn(
            GeminiModel::FlashLiteLatest,
            TaskMode::General,
            "[Router: Interactive Chart]\ncompare latency",
            false,
            false,
        );
        assert_eq!(chart.thinking_level, Some(ThinkingLevel::Medium));

        assert_eq!(
            thinking_effort_to_config(GeminiModel::Hydrogen4, Some("xhigh")).unwrap().thinking_level,
            Some(ThinkingLevel::XHigh)
        );
        assert_eq!(
            thinking_effort_to_config(GeminiModel::FlashLiteLatest, Some("xhigh")).unwrap().thinking_level,
            Some(ThinkingLevel::High)
        );
        assert!(is_thinking_config_unsupported_error(
            "Gemini request failed: HTTP 400 — Invalid JSON payload: Unknown name \"thinkingLevel\""
        ));
        assert!(!is_thinking_config_unsupported_error(
            "Gemini request failed: HTTP 503 — Service Unavailable"
        ));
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
