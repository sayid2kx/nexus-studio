//! Anthropic Claude LLM Provider adapter.

use super::types::{
    CanonicalChunk, CanonicalGenerateRequest, CanonicalMessage, CanonicalPart, CanonicalRole,
    CanonicalRound, CanonicalToolCall, CanonicalToolDef, LlmProvider, ProviderKind,
};
use anyhow::{Result, bail};
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const ANTHROPIC_API_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MAX_TOKENS: u32 = 4096;

pub struct AnthropicProvider {
    api_key: String,
    http: reqwest::Client,
    model: String,
}

#[derive(Serialize)]
struct AnthropicRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
    messages: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    stream: bool,
}

impl AnthropicProvider {
    pub fn new(api_key: impl Into<String>, model: Option<String>) -> Self {
        let api_key = api_key.into();
        let http = crate::crypto::tls::build_pqc_reqwest_client(
            None,
            Some(Duration::from_secs(60)),
            true,
            true,
            None,
            false,
        )
        .unwrap_or_default();
        Self {
            api_key,
            http,
            model: model.unwrap_or_else(|| "claude-3-5-sonnet-latest".to_string()),
        }
    }

    pub fn to_anthropic_messages(messages: &[CanonicalMessage]) -> Vec<Value> {
        let mut out = Vec::new();
        for msg in messages {
            match msg.role {
                CanonicalRole::System => {
                    continue;
                }
                CanonicalRole::User => {
                    let mut content_arr = Vec::new();
                    for part in &msg.parts {
                        if let CanonicalPart::Text { text } = part {
                            content_arr.push(json!({ "type": "text", "text": text }));
                        }
                    }
                    if !content_arr.is_empty() {
                        out.push(json!({
                            "role": "user",
                            "content": content_arr,
                        }));
                    }
                }
                CanonicalRole::Assistant => {
                    let mut content_arr = Vec::new();
                    for part in &msg.parts {
                        match part {
                            CanonicalPart::Text { text } => {
                                content_arr.push(json!({ "type": "text", "text": text }));
                            }
                            CanonicalPart::Thought { thought } => {
                                content_arr.push(json!({ "type": "thinking", "thinking": thought }));
                            }
                            CanonicalPart::ToolCall { id, name, arguments } => {
                                content_arr.push(json!({
                                    "type": "tool_use",
                                    "id": id,
                                    "name": name,
                                    "input": arguments,
                                }));
                            }
                            _ => {}
                        }
                    }
                    if !content_arr.is_empty() {
                        out.push(json!({
                            "role": "assistant",
                            "content": content_arr,
                        }));
                    }
                }
                CanonicalRole::Tool => {
                    let mut content_arr = Vec::new();
                    for part in &msg.parts {
                        if let CanonicalPart::ToolResult { tool_call_id, output, is_error } = part {
                            content_arr.push(json!({
                                "type": "tool_result",
                                "tool_use_id": tool_call_id,
                                "content": output,
                                "is_error": is_error,
                            }));
                        }
                    }
                    if !content_arr.is_empty() {
                        out.push(json!({
                            "role": "user",
                            "content": content_arr,
                        }));
                    }
                }
            }
        }
        out
    }

    pub fn to_anthropic_tools(tools: &[CanonicalToolDef]) -> Vec<Value> {
        tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "input_schema": t.parameters,
                })
            })
            .collect()
    }
}

