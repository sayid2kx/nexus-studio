//! Context bridging & multi-turn memory across model/mode switches
//! (port of `utils/context-bridge.ts`).
//!
//! TS parity notes:
//! - `resolve_model_and_prompt` accepts the full ids plus the TS shorthand
//!   ladder (`lite`, `flash-lite`, `flash-lite-latest`, `flash`,
//!   `flash-latest`, and `lite…`/`flash…` prefixes) and returns `None` for
//!   unknown tokens — **including model words like "messages"**.
//! - `resolve_mode_and_prompt` matches mode ids *and* their TS display names
//!   (`Coding`, `Architect`, `Debugger`, `General`, `Creative`) by equality or
//!   prefix — that's why `debugger` resolves to `debug`.
//! - The locked stub takes `ContextBridgeOptions` without char budgets, so the
//!   TS `maxChars` / `maxToolOutputChars` options live on
//!   [`format_previous_context_with_options`]; the locked
//!   [`format_previous_context`] uses the TS defaults (20_000 / 2_000).
//! - Char budgets count Rust `char`s (JS counts UTF-16 units); every ported
//!   test is ASCII, where both are identical.

use crate::types::{GeminiModel, Message, Role, TaskMode};

pub struct ContextBridgeOptions {
    pub from_model: Option<GeminiModel>,
    pub to_model: GeminiModel,
    pub from_mode: Option<TaskMode>,
    pub to_mode: TaskMode,
}

impl ContextBridgeOptions {
    pub const fn new(to_model: GeminiModel, to_mode: TaskMode) -> Self {
        Self {
            from_model: None,
            to_model,
            from_mode: None,
            to_mode,
        }
    }

    pub const fn with_previous(
        mut self,
        from_model: Option<GeminiModel>,
        from_mode: Option<TaskMode>,
    ) -> Self {
        self.from_model = from_model;
        self.from_mode = from_mode;
        self
    }
}

const DEFAULT_MAX_CHARS: usize = 20_000;
const DEFAULT_MAX_TOOL_OUTPUT_CHARS: usize = 2_000;

/// `TASK_MODES[id].name` from `config/system-prompts.ts` (verbatim).
const fn mode_display_name(mode: TaskMode) -> &'static str {
    match mode {
        TaskMode::Code => "Coding",
        TaskMode::Architect => "Architect",
        TaskMode::Debug => "Debugger",
        TaskMode::General => "General",
        TaskMode::Creative => "Creative",
        TaskMode::Medical => "Medical",
        TaskMode::Tutor => "Tutor",
    }
}

/// TS `trimmed.slice(spaceIndex).trim()` — first token + trailing prompt.
fn split_first_token(trimmed: &str) -> (&str, &str) {
    match trimmed.find(' ') {
        Some(index) => (trimmed[..index].trim(), trimmed[index..].trim()),
        None => (trimmed, ""),
    }
}

/// `/model lite|flash [prompt]` → (model, trailing prompt).
///
/// Port of the TS `resolveModelAndPrompt` ladder verbatim. Returns `None` for
/// empty input and for any unknown first token (e.g. `gpt-4o`, `claude-3-opus`,
/// `messages`) — only the ids and the `lite`/`flash` shorthands resolve.
pub fn resolve_model_and_prompt(s: &str) -> Option<(GeminiModel, Option<String>)> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (first_token, rest_prompt) = split_first_token(trimmed);
    let lower_first = first_token.to_lowercase();

    let found_model = if matches!(
        lower_first.as_str(),
        "gemini-flash-lite-latest" | "lite" | "flash-lite" | "flash-lite-latest"
    ) {
        GeminiModel::FlashLiteLatest
    } else if matches!(
        lower_first.as_str(),
        "gemini-flash-latest" | "flash" | "flash-latest"
    ) {
        GeminiModel::FlashLatest
    } else if matches!(
        lower_first.as_str(),
        "gemini-4-hydrogen" | "hydrogen" | "4-hydrogen" | "hydrogen-4" | "gemini-4"
    ) {
        GeminiModel::Hydrogen4
    } else if lower_first.starts_with("lite") {
        // (covers the TS `MODEL_IDS` exact match too — the ids are the first
        // three patterns above)
        GeminiModel::FlashLiteLatest
    } else if lower_first.starts_with("flash") {
        GeminiModel::FlashLatest
    } else if lower_first.starts_with("hydrogen") || lower_first.starts_with("gemini-4") {
        GeminiModel::Hydrogen4
    } else {
        return None;
    };

    let prompt = if rest_prompt.is_empty() {
        None
    } else {
        Some(rest_prompt.to_string())
    };
    Some((found_model, prompt))
}

