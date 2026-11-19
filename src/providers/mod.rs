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
        assert!(gemini_contents[2].parts[0].function_response.is_some());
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
}
