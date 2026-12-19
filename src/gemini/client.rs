//! Gemini REST streaming client — port of the `@google/genai` transport used
//! by `config/gemini.ts::createChat` + `utils/tool-protocol.ts::collectStream`.
//!
//! Replaces the SDK with a raw reqwest call to
//! `POST /v1beta/models/{model}:streamGenerateContent?alt=sse` and an
//! incremental SSE frame reader. Owned `Vec<u8>` buffer, zero re-copies:
//! chunks are appended as raw bytes, complete `data:` payloads are copied
//! exactly once into a caller-provided scratch buffer and parsed per event.
//! Retries are NOT implemented here — the chat layer owns the retry loop
//! (its matcher pattern-matches on 503/429/“Service Unavailable”/…, which the
//! error message of this client is guaranteed to surface).

use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::types::{Content, FunctionCall, GenerateRequest, GenerateRound};
use crate::utils::model_text::sanitize_model_text;

/// One streamed part handed to the caller's callback. Reasoning summaries
/// (`"thought": true` parts) arrive as [`StreamChunk::Thought`] — the chat
/// engine measures the real thinking phase from them (and can surface them
/// live), while answer text arrives as [`StreamChunk::Text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamChunk<'a> {
    Thought(&'a str),
    Text(&'a str),
}

const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// TS `AI_CLIENT_CACHE_LIMIT` — bounded per-API-key shared HTTP client cache.
const HTTP_CLIENT_CACHE_LIMIT: usize = 4;

/// Streaming client against `https://generativelanguage.googleapis.com/v1beta`.
pub struct GeminiClient {
    api_key: String,
    http: reqwest::Client,
}

impl GeminiClient {
    pub fn new(api_key: impl Into<String>) -> Self {
        let api_key = api_key.into();
        let http = shared_http_client(&api_key);
        Self { api_key, http }
    }

    /// Streams one round. `contents` = full history INCLUDING the new user
    /// turn. Calls `on_chunk` for every incremental piece (answer text as
    /// [`StreamChunk::Text`], reasoning summaries as [`StreamChunk::Thought`]
    /// — like `collectStream`'s onChunk, plus thought visibility).
    /// Cancellation token aborts the stream.
    pub async fn stream_generate(
        &self,
        req: &GenerateRequest,
        contents: &[Content],
        cancel: &CancellationToken,
        on_chunk: &mut (dyn FnMut(StreamChunk) + Send),
    ) -> Result<GenerateRound> {
        self.stream_generate_inner(req, contents, true, cancel, on_chunk)
            .await
    }

    /// Streams one round with tool calling disabled via `toolConfig` (`mode: "NONE"`)
    /// while keeping tool declarations intact so prior `functionCall`/`functionResponse`
    /// history remains schema-valid.
    pub async fn stream_generate_text_only(
        &self,
        req: &GenerateRequest,
        contents: &[Content],
        cancel: &CancellationToken,
        on_chunk: &mut (dyn FnMut(StreamChunk) + Send),
    ) -> Result<GenerateRound> {
        self.stream_generate_inner(req, contents, false, cancel, on_chunk)
            .await
    }

    async fn stream_generate_inner(
        &self,
        req: &GenerateRequest,
        contents: &[Content],
        allow_tool_calls: bool,
        cancel: &CancellationToken,
        on_chunk: &mut (dyn FnMut(StreamChunk) + Send),
    ) -> Result<GenerateRound> {
        let url = format!(
            "{BASE_URL}/models/{}:streamGenerateContent?alt=sse",
            req.model.as_str()
        );
        // Single-pass typed serialization (no Value DOM) — directly the
        // bytes reqwest would otherwise build by re-serializing a
        // `build_request_body` tree.
        let body = request_body_bytes_with_mode(req, contents, allow_tool_calls)?;

        let response = tokio::select! {
            _ = cancel.cancelled() => return Ok(GenerateRound::default()),
            res = self
                .http
                .post(&url)
                .header("x-goog-api-key", &self.api_key)
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body)
                .send() => res.map_err(|e| anyhow!("Gemini request failed: {e}"))?,
        };

        // Non-2xx: surface the HTTP status code AND the body detail so the
        // chat layer retry matcher (503 / 429 / "high demand" /
        // "Service Unavailable") ports unchanged from the TS version.
        if !response.status().is_success() {
            let status = response.status();
            let code = status.as_u16();
            let reason = status.canonical_reason().unwrap_or("Unknown");
            let detail = tokio::select! {
                _ = cancel.cancelled() => return Ok(GenerateRound::default()),
                txt = response.text() => txt.unwrap_or_default(),
            };
            let detail = detail.trim();
            if detail.is_empty() {
                bail!("Gemini request failed: HTTP {code} — {reason}");
            }
            bail!("Gemini request failed: HTTP {code} — {detail}");
        }

        // No total timeout: these streams run for minutes (whole tool rounds).
        let mut stream = response.bytes_stream();

        let mut parser = SseParser::default();
        // Reused across events: the payload is copied out of the reader buffer
        // exactly once, here, then parsed.
        let mut scratch: Vec<u8> = Vec::with_capacity(8 * 1024);

        let mut round = GenerateRound {
            text: String::with_capacity(2 * 1024),
            ..GenerateRound::default()
        };
        // TS `usageTokenCount` starts at 0 and the LAST seen total wins
        // (REST streams carry cumulative usage per chunk).
        let mut usage: i64 = 0;

        loop {
            // Drain every event already buffered before waiting on the socket,
            // stopping immediately if Esc/Stop landed mid-chunk.
            while parser.next_payload(&mut scratch) {
                if cancel.is_cancelled() {
                    break;
                }
                if scratch.is_empty() {
                    continue;
                }
                apply_payload(&mut round, &mut usage, &scratch, on_chunk)?;
            }
            if cancel.is_cancelled() {
                break;
            }

            // Cancellation drops the response (stream) the moment we return.
            // Esc-to-stop: cancellation breaks GRACEFULLY — the round streamed
            // so far is returned as `Ok`, and callers detect the interrupt via
            // `cancel.is_cancelled()` (the chat engine finalizes the partial
            // answer; the goal engine marks the goal aborted). An `Err` here
            // would surface as a pipeline error instead of an intended stop.
            let item = tokio::select! {
                _ = cancel.cancelled() => break,
                item = stream.next() => item,
            };
            let Some(chunk) = item else {
                // Natural EOF: flush a final event that lacks its blank-line
                // terminator.
                if parser.finish(&mut scratch) && !scratch.is_empty() {
                    apply_payload(&mut round, &mut usage, &scratch, on_chunk)?;
                }
                break;
            };
            match chunk {
                Ok(bytes) => parser.push(&bytes),
                Err(e) => bail!("Gemini stream error: {e}"),
            }
        }

        // TS: usage only counts when > 0 (`if (round.usageTokenCount > 0)`).
        round.total_tokens = (usage > 0).then_some(usage);
        Ok(round)
    }
}