/// `/mode code|debug|… [prompt]` → (mode, trailing prompt).
///
/// Port of the TS `resolveModeAndPrompt`: matches the mode id or its display
/// name (`Coding` … `Creative`) by equality or prefix, in `TASK_MODES` order.
pub fn resolve_mode_and_prompt(s: &str) -> Option<(TaskMode, Option<String>)> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (first_token, rest_prompt) = split_first_token(trimmed);
    let lower_first = first_token.to_lowercase();

    let found_mode = TaskMode::ALL.into_iter().find(|mode| {
        let id = mode.as_str();
        let name = mode_display_name(*mode).to_lowercase();
        id == lower_first
            || name == lower_first
            || id.starts_with(&lower_first)
            || name.starts_with(&lower_first)
    })?;

    let prompt = if rest_prompt.is_empty() {
        None
    } else {
        Some(rest_prompt.to_string())
    };
    Some((found_mode, prompt))
}

/// Budget helpers — the TS measures `String.length` (UTF-16 units); the port
/// counts `char`s (identical for the ASCII tests, and strictly more correct
/// for multibyte text).
fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn char_slice(s: &str, cap: usize) -> &str {
    if char_len(s) <= cap {
        return s;
    }
    s.char_indices().nth(cap).map(|(i, _)| &s[..i]).unwrap_or(s)
}

/// Compact recap of previous prompts/responses/tool results
/// (TS default budgets: 20 000 context chars, 2 000 tool-output chars).
pub fn format_previous_context(messages: &[Message]) -> String {
    format_previous_context_with_options(messages, DEFAULT_MAX_CHARS, DEFAULT_MAX_TOOL_OUTPUT_CHARS)
}

