//! Gemini LLM Provider adapter.

use super::types::{
    CanonicalChunk, CanonicalGenerateRequest, CanonicalMessage, CanonicalPart, CanonicalRole,
    CanonicalRound, CanonicalToolCall, CanonicalToolDef, LlmProvider, ProviderKind,
};
use crate::config::gemini::{
    DEFAULT_MAX_OUTPUT_TOKENS, DEFAULT_TOP_P, optimal_temperature, thinking_effort_to_config,
};
use crate::gemini::client::{GeminiClient, StreamChunk};
use crate::gemini::types::{
    Content, FunctionCall, FunctionCallWire, FunctionDeclaration, FunctionResponseWire,
    GenerateRequest, Part,
};
use crate::types::{GeminiModel, TaskMode};
use anyhow::Result;
use serde_json::json;
use std::collections::HashMap;
use tokio_util::sync::CancellationToken;

pub struct GeminiProvider {
    client: GeminiClient,
    model: GeminiModel,
}

impl GeminiProvider {
    pub fn new(api_key: impl Into<String>, model: Option<String>) -> Self {
        let api_key = api_key.into();
        let parsed_model = model
            .as_deref()
            .and_then(GeminiModel::parse)
            .unwrap_or(GeminiModel::FlashLiteLatest);
        Self {
            client: GeminiClient::new(api_key),
            model: parsed_model,
        }
    }

    pub fn to_gemini_contents(messages: &[CanonicalMessage]) -> Vec<Content> {
        // Map tool_call_id -> tool name so FunctionResponseWire uses the actual
        // declared tool name (required by Gemini's function-calling schema).
        let mut tool_names: HashMap<&str, &str> = HashMap::new();
        for msg in messages {
            for part in &msg.parts {
                if let CanonicalPart::ToolCall { id, name, .. } = part {
                    tool_names.insert(id.as_str(), name.as_str());
                }
            }
        }

        let mut out: Vec<Content> = Vec::with_capacity(messages.len());
        for msg in messages {
            let role = match msg.role {
                CanonicalRole::User => "user",
                CanonicalRole::Assistant => "model",
                CanonicalRole::System => "user",
                CanonicalRole::Tool => "user",
            };

            let mut parts = Vec::new();
            for part in &msg.parts {
                match part {
                    CanonicalPart::Text { text } => {
                        parts.push(Part::text(text));
                    }
                    CanonicalPart::Thought { thought } => {
                        // Thought parts from other providers or history are skipped
                        // unless empty — keep non-empty only as text fallback when
                        // no other parts exist, otherwise omit internal reasoning.
                        if msg.parts.len() == 1 {
                            parts.push(Part::text(thought));
                        }
                    }
                    CanonicalPart::ToolCall { name, arguments, .. } => {
                        parts.push(Part {
                            text: None,
                            function_call: Some(FunctionCallWire {
                                name: name.clone(),
                                args: arguments.clone(),
                            }),
                            function_response: None,
                            thought_signature: None,
                        });
                    }
                    CanonicalPart::ToolResult {
                        tool_call_id,
                        output,
                        is_error,
                    } => {
                        let name = tool_names
                            .get(tool_call_id.as_str())
                            .copied()
                            .unwrap_or("tool_result");
                        let value = if *is_error && !output.starts_with("Error:") {
                            format!("Error: {output}")
                        } else {
                            output.clone()
                        };
                        parts.push(Part {
                            text: None,
                            function_call: None,
                            function_response: Some(FunctionResponseWire {
                                name: name.to_string(),
                                response: json!({ "output": value }),
                            }),
                            thought_signature: None,
                        });
                    }
                    CanonicalPart::Opaque { provider, raw } => {
                        if provider == "gemini"
                            && let Ok(p) = serde_json::from_value::<Part>(raw.clone())
                        {
                            parts.push(p);
                        }
                    }
                }
            }

            if !parts.is_empty() {
                if let Some(last) = out.last_mut()
                    && last.role == role
                {
                    last.parts.extend(parts);
                } else {
                    out.push(Content {
                        role: role.to_string(),
                        parts,
                    });
                }
            }
        }
        out
    }

    pub fn to_gemini_tools(tools: &[CanonicalToolDef]) -> Vec<FunctionDeclaration> {
        tools
            .iter()
            .map(|t| FunctionDeclaration {
                name: t.name.clone(),
                description: t.description.clone(),
                parameters: Some(t.parameters.clone()),
            })
            .collect()
    }
}

#[async_trait::async_trait]
impl LlmProvider for GeminiProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gemini
    }

    fn default_model(&self) -> &'static str {
        "gemini-flash-lite-latest"
    }

    async fn stream_generate(
        &self,
        req: &CanonicalGenerateRequest,
        cancel: &CancellationToken,
        on_chunk: &mut (dyn FnMut(CanonicalChunk) + Send),
    ) -> Result<CanonicalRound> {
        let model = GeminiModel::parse(&req.model).unwrap_or(self.model);

        let tools = Self::to_gemini_tools(&req.tools);
        let contents = Self::to_gemini_contents(&req.messages);
        let thinking = thinking_effort_to_config(model, req.reasoning_effort.as_deref());
        let temperature = req
            .temperature
            .unwrap_or_else(|| optimal_temperature(model, TaskMode::General, None));

        let gemini_req = GenerateRequest {
            model,
            system_instruction: req.system_prompt.clone().unwrap_or_default(),
            tools,
            temperature: Some(temperature),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: req.max_tokens.or(Some(DEFAULT_MAX_OUTPUT_TOKENS)),
            thinking,
        };

        let mut round_thought = String::new();
        let mut adapter_on_chunk = |chunk: StreamChunk<'_>| match chunk {
            StreamChunk::Text(t) => on_chunk(CanonicalChunk::Text(t.to_string())),
            StreamChunk::Thought(th) => {
                round_thought.push_str(th);
                on_chunk(CanonicalChunk::Thought(th.to_string()));
            }
        };

        let gen_round = self
            .client
            .stream_generate(&gemini_req, &contents, cancel, &mut adapter_on_chunk)
            .await?;

        let tool_calls = gen_round
            .function_calls
            .into_iter()
            .map(|fc: FunctionCall| CanonicalToolCall {
                id: uuid::Uuid::new_v4().to_string(),
                name: fc.name,
                args: fc.args,
            })
            .collect();

        let mut round = CanonicalRound {
            text: gen_round.text,
            thought: round_thought,
            tool_calls,
            total_tokens: gen_round.total_tokens,
            finish_reason: gen_round.finish_reason.or_else(|| Some("stop".to_string())),
        };
        if self.kind().supports_strict_schema() {
            super::normalize_round_render_tools(&mut round);
        }
        Ok(round)
    }
}