// ─────────────────────────────────────────────
// Shared HTTP client (port of the TS AI client cache)
// ─────────────────────────────────────────────

static HTTP_CLIENTS: Lazy<Mutex<Vec<(String, reqwest::Client)>>> =
    Lazy::new(|| Mutex::new(Vec::new()));

/// Reqwest clients are pooled (cheap `Clone`), but rebuilding them per chat
/// would drop keep-alive sockets — mirror the TS bounded 4-key cache so
/// every chat for the same API key reuses one pool.
fn shared_http_client(api_key: &str) -> reqwest::Client {
    let mut cache = HTTP_CLIENTS.lock();
    if let Some((_, client)) = cache.iter().find(|(key, _)| key == api_key) {
        return client.clone();
    }
    let client = build_http_client();
    if cache.len() >= HTTP_CLIENT_CACHE_LIMIT {
        cache.remove(0); // evict the oldest entry
    }
    cache.push((api_key.to_string(), client.clone()));
    client
}

fn build_http_client() -> reqwest::Client {
    crate::crypto::tls::build_pqc_reqwest_client(
        Some(CONNECT_TIMEOUT),
        None,
        // Long-lived streams must never hit a total timeout.
        true,
        // SSE chunks must not sit in Nagle's buffer — deliver each byte
        // burst as soon as it arrives (first-token latency).
        true,
        None,
        false,
    )
    .expect("PQC reqwest client build cannot fail")
}

// ─────────────────────────────────────────────
// Request body (wire shapes of the Gemini REST API)
// ─────────────────────────────────────────────

#[derive(Serialize)]
struct GenerationConfigWire<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(rename = "topP", skip_serializing_if = "Option::is_none")]
    top_p: Option<f32>,
    #[serde(rename = "maxOutputTokens", skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<&'a u32>,
    #[serde(rename = "thinkingConfig", skip_serializing_if = "Option::is_none")]
    thinking_config: Option<&'a crate::types::ThinkingConfig>,
}

/// DOM builder for the wire body — kept for the wire-shape tests
/// (`request_body_bytes` is the production path used by `stream_generate`).
#[cfg(test)]
fn build_request_body(req: &GenerateRequest, contents: &[Content]) -> Value {
    use serde_json::json;
    let contents = serde_json::to_value(contents).unwrap_or_else(|_| json!([]));
    let generation_config = GenerationConfigWire {
        temperature: req.temperature,
        top_p: req.top_p,
        max_output_tokens: req.max_output_tokens.as_ref(),
        thinking_config: req.thinking.as_ref(),
    };
    let mut body = json!({
        "contents": contents,
        "systemInstruction": { "parts": [ { "text": req.system_instruction } ] },
        "generationConfig": generation_config,
    });
    if !req.tools.is_empty() {
        body["tools"] = json!([{ "functionDeclarations": &req.tools }]);
    }
    body
}

/// Direct typed → JSON-bytes serialization of the request body: ONE serde
/// pass with no intermediate `Value` DOM (`build_request_body` doubles the
/// work — to_value the contents, then reqwest re-serializes the DOM). Byte-
/// identical output to `serde_json::to_vec(&build_request_body(..))`.
#[derive(Serialize)]
struct RequestBodyWire<'a> {
    contents: &'a [Content],
    #[serde(rename = "systemInstruction")]
    system_instruction: SystemInstructionWire<'a>,
    #[serde(rename = "generationConfig")]
    generation_config: GenerationConfigWire<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<[ToolsWire<'a>; 1]>,
    #[serde(rename = "toolConfig", skip_serializing_if = "Option::is_none")]
    tool_config: Option<ToolConfigWire>,
}

#[derive(Serialize)]
struct ToolConfigWire {
    #[serde(rename = "functionCallingConfig")]
    function_calling_config: FunctionCallingConfigWire,
}

#[derive(Serialize)]
struct FunctionCallingConfigWire {
    mode: &'static str,
}

#[derive(Serialize)]
struct SystemInstructionWire<'a> {
    parts: [InstructionPartWire<'a>; 1],
}

#[derive(Serialize)]
struct InstructionPartWire<'a> {
    text: &'a str,
}

#[derive(Serialize)]
struct ToolsWire<'a> {
    #[serde(rename = "functionDeclarations")]
    function_declarations: &'a [crate::gemini::types::FunctionDeclaration],
}

pub fn request_body_bytes(req: &GenerateRequest, contents: &[Content]) -> Result<Vec<u8>> {
    request_body_bytes_with_mode(req, contents, true)
}