/// Port of `formatPreviousContext(messages, options)` with the TS
/// `maxChars` / `maxToolOutputChars` budgets explicit.
pub fn format_previous_context_with_options(
    messages: &[Message],
    max_chars: usize,
    max_tool_output_chars: usize,
) -> String {
    // Only take user and assistant messages
    let relevant: Vec<&Message> = messages
        .iter()
        .filter(|m| m.role == Role::User || m.role == Role::Assistant)
        .collect();
    if relevant.is_empty() {
        return String::new();
    }

    let formatted_turns: Vec<String> = relevant
        .iter()
        .map(|m| format_turn(m, max_tool_output_chars))
        .collect();

    let mut full_text = formatted_turns.join("\n\n");

    // If text exceeds budget, keep first user prompt (session objective) +
    // recent turns.
    if char_len(&full_text) > max_chars && formatted_turns.len() > 2 {
        let first_turn = formatted_turns[0].clone();
        let mut recent_turns: Vec<String> = Vec::new();
        let mut current_len = char_len(&first_turn) + 100;

        // Newest → oldest, skipping oversized turns but KEEPING TRYING smaller
        // (older) ones — a single giant turn must not silently drop every
        // newer turn after a `break`.
        for turn in formatted_turns[1..].iter().rev() {
            if current_len + char_len(turn) > max_chars {
                continue;
            }
            recent_turns.push(turn.clone());
            current_len += char_len(turn);
        }
        recent_turns.reverse();

        full_text = format!(
            "{}\n\n[... earlier conversation truncated ...]\n\n{}",
            first_turn,
            recent_turns.join("\n\n")
        );
    }

    // Last-resort hard cap: with ≤2 turns (or any path above) the budget could
    // still be exceeded. Cap each turn at an even slice of the budget,
    // guaranteeing output ≤ maxChars + marker overhead.
    if char_len(&full_text) > max_chars && !formatted_turns.is_empty() {
        const HARD_TRUNC_MARKER: &str = " [context truncated]";
        let join_overhead = (formatted_turns.len() - 1) * 2; // "\n\n" separators
        let marker_overhead = formatted_turns.len() * HARD_TRUNC_MARKER.len();
        let per_turn_cap = (max_chars as i64 - join_overhead as i64 - marker_overhead as i64)
            .checked_div(formatted_turns.len() as i64)
            .unwrap_or(1)
            .max(1) as usize;

        full_text = formatted_turns
            .iter()
            .map(|turn| {
                if char_len(turn) > per_turn_cap {
                    format!("{}{}", char_slice(turn, per_turn_cap), HARD_TRUNC_MARKER)
                } else {
                    turn.clone()
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n");
    }

    full_text
}

fn format_turn(message: &Message, max_tool_chars: usize) -> String {
    match message.role {
        Role::User => {
            let mut user_text = if message.content.is_empty() {
                message.model_prompt.as_deref().unwrap_or("")
            } else {
                message.content.as_str()
            };
            user_text = user_text.trim();

            let mut turn = String::with_capacity(user_text.len() + 32);
            turn.push_str("### User:\n");
            turn.push_str(user_text);
            if !message.attachments.is_empty() {
                let file_names = message
                    .attachments
                    .iter()
                    .map(|a| {
                        if a.file_name.is_empty() {
                            a.file_path.as_str()
                        } else {
                            a.file_name.as_str()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                turn.push_str("\n[Attached Files: ");
                turn.push_str(&file_names);
                turn.push(']');
            }
            turn
        }
        Role::Assistant | Role::System => {
            let mut parts: Vec<String> = Vec::new();

            if !message.tool_calls.is_empty() {
                let tool_details = message
                    .tool_calls
                    .iter()
                    .map(|tc| {
                        let mut out = match (&tc.output, &tc.error) {
                            (Some(output), _) if !output.is_empty() => output.clone(),
                            (_, Some(error)) if !error.is_empty() => format!("Error: {error}"),
                            _ => "success".to_string(),
                        };
                        if char_len(&out) > max_tool_chars {
                            out = format!(
                                "{}... [output truncated]",
                                char_slice(&out, max_tool_chars)
                            );
                        }
                        let args_str = if tc.args.is_null() {
                            "{}".to_string()
                        } else {
                            serde_json::to_string(&tc.args).unwrap_or_else(|_| "{}".to_string())
                        };
                        format!("[Tool Call: {}({})\nOutput: {}]", tc.name, args_str, out)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                parts.push(tool_details);
            }

            if !message.content.trim().is_empty() {
                parts.push(message.content.trim().to_string());
            }

            let assistant_text = if parts.is_empty() {
                "(acknowledged)".to_string()
            } else {
                parts.join("\n\n")
            };
            format!("### Assistant:\n{assistant_text}")
        }
    }
}

/// Wraps a new prompt with the full previous-session context recap when
/// switching models or modes, so context is never lost mid-session.
///
/// The `Model: …` note is only emitted when the model actually changed — a
/// mode-only switch must not claim a model transition (TS-tested behavior).
pub fn compose_prompt_with_previous_context(
    prompt: &str,
    raw_history: &[Message],
    options: &ContextBridgeOptions,
) -> String {
    let previous_data = format_previous_context(raw_history);
    if previous_data.is_empty() {
        return prompt.to_string();
    }

    let model_changed = matches!(options.from_model, Some(from) if from != options.to_model);
    let model_note = if model_changed {
        format!("Model: {}", options.to_model.display_name())
    } else {
        String::new()
    };
    let mode_note = format!("Mode: {}", mode_display_name(options.to_mode));

    let details = [model_note, mode_note]
        .into_iter()
        .filter(|note| !note.is_empty())
        .collect::<Vec<_>>()
        .join(" • ");
    let switch_header = if details.is_empty() {
        String::new()
    } else {
        format!(" ({details})")
    };

    format!(
        "[Session Context — Continuous Multi-Turn Memory{switch_header}]\n\
         The user has changed active model or mode within the current session.\n\
         Below is the verified record of previous user prompts, assistant answers, code discussions, and executed tool outputs from earlier in this session. Maintain complete continuity with this prior work:\n\
         \n\
         ---\n\
         {previous_data}\n\
         ---\n\
         \n\
         [Current User Request]:\n\
         {prompt}"
    )
}

// ─────────────────────────────────────────────
// Tests (port of context-bridge.test.ts)
// ─────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ToolCallEntry, ToolStatus};

    fn user_message(content: &str) -> Message {
        Message::new(Role::User, content)
    }

    fn assistant_message(content: &str) -> Message {
        Message::new(Role::Assistant, content)
    }

    fn assistant_with_tool(content: &str, name: &str, args: &str, output: Option<&str>) -> Message {
        let mut message = assistant_message(content);
        let mut call = ToolCallEntry::call(name, serde_json::from_str(args).expect("args json"));
        call.status = ToolStatus::Done;
        call.output = output.map(str::to_string);
        message.tool_calls.push(call);
        message
    }

    // ── Model & Mode Resolution ──
    #[test]
    fn resolves_model_without_prompt() {
        assert_eq!(
            resolve_model_and_prompt("flash"),
            Some((GeminiModel::FlashLatest, None))
        );
        assert_eq!(
            resolve_model_and_prompt("lite"),
            Some((GeminiModel::FlashLiteLatest, None))
        );
        assert_eq!(
            resolve_model_and_prompt("gemini-flash-latest"),
            Some((GeminiModel::FlashLatest, None))
        );
        assert_eq!(
            resolve_model_and_prompt("gemini-flash-lite-latest"),
            Some((GeminiModel::FlashLiteLatest, None))
        );
        assert_eq!(
            resolve_model_and_prompt("hydrogen"),
            Some((GeminiModel::Hydrogen4, None))
        );
        assert_eq!(
            resolve_model_and_prompt("gemini-4-hydrogen"),
            Some((GeminiModel::Hydrogen4, None))
        );
    }

    #[test]
    fn resolves_model_with_inline_prompt_text() {
        let (model, prompt) =
            resolve_model_and_prompt("flash write unit tests for our debugged function")
                .expect("resolves");
        assert_eq!(model, GeminiModel::FlashLatest);
        assert_eq!(
            prompt.as_deref(),
            Some("write unit tests for our debugged function")
        );

        let (model2, prompt2) =
            resolve_model_and_prompt("lite bulk summarize the error logs").expect("resolves");
        assert_eq!(model2, GeminiModel::FlashLiteLatest);
        assert_eq!(prompt2.as_deref(), Some("bulk summarize the error logs"));
    }

    #[test]
    fn returns_none_for_unknown_models() {
        assert_eq!(resolve_model_and_prompt(""), None);
        assert_eq!(resolve_model_and_prompt("gpt-4o"), None);
        assert_eq!(resolve_model_and_prompt("claude-3-opus"), None);
        // "messages" must NOT be treated as a flash-… prefix match
        assert_eq!(resolve_model_and_prompt("messages"), None);
    }

    #[test]
    fn resolves_mode_without_prompt() {
        assert_eq!(
            resolve_mode_and_prompt("creative"),
            Some((TaskMode::Creative, None))
        );
        assert_eq!(
            resolve_mode_and_prompt("debug"),
            Some((TaskMode::Debug, None))
        );
        assert_eq!(
            resolve_mode_and_prompt("code"),
            Some((TaskMode::Code, None))
        );
        assert_eq!(
            resolve_mode_and_prompt("architect"),
            Some((TaskMode::Architect, None))
        );
        assert_eq!(
            resolve_mode_and_prompt("general"),
            Some((TaskMode::General, None))
        );
    }

    #[test]
    fn resolves_mode_by_display_name_or_prefix() {
        assert_eq!(resolve_mode_and_prompt("coding").unwrap().0, TaskMode::Code);
        assert_eq!(
            resolve_mode_and_prompt("debugger").unwrap().0,
            TaskMode::Debug
        );
    }

    #[test]
    fn resolves_mode_with_inline_prompt_text() {
        let (mode, prompt) =
            resolve_mode_and_prompt("creative write an announcement for our bug fix")
                .expect("resolves");
        assert_eq!(mode, TaskMode::Creative);
        assert_eq!(
            prompt.as_deref(),
            Some("write an announcement for our bug fix")
        );

        let (mode2, prompt2) =
            resolve_mode_and_prompt("debug why does the test on line 42 throw NPE?")
                .expect("resolves");
        assert_eq!(mode2, TaskMode::Debug);
        assert_eq!(
            prompt2.as_deref(),
            Some("why does the test on line 42 throw NPE?")
        );
    }

    #[test]
    fn returns_none_for_unknown_modes() {
        assert_eq!(resolve_mode_and_prompt(""), None);
        assert_eq!(resolve_mode_and_prompt("cooking"), None);
    }

    // ── Previous Context Formatting & Composition ──
    #[test]
    fn returns_empty_string_if_no_relevant_messages() {
        let messages = vec![Message::new(Role::System, "Switched model")];
        assert_eq!(format_previous_context(&messages), "");
    }

    #[test]
    fn formats_user_and_assistant_turns() {
        let messages = vec![
            user_message("How do I fix this function?"),
            assistant_message("Add a null check at line 10."),
        ];

        let formatted = format_previous_context(&messages);
        assert!(formatted.contains("### User:\nHow do I fix this function?"));
        assert!(formatted.contains("### Assistant:\nAdd a null check at line 10."));
    }

    #[test]
    fn includes_tool_call_outputs_in_assistant_turns() {
        let messages = vec![
            user_message("Check src/index.ts"),
            assistant_with_tool(
                "I found an error on line 20.",
                "read_file",
                r#"{"path": "src/index.ts"}"#,
                Some("export const x = 42;\nfunction broken() {}"),
            ),
        ];

        let formatted = format_previous_context(&messages);
        assert!(formatted.contains("[Tool Call: read_file"));
        assert!(formatted.contains("export const x = 42;"));
        assert!(formatted.contains("I found an error on line 20."));
    }

    #[test]
    fn truncates_excessively_large_tool_outputs() {
        let long_output = "A".repeat(5000);
        let messages = vec![
            user_message("Read huge file"),
            assistant_with_tool(
                "Done reading",
                "read_file",
                r#"{"path": "huge.txt"}"#,
                Some(&long_output),
            ),
        ];

        let formatted = format_previous_context_with_options(&messages, DEFAULT_MAX_CHARS, 500);
        assert!(formatted.contains("[output truncated]"));
        assert!(formatted.chars().count() < 2000);
    }

    #[test]
    fn composes_prompt_with_previous_context_and_switch_annotations() {
        let messages = vec![
            user_message("Fix the auth middleware"),
            assistant_message("Auth middleware fixed with JWT verification."),
        ];

        let options = ContextBridgeOptions::new(GeminiModel::FlashLatest, TaskMode::Creative)
            .with_previous(Some(GeminiModel::FlashLiteLatest), Some(TaskMode::Debug));
        let composed = compose_prompt_with_previous_context(
            "Now write a marketing tweet celebrating this update!",
            &messages,
            &options,
        );

        assert!(composed.contains("Fix the auth middleware"));
        assert!(composed.contains("Auth middleware fixed with JWT verification."));
        assert!(composed.contains(
            "[Current User Request]:\nNow write a marketing tweet celebrating this update!"
        ));
        assert!(composed.contains("Creative"));
        assert!(composed.contains("Gemini Flash Latest"));
    }

    #[test]
    fn returns_current_prompt_directly_if_no_previous_context() {
        let options = ContextBridgeOptions::new(GeminiModel::FlashLiteLatest, TaskMode::Creative);
        let composed = compose_prompt_with_previous_context("Fresh start prompt", &[], &options);
        assert_eq!(composed, "Fresh start prompt");
    }

    // ── Truncation Guarantees (post-audit fixes) ──
    #[test]
    fn hard_caps_two_message_session_with_huge_reply() {
        let messages = vec![
            user_message("Summarize the design doc"),
            assistant_message(&"X".repeat(50_000)),
        ];

        let formatted =
            format_previous_context_with_options(&messages, 1000, DEFAULT_MAX_TOOL_OUTPUT_CHARS);
        assert!(formatted.chars().count() <= 1100);
        assert!(formatted.contains("[context truncated]"));
        assert!(formatted.contains("Summarize the design doc"));
    }

    #[test]
    fn skips_oversized_recent_turn_but_keeps_smaller_turns() {
        let messages = vec![
            user_message("First question about the module structure"),
            assistant_message("Short but important answer"),
            user_message(&"U".repeat(5000)),
        ];

        let formatted =
            format_previous_context_with_options(&messages, 1000, DEFAULT_MAX_TOOL_OUTPUT_CHARS);
        // The 5000-char user turn must be skipped, NOT silently drop every
        // newer turn after it — the short assistant reply must survive.
        assert!(formatted.contains("### Assistant:\nShort but important answer"));
    }

    #[test]
    fn emits_no_model_note_on_mode_only_switch() {
        let messages = vec![
            user_message("Check the config"),
            assistant_message("Config looks fine."),
        ];

        let options = ContextBridgeOptions::new(GeminiModel::FlashLiteLatest, TaskMode::Creative)
            .with_previous(Some(GeminiModel::FlashLiteLatest), Some(TaskMode::Code));
        let composed = compose_prompt_with_previous_context("Now write docs", &messages, &options);

        assert!(composed.contains("Mode: Creative"));
        assert!(!composed.contains("Model:"));
    }

    #[test]
    fn keeps_first_user_prompt_when_over_budget() {
        let messages = vec![
            user_message("Session objective: refactor router"),
            assistant_message(&"y".repeat(8000)),
            user_message("Second question"),
            assistant_message("Answer"),
        ];

        let formatted =
            format_previous_context_with_options(&messages, 500, DEFAULT_MAX_TOOL_OUTPUT_CHARS);
        assert!(formatted.contains("[... earlier conversation truncated ...]"));
        assert!(formatted.contains("Session objective: refactor router"));
        // Newest turns kept, middle oversized one skipped or truncated
        assert!(
            formatted.contains("### Assistant:\nAnswer")
                || formatted.contains("[context truncated]")
        );
    }
}
