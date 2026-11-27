// ─────────────────────────────────────────────
// Gemini REST types (port of @google/genai shapes used by nexus-cli)
// ─────────────────────────────────────────────

use crate::types::{GeminiModel, ThinkingConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Gemini function schema type strings (OBJECT, STRING, BOOLEAN, NUMBER, ARRAY).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SchemaType {
    #[serde(rename = "OBJECT")]
    Object,
    #[serde(rename = "STRING")]
    String,
    #[serde(rename = "BOOLEAN")]
    Boolean,
    #[serde(rename = "NUMBER")]
    Number,
    #[serde(rename = "ARRAY")]
    Array,
}

/// Function declaration handed to the model as a callable tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDeclaration {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionCall {
    pub name: String,
    pub args: Value,
    /// Gemini rest `thoughtSignature` echoed with this call's Part on the
    /// next request (required ≥ Gemini 3: a replayed functionCall part
    /// without it is rejected with HTTP 400 `INVALID_ARGUMENT`).
    pub thought_signature: Option<String>,
}

/// A part of a `Content` turn: text, function call, or function response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function_call: Option<FunctionCallWire>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function_response: Option<FunctionResponseWire>,
    /// Room-bound `thoughtSignature` carried by the streamed part; must be
    /// preserved verbatim when the turn is replayed (Gemini 3 enforcement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thought_signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionCallWire {
    pub name: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionResponseWire {
    pub name: String,
    pub response: Value,
}

/// One conversation turn: `role` is `"user"` or `"model"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub role: String,
    pub parts: Vec<Part>,
}

impl Part {
    pub fn text(t: impl Into<String>) -> Part {
        Part {
            text: Some(t.into()),
            function_call: None,
            function_response: None,
            thought_signature: None,
        }
    }
}

impl Content {
    pub fn user_text(t: impl Into<String>) -> Content {
        Content {
            role: "user".into(),
            parts: vec![Part::text(t)],
        }
    }

    pub fn model_text(t: impl Into<String>) -> Content {
        Content {
            role: "model".into(),
            parts: vec![Part::text(t)],
        }
    }

    /// A turn carrying function results back to the model (role: user).
    pub fn function_responses(responses: Vec<(String, Value)>) -> Content {
        Content {
            role: "user".into(),
            parts: responses
                .into_iter()
                .map(|(name, response)| Part {
                    text: None,
                    function_call: None,
                    function_response: Some(FunctionResponseWire { name, response }),
                    thought_signature: None,
                })
                .collect(),
        }
    }
}

/// Request parameters for one generate-stream call.
#[derive(Debug, Clone)]
pub struct GenerateRequest {
    pub model: GeminiModel,
    pub system_instruction: String,
    pub tools: Vec<FunctionDeclaration>,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub max_output_tokens: Option<u32>,
    pub thinking: Option<ThinkingConfig>,
}

/// Aggregated result of one streamed round.
#[derive(Debug, Clone, Default)]
pub struct GenerateRound {
    pub text: String,
    pub function_calls: Vec<FunctionCall>,
    pub total_tokens: Option<i64>,
    /// Char count of the reasoning summaries streamed this round
    /// (`thought: true` parts) — > 0 proves the model actually thought.
    pub thought_chars: usize,
    /// `thoughtSignature` of the last text/thought part carrying one in this
    /// round — replayed on continuation turns to preserve reasoning context.
    pub text_signature: Option<String>,
    /// Last seen `candidates[0].finishReason` (`"STOP"`, `"MAX_TOKENS"`,
    /// `"MALFORMED_FUNCTION_CALL"`, `"SAFETY"`, etc.).
    pub finish_reason: Option<String>,
}

impl GenerateRound {
    /// Build the model [`Content`] turn representing this round so subsequent
    /// rounds preserve text, function calls, and Gemini `thoughtSignature`s
    /// verbatim.
    ///
    /// When `text` is empty and no `functionCall` carries its own
    /// `thought_signature`, an empty-string text `Part` carries `text_signature`
    /// so every serialized `Part` retains a valid protobuf `data` field while
    /// preserving the reasoning signature.
    pub fn to_model_content(&self) -> Content {
        let mut parts: Vec<Part> = Vec::with_capacity(self.function_calls.len() + 1);
        if !self.text.is_empty() {
            parts.push(Part {
                text: Some(self.text.clone()),
                function_call: None,
                function_response: None,
                thought_signature: self.text_signature.clone(),
            });
        } else if self.text_signature.is_some()
            && !self
                .function_calls
                .iter()
                .any(|fc| fc.thought_signature.is_some())
        {
            parts.push(Part {
                text: Some(String::new()),
                function_call: None,
                function_response: None,
                thought_signature: self.text_signature.clone(),
            });
        }
        for fc in &self.function_calls {
            parts.push(Part {
                text: None,
                function_call: Some(FunctionCallWire {
                    name: fc.name.clone(),
                    args: fc.args.clone(),
                }),
                function_response: None,
                thought_signature: fc.thought_signature.clone(),
            });
        }
        Content {
            role: "model".into(),
            parts,
        }
    }
}
