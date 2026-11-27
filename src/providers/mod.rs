//! Provider-neutral LLM client layer.
//!
//! Exposes a uniform, canonical interface (`LlmProvider`) that works
//! across Google Gemini, Anthropic Claude, OpenAI, and Grok (xAI) / local models.

pub mod anthropic;
pub mod gemini;
pub mod openai;
pub mod types;

pub use anthropic::AnthropicProvider;
pub use gemini::GeminiProvider;
pub use openai::OpenAiProvider;
pub use types::*;

/// Factory function to create an LLM provider based on provider kind.
pub fn create_provider(
    kind: ProviderKind,
    api_key: impl Into<String>,
    model: Option<String>,
    base_url: Option<String>,
) -> Box<dyn LlmProvider> {
    match kind {
        ProviderKind::Gemini => Box::new(GeminiProvider::new(api_key, model)),
        ProviderKind::Anthropic => Box::new(AnthropicProvider::new(api_key, model)),
        ProviderKind::OpenAi => Box::new(OpenAiProvider::new(ProviderKind::OpenAi, api_key, base_url, model)),
        ProviderKind::Grok => Box::new(OpenAiProvider::new(ProviderKind::Grok, api_key, base_url, model)),
        ProviderKind::Local => Box::new(OpenAiProvider::new(ProviderKind::Local, api_key, base_url, model)),
    }
}

/// Canonical render tool declarations built from `src/render/schema.rs` JSON Schemas.
pub fn render_tool_declarations() -> Vec<CanonicalToolDef> {
    vec![
        CanonicalToolDef {
            name: "render_chart".to_string(),
            description: "Render an interactive chart (bar, line, area, pie, donut) from structured numeric series."
                .to_string(),
            parameters: crate::render::chart_json_schema(),
        },
        CanonicalToolDef {
            name: "render_kpi".to_string(),
            description: "Render KPI metric cards with optional trend deltas and sparklines."
                .to_string(),
            parameters: crate::render::kpi_json_schema(),
        },
    ]
}

/// Append `render_chart` and `render_kpi` tool definitions only for providers
/// with strict schema support (`supports_strict_schema()`).
pub fn append_render_tools_if_supported(kind: ProviderKind, tools: &mut Vec<CanonicalToolDef>) {
    if !kind.supports_strict_schema() {
        return;
    }
    for decl in render_tool_declarations() {
        if !tools.iter().any(|t| t.name == decl.name) {
            tools.push(decl);
        }
    }
}

/// Normalize a `render_chart` / `render_kpi` tool call into a synthetic Markdown fence.
pub fn normalize_render_tool_call_to_fence(
    name: &str,
    args: &serde_json::Value,
) -> Option<String> {
    let fence_lang = match name {
        "render_chart" => "chart",
        "render_kpi" => "kpi",
        _ => return None,
    };
    let json_body = serde_json::to_string(args).ok()?;
    Some(format!("\n```{fence_lang}\n{json_body}\n```\n"))
}

