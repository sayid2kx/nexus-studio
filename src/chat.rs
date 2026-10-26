//! Chat orchestration — port of `hooks/useChat.ts`.
//!
//! Turn lifecycle: streamed rounds, the multi-round tool loop with
//! parallel read-only batches, permission pauses through the UI gate,
//! context bridging across model/mode switches, latest-round token
//! accounting, and fire-and-forget MongoDB persistence.
//! Invariants (nexus-cli AGENTS.md #6/#7): history always rebuilt through the
//! validated alternating builder; prompts/responses/tool results survive
//! model & mode switches verbatim.

use crate::config::gemini::{
    get_api_key, DEFAULT_MAX_OUTPUT_TOKENS, DEFAULT_TEMPERATURE, DEFAULT_TOP_P,
};
use crate::config::modes::{get_mode_config, get_system_prompt, EnvironmentContext};
use crate::gemini::client::GeminiClient;
use crate::gemini::history::build_gemini_history;
use crate::gemini::types::{Content, FunctionCallWire, GenerateRequest, GenerateRound, Part};
use crate::services::permission::PermissionService;
use crate::services::session_store::{smart_title_from, SessionStore};
use crate::tools::executor::execute_tool;
use crate::types::{
    AttachedFileInfo, GeminiModel, GoalState, HistoryItem, Message, PermissionDecision,
    PermissionRequest, Role, TaskMode, ToolCallEntry, ToolStatus,
};
use anyhow::{anyhow, Result};
use parking_lot::{Mutex, RwLock};
use serde_json::json;
use std::collections::HashMap;
use std::iter::once;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

/// Options carried alongside a user submission (context bridge & overrides).
#[derive(Debug, Clone, Default)]
pub struct SendMessageOptions {
    pub prompt_for_model: Option<String>,
    pub attachments: Vec<AttachedFileInfo>,
    pub model_id: Option<GeminiModel>,
    pub mode: Option<TaskMode>,
    pub from_model: Option<GeminiModel>,
    pub to_model: Option<GeminiModel>,
    pub from_mode: Option<TaskMode>,
    pub to_mode: Option<TaskMode>,
    pub force_context_bridge: bool,
}

/// Events flowing from the chat engine to the UI event loop.
pub enum ChatEvent {
    HistoryCommitted(HistoryItem),
    StreamDelta(String),
    Thinking(bool),
    ToolCallsUpdated(Vec<ToolCallEntry>),
    TokensUpdated(i64),
    PermissionRequested(Box<PermissionRequest>),
    GoalUpdated(Box<GoalState>),
    TurnFinished,
}

/// Truncate one tool output for the model-facing summary (char-wise like
/// JS `slice(0, 2000)`; keep the suffix byte-identical with the history
/// builder's own truncation).
fn cut_for_history(out: &str) -> String {
    if out.chars().count() <= 2000 {
        return out.to_string();
    }
    let cut: String = out.chars().take(2000).collect();
    format!("{cut}... [output truncated]")
}