pub fn request_body_bytes_with_mode(
    req: &GenerateRequest,
    contents: &[Content],
    allow_tool_calls: bool,
) -> Result<Vec<u8>> {
    let tools = (!req.tools.is_empty()).then(|| {
        [ToolsWire {
            function_declarations: &req.tools,
        }]
    });
    let tool_config = (!allow_tool_calls && !req.tools.is_empty()).then_some(ToolConfigWire {
        function_calling_config: FunctionCallingConfigWire { mode: "NONE" },
    });
    serde_json::to_vec(&RequestBodyWire {
        contents,
        system_instruction: SystemInstructionWire {
            parts: [InstructionPartWire {
                text: &req.system_instruction,
            }],
        },
        generation_config: GenerationConfigWire {
            temperature: req.temperature,
            top_p: req.top_p,
            max_output_tokens: req.max_output_tokens.as_ref(),
            thinking_config: req.thinking.as_ref(),
        },
        tools,
        tool_config,
    })
    .map_err(|e| anyhow!("request body serialization failed: {e}"))
}

// ─────────────────────────────────────────────
// SSE frame reader
// ─────────────────────────────────────────────

/// Incremental reader over raw HTTP (chunked) bytes, per the SSE spec framed
/// as lines terminated by `\n` (optionally `\r\n`). Owns ONE growable
/// buffer: chunks extend it, complete payloads are copied into `scratch`,
/// and a read cursor advances until an amortized compaction is needed.
#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
    /// First unread byte. Completed events advance this cursor instead of
    /// draining the front of the Vec, which would memmove the remaining SSE
    /// frames once per event in a large HTTP chunk.
    offset: usize,
}

impl SseParser {
    /// Append raw bytes from the HTTP body. Exposed for benchmarks and
    /// embedders that own their own transport.
    pub fn push(&mut self, chunk: &[u8]) {
        // Compact only after a meaningful prefix has been consumed. Across a
        // stream of small frames this makes buffer movement amortized rather
        // than quadratic in the number of events.
        if self.offset > 0 && (self.offset >= 32 * 1024 || self.offset >= self.buf.len() / 2) {
            let unread = self.buf.len() - self.offset;
            self.buf.copy_within(self.offset.., 0);
            self.buf.truncate(unread);
            self.offset = 0;
        }
        self.buf.extend_from_slice(chunk);
    }

    /// Extracts the next complete event payload (`data:` lines joined with
    /// `\n`, terminated by an empty line) into `scratch`, if one is fully
    /// buffered. Returns `true` when an event was emitted.
    pub fn next_payload(&mut self, scratch: &mut Vec<u8>) -> bool {
        scratch.clear();
        let mut complete = false;
        let mut boundary = false; // a blank line terminated the event
        let mut consumed = 0usize; // bytes through the terminating blank line
        let mut start = self.offset;

        while let Some(rel) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let nl = start + rel;
            let mut line_end = nl;
            if line_end > start && self.buf[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            let line = &self.buf[start..line_end];
            if let Some(rest) = line.strip_prefix(b"data:") {
                let rest = rest.strip_prefix(b" ").unwrap_or(rest);
                if !scratch.is_empty() {
                    scratch.push(b'\n');
                }
                scratch.extend_from_slice(rest);
                complete = true;
            }
            // "event:", "id:", "retry:" and ":" comment lines are ignored —
            // they carry nothing the SDK acted on either.
            start = nl + 1;
            if line.is_empty() {
                // Blank line = event boundary.
                if complete {
                    consumed = start;
                    boundary = true;
                    break;
                }
                consumed = start; // leading blank lines: discard and continue
            }
        }

        // Without a blank-line boundary the event may still grow (more
        // `data:` lines or chunk splits) — leave it buffered for a later
        // call or the end-of-stream flush in `finish`.
        if !(complete && boundary) {
            // Drop fully consumed leading blank/comment frames without
            // moving the still-unread suffix.
            if consumed > 0 {
                self.offset = consumed;
            }
            return false;
        }
        self.offset = consumed;
        if self.offset == self.buf.len() {
            self.buf.clear();
            self.offset = 0;
        }
        self.maybe_shrink();
        true
    }

    /// End-of-stream flush: emits a final event whose blank-line terminator
    /// never arrived.
    pub fn finish(&mut self, scratch: &mut Vec<u8>) -> bool {
        scratch.clear();
        let mut complete = false;
        let mut start = self.offset;
        while let Some(rel) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let nl = start + rel;
            let mut line_end = nl;
            if line_end > start && self.buf[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            if let Some(rest) = self.buf[start..line_end].strip_prefix(b"data:") {
                let rest = rest.strip_prefix(b" ").unwrap_or(rest);
                if !scratch.is_empty() {
                    scratch.push(b'\n');
                }
                scratch.extend_from_slice(rest);
                complete = true;
            }
            start = nl + 1;
        }
        // Trailing line without a newline at all.
        if let Some(rest) = self.buf[start..].strip_prefix(b"data:") {
            let rest = rest.strip_prefix(b" ").unwrap_or(rest);
            if !scratch.is_empty() {
                scratch.push(b'\n');
            }
            scratch.extend_from_slice(rest);
            complete = true;
        }
        self.buf.clear();
        self.offset = 0;
        self.maybe_shrink();
        complete
    }

    /// Keep memory bounded on very long sessions: only give capacity back
    /// when the buffer actually went oversized.
    fn maybe_shrink(&mut self) {
        if self.buf.is_empty() && self.buf.capacity() > 256 * 1024 {
            self.buf.shrink_to_fit();
        }
    }
}

// ─────────────────────────────────────────────
// Event interpretation — collectStream semantics
// ─────────────────────────────────────────────

