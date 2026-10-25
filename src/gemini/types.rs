// ─────────────────────────────────────────────
// Gemini REST types (port of @google/genai shapes used by nexus-cli)
// ─────────────────────────────────────────────

use crate::types::GeminiModel;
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
        Part { text: Some(t.into()), function_call: None, function_response: None }
    }
}

impl Content {
    pub fn user_text(t: impl Into<String>) -> Content {
        Content { role: "user".into(), parts: vec![Part::text(t)] }
    }

    pub fn model_text(t: impl Into<String>) -> Content {
        Content { role: "model".into(), parts: vec![Part::text(t)] }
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
}

/// Aggregated result of one streamed round.
#[derive(Debug, Clone, Default)]
pub struct GenerateRound {
    pub text: String,
    pub function_calls: Vec<FunctionCall>,
    pub total_tokens: Option<i64>,
}