/// Fold any render tool calls in a `CanonicalRound` into `round.text` fences so
/// downstream streaming and rendering follow one uniform code path.
pub fn normalize_round_render_tools(round: &mut CanonicalRound) {
    let mut remaining = Vec::with_capacity(round.tool_calls.len());
    for tc in round.tool_calls.drain(..) {
        if let Some(fence) = normalize_render_tool_call_to_fence(&tc.name, &tc.args) {
            round.text.push_str(&fence);
        } else {
            remaining.push(tc);
        }
    }
    round.tool_calls = remaining;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn contract_gemini_message_translation() {
        let canonical_msgs = vec![
            CanonicalMessage::user("Hello world"),
            CanonicalMessage {
                role: CanonicalRole::Assistant,
                parts: vec![
                    CanonicalPart::Text { text: "Thinking...".into() },
                    CanonicalPart::ToolCall {
                        id: "call_1".into(),
                        name: "read_file".into(),
                        arguments: json!({ "path": "src/lib.rs" }),
                    },
                ],
            },
            CanonicalMessage::tool_response("call_1", "file content here", false),
        ];

        let gemini_contents = GeminiProvider::to_gemini_contents(&canonical_msgs);
        assert_eq!(gemini_contents.len(), 3);
        assert_eq!(gemini_contents[0].role, "user");
        assert_eq!(gemini_contents[1].role, "model");
        assert_eq!(gemini_contents[1].parts.len(), 2);
        assert!(gemini_contents[1].parts[1].function_call.is_some());
        assert_eq!(gemini_contents[2].role, "user");
        let fr = gemini_contents[2].parts[0]
            .function_response
            .as_ref()
            .expect("functionResponse part");
        assert_eq!(fr.name, "read_file");
    }

    #[test]
    fn contract_anthropic_message_translation() {
        let canonical_msgs = vec![
            CanonicalMessage::user("Inspect code"),
            CanonicalMessage {
                role: CanonicalRole::Assistant,
                parts: vec![
                    CanonicalPart::Thought { thought: "Need to check Cargo.toml".into() },
                    CanonicalPart::ToolCall {
                        id: "call_abc".into(),
                        name: "read_file".into(),
                        arguments: json!({ "path": "Cargo.toml" }),
                    },
                ],
            },
            CanonicalMessage::tool_response("call_abc", "[package] name = 'nexus'", false),
        ];

        let anthropic_msgs = AnthropicProvider::to_anthropic_messages(&canonical_msgs);
        assert_eq!(anthropic_msgs.len(), 3);
        assert_eq!(anthropic_msgs[0]["role"], "user");
        assert_eq!(anthropic_msgs[1]["role"], "assistant");
        let asst_parts = anthropic_msgs[1]["content"].as_array().unwrap();
        assert_eq!(asst_parts[0]["type"], "thinking");
        assert_eq!(asst_parts[1]["type"], "tool_use");
        assert_eq!(asst_parts[1]["name"], "read_file");
        // Tool result is placed in role "user"
        assert_eq!(anthropic_msgs[2]["role"], "user");
        let tool_parts = anthropic_msgs[2]["content"].as_array().unwrap();
        assert_eq!(tool_parts[0]["type"], "tool_result");
        assert_eq!(tool_parts[0]["tool_use_id"], "call_abc");
    }

    #[test]
    fn contract_openai_grok_message_translation() {
        let canonical_msgs = vec![
            CanonicalMessage::user("What dependencies exist?"),
            CanonicalMessage {
                role: CanonicalRole::Assistant,
                parts: vec![
                    CanonicalPart::Text { text: "Let me check".into() },
                    CanonicalPart::ToolCall {
                        id: "call_xyz".into(),
                        name: "read_file".into(),
                        arguments: json!({ "path": "Cargo.toml" }),
                    },
                ],
            },
            CanonicalMessage::tool_response("call_xyz", "tokio = 1", false),
        ];

        let openai_msgs = OpenAiProvider::to_openai_messages(&canonical_msgs, Some("You are Nexus"));
        assert_eq!(openai_msgs.len(), 4); // System + User + Assistant + Tool
        assert_eq!(openai_msgs[0]["role"], "system");
        assert_eq!(openai_msgs[1]["role"], "user");
        assert_eq!(openai_msgs[2]["role"], "assistant");
        assert!(openai_msgs[2]["tool_calls"].is_array());
        assert_eq!(openai_msgs[3]["role"], "tool");
        assert_eq!(openai_msgs[3]["tool_call_id"], "call_xyz");
    }

    #[test]
    fn render_tools_gated_by_capability_and_normalized_to_fences() {
        assert!(ProviderKind::Gemini.supports_strict_schema());
        assert!(ProviderKind::OpenAi.supports_strict_schema());
        assert!(ProviderKind::Anthropic.supports_strict_schema());
        assert!(!ProviderKind::Grok.supports_strict_schema());
        assert!(!ProviderKind::Local.supports_strict_schema());

        let mut local_tools = Vec::new();
        append_render_tools_if_supported(ProviderKind::Local, &mut local_tools);
        assert!(local_tools.is_empty());

        let mut gemini_tools = Vec::new();
        append_render_tools_if_supported(ProviderKind::Gemini, &mut gemini_tools);
        assert_eq!(gemini_tools.len(), 2);

        let mut round = CanonicalRound {
            text: "Summary:".to_string(),
            thought: String::new(),
            tool_calls: vec![
                CanonicalToolCall {
                    id: "1".into(),
                    name: "render_chart".into(),
                    args: json!({
                        "type": "bar",
                        "title": "Latency",
                        "labels": ["A", "B"],
                        "series": [{"name": "ms", "values": [10, 20]}]
                    }),
                },
                CanonicalToolCall {
                    id: "2".into(),
                    name: "read_file".into(),
                    args: json!({"path": "Cargo.toml"}),
                },
            ],
            total_tokens: None,
            finish_reason: None,
        };
        normalize_round_render_tools(&mut round);
        assert_eq!(round.tool_calls.len(), 1);
        assert_eq!(round.tool_calls[0].name, "read_file");
        assert!(round.text.contains("```chart\n"));
        assert_eq!(
            crate::render::validate_message(&round.text),
            vec![crate::render::schema::FenceValidationOutcome {
                kind: "chart",
                outcome: "ok"
            }]
        );
    }
}