/// Serialized tool-call summaries for the assistant turn — matches the
/// history builder's `[Executed …]` shape, exported for parity tests.
pub fn tool_call_summaries(entries: &[ToolCallEntry]) -> String {
    entries
        .iter()
        .map(|tc| {
            let out = match tc.inspectable_output() {
                Some(o) => o.to_string(),
                None => "success".to_string(),
            };
            format!("[Executed {}: {}]", tc.name, cut_for_history(&out))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ─────────────────────────────────────────────
// Permission gate bridging the executor ↔ UI prompt
// ─────────────────────────────────────────────

struct UiGate {
    events: mpsc::UnboundedSender<ChatEvent>,
    resolver: Mutex<Option<oneshot::Sender<PermissionDecision>>>,
}

#[async_trait::async_trait]
impl crate::types::PermissionGate for UiGate {
    async fn request(&self, req: PermissionRequest) -> PermissionDecision {
        let (tx, rx) = oneshot::channel();
        *self.resolver.lock() = Some(tx);
        let _ = self.events.send(ChatEvent::PermissionRequested(Box::new(req)));
        match rx.await {
            Ok(d) => d,
            Err(_) => PermissionDecision::No, // UI gone — deny safely
        }
    }
}

// ─────────────────────────────────────────────
// Chat engine
// ─────────────────────────────────────────────

/// Owns model/mode selection, raw history, session id, persistence, and the
/// turn lifecycle (identity of TS `useChat` hook state).
pub struct ChatEngine {
    pub events: mpsc::UnboundedSender<ChatEvent>,
    pub permission: Arc<PermissionService>,
    pub store: Arc<SessionStore>,
    gate: Arc<UiGate>,
    /// Raw message history incl. system notices (context-bridge source).
    raw_history: RwLock<Vec<Message>>,
    pub model: RwLock<GeminiModel>,
    pub mode: RwLock<TaskMode>,
    pub session_id: RwLock<String>,
    session_title: RwLock<String>,
    token_count: RwLock<i64>,
    /// Model/mode switch markers pending context bridging (lastChangeInfoRef).
    change_info: RwLock<ChangeInfo>,
    /// Cached HTTP client per API key (bounded, mirrors TS getAiClient).
    clients: Mutex<HashMap<String, Arc<GeminiClient>>>,
    client_order: Mutex<Vec<String>>,
    /// Esc-to-stop: interrupt token for the in-flight turn (refreshed per
    /// turn). Cancelling makes `stream_generate` return the partial round
    /// gracefully and unblocks a pending permission prompt.
    turn_cancel: Mutex<tokio_util::sync::CancellationToken>,
}

#[derive(Default, Debug, Clone)]
struct ChangeInfo {
    from_model: Option<GeminiModel>,
    from_mode: Option<TaskMode>,
}

const CLIENT_CACHE_LIMIT: usize = 4;
const TOOL_LOOP_MAX_ITERATIONS: usize = 10;
const TRANSIENT_RETRY_ATTEMPTS: usize = 3;

impl ChatEngine {
    pub fn new(events: mpsc::UnboundedSender<ChatEvent>) -> Self {
        Self {
            events: events.clone(),
            permission: Arc::new(PermissionService::new()),
            store: Arc::new(SessionStore::new()),
            gate: Arc::new(UiGate { events, resolver: Mutex::new(None) }),
            raw_history: RwLock::new(Vec::new()),
            model: RwLock::new(GeminiModel::default()),
            mode: RwLock::new(TaskMode::default()),
            session_id: RwLock::new(uuid::Uuid::new_v4().to_string()),
            session_title: RwLock::new("New Session".to_string()),
            token_count: RwLock::new(0),
            change_info: RwLock::new(ChangeInfo::default()),
            clients: Mutex::new(HashMap::new()),
            client_order: Mutex::new(Vec::new()),
            turn_cancel: Mutex::new(tokio_util::sync::CancellationToken::new()),
        }
    }

    /// Esc-to-stop: interrupt the in-flight turn. Cancels the model stream at
    /// the next SSE chunk boundary and unblocks a pending permission prompt
    /// (resolved as `No`) so the tool loop unwinds promptly. The turn then
    /// finalizes gracefully — partial text is committed as the assistant
    /// message and `TurnFinished` still fires (input re-enables).
    pub fn cancel_turn(&self) {
        self.turn_cancel.lock().cancel();
        if let Some(tx) = self.gate.resolver.lock().take() {
            let _ = tx.send(PermissionDecision::No);
        }
    }

    fn turn_cancelled(&self) -> bool {
        self.turn_cancel.lock().is_cancelled()
    }

    /// Snapshot of the raw history (clone-on-read, like TS refs).
    pub fn snapshot_history(&self) -> Vec<Message> {
        self.raw_history.read().clone()
    }

    /// Resolve an on-screen permission prompt (app calls with user decision).
    pub fn resolve_permission(&self, decision: PermissionDecision) {
        if let Some(tx) = self.gate.resolver.lock().take() {
            let _ = tx.send(decision);
        }
    }

    /// True when the call needs prompting (no "Always" grant for target).
    pub fn needs_permission(&self, req: &PermissionRequest) -> bool {
        !self.permission.has_grant(&req.tool, &req.target)
    }

    /// Record an "Always" grant for the request's target.
    pub fn grant_always(&self, req: &PermissionRequest) {
        self.permission.grant_always(&req.tool, &req.target);
    }

    fn commit_items(&self, items: Vec<HistoryItem>) {
        for item in items {
            if let HistoryItem::Message(message) = &item {
                self.raw_history.write().push(message.clone());
            }
            let _ = self.events.send(ChatEvent::HistoryCommitted(item));
        }
    }

    /// Append a finished message to history + commit it to the transcript.
    pub fn commit(&self, message: Message) {
        self.commit_items(vec![HistoryItem::Message(message)]);
    }

    /// System notice: lands in raw history AND the visible transcript.
    pub fn add_system_message(&self, content: impl Into<String>) {
        self.commit(Message::new(Role::System, content.into()));
    }

    fn persist(self: &Arc<Self>, model: GeminiModel, mode: TaskMode) {
        let store = self.store.clone();
        let session = StoredSnapshot {
            id: self.session_id.read().clone(),
            title: self.session_title.read().clone(),
            messages: self.snapshot_history(),
            token_count: *self.token_count.read(),
            model,
            mode,
        };
        tokio::spawn(async move {
            store.save_session(&session.into_stored()).await;
        });
    }

    fn client_for_key(self: &Arc<Self>, api_key: &str) -> Arc<GeminiClient> {
        let mut clients = self.clients.lock();
        if let Some(c) = clients.get(api_key) {
            return c.clone();
        }
        let client = Arc::new(GeminiClient::new(api_key));
        if clients.len() >= CLIENT_CACHE_LIMIT {
            let oldest = self.client_order.lock().first().cloned();
            if let Some(key) = oldest {
                self.client_order.lock().retain(|k| k != &key);
                clients.remove(&key);
            }
        }
        self.client_order.lock().push(api_key.to_string());
        clients.insert(api_key.to_string(), client.clone());
        client
    }

    // ── switchModel / switchMode (context continuity, invariant #7) ──

    pub fn switch_model(&self, new_model: GeminiModel) {
        if new_model != *self.model.read() {
            self.change_info.write().from_model = Some(*self.model.read());
            *self.model.write() = new_model;
        }
    }

    pub fn switch_mode(&self, new_mode: TaskMode) {
        if new_mode != *self.mode.read() {
            self.change_info.write().from_mode = Some(*self.mode.read());
            *self.mode.write() = new_mode;
        }
    }

    /// Load a stored session (adopt messages/tokens/model/mode). Does not
    /// emit transcript events — callers rebuild the `<Static>` block
    /// themselves (App.tsx re-mounts Static on history replacement).
    pub fn load_stored_session(&self, stored: &crate::types::StoredSession) -> Vec<HistoryItem> {
        self.raw_history.write().clone_from(&stored.messages);
        *self.session_id.write() = stored.id.clone();
        *self.session_title.write() = stored.title.clone();
        *self.token_count.write() = stored.token_count;
        *self.model.write() = stored.model;
        *self.mode.write() = stored.mode;
        *self.change_info.write() = ChangeInfo::default();

        let cfg = get_mode_config(stored.mode);
        let welcome = HistoryItem::Welcome(crate::types::WelcomeInfo {
            model: stored.model.display_name().to_string(),
            model_id: stored.model.as_str().to_string(),
            has_api_key: get_api_key().is_some(),
            mode: cfg.name.to_string(),
            mode_icon: cfg.icon.to_string(),
        });
        once(welcome)
            .chain(stored.messages.iter().cloned().map(HistoryItem::Message))
            .collect()
    }

    /// Reset to a fresh session (`/new`, `/clear`); returns the new id.
    pub fn start_new_session(&self) -> String {
        self.raw_history.write().clear();
        let id = uuid::Uuid::new_v4().to_string();
        *self.session_id.write() = id.clone();
        *self.session_title.write() = "New Session".to_string();
        *self.token_count.write() = 0;
        *self.change_info.write() = ChangeInfo::default();
        id
    }

    pub fn token_count(&self) -> i64 {
        *self.token_count.read()
    }

    pub fn session_id_snapshot(&self) -> String {
        self.session_id.read().clone()
    }

    pub fn session_title(&self) -> String {
        self.session_title.read().clone()
    }

    // ── Main entry (port of sendMessage) ─────────────

    pub async fn send_message(self: &Arc<Self>, content: String, options: SendMessageOptions) {
        if let Err(err) = self.send_message_inner(content, options).await {
            self.handle_turn_error(anyhow!("{err}")).await;
        }
    }

    async fn send_message_inner(
        self: &Arc<Self>,
        content: String,
        options: SendMessageOptions,
    ) -> Result<()> {
        let Some(api_key) = get_api_key() else {
            let user_msg = Message::new(Role::User, content);
            let error_msg = Message::new(
                Role::System,
                "**GEMINI_API_KEY not found.** Set your API key in `.env` or run:\n\n\
                 ```bash\nexport GEMINI_API_KEY=\"your-key-here\"\n```\n\n\
                 Get a free key → https://aistudio.google.com/apikey",
            );
            self.commit_items(vec![
                HistoryItem::Message(user_msg),
                HistoryItem::Message(error_msg),
            ]);
            // The turn is over without any engine work — still tell the UI so
            // its working state resolves (input re-enables) when the turn is
            // driven from a spawned task.
            let _ = self.events.send(ChatEvent::TurnFinished);
            return Ok(());
        };

        // ── Determine active model/mode for this turn ──
        let target_model = options.model_id.unwrap_or(*self.model.read());
        let target_mode = options.mode.unwrap_or(*self.mode.read());
        if target_model != *self.model.read() {
            self.change_info.write().from_model = Some(*self.model.read());
            *self.model.write() = target_model;
        }
        if let Some(from) = options.from_model {
            self.change_info.write().from_model = Some(from);
        }
        if target_mode != *self.mode.read() {
            self.change_info.write().from_mode = Some(*self.mode.read());
            *self.mode.write() = target_mode;
        }
        if let Some(from) = options.from_mode {
            self.change_info.write().from_mode = Some(from);
        }

        // ── Context bridge on model/mode switches (invariant #7) ──
        let change = self.change_info.read().clone();
        let should_bridge = options.force_context_bridge
            || change.from_model.is_some()
            || change.from_mode.is_some();
        let mut effective_prompt =
            options.prompt_for_model.clone().unwrap_or_else(|| content.to_string());
        if should_bridge && !self.raw_history.read().is_empty() {
            effective_prompt = crate::utils::context_bridge::compose_prompt_with_previous_context(
                &effective_prompt,
                &self.snapshot_history(),
                &crate::utils::context_bridge::ContextBridgeOptions {
                    from_model: change.from_model,
                    to_model: target_model,
                    from_mode: change.from_mode,
                    to_mode: target_mode,
                },
            );
            *self.change_info.write() = ChangeInfo::default(); // consumed
        }

        // ── Commit user message to permanent history ──
        let mut user_msg = Message::new(Role::User, content);
        user_msg.attachments = options.attachments.clone();
        user_msg.model_prompt = (effective_prompt != user_msg.content)
            .then(|| effective_prompt.to_string());
        self.commit(user_msg.clone());

        // Smart title from the first user prompt.
        if self.session_title.read().as_str() == "New Session" {
            *self.session_title.write() = smart_title_from(&user_msg.content);
        }
        let turn_started_epoch = now_ms();
        self.persist(target_model, target_mode);

        let _ = self.events.send(ChatEvent::Thinking(true));
        let turn_started = std::time::Instant::now();

        // ── Esc-to-stop token: fresh per turn; a (late) cancel from a
        // previous turn never leaks into this one ──
        *self.turn_cancel.lock() = tokio_util::sync::CancellationToken::new();
        let cancel = self.turn_cancel.lock().clone();

        // ── GenerateRequest (port of TS createChat config) ──
        let req = GenerateRequest {
            model: target_model,
            system_instruction: get_system_prompt(
                target_mode,
                &EnvironmentContext {
                    cwd: std::env::current_dir()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|_| ".".into()),
                    platform: std::env::consts::OS.into(),
                    date: chrono::Utc::now().format("%Y-%m-%d").to_string(),
                },
            ),
            tools: crate::tools::definitions::tool_declarations(),
            temperature: get_mode_config(target_mode).temperature.or(Some(DEFAULT_TEMPERATURE)),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
        };

        // ── Validated alternating contents (excludes the just-pushed user
        // message — mirrors TS buildGeminiHistory(raw.slice(0, -1))) ──
        let raw = self.snapshot_history();
        let mut conversation = build_gemini_history(&raw[..raw.len() - 1]);
        conversation.push(Content::user_text(&effective_prompt));

        let client = self.client_for_key(&api_key);

        // ── First streamed round (with transient retry) ──
        let first = self.stream_round_with_retry(&client, &req, &conversation).await?;
        let mut round = {
            let RoundReport { round, thinking_ms, .. } = &first;
            let _ = thinking_ms;
            round.clone()
        };
        conversation.push(model_turn_content(&round));

        let mut accumulated_text = round.text.clone();
        let mut final_text = String::new();
        // Token accounting only resets on real usage data — a cancelled turn
        // (no usage chunk streamed) keeps the previous count.
        let mut context_tokens =
            round_total_tokens_opt(&round).unwrap_or_else(|| *self.token_count.read());
        let mut any_tool_calls = false;
        let mut iteration = 0usize;
        let slots: Arc<RwLock<Vec<ToolCallEntry>>> = Arc::new(RwLock::new(Vec::new()));

        // ── Multi-round tool loop (port of executeToolCalls) ──
        let tool_ctx = crate::types::ToolContext {
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            prompt: self.gate.clone(),
        };
        let mut fcs = std::mem::take(&mut round.function_calls);
        if !fcs.is_empty() {
            any_tool_calls = true;
            // Esc-to-stop: `!cancel.is_cancelled()` — once the interrupt
            // lands, no further model rounds start and the turn finalizes
            // with what streamed so far.
            while !fcs.is_empty() && iteration < TOOL_LOOP_MAX_ITERATIONS && !cancel.is_cancelled() {
                iteration += 1;
                let base = slots.read().len();

                // Register the batch in the model's original call order.
                let mut batch: Vec<(usize, ToolCallEntry)> = Vec::with_capacity(fcs.len());
                for fc in fcs.drain(..) {
                    let entry = ToolCallEntry::call(&fc.name, fc.args);
                    let idx = {
                        let mut w = slots.write();
                        let idx = w.len();
                        w.push(entry.clone());
                        idx
                    };
                    batch.push((idx, entry));
                }
                let _ = self.events.send(ChatEvent::ToolCallsUpdated(slots.read().clone()));

                // Partition: ungated read-only calls run concurrently; gated
                // calls sequential (single-slot permission prompt).
                let mut parallel: Vec<(usize, ToolCallEntry)> = Vec::new();
                let mut gated: Vec<(usize, ToolCallEntry)> = Vec::new();
                for (idx, entry) in batch {
                    if self.permission.find_permission_request(&entry.name, &entry.args).is_some()
                    {
                        gated.push((idx, entry));
                    } else {
                        parallel.push((idx, entry));
                    }
                }

                if parallel.len() > 1 {
                    // Independent read-only calls execute concurrently — the
                    // biggest latency win on multi-tool agentic turns.
                    let futs = parallel.into_iter().map(|(idx, entry)| {
                        Self::run_tool_entry(self.clone(), tool_ctx.clone(), idx, slots.clone(), entry)
                    });
                    futures_util::future::join_all(futs).await;
                } else {
                    for (idx, entry) in parallel {
                        Self::run_tool_entry(self.clone(), tool_ctx.clone(), idx, slots.clone(), entry)
                            .await;
                    }
                }
                for (idx, entry) in gated {
                    Self::run_tool_entry(self.clone(), tool_ctx.clone(), idx, slots.clone(), entry)
                        .await;
                }

                // Function-response turn in the original call order.
                let snapshot = slots.read().clone();
                let responses: Vec<(String, serde_json::Value)> = snapshot
                    .iter()
                    .skip(base)
                    .map(|e| (e.name.clone(), model_output_value(e)))
                    .collect();
                conversation.push(Content::function_responses(responses));

                // Esc-to-stop: skip the next model round once the interrupt
                // landed (tool results stay in the history builder's shape —
                // the conversation vector is dropped at finalize).
                if cancel.is_cancelled() {
                    break;
                }

                // Next model round with the tool results fed back.
                let rep = self.stream_round_with_retry(&client, &req, &conversation).await?;
                round = rep.round;
                accumulated_text.push_str(round.text.as_str());
                final_text.push_str(round.text.as_str());
                if let Some(t) = round_total_tokens_opt(&round) {
                    context_tokens = t;
                }
                conversation.push(model_turn_content(&round));
                fcs = std::mem::take(&mut round.function_calls);
            }
        }

        // ── Finalize the assistant message ── (also the Esc-to-stop path:
        // whatever streamed before the interrupt is committed verbatim)
        let final_for_msg = if !final_text.is_empty() { &final_text } else { &accumulated_text };
        let sanitized =
            crate::utils::model_text::sanitize_model_text(final_for_msg);
        if sanitized.is_empty() && cancel.is_cancelled() {
            // Interrupted before any output: a short stop marker instead of
            // an empty bubble.
            self.add_system_message("⏹ Response stopped.");
        } else {
            let mut assistant = Message::new(Role::Assistant, sanitized);
            assistant.turn_started_at = Some(turn_started_epoch);
            assistant.thinking_ms = first.thinking_ms;
            assistant.total_ms = Some(turn_started.elapsed().as_millis() as i64);
            assistant.model_id = Some(target_model.as_str().into());
            assistant.mode_id = Some(target_mode.as_str().into());
            if any_tool_calls {
                assistant.tool_calls = slots.read().clone();
            }
            self.commit(assistant);
        }

        let _ = self.events.send(ChatEvent::Thinking(false));
        if any_tool_calls {
            let _ = self.events.send(ChatEvent::ToolCallsUpdated(Vec::new()));
        }
        *self.token_count.write() = context_tokens;
        let _ = self.events.send(ChatEvent::TokensUpdated(context_tokens));
        self.persist(target_model, target_mode);
        let _ = self.events.send(ChatEvent::TurnFinished);
        Ok(())
    }

    /// One tool call: status transitions, gating, execution, write-back into
    /// `slots[idx]`, broadcasting snapshots to the UI.
    async fn run_tool_entry(
        engine: Arc<ChatEngine>,
        ctx: crate::types::ToolContext,
        idx: usize,
        slots: Arc<RwLock<Vec<ToolCallEntry>>>,
        entry: ToolCallEntry,
    ) {
        let gated =
            engine.permission.find_permission_request(&entry.name, &entry.args);
        let needs_prompt = gated.as_ref().is_some_and(|r| engine.needs_permission(r));

        {
            let mut w = slots.write();
            let slot = &mut w[idx];
            slot.status =
                if needs_prompt { ToolStatus::Awaiting } else { ToolStatus::Running };
            slot.started_at = Some(now_ms());
        }
        let _ = engine.events.send(ChatEvent::ToolCallsUpdated(slots.read().clone()));

        let started = std::time::Instant::now();
        let result = execute_tool(
            &crate::types::ToolCall { name: entry.name.clone(), args: entry.args.clone() },
            &ctx,
        )
        .await;

        {
            let mut w = slots.write();
            let slot = &mut w[idx];
            slot.status =
                if result.success { ToolStatus::Done } else { ToolStatus::Error };
            slot.output = result.output.clone();
            slot.error = result.error.clone();
            slot.duration_ms = Some(started.elapsed().as_millis() as u64);
        }
        let _ = engine.events.send(ChatEvent::ToolCallsUpdated(slots.read().clone()));
    }

    /// Streams one round; forwards chunk text to the UI (first token also
    /// flips the thinking flag). Returns the round + first-token latency.
    /// Bound to the engine's per-turn token so an Esc interrupt reaches the
    /// SSE stream (client returns the partial round; caller sees the cancel).
    async fn stream_round(
        &self,
        client: &GeminiClient,
        req: &GenerateRequest,
        contents: &[Content],
    ) -> Result<RoundReport> {
        let cancel = self.turn_cancel.lock().clone();
        let events = self.events.clone();
        let first: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
        let started = std::time::Instant::now();
        let first_ref = first.clone();
        let round = client
            .stream_generate(req, contents, &cancel, &mut move |chunk: &str| {
                let mut f = first_ref.lock();
                if f.is_none() {
                    *f = Some(std::time::Instant::now());
                    drop(f);
                    let _ = events.send(ChatEvent::Thinking(false));
                } else {
                    drop(f);
                }
                let _ = events.send(ChatEvent::StreamDelta(chunk.to_string()));
            })
            .await?;
        let thinking_ms = first.lock().map(|t| (t - started).as_millis() as i64);
        Ok(RoundReport { round, thinking_ms })
    }

    /// stream_round with the TS transient 503/429 retry (max 3 attempts).
    async fn stream_round_with_retry(
        &self,
        client: &GeminiClient,
        req: &GenerateRequest,
        contents: &[Content],
    ) -> Result<RoundReport> {
        let mut attempt = 0usize;
        loop {
            // A queued interrupt never waits out a retry backoff.
            if self.turn_cancelled() {
                return Ok(RoundReport { round: GenerateRound::default(), thinking_ms: None });
            }
            attempt += 1;
            match self.stream_round(client, req, contents).await {
                Ok(r) => return Ok(r),
                Err(e) => {
                    let msg = format!("{e:#}");
                    let transient = ["503", "429", "high demand", "Service Unavailable"]
                        .iter()
                        .any(|m| msg.contains(m));
                    if attempt <= TRANSIENT_RETRY_ATTEMPTS && transient {
                        tokio::time::sleep(std::time::Duration::from_millis(1000 * attempt as u64))
                            .await;
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    async fn handle_turn_error(self: &Arc<Self>, err: anyhow::Error) {
        let _ = self.events.send(ChatEvent::Thinking(false));
        // Rescue the permission state machine: never leave a dangling prompt.
        if let Some(tx) = self.gate.resolver.lock().take() {
            let _ = tx.send(PermissionDecision::No);
        }
        self.add_system_message(format!("**Error:** {}", trimmed(&err)));
        let _ = self.events.send(ChatEvent::TurnFinished);
    }
}

fn trimmed(err: &anyhow::Error) -> String {
    format!("{err}").trim().to_string()
}

fn round_total_tokens_opt(round: &GenerateRound) -> Option<i64> {
    round.total_tokens.filter(|t| *t > 0)
}

/// Gemini-facing output value for a settled tool call (`output` on success,
/// `Error: …` on failure — mirrors the TS tool result → Part mapping).
fn model_output_value(e: &ToolCallEntry) -> serde_json::Value {
    match e.status {
        ToolStatus::Done => json!({ "output": e.output.clone().unwrap_or_default() }),
        ToolStatus::Error => {
            json!({ "output": format!("Error: {}", e.error.clone().unwrap_or_default()) })
        }
        _ => json!({ "output": "success" }),
    }
}

struct RoundReport {
    round: GenerateRound,
    thinking_ms: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cancel-before-decision: a pending permission prompt resolves as `No`
    /// (never left dangling) and the per-turn token flips to cancelled.
    #[tokio::test]
    async fn cancel_turn_resolves_pending_prompt_as_no() {
        use crate::types::{PermissionGate, PermissionRequest};
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        let gate = engine.gate.clone();

        // Executor-side: park in the gate exactly like a gated tool call does
        // (UiGate::request plants its oneshot sender and awaits a decision).
        let parked = tokio::spawn(async move {
            gate.request(PermissionRequest {
                id: "t1".into(),
                tool: "run_command".into(),
                action: "Execute".into(),
                target: "git status".into(),
                preview: None,
            })
            .await
        });
        // Let the blocker plant its resolver sender first.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        engine.cancel_turn();
        assert!(engine.turn_cancelled());
        let decision = parked.await.expect("blocker finishes");
        assert!(matches!(decision, PermissionDecision::No));
        // Resolver slot drained — no dangling prompt on the next turn.
        assert!(engine.gate.resolver.lock().is_none());
    }

    /// A pre-cancelled turn token is replaced by the next send — the fresh
    /// token starts uncancelled (no stale-interrupt leak).
    #[test]
    fn fresh_token_per_turn_replaces_cancelled_one() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        engine.cancel_turn();
        assert!(engine.turn_cancelled());
        // send_message_inner refreshes the token at turn start; simulate:
        *engine.turn_cancel.lock() = tokio_util::sync::CancellationToken::new();
        assert!(!engine.turn_cancelled());
    }

    /// stream_round_with_retry never waits out the retry backoff after a
    /// queued interrupt.
    #[tokio::test]
    async fn retry_loop_returns_immediately_when_cancelled() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        engine.cancel_turn();
        let started = std::time::Instant::now();
        let rep = engine
            .stream_round_with_retry(
                &GeminiClient::new("k"),
                &GenerateRequest {
                    model: GeminiModel::default(),
                    system_instruction: String::new(),
                    tools: Vec::new(),
                    temperature: None,
                    top_p: None,
                    max_output_tokens: None,
                },
                &[],
            )
            .await
            .expect("cancelled retry returns Ok");
        assert!(rep.round.text.is_empty());
        assert!(rep.thinking_ms.is_none());
        assert!(started.elapsed().as_millis() < 500);
    }
}

/// Build the model `Content` for a streamed round (text part + any
/// function-call parts) so subsequent rounds see it in `contents`.
/// Per-part `thoughtSignature`s collected during streaming are echoed
/// verbatim here — Gemini ≥3 rejects replayed functionCall parts without
/// them (HTTP 400 `INVALID_ARGUMENT`).
fn model_turn_content(round: &GenerateRound) -> Content {
    let mut parts: Vec<Part> = Vec::with_capacity(round.function_calls.len() + 1);
    if !round.text.is_empty() {
        parts.push(Part {
            text: Some(round.text.as_str().into()),
            function_call: None,
            function_response: None,
            thought_signature: round.text_signature.clone(),
        });
    }
    for fc in &round.function_calls {
        parts.push(Part {
            text: None,
            function_call: Some(FunctionCallWire { name: fc.name.clone(), args: fc.args.clone() }),
            function_response: None,
            thought_signature: fc.thought_signature.clone(),
        });
    }
    Content { role: "model".into(), parts }
}

// ─────────────────────────────────────────────
// Persistence snapshot
// ─────────────────────────────────────────────

struct StoredSnapshot {
    id: String,
    title: String,
    messages: Vec<Message>,
    token_count: i64,
    model: GeminiModel,
    mode: TaskMode,
}

impl StoredSnapshot {
    fn into_stored(self) -> crate::types::StoredSession {
        crate::types::StoredSession {
            id: self.id,
            title: self.title,
            model: self.model,
            mode: self.mode,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            token_count: self.token_count,
            message_count: self.messages.len() as i64,
            messages: self.messages,
        }
    }
}
