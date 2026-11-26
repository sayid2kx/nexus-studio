//! Gemini LLM Provider adapter.

use super::types::{
    CanonicalChunk, CanonicalGenerateRequest, CanonicalMessage, CanonicalPart, CanonicalRole,
    CanonicalRound, CanonicalToolCall, CanonicalToolDef, LlmProvider, ProviderKind,
};
use crate::gemini::client::{GeminiClient, StreamChunk};
use crate::gemini::types::{
    Content, FunctionCall, FunctionCallWire, FunctionDeclaration, FunctionResponseWire,
    GenerateRequest, Part,
};
use crate::types::GeminiModel;
use anyhow::Result;
use serde_json::json;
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
        let mut out = Vec::with_capacity(messages.len());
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
                        parts.push(Part::text(thought));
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
                    CanonicalPart::ToolResult { output, .. } => {
                        parts.push(Part {
                            text: None,
                            function_call: None,
                            function_response: Some(FunctionResponseWire {
                                name: "tool_result".to_string(),
                                response: json!({ "output": output }),
                            }),
                            thought_signature: None,
                        });
                    }
                    CanonicalPart::Opaque { raw, .. } => {
                        if let Ok(p) = serde_json::from_value::<Part>(raw.clone()) {
                            parts.push(p);
                        }
                    }
                }
            }

            if !parts.is_empty() {
                out.push(Content {
                    role: role.to_string(),
                    parts,
                });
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

        let gemini_req = GenerateRequest {
            model,
            system_instruction: req.system_prompt.clone().unwrap_or_default(),
            tools,
            temperature: req.temperature,
            top_p: None,
            max_output_tokens: req.max_tokens,
            thinking: None,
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
            finish_reason: Some("stop".to_string()),
        };
        if self.kind().supports_strict_schema() {
            super::normalize_round_render_tools(&mut round);
        }
        Ok(round)
    }
}
