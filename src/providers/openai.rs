//! OpenAI & Grok (xAI) & Local OpenAI-compatible LLM Provider adapter.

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

pub struct OpenAiProvider {
    kind: ProviderKind,
    api_key: String,
    base_url: String,
    model: String,
    http: reqwest::Client,
}

#[derive(Serialize)]
struct OpenAiChatRequest<'a> {
    model: &'a str,
    messages: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    stream: bool,
}

impl OpenAiProvider {
    pub fn new(
        kind: ProviderKind,
        api_key: impl Into<String>,
        base_url: Option<String>,
        model: Option<String>,
    ) -> Self {
        let api_key = api_key.into();
        let default_url = match kind {
            ProviderKind::Grok => "https://api.x.ai/v1",
            ProviderKind::Local => "http://localhost:11434/v1",
            _ => "https://api.openai.com/v1",
        };
        let default_model = match kind {
            ProviderKind::Grok => "grok-2-latest",
            ProviderKind::Local => "llama3",
            _ => "gpt-4o",
        };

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
            kind,
            api_key,
            base_url: base_url.unwrap_or_else(|| default_url.to_string()),
            model: model.unwrap_or_else(|| default_model.to_string()),
            http,
        }
    }

    pub fn to_openai_messages(messages: &[CanonicalMessage], system_prompt: Option<&str>) -> Vec<Value> {
        let mut out = Vec::new();

        if let Some(sys) = system_prompt {
            if !sys.trim().is_empty() {
                out.push(json!({
                    "role": "system",
                    "content": sys,
                }));
            }
        }

        for msg in messages {
            match msg.role {
                CanonicalRole::System => {
                    for part in &msg.parts {
                        if let CanonicalPart::Text { text } = part {
                            out.push(json!({
                                "role": "system",
                                "content": text,
                            }));
                        }
                    }
                }
                CanonicalRole::User => {
                    let mut text_acc = String::new();
                    for part in &msg.parts {
                        if let CanonicalPart::Text { text } = part {
                            text_acc.push_str(text);
                        }
                    }
                    out.push(json!({
                        "role": "user",
                        "content": text_acc,
                    }));
                }
                CanonicalRole::Assistant => {
                    let mut text_acc = String::new();
                    let mut tool_calls_arr = Vec::new();

                    for part in &msg.parts {
                        match part {
                            CanonicalPart::Text { text } => {
                                text_acc.push_str(text);
                            }
                            CanonicalPart::ToolCall { id, name, arguments } => {
                                tool_calls_arr.push(json!({
                                    "id": id,
                                    "type": "function",
                                    "function": {
                                        "name": name,
                                        "arguments": arguments.to_string(),
                                    }
                                }));
                            }
                            _ => {}
                        }
                    }

                    let mut obj = json!({
                        "role": "assistant",
                    });
                    if !text_acc.is_empty() {
                        obj["content"] = Value::String(text_acc);
                    }
                    if !tool_calls_arr.is_empty() {
                        obj["tool_calls"] = Value::Array(tool_calls_arr);
                    }
                    out.push(obj);
                }
                CanonicalRole::Tool => {
                    for part in &msg.parts {
                        if let CanonicalPart::ToolResult { tool_call_id, output, .. } = part {
                            out.push(json!({
                                "role": "tool",
                                "tool_call_id": tool_call_id,
                                "content": output,
                            }));
                        }
                    }
                }
            }
        }
        out
    }

    pub fn to_openai_tools(tools: &[CanonicalToolDef]) -> Vec<Value> {
        tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    }
                })
            })
            .collect()
    }
}

#[async_trait::async_trait]
impl LlmProvider for OpenAiProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn default_model(&self) -> &'static str {
        match self.kind {
            ProviderKind::Grok => "grok-2-latest",
            ProviderKind::Local => "llama3",
            _ => "gpt-4o",
        }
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

        let messages = Self::to_openai_messages(&req.messages, req.system_prompt.as_deref());
        let tools = Self::to_openai_tools(&req.tools);

        let chat_req = OpenAiChatRequest {
            model,
            messages,
            tools,
            temperature: req.temperature,
            max_tokens: req.max_tokens,
            stream: true,
        };

        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));

        let mut headers = HeaderMap::new();
        headers.insert(
            "Authorization",
            HeaderValue::from_str(&format!("Bearer {}", self.api_key))?,
        );
        headers.insert("Content-Type", HeaderValue::from_static("application/json"));

        let res = self
            .http
            .post(&url)
            .headers(headers)
            .json(&chat_req)
            .send()
            .await?;

        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            bail!("{} API error (HTTP {status}): {body}", self.kind.as_str());
        }

        let mut stream = res.bytes_stream();
        let mut text_acc = String::new();
        let mut thought_acc = String::new();
        let mut tool_calls_map: std::collections::BTreeMap<usize, (String, String, String)> =
            std::collections::BTreeMap::new();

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
                                    if let Some(choices) = val.get("choices").and_then(Value::as_array) {
                                        for choice in choices {
                                            if let Some(delta) = choice.get("delta") {
                                                // 1. Text content
                                                if let Some(content) = delta.get("content").and_then(Value::as_str) {
                                                    text_acc.push_str(content);
                                                    on_chunk(CanonicalChunk::Text(content.to_string()));
                                                }

                                                // 2. Reasoning / thought (Grok, DeepSeek, OpenAI o1/o3 reasoning_content)
                                                if let Some(reasoning) = delta.get("reasoning_content").or_else(|| delta.get("reasoning")).and_then(Value::as_str) {
                                                    thought_acc.push_str(reasoning);
                                                    on_chunk(CanonicalChunk::Thought(reasoning.to_string()));
                                                }

                                                // 3. Streaming tool calls
                                                if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                                                    for tc in tool_calls {
                                                        let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                                                        let entry = tool_calls_map.entry(idx).or_insert_with(|| {
                                                            (String::new(), String::new(), String::new())
                                                        });

                                                        let mut delta_id: Option<String> = None;
                                                        let mut delta_name: Option<String> = None;

                                                        if let Some(id) = tc.get("id").and_then(Value::as_str) {
                                                            entry.0 = id.to_string();
                                                            delta_id = Some(id.to_string());
                                                        }
                                                        if let Some(func) = tc.get("function") {
                                                            if let Some(name) = func.get("name").and_then(Value::as_str) {
                                                                entry.1.push_str(name);
                                                                delta_name = Some(name.to_string());
                                                            }
                                                            if let Some(args_chunk) = func.get("arguments").and_then(Value::as_str) {
                                                                entry.2.push_str(args_chunk);
                                                                on_chunk(CanonicalChunk::ToolCallDelta {
                                                                    index: idx,
                                                                    id: delta_id,
                                                                    name: delta_name,
                                                                    args_delta: args_chunk.to_string(),
                                                                });
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let tool_calls = tool_calls_map
            .into_values()
            .map(|(id, name, args_str)| {
                let args = serde_json::from_str::<Value>(&args_str).unwrap_or_else(|_| json!({}));
                CanonicalToolCall {
                    id: if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id },
                    name,
                    args,
                }
            })
            .collect();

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