/// Interprets one `data:` payload (a GenerateContentResponse chunk):
/// - `usageMetadata.totalTokenCount` (camelCase wire) — last value wins;
/// - `candidates[0].content.parts` text → sanitized, aggregated AND reported
///   through `on_chunk` as [`StreamChunk::Text`] (empty-after-sanitize
///   skipped), exactly like `collectStream`;
/// - `thought: true` parts → sanitized and reported as
///   [`StreamChunk::Thought`] (reasoning summaries — never aggregated into
///   the answer text), so the engine can measure the real thinking phase;
/// - parts with `functionCall` → collected in order (with their
///   `thoughtSignature` preserved — required when the turn is replayed),
///   consecutive identical repeats (same name + args) suppressed defensively;
/// - the last text-part `thoughtSignature` seen lands in
///   `round.text_signature` for the same replay requirement.
// ── Typed SSE payload ─────────────────────────────────────────────────
// One borrowed deserialization pass instead of building a `serde_json::Value`
// DOM per streamed chunk. Only the fields `collectStream` semantics consume
// are declared; unknown JSON fields are skipped by serde, exactly like the
// former `Value::get` lookups.

#[derive(serde::Deserialize)]
struct PayloadWire<'a> {
    #[serde(default, borrow)]
    candidates: Vec<CandidateWire<'a>>,
    #[serde(default, rename = "usageMetadata")]
    usage_metadata: Option<UsageMetadataWire>,
    #[serde(default)]
    error: Option<Value>,
    #[serde(default, rename = "promptFeedback")]
    prompt_feedback: Option<PromptFeedbackWire<'a>>,
}

#[derive(serde::Deserialize)]
struct CandidateWire<'a> {
    #[serde(default, rename = "finishReason", borrow)]
    finish_reason: Option<std::borrow::Cow<'a, str>>,
    #[serde(default)]
    content: Option<ContentWire<'a>>,
}

#[derive(serde::Deserialize)]
struct ContentWire<'a> {
    #[serde(default, borrow)]
    parts: Vec<PartWire<'a>>,
}

#[derive(serde::Deserialize)]
struct PartWire<'a> {
    // `Cow` + `borrow`: borrowed for escape-free strings, owned when the JSON
    // needs unescaping (`\n`, `\"`, …) — a plain `&str` would reject those.
    #[serde(default, borrow)]
    text: Option<std::borrow::Cow<'a, str>>,
    #[serde(default)]
    thought: Option<bool>,
    #[serde(default, rename = "functionCall")]
    function_call: Option<FunctionCallWire>,
    #[serde(default, rename = "thoughtSignature", borrow)]
    thought_signature: Option<std::borrow::Cow<'a, str>>,
}

#[derive(serde::Deserialize)]
struct FunctionCallWire {
    #[serde(default)]
    name: String,
    #[serde(default)]
    args: Option<Value>,
}

#[derive(serde::Deserialize)]
struct UsageMetadataWire {
    #[serde(default, rename = "totalTokenCount")]
    total_token_count: Option<i64>,
}

#[derive(serde::Deserialize)]
struct PromptFeedbackWire<'a> {
    #[serde(default, rename = "blockReason", borrow)]
    block_reason: Option<std::borrow::Cow<'a, str>>,
}

pub fn apply_payload(
    round: &mut GenerateRound,
    usage: &mut i64,
    payload: &[u8],
    on_chunk: &mut dyn FnMut(StreamChunk),
) -> Result<()> {
    let chunk: PayloadWire<'_> = serde_json::from_slice(payload)
        .map_err(|e| anyhow!("Gemini stream: malformed SSE payload: {e}"))?;

    if let Some(err_obj) = &chunk.error {
        let code = err_obj.get("code").and_then(Value::as_i64);
        let detail = String::from_utf8_lossy(payload);
        if let Some(code) = code {
            bail!("Gemini request failed: HTTP {code} — {}", detail.trim());
        }
        bail!("Gemini request failed: {}", detail.trim());
    }

    if let Some(total) = chunk.usage_metadata.and_then(|u| u.total_token_count) {
        *usage = total;
    }

    // Finish/block reasons are extracted (owned) BEFORE `candidates` is
    // consumed by value below, so the parts loop can move `args` out of
    // each `FunctionCallWire` instead of deep-cloning the `Value` DOM.
    let finish_reason = chunk
        .candidates
        .first()
        .and_then(|c| c.finish_reason.as_deref())
        .filter(|reason| !reason.is_empty())
        .map(str::to_string);
    if let Some(reason) = finish_reason {
        round.finish_reason = Some(reason);
    } else if round.finish_reason.is_none()
        && let Some(block_reason) = chunk.prompt_feedback.and_then(|p| p.block_reason)
        && !block_reason.is_empty()
    {
        round.finish_reason = Some(format!("PROMPT_BLOCKED:{block_reason}"));
    }

    let Some(parts) = chunk
        .candidates
        .into_iter()
        .next()
        .and_then(|c| c.content)
        .map(|c| c.parts)
    else {
        return Ok(());
    };

    for part in parts {
        let thought_signature = part
            .thought_signature.as_deref()
            .and_then(|s| (!s.is_empty()).then(|| s.to_string()));

        // A function call may only stream once, but dedupe identical
        // consecutive repeats defensively (same name + args as the last one).
        if let Some(fc) = part.function_call {
            let args = fc
                .args
                .filter(|v| !v.is_null())
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            let duplicate = round
                .function_calls
                .last()
                .is_some_and(|last| last.name == fc.name && args_equal(&last.args, &args));
            if !duplicate {
                round.function_calls.push(FunctionCall {
                    name: fc.name,
                    args,
                    thought_signature: thought_signature.clone(),
                });
            }
        }

        // Thought parts are reasoning summaries — preserve any `thoughtSignature`
        // before skipping answer-text aggregation.
        if part.thought.unwrap_or(false) {
            if let Some(t) = part.text.as_deref() {
                let safe = sanitize_model_text(t);
                if !safe.is_empty() {
                    round.thought_chars += safe.chars().count();
                    on_chunk(StreamChunk::Thought(&safe));
                }
            }
            if thought_signature.is_some() {
                round.text_signature = thought_signature;
            }
            continue;
        }
        if part.text.is_some() && thought_signature.is_some() {
            round.text_signature = thought_signature;
        }
        if let Some(t) = part.text.as_deref() {
            let safe = sanitize_model_text(t);
            if !safe.is_empty() {
                round.text.push_str(&safe);
                on_chunk(StreamChunk::Text(&safe));
            }
        }
    }
    Ok(())
}