#[async_trait::async_trait]
impl LlmProvider for AnthropicProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    fn default_model(&self) -> &'static str {
        "claude-3-5-sonnet-latest"
    }

    async fn stream_generate(
        &self,
        req: &CanonicalGenerateRequest,
        cancel: &CancellationToken,
        on_chunk: &mut (dyn FnMut(CanonicalChunk) + Send),
    ) -> Result<CanonicalRound> {
        let model = if !req.model.is_empty() {
            &req.model
        } else {
            &self.model
        };

        let messages = Self::to_anthropic_messages(&req.messages);
        let tools = Self::to_anthropic_tools(&req.tools);

        let anthropic_req = AnthropicRequest {
            model,
            max_tokens: req.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            system: req.system_prompt.as_deref(),
            messages,
            tools,
            temperature: req.temperature,
            stream: true,
        };

        let mut headers = HeaderMap::new();
        headers.insert("x-api-key", HeaderValue::from_str(&self.api_key)?);
        headers.insert("anthropic-version", HeaderValue::from_static(ANTHROPIC_VERSION));
        headers.insert("content-type", HeaderValue::from_static("application/json"));

        let res = self
            .http
            .post(ANTHROPIC_API_URL)
            .headers(headers)
            .json(&anthropic_req)
            .send()
            .await?;

        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            bail!("Anthropic API error (HTTP {status}): {body}");
        }

        let mut stream = res.bytes_stream();
        let mut text_acc = String::new();
        let mut thought_acc = String::new();
        let mut tool_calls: Vec<CanonicalToolCall> = Vec::new();
        let mut current_tool_id = String::new();
        let mut current_tool_name = String::new();
        let mut current_tool_args_str = String::new();

        let mut buffer = String::new();

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    bail!("Request cancelled by user");
                }
                chunk_opt = stream.next() => {
                    let Some(chunk_res) = chunk_opt else { break; };
                    let chunk = chunk_res?;
                    buffer.push_str(&String::from_utf8_lossy(&chunk));

                    while let Some(pos) = buffer.find("\n\n") {
                        let event_str = buffer[..pos].to_string();
                        buffer.drain(..pos + 2);

                        for line in event_str.lines() {
                            if let Some(data) = line.strip_prefix("data: ") {
                                if data == "[DONE]" {
                                    continue;
                                }
                                if let Ok(val) = serde_json::from_str::<Value>(data) {
                                    let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                                    match ev_type {
                                        "content_block_start" => {
                                            if let Some(cb) = val.get("content_block") {
                                                let block_type = cb.get("type").and_then(Value::as_str).unwrap_or("");
                                                if block_type == "tool_use" {
                                                    current_tool_id = cb.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                                                    current_tool_name = cb.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                                                    current_tool_args_str.clear();
                                                }
                                            }
                                        }
                                        "content_block_delta" => {
                                            if let Some(delta) = val.get("delta") {
                                                let delta_type = delta.get("type").and_then(Value::as_str).unwrap_or("");
                                                if delta_type == "text_delta" {
                                                    if let Some(t) = delta.get("text").and_then(Value::as_str) {
                                                        text_acc.push_str(t);
                                                        on_chunk(CanonicalChunk::Text(t.to_string()));
                                                    }
                                                } else if delta_type == "thinking_delta" {
                                                    if let Some(th) = delta.get("thinking").and_then(Value::as_str) {
                                                        thought_acc.push_str(th);
                                                        on_chunk(CanonicalChunk::Thought(th.to_string()));
                                                    }
                                                } else if delta_type == "input_json_delta" {
                                                    if let Some(p) = delta.get("partial_json").and_then(Value::as_str) {
                                                        current_tool_args_str.push_str(p);
                                                        on_chunk(CanonicalChunk::ToolCallDelta {
                                                            index: tool_calls.len(),
                                                            id: Some(current_tool_id.clone()),
                                                            name: Some(current_tool_name.clone()),
                                                            args_delta: p.to_string(),
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                        "content_block_stop" => {
                                            if !current_tool_name.is_empty() {
                                                let args = serde_json::from_str::<Value>(&current_tool_args_str)
                                                    .unwrap_or_else(|_| json!({}));
                                                tool_calls.push(CanonicalToolCall {
                                                    id: if current_tool_id.is_empty() { uuid::Uuid::new_v4().to_string() } else { current_tool_id.clone() },
                                                    name: current_tool_name.clone(),
                                                    args,
                                                });
                                                current_tool_id.clear();
                                                current_tool_name.clear();
                                                current_tool_args_str.clear();
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut round = CanonicalRound {
            text: text_acc,
            thought: thought_acc,
            tool_calls,
            total_tokens: None,
            finish_reason: Some("stop".to_string()),
        };
        if self.kind().supports_strict_schema() {
            super::normalize_round_render_tools(&mut round);
        }
        Ok(round)
    }
}
