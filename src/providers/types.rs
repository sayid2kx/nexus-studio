//! Provider-neutral core abstractions and wire data structures.
//!
//! Decouples the chat engine, goal loop, and tool calling runtime from any
//! specific vendor SDK (Gemini, Anthropic Claude, OpenAI, Grok/xAI, local models).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Gemini,
    Anthropic,
    OpenAi,
    Grok,
    Local,
}

impl ProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Grok => "grok",
            Self::Local => "local",
        }
    }

    /// Whether this provider supports strict JSON Schema function declarations
    /// for structured visual tool calls (`render_chart`, `render_kpi`).
    pub const fn supports_strict_schema(self) -> bool {
        matches!(self, Self::Gemini | Self::Anthropic | Self::OpenAi)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanonicalRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CanonicalPart {
    Text {
        text: String,
    },
    Thought {
        thought: String,
    },
    ToolCall {
        id: String,
        name: String,
        arguments: Value,
    },
    ToolResult {
        tool_call_id: String,
        output: String,
        is_error: bool,
    },
    Opaque {
        provider: String,
        raw: Value,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalMessage {
    pub role: CanonicalRole,
    pub parts: Vec<CanonicalPart>,
}

impl CanonicalMessage {
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: CanonicalRole::System,
            parts: vec![CanonicalPart::Text { text: text.into() }],
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: CanonicalRole::User,
            parts: vec![CanonicalPart::Text { text: text.into() }],
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: CanonicalRole::Assistant,
            parts: vec![CanonicalPart::Text { text: text.into() }],
        }
    }

    pub fn tool_response(tool_call_id: impl Into<String>, output: impl Into<String>, is_error: bool) -> Self {
        Self {
            role: CanonicalRole::Tool,
            parts: vec![CanonicalPart::ToolResult {
                tool_call_id: tool_call_id.into(),
                output: output.into(),
                is_error,
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalToolDef {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalGenerateRequest {
    pub model: String,
    pub system_prompt: Option<String>,
    pub messages: Vec<CanonicalMessage>,
    pub tools: Vec<CanonicalToolDef>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub reasoning_effort: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CanonicalChunk {
    Text(String),
    Thought(String),
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        args_delta: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, Default)]
pub struct CanonicalRound {
    pub text: String,
    pub thought: String,
    pub tool_calls: Vec<CanonicalToolCall>,
    pub total_tokens: Option<i64>,
    pub finish_reason: Option<String>,
}

#[async_trait::async_trait]
pub trait LlmProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    fn default_model(&self) -> &'static str;

    async fn stream_generate(
        &self,
        req: &CanonicalGenerateRequest,
        cancel: &tokio_util::sync::CancellationToken,
        on_chunk: &mut (dyn FnMut(CanonicalChunk) + Send),
    ) -> anyhow::Result<CanonicalRound>;
}