/// TS `JSON.stringify(args ?? {})` — used for the consecutive-duplicate check.
fn args_equal(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    let a_empty = a.is_null() || a.as_object().is_some_and(|o| o.is_empty());
    let b_empty = b.is_null() || b.as_object().is_some_and(|o| o.is_empty());
    a_empty && b_empty
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ── SSE parser (chunk-split scenarios) ──────────────────────────────

    fn events_of(chunks: &[&str]) -> Vec<String> {
        let mut parser = SseParser::default();
        let mut scratch = Vec::new();
        let mut out = Vec::new();
        for chunk in chunks {
            parser.push(chunk.as_bytes());
            while parser.next_payload(&mut scratch) {
                out.push(String::from_utf8_lossy(&scratch).into_owned());
            }
        }
        if parser.finish(&mut scratch) && !scratch.is_empty() {
            out.push(String::from_utf8_lossy(&scratch).into_owned());
        }
        out
    }

    #[test]
    fn parser_reads_all_events_from_a_single_chunk() {
        let events = events_of(&["data: {\"a\":1}\n\ndata: {\"b\":2}\n\n"]);
        assert_eq!(events, vec!["{\"a\":1}", "{\"b\":2}"]);
    }

    #[test]
    fn parser_advances_a_cursor_between_frames_in_one_chunk() {
        let mut parser = SseParser::default();
        let mut scratch = Vec::new();
        parser.push(b"data: first\n\ndata: second\n\n");
        assert!(parser.next_payload(&mut scratch));
        assert_eq!(scratch, b"first");
        // The unread frame remains in place; the parser records its offset
        // instead of shifting the Vec after every event.
        assert!(!parser.buf.is_empty());
        assert!(parser.offset > 0);
        assert!(parser.next_payload(&mut scratch));
        assert_eq!(scratch, b"second");
        assert!(parser.buf.is_empty());
        assert_eq!(parser.offset, 0);
    }

    #[test]
    fn parser_handles_payload_ssplit_across_chunk_reads() {
        // One "data: " payload spanning multiple chunk reads at arbitrary
        // byte boundaries (mid-JSON, mid "data: ", without any newline).
        let events = events_of(&["data: {\"te", "xt\": \"héllo\", ", "\"n\": 4}\n\n"]);
        assert_eq!(events, vec!["{\"text\": \"héllo\", \"n\": 4}"]);
    }

    #[test]
    fn parser_ignores_event_id_and_comment_lines() {
        let events = events_of(&[
            ": keepalive\n\n",
            "event: message\ndata: {\"x\":1}\nid: 12\nretry: 3000\n\n",
        ]);
        assert_eq!(events, vec!["{\"x\":1}"]);
    }

    #[test]
    fn parser_joins_multiple_data_lines_with_newline() {
        let events = events_of(&["data: line1\ndata: line2\n\n"]);
        assert_eq!(events, vec!["line1\nline2"]);
    }

    #[test]
    fn parser_accepts_crlf_terminators() {
        let events = events_of(&["data: {\"a\":1}\r\n\r\n"]);
        assert_eq!(events, vec!["{\"a\":1}"]);
    }

    #[test]
    fn parser_withholds_event_until_its_blank_terminator() {
        let mut parser = SseParser::default();
        let mut scratch = Vec::new();
        parser.push(b"data: {\"a\":1}\n");
        assert!(!parser.next_payload(&mut scratch));
        parser.push(b"da"); // incomplete `data:` line spanning chunks
        assert!(!parser.next_payload(&mut scratch));
        parser.push(b"ta: line2\n\n");
        assert!(parser.next_payload(&mut scratch));
        assert_eq!(scratch, "{\"a\":1}\nline2".as_bytes());
        assert!(!parser.next_payload(&mut scratch));
    }

    #[test]
    fn parser_finish_flushes_unterminated_final_event() {
        let events = events_of(&["data: {\"a\":1}\n\ndata: {\"b\":2}\n"]);
        // The final `data:` line never got its blank terminator but the last
        // line DOES end with \n → withheld by next_payload, flushed at EOF.
        assert_eq!(events, vec!["{\"a\":1}", "{\"b\":2}"]);

        let events = events_of(&["data: {\"c\":3}"]);
        assert_eq!(events, vec!["{\"c\":3}"]);
    }

    #[test]
    fn parser_buffer_shrinks_only_when_oversized() {
        // Simulate an oversized buffer, then drain it completely.
        let big = "data: ".to_string() + &"x".repeat(300 * 1024) + "\n\n";
        let mut parser = SseParser::default();
        let mut scratch = Vec::new();
        parser.push(big.as_bytes());
        assert!(parser.next_payload(&mut scratch));
        assert!(parser.buf.is_empty());
        assert!(parser.buf.capacity() <= 256 * 1024);
        // And the parser keeps working right after the shrink.
        parser.push(b"data: {\"a\":1}\n\n");
        assert!(parser.next_payload(&mut scratch));
        assert_eq!(scratch, b"{\"a\":1}");
    }

    // ── apply_payload (collectStream semantics) ─────────────────────────

    #[test]
    fn apply_payload_collects_function_calls_and_cumulative_usage() {
        let payload = json!({
            "candidates": [{
                "content": { "role": "model", "parts": [
                    { "functionCall": { "name": "read_file", "args": { "path": "a.rs" } } }
                ]}
            }],
            "usageMetadata": { "promptTokenCount": 120, "totalTokenCount": 187 }
        });
        let mut round = GenerateRound::default();
        let mut usage = 0;
        apply_payload(
            &mut round,
            &mut usage,
            payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();

        // Function call with camelCase wire `functionCall`, name required.
        assert_eq!(round.function_calls.len(), 1);
        assert_eq!(round.function_calls[0].name, "read_file");
        assert_eq!(round.function_calls[0].args, json!({ "path": "a.rs" }));
        // Usage = the aggregate round already reported by this chunk.
        assert_eq!(usage, 187);
        assert!(round.text.is_empty());
    }

    #[test]
    fn apply_payload_missing_name_and_args_match_ts_fallbacks() {
        let payload = json!({ "candidates": [{ "content": { "parts": [
            { "functionCall": {} }
        ]}, "usageMetadata": {}}]});
        let mut round = GenerateRound::default();
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(round.function_calls.len(), 1);
        assert_eq!(round.function_calls[0].name, ""); // TS `fc.name ?? ''`
        assert_eq!(round.function_calls[0].args, json!({})); // TS `fc.args ?? {}`
    }

    #[test]
    fn apply_payload_suppresses_consecutive_identical_call_repeats() {
        let mut round = GenerateRound::default();
        let payload = json!({ "candidates": [{ "content": { "parts": [
            { "functionCall": { "name": "list_directory", "args": { "path": "." } } }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(round.function_calls.len(), 1); // duplicate dropped

        // …but a different name or args still appends.
        let other = json!({ "candidates": [{ "content": { "parts": [
            { "functionCall": { "name": "list_directory", "args": { "path": "src" } } }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            other.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(round.function_calls.len(), 2);
    }

    #[test]
    fn apply_payload_handles_escaped_json_strings() {
        // Regression: a plain `&str` borrow rejects JSON strings that need
        // unescaping (`\n`, `\"`); the payload fields are Cow.
        let payload = br#"{"candidates":[{"content":{"parts":[
            {"text":"line one\nline two \"quoted\"","thoughtSignature":"sig-1"}
        ]}}]}"#;
        let mut round = GenerateRound::default();
        let mut chunks: Vec<String> = Vec::new();
        apply_payload(&mut round, &mut 0, payload, &mut |c| match c {
            StreamChunk::Text(t) | StreamChunk::Thought(t) => chunks.push(t.to_string()),
        })
        .unwrap();
        assert_eq!(round.text, "line one\nline two \"quoted\"");
        assert_eq!(chunks, vec!["line one\nline two \"quoted\""]);
        assert_eq!(round.text_signature.as_deref(), Some("sig-1"));
    }

    #[test]
    fn apply_payload_last_usage_value_wins() {
        let mut round = GenerateRound::default();
        let mut usage = 0;
        let empty = json!({ "candidates": []});
        for total in [10i64, 187, 900] {
            let payload = json!({ "usageMetadata": { "totalTokenCount": total }, "candidates": []});
            apply_payload(
                &mut round,
                &mut usage,
                payload.to_string().as_bytes(),
                &mut |_| {},
            )
            .unwrap();
        }
        apply_payload(
            &mut round,
            &mut usage,
            empty.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(usage, 900);
    }

    #[test]
    fn apply_payload_thought_parts_are_excluded_and_error_chunks_rejected() {
        let mut round = GenerateRound::default();
        let payload = json!({ "candidates": [{ "content": { "parts": [
            { "text": "thinking…", "thought": true }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert!(round.text.is_empty()); // thought text never aggregates

        let bad = b"not json{";
        assert!(apply_payload(&mut round, &mut 0, bad, &mut |_| {}).is_err());
    }

    /// Text aggregation + on_chunk mirroring. Ignored while the sibling
    /// `utils/model_text.rs` sanitizer is still a stub (`unimplemented!()`).
    #[test]
    fn apply_payload_aggregates_text_and_drives_on_chunk() {
        let mut round = GenerateRound::default();
        let mut chunks = Vec::new();
        let payload = json!({ "candidates": [{ "content": { "parts": [
            { "text": "Hel" }, { "functionCall": { "name": "t", "args": {} } }, { "text": "lo!" }, { "text": "" }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |s| {
                if let StreamChunk::Text(t) = s {
                    chunks.push(t.to_string())
                }
            },
        )
        .unwrap();
        // Aggregation plumbing: every non-empty sanitized part went through
        // on_chunk in part order and is concatenated into the round text
        // through the SAME sanitizer the client uses (sanitizer-agnostic).
        assert_eq!(chunks.len(), 2);
        assert_eq!(round.text, chunks.concat());
    }

    /// Reasoning summaries stream as `Thought` chunks (never as answer text)
    /// and are counted in `round.thought_chars` — the engine measures the
    /// real thinking phase from them.
    #[test]
    fn apply_payload_streams_thought_chunks_without_polluting_text() {
        let mut round = GenerateRound::default();
        let mut thoughts = Vec::new();
        let mut texts = Vec::new();
        let payload = json!({ "candidates": [{ "content": { "parts": [
            { "text": "weighing options…", "thought": true },
            { "text": "Answer body" },
            { "text": " more reasoning", "thought": true }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |s| match s {
                StreamChunk::Thought(t) => thoughts.push(t.to_string()),
                StreamChunk::Text(t) => texts.push(t.to_string()),
            },
        )
        .unwrap();
        assert_eq!(thoughts, vec!["weighing options…", " more reasoning"]);
        assert_eq!(texts, vec!["Answer body"]);
        assert_eq!(round.text, "Answer body"); // thoughts never aggregate
        assert!(round.thought_chars > 0);
        assert_eq!(
            round.thought_chars,
            "weighing options…".chars().count() + " more reasoning".chars().count()
        );
    }

    /// Gemini ≥3 enforcement wire: `thoughtSignature` on both function-call
    /// parts and text parts is round-tripped so the replayed model turn is
    /// never rejected with `INVALID_ARGUMENT` (missing thought_signature).
    #[test]
    fn apply_payload_preserves_thought_signatures_for_replay() {
        let mut round = GenerateRound::default();
        let payload = json!({ "candidates": [{ "content": { "parts": [
            { "text": "checking", "thought": true },
            { "functionCall": { "name": "run_command", "args": { "command": "ls" } },
              "thoughtSignature": "SIG-A" },
            { "text": "and also…" },
            { "functionCall": { "name": "list_directory", "args": {} },
              "thoughtSignature": "SIG-B" }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();

        // Each function call keeps its own signature…
        assert_eq!(
            round.function_calls[0].thought_signature.as_deref(),
            Some("SIG-A")
        );
        assert_eq!(
            round.function_calls[1].thought_signature.as_deref(),
            Some("SIG-B")
        );
        // …and no signed text part means no round-level signature.
        assert!(round.text_signature.is_none());
        // Thought parts never aggregate text.
        assert_eq!(round.text, "and also…");

        // A signed text part sets the round's text signature (last wins).
        let mut round = GenerateRound::default();
        let signed = json!({ "candidates": [{ "content": { "parts": [
            { "text": "a" }, { "text": "b", "thoughtSignature": "SIG-T" }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            signed.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(round.text_signature.as_deref(), Some("SIG-T"));

        // Unsigned/empty signatures never overwrite a captured one.
        let unsigned = json!({ "candidates": [{ "content": { "parts": [
            { "text": "c" }
        ]}}]});
        apply_payload(
            &mut round,
            &mut 0,
            unsigned.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(round.text_signature.as_deref(), Some("SIG-T"));

        // Replay serialization: the Part carries the signature on the wire.
        let wire = serde_json::to_value(super::super::types::Part {
            text: None,
            function_call: Some(super::super::types::FunctionCallWire {
                name: "run_command".into(),
                args: json!({}),
            }),
            function_response: None,
            thought_signature: Some("SIG-A".into()),
        })
        .unwrap();
        assert_eq!(
            wire,
            json!({ "functionCall": { "name": "run_command", "args": {} },
                    "thoughtSignature": "SIG-A" })
        );
    }

    // ── request body (wire JSON) ────────────────────────────────────────

    #[test]
    fn request_body_matches_gemini_rest_wire_shapes() {
        let req = GenerateRequest {
            model: crate::types::GeminiModel::FlashLiteLatest,
            system_instruction: "SYS".to_string(),
            tools: vec![super::super::types::FunctionDeclaration {
                name: "read_file".to_string(),
                description: "r".to_string(),
                parameters: Some(json!({ "type": "OBJECT" })),
            }],
            temperature: Some(0.2),
            top_p: Some(0.95),
            max_output_tokens: Some(8192),
            thinking: None,
        };
        let contents = vec![Content {
            role: "user".to_string(),
            parts: vec![super::super::types::Part {
                text: Some("hi".to_string()),
                function_call: Some(super::super::types::FunctionCallWire {
                    name: "f".to_string(),
                    args: json!({ "k": 1 }),
                }),
                function_response: None,
                thought_signature: None,
            }],
        }];
        let body = build_request_body(&req, &contents);
        assert_eq!(
            body["systemInstruction"],
            json!({ "parts": [ { "text": "SYS" } ] })
        );
        assert_eq!(
            body["tools"],
            json!([ { "functionDeclarations": [
                { "name": "read_file", "description": "r", "parameters": { "type": "OBJECT" } }
            ]}])
        );
        assert_eq!(
            body["generationConfig"],
            // Same literal the impl serializes (f32 wire, matches TS 0.2 numerically).
            json!({ "temperature": 0.2f32, "topP": 0.95f32, "maxOutputTokens": 8192 })
        );
        assert_eq!(body["contents"][0]["role"], "user");
        assert_eq!(body["contents"][0]["parts"][0]["text"], "hi");
        // Part wire camelCase: `functionCall` / `functionResponse` (+ args).
        assert_eq!(
            body["contents"][0]["parts"][0]["functionCall"],
            json!({ "name": "f", "args": { "k": 1 } })
        );
        assert!(
            body["contents"][0]["parts"][0]
                .get("functionResponse")
                .is_none()
        );
    }

    #[test]
    fn request_body_omits_unset_generation_config_and_tools() {
        let req = GenerateRequest {
            model: crate::types::GeminiModel::Hydrogen4,
            system_instruction: String::new(),
            tools: Vec::new(),
            temperature: None,
            top_p: None,
            max_output_tokens: None,
            thinking: None,
        };
        let body = build_request_body(&req, &[]);
        assert_eq!(body["contents"], json!([]));
        assert_eq!(body["generationConfig"], json!({})); // every field skipped
        assert!(body.get("tools").is_none());

        // serde Option fields — anything set is on the wire, unset is skipped.
        let wire = serde_json::to_value(GenerationConfigWire {
            temperature: Some(0.2),
            top_p: None,
            max_output_tokens: Some(&8192),
            thinking_config: None,
        })
        .unwrap();
        assert_eq!(
            wire,
            json!({ "temperature": 0.2f32, "maxOutputTokens": 8192 })
        );
    }

    /// `request_body_bytes` (single typed pass, used by `stream_generate`)
    /// must carry the same wire shapes as the `build_request_body` DOM.
    /// Floats differ by representation — the DOM widens `0.2f32` to
    /// `0.20000000298023224` while the direct pass writes serde_json's
    /// f32 shortest form `0.2` (exactly what TS `JSON.stringify(0.2)`
    /// emits) — so the full case is compared structurally with the
    /// temperature numerically close; the no-float case is byte-exact.
    #[test]
    fn request_body_bytes_matches_dom_path_byte_for_byte() {
        let full = GenerateRequest {
            model: crate::types::GeminiModel::Hydrogen4,
            system_instruction: "SYS".to_string(),
            tools: vec![super::super::types::FunctionDeclaration {
                name: "read_file".to_string(),
                description: "r".to_string(),
                parameters: Some(json!({ "type": "OBJECT" })),
            }],
            temperature: Some(0.2),
            top_p: None,
            max_output_tokens: Some(8192),
            thinking: None,
        };
        let contents = vec![Content {
            role: "user".to_string(),
            parts: vec![super::super::types::Part {
                text: Some("hi".to_string()),
                function_call: None,
                function_response: None,
                thought_signature: None,
            }],
        }];
        let dom = build_request_body(&full, &contents);
        let direct: Value =
            serde_json::from_slice(&request_body_bytes(&full, &contents).unwrap()).unwrap();
        assert_eq!(dom["contents"], direct["contents"]);
        assert_eq!(dom["systemInstruction"], direct["systemInstruction"]);
        assert_eq!(dom["tools"], direct["tools"]);
        assert_eq!(
            dom["generationConfig"]["maxOutputTokens"],
            direct["generationConfig"]["maxOutputTokens"]
        );
        let (a, b) = (
            dom["generationConfig"]["temperature"].as_f64().unwrap(),
            direct["generationConfig"]["temperature"].as_f64().unwrap(),
        );
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");

        let bare = GenerateRequest {
            model: crate::types::GeminiModel::FlashLiteLatest,
            system_instruction: String::new(),
            tools: Vec::new(),
            temperature: None,
            top_p: None,
            max_output_tokens: None,
            thinking: None,
        };
        let dom = build_request_body(&bare, &[]);
        assert_eq!(
            request_body_bytes(&bare, &[]).unwrap(),
            serde_json::to_vec(&dom).unwrap(),
        );
        assert!(!direct.as_object().unwrap().contains_key("toolConfig"));

        let text_only: Value = serde_json::from_slice(
            &request_body_bytes_with_mode(&full, &contents, false).unwrap(),
        )
        .unwrap();
        assert_eq!(text_only["tools"], direct["tools"]);
        assert_eq!(
            text_only["toolConfig"]["functionCallingConfig"]["mode"],
            "NONE"
        );

        let with_thinking = GenerateRequest {
            model: crate::types::GeminiModel::Hydrogen4,
            system_instruction: "SYS".to_string(),
            tools: Vec::new(),
            temperature: Some(1.0),
            top_p: Some(0.95),
            max_output_tokens: Some(65536),
            thinking: Some(crate::types::ThinkingConfig {
                thinking_level: Some(crate::types::ThinkingLevel::XHigh),
                include_thoughts: Some(true),
            }),
        };
        let th: Value =
            serde_json::from_slice(&request_body_bytes(&with_thinking, &contents).unwrap()).unwrap();
        assert_eq!(
            th["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "xhigh"
        );
        assert_eq!(
            th["generationConfig"]["thinkingConfig"]["includeThoughts"],
            true
        );
    }

    #[test]
    fn apply_payload_captures_finish_reason_and_thought_signature_on_thoughts() {
        let payload = json!({
            "candidates": [{
                "finishReason": "STOP",
                "content": { "role": "model", "parts": [
                    { "thought": true, "text": "Reasoning...", "thoughtSignature": "sig-thought-1" },
                    { "text": "", "thoughtSignature": "sig-empty-2" }
                ]}
            }]
        });
        let mut round = GenerateRound::default();
        let mut usage = 0;
        apply_payload(&mut round, &mut usage, payload.to_string().as_bytes(), &mut |_| {}).unwrap();
        assert_eq!(round.finish_reason.as_deref(), Some("STOP"));
        assert_eq!(round.text_signature.as_deref(), Some("sig-empty-2"));
        assert!(round.thought_chars > 0);
    }

    #[test]
    fn apply_payload_surfaces_inline_sse_error_and_prompt_block_reason() {
        let mut round = GenerateRound::default();
        let err_payload = json!({
            "error": {
                "code": 503,
                "message": "The model is currently experiencing high demand.",
                "status": "UNAVAILABLE"
            }
        });
        let err = apply_payload(
            &mut round,
            &mut 0,
            err_payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("HTTP 503"), "{msg}");
        assert!(msg.contains("high demand"), "{msg}");

        let blocked_payload = json!({
            "promptFeedback": {
                "blockReason": "SAFETY"
            }
        });
        apply_payload(
            &mut round,
            &mut 0,
            blocked_payload.to_string().as_bytes(),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(round.finish_reason.as_deref(), Some("PROMPT_BLOCKED:SAFETY"));
    }

    #[test]
    fn to_model_content_preserves_signature_with_valid_part_data() {
        let round = GenerateRound {
            text: String::new(),
            function_calls: vec![FunctionCall {
                name: "read_file".into(),
                args: json!({ "path": "Cargo.toml" }),
                thought_signature: None,
            }],
            total_tokens: None,
            thought_chars: 12,
            text_signature: Some("sig-thought".into()),
            finish_reason: Some("STOP".into()),
        };
        let content = round.to_model_content();
        assert_eq!(content.role, "model");
        assert_eq!(content.parts.len(), 2);
        assert_eq!(content.parts[0].text.as_deref(), Some(""));
        assert_eq!(content.parts[0].thought_signature.as_deref(), Some("sig-thought"));
        assert_eq!(
            content.parts[1].function_call.as_ref().unwrap().name,
            "read_file"
        );
    }
}
