//! Chat orchestration — port of `hooks/useChat.ts`.
//!
//! Turn lifecycle: streamed rounds, the multi-round tool loop with
//! parallel read-only batches, permission pauses through the UI gate,
//! context bridging across model/mode switches, latest-round token
//! accounting, and fire-and-forget MongoDB persistence.
//! Invariants (nexus-cli AGENTS.md #6/#7): history always rebuilt through the
//! validated alternating builder; prompts/responses/tool results survive
//! model & mode switches verbatim.

use crate::config::gemini::{DEFAULT_MAX_OUTPUT_TOKENS, DEFAULT_TOP_P, get_api_key};
use crate::config::modes::{EnvironmentContext, get_mode_config, get_system_prompt};
use crate::gemini::client::{GeminiClient, StreamChunk};
use crate::gemini::history::build_gemini_history_opts;
use crate::gemini::types::{Content, GenerateRequest, GenerateRound, Part};
use crate::services::permission::PermissionService;
use crate::services::session_store::{SessionStore, smart_title_from};
use crate::tools::executor::execute_tool;
use crate::types::{
    AttachedFileInfo, GeminiModel, GoalState, HistoryItem, Message, PermissionDecision,
    PermissionRequest, QuestionRequest, Role, TaskMode, TodoItem, TodoStatus, ToolCallEntry,
    ToolStatus,
};
use anyhow::{Result, anyhow};
use parking_lot::{Mutex, RwLock};
use serde_json::json;
use std::collections::HashMap;
use std::iter::once;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

/// Options carried alongside a user submission (context bridge & overrides).
#[derive(Debug, Clone, Default)]
pub struct SendMessageOptions {
    pub prompt_for_model: Option<String>,
    /// Ephemeral per-turn context appended to the system instruction. Unlike
    /// `prompt_for_model`, this is not persisted into the user message history.
    pub turn_context: Option<String>,
    pub attachments: Vec<AttachedFileInfo>,
    pub model_id: Option<GeminiModel>,
    pub mode: Option<TaskMode>,
    pub from_model: Option<GeminiModel>,
    pub to_model: Option<GeminiModel>,
    pub from_mode: Option<TaskMode>,
    pub to_mode: Option<TaskMode>,
    pub force_context_bridge: bool,
    /// Set on `/plan` turns: turns the turn into a read-only planning pass,
    /// appends [`crate::config::modes::PLAN_MODE`] to the system prompt, and
    /// records the answer as a pending plan (`PlanReady` event) once done.
    pub plan_objective: Option<String>,
}

/// One bounded slice of a conversation transcript. `before` is the next
/// exclusive end index for loading older messages.
#[derive(Debug, Clone)]
pub struct HistoryPage {
    pub messages: Vec<Message>,
    pub before: usize,
    pub has_more: bool,
}

/// The in-flight turn as the browser would have rendered it from the live
/// stream: partial answer, reasoning preview, tool cards. Used by the
/// reconnect snapshot (SSE has no replay for a fresh subscriber).
#[derive(Debug, Clone, Default)]
pub struct LiveTurn {
    pub draft: String,
    pub thought: String,
    pub tools: Vec<ToolCallEntry>,
}

pub const MAX_HISTORY_PAGE_SIZE: usize = 100;

/// Events flowing from the chat engine to the UI event loop.
#[derive(Debug)]
pub enum ChatEvent {
    HistoryCommitted(Box<HistoryItem>),
    StreamDelta(String),
    /// A reasoning-summary delta streamed by the model (`thought: true`
    /// part) — the app previews live thinking while the spinner runs.
    ThoughtDelta(String),
    Thinking(bool),
    /// Snapshot of the live tool-call list. `Arc` so the per-call status
    /// broadcasts never deep-clone every entry's (potentially 50k-char)
    /// output into the UI — the clone happens once, at the sender.
    ToolCallsUpdated(std::sync::Arc<Vec<ToolCallEntry>>),
    TokensUpdated(i64),
    PermissionRequested(Box<PermissionRequest>),
    GoalUpdated(Box<GoalState>),
    /// The model replaced the todo list (`todo_write` settled) — the UI
    /// renders the checklist live.
    TodoUpdated(std::sync::Arc<Vec<TodoItem>>),
    /// The model is waiting for the user's structured answers (`ask_user`).
    QuestionAsked(Box<QuestionRequest>),
    /// A `/plan` turn finished and recorded its pending plan — the app opens
    /// the approval picker (execute / refine / discard).
    PlanReady(Box<PlanProposal>),
    TurnFinished,
    /// A `!` shell-passthrough run finished (app-side task → UI loop).
    PassthroughDone,
    /// Engine-driven transcript reset: auto-compaction crossed the 85%
    /// context line and rolled into a fresh session. The app re-mounts a
    /// clean `<Static>` (e.g. on `/new`); the carried todo list and the
    /// fresh-session notice follow in subsequent events.
    SessionReset,
}

impl ChatEvent {
    /// Presentation-only events. Losing one mid-turn is recoverable (the
    /// browser resyncs against the engine snapshot); losing a committed
    /// message, a turn boundary, or a prompt would strand the UI.
    pub const fn is_droppable(&self) -> bool {
        matches!(self, Self::StreamDelta(_) | Self::ThoughtDelta(_))
    }
}

/// Engine events the web adapter consumes.
///
/// `Unbounded` is for tests and embedders that own the receiver directly; the
/// server uses one [`ChatEventQueue`] so the engine never blocks and the pump
/// reads a single ordered stream.
#[derive(Clone)]
enum ChatEventSenderKind {
    Queue(Arc<ChatEventQueue>),
    Unbounded(mpsc::UnboundedSender<ChatEvent>),
}

/// Submits engine events to the UI path.
///
/// Production uses a bounded, ordered [`ChatEventQueue`]: `send` never blocks,
/// presentation deltas are dropped first when the consumer falls behind (the
/// browser resyncs against the engine snapshot), and every state-bearing
/// event — committed messages, turn boundaries, permission and question
/// prompts — is enqueued, so backpressure can never strand the transcript or
/// the input latch. A single queue (rather than a channel plus side buffer)
/// keeps event order exact, which the browser's append-only transcript
/// depends on.
#[derive(Clone)]
pub struct ChatEventSender {
    kind: ChatEventSenderKind,
}

/// Ordered, bounded hand-off from the engine to the event pump.
pub struct ChatEventQueue {
    inner: parking_lot::Mutex<std::collections::VecDeque<ChatEvent>>,
    notify: Notify,
    dropped: AtomicU64,
    /// Deltas stop being accepted past this depth; state events keep flowing.
    soft_cap: usize,
}

/// Hard ceiling. Past this the oldest event is evicted (and the loss is
/// reported, so the browser resyncs) — a consumer that stopped forever must
/// not be able to OOM the server.
const EVENT_QUEUE_HARD_CAP: usize = 4_096;

impl ChatEventQueue {
    fn new(soft_cap: usize) -> Self {
        Self {
            inner: parking_lot::Mutex::new(std::collections::VecDeque::new()),
            notify: Notify::new(),
            dropped: AtomicU64::new(0),
            soft_cap: soft_cap.max(1),
        }
    }

    fn push(&self, event: ChatEvent) -> Result<(), Box<ChatEvent>> {
        let mut queue = self.inner.lock();
        // Producer-side coalescing: adjacent presentation deltas concatenate
        // into the queue tail (reusing its String capacity) instead of
        // growing the backlog by one allocation per streamed chunk. The
        // consumer coalesces the same pairs, so the observable output is
        // unchanged; only below the soft cap so the shedding semantics at
        // saturation are untouched.
        if queue.len() < self.soft_cap
            && let Some(tail) = queue.back_mut()
            && merge_presentation_delta(tail, &event)
        {
            drop(queue);
            self.notify.notify_one();
            return Ok(());
        }
        if queue.len() >= self.soft_cap && event.is_droppable() {
            self.dropped.fetch_add(1, Ordering::Release);
            return Err(Box::new(event));
        }
        if queue.len() >= EVENT_QUEUE_HARD_CAP {
            // Consumer is gone or hopelessly behind: evict the oldest
            // DROPPABLE event — never a state-bearing one (committed
            // messages, turn boundaries, permission/question prompts). If
            // the queue holds nothing droppable, drop the incoming event
            // only if it is droppable — a state event may exceed the cap:
            // correctness beats boundedness. Either way the browser is told
            // (`lagged`) to rebuild from the engine snapshot.
            match queue.iter().position(|e| e.is_droppable()) {
                Some(pos) => {
                    queue.remove(pos);
                    self.dropped.fetch_add(1, Ordering::Release);
                }
                None => {
                    if event.is_droppable() {
                        self.dropped.fetch_add(1, Ordering::Release);
                        return Err(Box::new(event));
                    }
                    // All-state queue (practically impossible): enqueue
                    // anyway rather than lose the event.
                }
            }
        }
        queue.push_back(event);
        drop(queue);
        self.notify.notify_one();
        Ok(())
    }

    /// Drain up to `max` events in order. Empty when the pump is caught up.
    pub(crate) fn pop_batch(&self, max: usize) -> Vec<ChatEvent> {
        let mut queue = self.inner.lock();
        let take = max.min(queue.len());
        queue.drain(..take).collect()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.inner.lock().is_empty()
    }

    /// Resolve once something is queued. `Notify` stores one permit, so a
    /// push that lands between `is_empty()` and `wait()` cannot be lost.
    pub(crate) async fn wait(&self) {
        self.notify.notified().await;
    }

    /// Deltas (or, at the hard cap, older events) the consumer missed.
    pub(crate) fn take_dropped(&self) -> u64 {
        self.dropped.swap(0, Ordering::AcqRel)
    }

    /// Current depth (diagnostics/tests).
    #[cfg(test)]
    pub(crate) fn depth(&self) -> usize {
        self.inner.lock().len()
    }
}

/// Merge an incoming presentation delta into the queue tail when they are
/// the same delta channel. Returns `true` when merged.
fn merge_presentation_delta(tail: &mut ChatEvent, incoming: &ChatEvent) -> bool {
    match (tail, incoming) {
        (ChatEvent::StreamDelta(prev), ChatEvent::StreamDelta(text)) => {
            prev.push_str(text);
            true
        }
        (ChatEvent::ThoughtDelta(prev), ChatEvent::ThoughtDelta(text)) => {
            prev.push_str(text);
            true
        }
        _ => false,
    }
}

/// Presentation backlog the queue accepts before it starts shedding deltas.
pub const CHAT_EVENT_CAPACITY: usize = 256;

/// Construct the production event path: one ordered queue the pump drains.
pub fn bounded_chat_event_channel(
    capacity: usize,
) -> (ChatEventSender, Arc<ChatEventQueue>) {
    let queue = Arc::new(ChatEventQueue::new(capacity));
    (
        ChatEventSender {
            kind: ChatEventSenderKind::Queue(queue.clone()),
        },
        queue,
    )
}

impl ChatEventSender {
    /// Non-blocking submit. Presentation deltas may be dropped once the queue
    /// is saturated; state-bearing events are always enqueued in order.
    pub fn send(&self, event: ChatEvent) -> Result<(), Box<ChatEvent>> {
        match &self.kind {
            ChatEventSenderKind::Queue(queue) => queue.push(event),
            ChatEventSenderKind::Unbounded(tx) => tx.send(event).map_err(|err| Box::new(err.0)),
        }
    }
}

impl From<mpsc::UnboundedSender<ChatEvent>> for ChatEventSender {
    fn from(tx: mpsc::UnboundedSender<ChatEvent>) -> Self {
        Self {
            kind: ChatEventSenderKind::Unbounded(tx),
        }
    }
}

/// A recorded plan from a `/plan` turn, waiting for approval (`/go` / picker).
#[derive(Debug, Clone)]
pub struct PlanProposal {
    pub objective: String,
    pub plan_text: String,
}

/// Truncate one tool output for the model-facing summary (char-wise like
/// JS `slice(0, 2000)`; keep the suffix byte-identical with the history
/// builder's own truncation).
fn cut_for_history(out: &str) -> String {
    // Single char scan: collect the first 2000 chars while detecting
    // overflow, instead of counting the whole string and then re-iterating.
    let mut cut = String::with_capacity(2048);
    let mut count = 0usize;
    let mut iter = out.chars();
    while count < 2000 {
        match iter.next() {
            Some(c) => {
                count += 1;
                cut.push(c);
            }
            None => break,
        }
    }
    if iter.next().is_none() {
        return out.to_string();
    }
    cut.push_str("... [output truncated]");
    cut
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

// Permission gate bridging the executor ↔ UI prompt
// ─────────────────────────────────────────────

struct UiGate {
    events: ChatEventSender,
    resolver: Mutex<Option<oneshot::Sender<PermissionDecision>>>,
    /// Headless/scripted runs have no UI to answer prompts — when set,
    /// every request is auto-approved once (never persisted as a grant).
    /// Shared with the question gate (one flag covers both modals).
    auto: std::sync::Arc<RwLock<bool>>,
    /// Shared Esc token — re-checked after the resolver is planted.
    turn_cancel: std::sync::Arc<Mutex<tokio_util::sync::CancellationToken>>,
    /// The full request currently parked (shown in snapshots, bound to ids).
    pending: std::sync::Arc<parking_lot::Mutex<Option<PermissionRequest>>>,
}

#[async_trait::async_trait]
impl crate::types::PermissionGate for UiGate {
    async fn request(&self, req: PermissionRequest) -> PermissionDecision {
        if *self.auto.read() {
            return PermissionDecision::Once;
        }
        let (tx, rx) = oneshot::channel();
        *self.resolver.lock() = Some(tx);
        *self.pending.lock() = Some(req.clone());
        // An Esc that landed between the cancel and this plant (or during
        // the gap before any resolver existed) must not park forever —
        // deny immediately instead.
        if self.turn_cancel.lock().is_cancelled() {
            self.resolver.lock().take();
            *self.pending.lock() = None;
            return PermissionDecision::No;
        }
        if self
            .events
            .send(ChatEvent::PermissionRequested(Box::new(req)))
            .is_err()
        {
            self.resolver.lock().take();
            *self.pending.lock() = None;
            return PermissionDecision::No;
        }
        match rx.await {
            Ok(d) => {
                *self.pending.lock() = None;
                d
            }
            Err(_) => {
                *self.pending.lock() = None;
                PermissionDecision::No // UI gone — deny safely
            }
        }
    }
}

/// Interactive question gate (`ask_user`): parks a oneshot resolver in the
/// engine API surface (`resolve_question`) while the browser renders the
/// question prompt. Headless runs share the auto-approve flag: ask
/// immediately degrades so the model proceeds on stated assumptions.
struct UiQuestions {
    events: ChatEventSender,
    resolver: Mutex<Option<oneshot::Sender<Vec<String>>>>,
    auto: std::sync::Arc<RwLock<bool>>,
    /// Shared Esc token — re-checked after the resolver is planted.
    turn_cancel: std::sync::Arc<Mutex<tokio_util::sync::CancellationToken>>,
    /// The batch currently parked (shown in snapshots, bound to ids).
    pending: std::sync::Arc<parking_lot::Mutex<Option<QuestionRequest>>>,
}

#[async_trait::async_trait]
impl crate::types::QuestionGate for UiQuestions {
    async fn ask(&self, req: QuestionRequest) -> Option<Vec<String>> {
        if *self.auto.read() {
            return None; // headless: proceed on assumptions, never hang
        }
        let (tx, rx) = oneshot::channel();
        *self.resolver.lock() = Some(tx);
        *self.pending.lock() = Some(req.clone());
        // Same Esc window as UiGate: a stop already requested must degrade
        // to "dismissed" instead of parking a prompt nobody can answer.
        if self.turn_cancel.lock().is_cancelled() {
            self.resolver.lock().take();
            *self.pending.lock() = None;
            return None;
        }
        if self
            .events
            .send(ChatEvent::QuestionAsked(Box::new(req)))
            .is_err()
        {
            self.resolver.lock().take();
            *self.pending.lock() = None;
            return None;
        }
        // The UI dropping the prompt means it was dismissed.
        let answers = rx.await.ok();
        *self.pending.lock() = None;
        answers
    }
}

// ─────────────────────────────────────────────
// Chat engine
// ─────────────────────────────────────────────

/// Owns model/mode selection, raw history, session id, persistence, and the
/// turn lifecycle (identity of TS `useChat` hook state).
pub struct ChatEngine {
    pub events: ChatEventSender,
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
    turn_cancel: std::sync::Arc<Mutex<tokio_util::sync::CancellationToken>>,
    /// `/compact` 80% hint emitted at most once per session.
    compact_warned: RwLock<bool>,
    /// Structured handoff produced by `/compact` (rides on every turn's
    /// system prompt — no alternation constraints apply there).
    compact_summary: RwLock<Option<String>>,
    /// Model-maintained todo list (latest `todo_write` call of the session).
    todos: RwLock<Vec<TodoItem>>,
    /// Interactive question gate for `ask_user` (pause → answers).
    question_gate: Arc<UiQuestions>,
    /// Plan recorded by a `/plan` turn, pending `/go` execution.
    pending_plan: RwLock<Option<PlanProposal>>,
    /// Interrupt token for an in-flight plan execution (`/go` task loop).
    plan_cancel: Mutex<CancellationToken>,
    /// True while the plan executor runs task turns — app Esc routes to
    /// `cancel_plan` between (and during) task turns.
    plan_running: RwLock<bool>,
    /// Completed user turns since the last auto-distillation (cadence).
    distill_turns: RwLock<u32>,
    /// Raw-history index where the verbatim recent window starts; turns
    /// before it are carried by the rolling digest. [`NO_DISTILL_BOUNDARY`]
    /// means no distillation has happened yet.
    distill_boundary: RwLock<usize>,
    /// Partial answer of the in-flight turn. Mirrors what already streamed so
    /// a browser that connects/reconnects mid-turn renders the text instead of
    /// a bare spinner (the bus has no replay). Cleared at turn finalize.
    live_draft: RwLock<String>,
    /// Reasoning preview of the in-flight turn (same reconnect rationale).
    live_thought: RwLock<String>,
    /// Tool-call cards of the in-flight turn. Engine-owned so the batch
    /// snapshots broadcast to the UI and the reconnect snapshot read the same
    /// list (only one turn can run at a time).
    live_tools: RwLock<Vec<ToolCallEntry>>,
    /// SessionStart hooks fired (lazily, awaited inside the first turn of a
    /// session so their additional context lands in that turn). Reset on
    /// new-session / restore / fresh-session roll.
    session_start_fired: RwLock<bool>,
}

#[derive(Default, Debug, Clone)]
struct ChangeInfo {
    from_model: Option<GeminiModel>,
    from_mode: Option<TaskMode>,
}

const CLIENT_CACHE_LIMIT: usize = 4;
const TOOL_LOOP_MAX_ITERATIONS: usize = 10;
const TRANSIENT_RETRY_ATTEMPTS: usize = 3;

// ── Context window management (SOTA: never let a session silently rot) ──

/// Both supported Gemini models expose a 1M-token context window.
pub const CONTEXT_WINDOW_TOKENS: i64 = 1_048_576;
/// Context pressure where the status rail turns amber and (once per
/// session) a `/compact` hint is emitted.
pub const CONTEXT_WARN_RATIO: f64 = 0.80;
/// Context pressure where the next turn auto-compacts before running.
pub const AUTO_COMPACT_RATIO: f64 = 0.85;

/// Percent of the context window used by `tokens` (0–100+, clamped ≥ 0).
pub fn context_usage_pct(tokens: i64) -> i64 {
    if tokens <= 0 {
        return 0;
    }
    ((tokens as f64 / CONTEXT_WINDOW_TOKENS as f64) * 100.0).round() as i64
}

/// Model-side truncation caps for the `!` shell passthrough commit.
const SHELL_DISPLAY_CAP_CHARS: usize = 4_000;
const SHELL_MODEL_CAP_CHARS: usize = 8_000;

/// Summary-system prompt for `/compact` (structured handoff, facts only).
const COMPACT_SYSTEM_PROMPT: &str = "You are the context compactor for an ongoing coding-assistant session. Summarize the conversation below into a durable handoff for a fresh assistant with NO access to the original transcript.\n\nProduce EXACTLY these markdown sections, preserving exact paths, commands, identifiers and code snippets:\n## Objectives\n## Decisions & Constraints\n## Files & Changes\n## Commands & Results\n## Current State & Next Steps\n\nRules: at most 500 words total. Facts only — no advice, no filler, no preamble.";

const COMPACT_USER_HEADER: &str = "Summarize the conversation transcript below into the structured handoff described in your instructions.";

const COMPACT_NOTICE: &str = "🗜️ **Context compacted** — the earlier conversation was replaced with the structured summary below (the model sees the summary on every turn). Run `/compact` again at any time.";

// ── Auto context distillation (rolling digest) ─────────────────────────
// Every few completed turns the turns that fell out of the recent window
// are folded into a rolling digest which rides the system prompt — the
// model works from digest + live tail instead of the whole raw transcript.
// Non-destructive: `raw_history` (UI transcript, MongoDB payload) is kept.

/// Distillation cadence: fold older turns every N completed user turns.
pub const DISTILL_EVERY_N_TURNS: u32 = 3;
/// Recent raw messages kept verbatim in the model window (≈ 4 exchanges).
const DISTILL_KEEP_RECENT_MESSAGES: usize = 8;
/// Raw-history index sentinel meaning "no distillation boundary yet".
pub const NO_DISTILL_BOUNDARY: usize = usize::MAX;

/// Rolling-digest system prompt — a summarizer that MERGES new older turns
/// into the existing digest ([`COMPACT_SYSTEM_PROMPT`], by contrast,
/// rebuilds the handoff from scratch for the destructive `/compact`).
const DIGEST_SYSTEM_PROMPT: &str = "You are the context curator for an ongoing coding-assistant session. You maintain a ROLLING DIGEST of the most important information from older conversation turns, so the working assistant can rely on it without the full raw transcript.\n\nProduce the merged digest as EXACTLY these markdown sections, preserving exact paths, commands, identifiers and code snippets:\n## Objectives\n## Decisions & Constraints\n## Files & Changes\n## Commands & Results\n## Current State & Next Steps\n\nMerge rules: start from the existing digest (may be empty), fold in the facts of the new transcript slice, drop trivia and stale intermediate state, and resolve contradictions in favor of the newest information. At most 700 words total. Facts only — no advice, no filler, no preamble.";

const DIGEST_USER_HEADER: &str =
    "Merge the transcript slice below into the rolling digest described in your instructions.";

const DIGEST_NOTICE: &str = "🫧 **Context distilled** — older turns were folded into the rolling digest; the model now works from the digest plus the most recent messages.";

/// A finished `!` shell passthrough run (committed by the app layer).
pub struct ShellRunReport {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i64,
    pub timed_out: bool,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
}

impl ShellRunReport {
    /// Combined stdout+stderr view with the TS-style truncation footer.
    fn combined_capped(&self, cap_chars: usize) -> String {
        let mut body = self.stdout.clone();
        if !self.stderr.trim().is_empty() {
            if !body.is_empty() {
                body.push_str("\n--- stderr ---\n");
            }
            body.push_str(&self.stderr);
        }
        let body = crate::utils::tool_output::sanitize_tool_bytes(&body);
        cut_chars_with_marker(&body, cap_chars)
    }

    /// Status word for the transcript footer (`exit 0`, `exit 3`, `timed out`).
    pub fn status_label(&self) -> String {
        if self.timed_out {
            "timed out".into()
        } else {
            format!("exit {}", self.exit_code)
        }
    }
}

/// Char-wise cap with a truncation marker (never splits a codepoint).
fn cut_chars_with_marker(s: &str, cap: usize) -> String {
    let mut cut = String::with_capacity(cap + 24);
    let mut count = 0usize;
    let mut iter = s.chars();
    while count < cap {
        match iter.next() {
            Some(c) => {
                count += 1;
                cut.push(c);
            }
            None => break,
        }
    }
    if iter.next().is_none() {
        return s.to_string();
    }
    cut.push_str("… [output truncated]");
    cut
}

/// The post-compaction system-prompt section carrying the structured
/// summary on every subsequent turn.
fn compact_summary_section(summary: &str) -> String {
    format!(
        "---\n# Compacted Session Summary (auto-generated by `/compact`)\n\
         The full conversation transcript was summarized to free context window space. \
         This is the authoritative record of everything that happened before this point.\n\n\
         {summary}\n---"
    )
}

// ─────────────────────────────────────────────
// 85% auto-roll: auto-compact → fresh session carrying the remaining work
// ─────────────────────────────────────────────

/// True when the todo item still needs work (carried across the roll).
fn todo_pending(t: &TodoItem) -> bool {
    t.status != TodoStatus::Completed
}

/// The model-facing handoff for a fresh-session roll: the compaction
/// digest plus the remaining (non-completed) work the harness kept, so the
/// fresh session resumes instead of starting from nothing. `None` when
/// there is genuinely nothing to carry (no summary, no open tasks).
pub fn build_roll_carry(summary: Option<&str>, todos: &[TodoItem]) -> Option<String> {
    let summary = summary.map(str::trim).unwrap_or("");
    let remaining: Vec<&TodoItem> = todos.iter().filter(|t| todo_pending(t)).collect();
    if summary.is_empty() && remaining.is_empty() {
        return None;
    }
    let mut carry = String::with_capacity(summary.len() + remaining.len() * 64 + 128);
    if !summary.is_empty() {
        carry.push_str(summary);
    }
    if !remaining.is_empty() {
        if !carry.is_empty() {
            carry.push_str("\n\n");
        }
        carry.push_str("### Remaining work (session was auto-rolled — continue from here)\n");
        for (i, t) in remaining.iter().enumerate() {
            carry.push_str(&format!(
                "{}. [{}] {}\n",
                i + 1,
                t.status.as_str(),
                t.content
            ));
        }
        while carry.ends_with('\n') {
            carry.pop();
        }
    }
    Some(carry)
}

/// The user-facing notice committed into the fresh transcript after a roll.
fn auto_roll_notice(remaining: usize) -> String {
    if remaining == 1 {
        "🚀 **85% context use** — auto-compacted and rolled into a **fresh session**.\n\n\
         The compaction handoff and the 1 remaining task now ride this session — \
         continue with the work (`/todo` to see it)."
            .to_string()
    } else if remaining > 1 {
        format!(
            "🚀 **85% context use** — auto-compacted and rolled into a **fresh session**.\n\n\
             The compaction handoff and **{remaining} remaining tasks** now ride this \
             session — continue with the work (`/todo` to see the list)."
        )
    } else {
        "🚀 **85% context use** — auto-compacted and rolled into a **fresh session**.\n\n\
         The compaction handoff now rides this session's system prompt — continue \
         where the previous session left off."
            .to_string()
    }
}

// ─────────────────────────────────────────────
// Self-review (`think_again`) — the model-decided rethink budget
// ─────────────────────────────────────────────

/// Max `think_again` grants per turn (each grant is a full extra agent
/// round; the tool loop's own 10-iteration cap stays as the outer bound).
pub const RETHINK_MAX_ROUNDS: usize = 4;

/// Budget-aware result text for one `think_again` call. `ordinal` is the
/// 1-based count of think_again grants within the turn; past the cap the
/// response flips to a finalize directive so the model cannot loop forever.
/// The model's own `reason` (what to focus on) is echoed back into the
/// granted round.
pub fn rethink_response(ordinal: usize, reason: &str) -> String {
    let focus = reason.trim();
    let mut s = String::with_capacity(560);
    if ordinal > RETHINK_MAX_ROUNDS {
        s.push_str("Self-review budget exhausted (");
        s.push_str(&RETHINK_MAX_ROUNDS.to_string());
        s.push_str(
            " rethink rounds). Do NOT call think_again again — finalize your best solution now.",
        );
        return s;
    }
    s.push_str("♻ Rethink round granted (");
    s.push_str(&ordinal.to_string());
    s.push('/');
    s.push_str(&RETHINK_MAX_ROUNDS.to_string());
    s.push_str(
        "). In this round:\n\
- Re-read the user's original request and re-verify EVERY requirement, edge case and constraint against your previous answer.\n\
- If a defect or gap exists: output the COMPLETE corrected solution (full files/commands — never a change summary alone), starting with a `♻ Rethink` header line and ending with a short `Changes:` list.\n\
- If you are now certain everything is correct, simply finish the answer (optionally ending with a `VERIFIED` line). Do not call think_again again without a genuine defect to chase.",
    );
    if !focus.is_empty() {
        s.push_str("\nFocus for this round: ");
        s.push_str(focus);
    }
    s
}

// ─────────────────────────────────────────────
// `/plan` → `/go` — read-only plan, then task-by-task execution
// ─────────────────────────────────────────────

/// `/plan <objective>` model prompt (the PLAN_MODE section rides on the
/// system prompt): research the codebase read-only, clarify through
/// `ask_user` when needed, emit the plan sections.
pub fn build_plan_prompt(objective: &str) -> String {
    let mut s = String::with_capacity(560 + objective.len());
    s.push_str(
        "Create an implementation plan for the objective below. You are in plan \
mode: research the codebase read-only first, then produce the plan in the \
exact sections your instructions define.\n\n## Objective\n",
    );
    s.push_str(&cut_chars_with_marker(objective, 4_000));
    s.push_str(
        "\n\nThis turn changes nothing — no writes, no installs, no state \
changes. Ask `ask_user` questions first when key decisions are undecidable, \
then ground every task in the real codebase condition.",
    );
    s
}

/// `/go` phase 1 — convert the approved plan into the working todo list
/// (one `todo_write` call, then stop; implementation starts next turn).
pub fn build_plan_todo_prompt(plan: &PlanProposal, focus: Option<&str>) -> String {
    let mut s = String::with_capacity(700 + plan.plan_text.len());
    s.push_str(
        "The implementation plan below is APPROVED for execution. Convert it \
into the working todo list now.\n\n## Objective\n",
    );
    s.push_str(&cut_chars_with_marker(&plan.objective, 2_000));
    s.push_str("\n\n## Approved plan (verbatim)\n");
    s.push_str(&cut_chars_with_marker(&plan.plan_text, 12_000));
    if let Some(focus) = focus.map(str::trim).filter(|f| !f.is_empty()) {
        s.push_str("\n\n## Execution focus (user)\n");
        s.push_str(&cut_chars_with_marker(focus, 2_000));
        s.push('\n');
    }
    s.push_str(
        "\n\nTask: call `todo_write` ONCE with the complete task list derived \
from the plan's `### Tasks` section (3 recommended, at most \
__MAX__): imperative one-liners, file-targeted where possible, sequenced so \
the project stays buildable between tasks, each independently verifiable. \
This round records the list and does nothing else — no implementation, no \
edits, further rounds handle the tasks one by one.",
    );
    s.replace("__MAX__", &MAX_TASKS.to_string())
}

/// `/go` phase 2 — the per-task round prompt. Each task gets its own
/// focused agent round; the internal approach ("pseudo plan") is decided
/// silently and never printed to the user (Harness Playbook).
pub fn build_task_prompt(
    objective: &str,
    plan_text: &str,
    queue: &[TodoItem],
    task_idx: usize,
) -> String {
    let n = queue.len();
    let task = &queue[task_idx.min(n.saturating_sub(1))];
    let mut s = String::with_capacity(900 + plan_text.len());
    s.push_str("## Objective\n");
    s.push_str(&cut_chars_with_marker(objective, 2_000));
    s.push_str("\n\n## Approved plan\n");
    s.push_str(&cut_chars_with_marker(plan_text, 12_000));
    s.push_str("\n\n## Todo list state (harness-tracked)\n");
    s.push_str(&crate::services::todo::render_prompt_state(
        &crate::services::todo::with_running(queue, task_idx),
    ));
    s.push_str(&format!(
        "\n\n## Now executing task {i} of {n} (IN PROGRESS)\n{i_content}\n\n\
Protocol for this round:\n\
1. Decide the approach internally before touching code: exact files, edits, \
verification. Never print this working plan — the user sees execution, not a \
plan; skip the decision entirely when the task is trivial.\n\
2. Implement ONLY this task. Adjacent issues are mentioned at the end as \
notes, never expanded into extra edits.\n\
3. Verify with the project's own machinery (build/tests for the touched \
code); an unverified change is not done.\n\
4. When verified, call `todo_write` marking this task `completed` (send the \
full list). Finish with a 1-3 line receipt — files changed + evidence.",
        i = task_idx + 1,
        n = n,
        i_content = task.content,
    ));
    if !task.active_form.is_empty() && task.active_form != task.content {
        s.push_str(&format!(
            "\nDisplayed while this task runs: “{}”.",
            task.active_form
        ));
    }
    s
}

/// Recommended maximum tasks converted from one plan.
pub const MAX_TASKS: usize = 8;

impl ChatEngine {
    /// `/go` — execute the pending plan: convert it into the todo list
    /// (one focused turn), then run ONE dedicated agent round per task,
    /// flipping the checklist as it proceeds (per-task statuses are
    /// harness-enforced so the panel never drifts from reality). Esc stops
    /// the loop (`cancel_plan`); the next `/go` re-executes only what is
    /// still pending on the list.
    pub async fn execute_plan(self: &Arc<Self>, focus: Option<String>) {
        if get_api_key().is_none() {
            self.add_system_message(
                "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to execute plans.",
            );
            return;
        }
        let Some(plan) = self.pending_plan() else {
            self.add_system_message(
                "No pending plan — run `/plan <objective>` first to research & propose one, then `/go` to execute it.",
            );
            return;
        };
        self.refresh_plan_token();
        self.set_plan_running(true);
        // RAII: a panic anywhere in the loop releases the latch instead of
        // leaving every future turn behind a permanent "A plan is executing".
        let _plan_guard = PlanRunGuard(self.clone());
        self.add_system_message(format!(
            "🧭 **Executing plan**{} — converting it into the todo list first; \
each task then runs as its own focused round. Press `Esc` anytime to stop.",
            if focus.is_some() { " (with focus)" } else { "" }
        ));

        // ── Phase 1: plan → todo list — skipped on /go resume when the
        // list already exists (completed tasks stay completed) ──
        let mut queue = self.todos();
        if queue.is_empty() {
            let todo_prompt = build_plan_todo_prompt(&plan, focus.as_deref());
            self.send_message(
                "🧭 /go · recording tasks".to_string(),
                SendMessageOptions {
                    prompt_for_model: Some(todo_prompt),
                    ..Default::default()
                },
            )
            .await;
            if self.last_turn_is_engine_error() {
                // The plan stays pending — /go retries phase 1.
                self.add_system_message(
                    "⚠️ **Task recording errored** — the plan stays on hold. Run `/go` to retry.",
                );
                return;
            }
            if self.plan_loop_should_stop(None) {
                // Esc before the list was recorded — the plan stays pending.
                self.add_system_message(
                    "🛑 **Plan execution stopped** before the task list was recorded. Run `/go` again to resume.",
                );
                return;
            }
            queue = self.todos();
            if queue.is_empty() {
                queue = crate::services::todo::todos_from_plan(&plan.plan_text, &plan.objective);
                self.update_todo_state(queue.clone());
                self.add_system_message(format!(
                    "📋 The model did not record a todo list — decomposed the plan into {} task(s) automatically.",
                    queue.len()
                ));
            }
        } else {
            // Resume: the recorded list is authoritative — finished tasks
            // keep their completed marks.
            self.add_system_message(format!(
                "🧭 **Resuming the plan** — {} task(s) remain on the board.",
                queue.iter().filter(|t| t.status != TodoStatus::Completed).count()
            ));
        }
        let n = queue.len();

        // ── Phase 2: one focused round per task ──
        let mut phase2_errored = false;
        for idx in 0..n {
            if queue[idx].status == TodoStatus::Completed {
                continue; // resumed /go: already finished
            }
            let content = queue[idx].content.clone();
            if self.plan_loop_should_stop(Some(&self.todos())) {
                break;
            }
            self.update_todo_state(crate::services::todo::with_running(&queue, idx));
            let prompt = build_task_prompt(&plan.objective, &plan.plan_text, &queue, idx);
            let display: String = content.chars().take(64).collect();
            self.send_message(
                format!("🧭 task {}/{n}: {display}", idx + 1),
                SendMessageOptions {
                    prompt_for_model: Some(prompt),
                    ..Default::default()
                },
            )
            .await;
            if self.last_turn_is_engine_error() {
                // The task turn errored (bad API case). Leave the task
                // unmarked and stop — the user can inspect and resume.
                phase2_errored = true;
                self.add_system_message(format!(
                    "⚠️ **Plan task {}/{} errored** — execution stopped; the task stays pending. Fix the issue and run `/go` to resume.",
                    idx + 1,
                    n
                ));
                break;
            }
            // Esc mid-task: the turn finalised with partial work — the task
            // is NOT done, stop before any completion marking.
            if self.plan_loop_should_stop(None) {
                break;
            }
            // Harness enforcement: the model was told to mark the task via
            // todo_write; if it restructured/renamed instead, force the live
            // list forward so the panel always reflects reality — merging
            // into the live list, never resurrecting dropped rows.
            if !self.mark_todo_completed(&content) {
                self.update_todo_state(force_complete_through(&self.todos(), &content));
            }
        }

        if self.plan_cancel.lock().is_cancelled() {
            // Demote a half-finished in_progress row to pending — the stop
            // notice promises "the rest are pending", the panel matches.
            // (The plan stays pending so `/go` can resume.)
            let mut todos = self.todos();
            let mut demoted = false;
            for t in todos.iter_mut() {
                if t.status == TodoStatus::InProgress {
                    t.status = TodoStatus::Pending;
                    demoted = true;
                }
            }
            if demoted {
                self.update_todo_state(todos);
            }
            self.add_system_message(
                "🛑 **Plan execution stopped** — completed tasks stay marked, the rest are pending. Run `/go` to resume.",
            );
        } else if phase2_errored {
            // The board keeps completed tasks; `/go` resumes where it stopped.
            self.add_system_message(
                "⚠️ **Plan paused** — completed tasks stay marked. Fix the issue and run `/go` to resume.",
            );
        } else {
            // Clean completion — release the plan so the next `/go` starts fresh.
            self.clear_pending_plan();
            let todos = self.todos();
            let (done, total) = crate::services::todo::done_ratio(&todos);
            self.add_system_message(format!(
                "✅ **Plan executed** — {done}/{total} todo tasks complete. Verify with `git diff` / the project's checks.",
            ));
        }
    }

    /// Stop conditions shared by the plan loop: Esc (`plan_running` flipped
    /// off), plan token cancelled, or every task on the board completed.
    fn plan_loop_should_stop(&self, queue: Option<&[TodoItem]>) -> bool {
        if !self.plan_running() || self.plan_cancel.lock().is_cancelled() {
            return true;
        }
        queue.is_some_and(crate::services::todo::all_done)
    }

    /// True when the previous turn ended as an engine-written error notice.
    /// The engine only writes the `**Error:` prefix on System messages —
    /// the model's own prose must never abort the `/go` loop.
    fn last_turn_is_engine_error(&self) -> bool {
        matches!(
            self.raw_history.read().last(),
            Some(m) if m.role == Role::System && m.content.starts_with("**Error:")
        )
    }
}

/// RAII release of the `/go` latch — a panic anywhere in the loop flips
/// `plan_running` back instead of bricking every future turn behind a
/// phantom "A plan is executing".
struct PlanRunGuard(std::sync::Arc<ChatEngine>);

impl Drop for PlanRunGuard {
    fn drop(&mut self) {
        self.0.set_plan_running(false);
    }
}

/// Mark `content` and every preceding row completed **in the live list** —
/// preserving any restructuring the model did mid-run (dropped or renamed
/// rows survive). Falls back to the untouched live list when `content` is
/// gone.
fn force_complete_through(live: &[TodoItem], content: &str) -> Vec<TodoItem> {
    match live.iter().position(|t| t.content == content) {
        Some(pos) => live
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if i <= pos && t.status != TodoStatus::Completed {
                    TodoItem { status: TodoStatus::Completed, ..t.clone() }
                } else {
                    t.clone()
                }
            })
            .collect(),
        None => live.to_vec(),
    }
}

// ─────────────────────────────────────────────
// `/redo` — re-solve the last prompt from scratch
// ─────────────────────────────────────────────

/// Most recent (user request, assistant answer) pair — the `/redo` target.
/// System notices are transparent; the user turn must sit directly below
/// the answer in the raw history.
pub fn last_exchange(messages: &[Message]) -> Option<(String, String)> {
    let mut answer: Option<&Message> = None;
    let mut user: Option<&Message> = None;
    for m in messages.iter().rev() {
        if m.role == Role::System {
            continue;
        }
        if m.role == Role::Assistant {
            if answer.is_none() {
                answer = Some(m);
            }
            continue;
        }
        // User turn — the one directly below the most recent answer.
        user = Some(m);
        break;
    }
    let (u, a) = (user?, answer?);
    Some((u.content.clone(), a.content.clone()))
}

/// `/redo` model prompt: brands the previous answer as flawed, orders a
/// fresh complete re-solve, and appends the user's complaint as feedback.
pub fn build_redo_prompt(user_request: &str, previous_answer: &str, focus: &str) -> String {
    let mut s = String::with_capacity(1400);
    s.push_str(
        "The user is NOT satisfied with the previous answer below — it may contain bugs, miss requirements, or take a wrong approach.\n\n\
## Original request\n",
    );
    s.push_str(&cut_chars_with_marker(user_request, 2_000));
    s.push_str("\n\n## Previous answer (to be evaluated, then replaced)\n");
    s.push_str(&cut_chars_with_marker(previous_answer, 12_000));
    s.push_str(
        "\n\n## Task: RE-SOLVE from scratch\n\
- Diagnosis first (no need to print it): identify what was wrong or fragile in the previous answer.\n\
- Produce a COMPLETE, correct solution to the original request. Change the approach where it was wrong; do not restate the previous solution with cosmetic edits.\n\
- If the previous approach was directionally right, fix it thoroughly — but treat every one of its claims as suspect until re-verified.\n\
- Verify the result before answering: re-check each requirement, and run the project's build/tests with tools when available.\n\
- End your reply with a short `Changes:` list contrasting it with the previous attempt.",
    );
    if !focus.trim().is_empty() {
        s.push_str("\n\n## User feedback\n");
        s.push_str(&cut_chars_with_marker(focus, 2_000));
        s.push('\n');
    }
    s
}

impl ChatEngine {
    pub fn new(events: impl Into<ChatEventSender>) -> Self {
        let auto_flag = Arc::new(RwLock::new(false));
        let events = events.into();
        // Shared with the permission/question gates so they can re-check
        // the Esc token after planting their resolver.
        let turn_cancel = std::sync::Arc::new(Mutex::new(tokio_util::sync::CancellationToken::new()));
        let pending_permission = std::sync::Arc::new(parking_lot::Mutex::new(None));
        let pending_question = std::sync::Arc::new(parking_lot::Mutex::new(None));
        Self {
            events: events.clone(),
            permission: Arc::new(PermissionService::new()),
            store: Arc::new(SessionStore::new()),
            gate: Arc::new(UiGate {
                events: events.clone(),
                resolver: Mutex::new(None),
                auto: auto_flag.clone(),
                turn_cancel: turn_cancel.clone(),
                pending: pending_permission,
            }),
            raw_history: RwLock::new(Vec::new()),
            model: RwLock::new(GeminiModel::default()),
            mode: RwLock::new(TaskMode::default()),
            session_id: RwLock::new(uuid::Uuid::new_v4().to_string()),
            session_title: RwLock::new("New Session".to_string()),
            token_count: RwLock::new(0),
            change_info: RwLock::new(ChangeInfo::default()),
            clients: Mutex::new(HashMap::new()),
            client_order: Mutex::new(Vec::new()),
            turn_cancel: turn_cancel.clone(),
            compact_warned: RwLock::new(false),
            compact_summary: RwLock::new(None),
            todos: RwLock::new(Vec::new()),
            question_gate: Arc::new(UiQuestions {
                events,
                resolver: Mutex::new(None),
                auto: auto_flag,
                turn_cancel,
                pending: pending_question,
            }),
            pending_plan: RwLock::new(None),
            plan_cancel: Mutex::new(CancellationToken::new()),
            plan_running: RwLock::new(false),
            distill_turns: RwLock::new(0),
            distill_boundary: RwLock::new(NO_DISTILL_BOUNDARY),
            live_draft: RwLock::new(String::new()),
            live_thought: RwLock::new(String::new()),
            live_tools: RwLock::new(Vec::new()),
            session_start_fired: RwLock::new(false),
        }
    }

    /// Esc-to-stop: interrupt the in-flight turn. Cancels the model stream at
    /// the next SSE chunk boundary and unblocks a pending permission prompt
    /// (resolved as `No`) so the tool loop unwinds promptly. The turn then
    /// finalizes gracefully — partial text is committed as the assistant
    /// message and `TurnFinished` still fires (input re-enables). An open
    /// question prompt (`ask_user`) is dropped the same way: the awaiting
    /// tool sees "dismissed" and the model is told to proceed.
    pub fn cancel_turn(&self) {
        self.turn_cancel.lock().cancel();
        let _ = self.events.send(ChatEvent::Thinking(false));
        if let Some(tx) = self.gate.resolver.lock().take() {
            let _ = tx.send(PermissionDecision::No);
        }
        // Dropping the sender resolves `UiQuestions::ask` with `Err` → the
        // executor's "dismissed" message — no dangling oneshot either way.
        self.question_gate.resolver.lock().take();
    }

    /// Start an interruptible engine-side task (such as Web `/compact`) with
    /// a fresh token that `cancel_turn` can stop.
    pub fn begin_cancelable_task(&self) -> CancellationToken {
        let cancel = CancellationToken::new();
        *self.turn_cancel.lock() = cancel.clone();
        cancel
    }

    /// Fresh Esc-to-stop token, created synchronously at claim time (never
    /// inside the spawned turn) so a cancel that lands between the busy claim
    /// and the turn's first token use still stops the turn instead of the
    /// previous one.
    pub fn refresh_turn_cancel(&self) {
        *self.turn_cancel.lock() = CancellationToken::new();
    }

    fn turn_cancelled(&self) -> bool {
        self.turn_cancel.lock().is_cancelled()
    }

    /// `plan_running` + an interrupt token for the `/go` task loop: stops the
    /// remaining plan tasks (Esc between/below task turns) and cancels the
    /// in-flight model round through `cancel_turn`.
    pub fn cancel_plan(&self) {
        *self.plan_running.write() = false;
        self.plan_cancel.lock().cancel();
        self.cancel_turn();
    }

    pub fn cancel_plan_token(&self) -> CancellationToken {
        self.plan_cancel.lock().clone()
    }

    pub fn plan_running(&self) -> bool {
        *self.plan_running.read()
    }

    fn set_plan_running(&self, running: bool) {
        *self.plan_running.write() = running;
    }

    fn refresh_plan_token(&self) {
        *self.plan_cancel.lock() = CancellationToken::new();
    }

    /// Snapshot of the raw history (clone-on-read, like TS refs).
    pub fn snapshot_history(&self) -> Vec<Message> {
        self.raw_history.read().clone()
    }

    /// Clone only one transcript page instead of duplicating the full
    /// session for browser boot, reconnect, or scrollback requests.
    pub fn snapshot_history_page(&self, before: Option<usize>, limit: usize) -> HistoryPage {
        let history = self.raw_history.read();
        let end = before.unwrap_or(history.len()).min(history.len());
        let start = end.saturating_sub(limit.clamp(1, MAX_HISTORY_PAGE_SIZE));
        HistoryPage {
            messages: history[start..end].to_vec(),
            before: start,
            has_more: start > 0,
        }
    }

    /// Snapshot of the in-flight turn — what has streamed but not committed.
    /// The browser merges it on boot/reconnect; it is empty while idle.
    #[cfg(test)]
    pub(crate) fn push_live_tool(&self, entry: ToolCallEntry) {
        self.live_tools.write().push(entry);
    }

    pub fn live_turn(&self) -> LiveTurn {
        LiveTurn {
            draft: self.live_draft.read().clone(),
            thought: self.live_thought.read().clone(),
            tools: self.live_tools.read().clone(),
        }
    }

    pub(crate) fn reset_live_turn(&self) {
        self.live_draft.write().clear();
        self.live_thought.write().clear();
        self.live_tools.write().clear();
    }

    pub(crate) fn append_live_delta(&self, text: &str) {
        self.live_draft.write().push_str(text);
    }

    pub(crate) fn append_live_thought(&self, text: &str) {
        self.live_thought.write().push_str(text);
    }

    /// Resolve an on-screen permission prompt, bound to the request id the
    /// user actually saw. When `id` is `Some` and does not match the parked
    /// request, nothing is resolved (`false`) — a stale dialog must never
    /// approve whatever call happens to be parked next. `None` keeps the
    /// legacy "resolve whatever is pending" behavior for non-browser callers.
    pub fn resolve_permission(
        &self,
        id: Option<&str>,
        decision: PermissionDecision,
    ) -> bool {
        if let Some(expected) = id {
            let current = self.gate.pending.lock();
            match current.as_ref() {
                Some(req) if req.id == expected => {}
                _ => return false,
            }
        }
        if let Some(tx) = self.gate.resolver.lock().take() {
            // Clear synchronously so any snapshot after this handler returns
            // sees no stale prompt (the gate drops its own reference too).
            let req = self.gate.pending.lock().take();
            let _ = tx.send(decision);
            // Persist "Always" grants to the executor's shared grant store so
            // the chat engine's permission check and execute_tool stay in sync.
            if let (Some(req), PermissionDecision::Always) = (req, decision) {
                crate::tools::executor::permission_service()
                    .grant_always(&req.tool, &req.target);
            }
            return true;
        }
        false
    }

    /// The permission request currently parked (for reconnect snapshots).
    pub fn pending_permission(&self) -> Option<PermissionRequest> {
        self.gate.pending.lock().clone()
    }

    /// The `ask_user` batch currently parked (for reconnect snapshots).
    pub fn pending_question(&self) -> Option<QuestionRequest> {
        self.question_gate.pending.lock().clone()
    }

    /// Resolve an open question prompt (`ask_user`) with the user's answer
    /// sheet — one entry per question, `""` for skipped. Bound to the request
    /// id when supplied (stale dialogs resolve nothing). Returns `false` when
    /// no matching prompt was pending.
    pub fn resolve_question(&self, id: Option<&str>, answers: Vec<String>) -> bool {
        if let Some(expected) = id {
            let current = self.question_gate.pending.lock();
            match current.as_ref() {
                Some(req) if req.id == expected => {}
                _ => return false,
            }
        }
        match self.question_gate.resolver.lock().take() {
            Some(tx) => {
                *self.question_gate.pending.lock() = None;
                let _ = tx.send(answers);
                true
            }
            None => false,
        }
    }

    // ── Todo list state (`todo_write` interception + `/go` executor) ──

    /// Snapshot of the model-maintained todo list.
    pub fn todos(&self) -> Vec<TodoItem> {
        self.todos.read().clone()
    }

    /// Replace + broadcast the todo list (the `todo_write` interception and
    /// the plan executor funnel through this).
    pub fn update_todo_state(&self, todos: Vec<TodoItem>) {
        *self.todos.write() = todos;
        let snapshot: Arc<Vec<TodoItem>> = Arc::new(self.todos.read().clone());
        let _ = self.events.send(ChatEvent::TodoUpdated(snapshot));
    }

    /// Mark the item whose content matches `content` as completed (returns
    /// false when the model restructured the list and the entry is gone).
    fn mark_todo_completed(&self, content: &str) -> bool {
        let mut current = self.todos.write();
        if let Some(pos) = current.iter().position(|t| t.content == content) {
            current[pos].status = TodoStatus::Completed;
            drop(current);
            let snapshot: Arc<Vec<TodoItem>> = Arc::new(self.todos.read().clone());
            let _ = self.events.send(ChatEvent::TodoUpdated(snapshot));
            true
        } else {
            false
        }
    }

    /// Wipe + broadcast an empty list (`/todo clear`, session resets).
    pub fn clear_todo_state(&self) {
        *self.todos.write() = Vec::new();
        let _ = self
            .events
            .send(ChatEvent::TodoUpdated(Arc::new(Vec::new())));
    }

    // ── Pending plan (`/plan` → approval → `/go`) ────────────────────

    pub fn pending_plan(&self) -> Option<PlanProposal> {
        self.pending_plan.read().clone()
    }

    pub fn clear_pending_plan(&self) {
        *self.pending_plan.write() = None;
    }

    fn record_plan(&self, objective: String, plan_text: String) {
        *self.pending_plan.write() = Some(PlanProposal {
            objective,
            plan_text,
        });
        if let Some(plan) = self.pending_plan.read().clone() {
            let _ = self.events.send(ChatEvent::PlanReady(Box::new(plan)));
        }
    }

    /// True when the call needs prompting (no "Always" grant for target).
    pub fn needs_permission(&self, req: &PermissionRequest) -> bool {
        !self.permission.has_grant(&req.tool, &req.target)
    }

    /// Headless mode: auto-approve every gated call (session-scoped `Once`,
    /// never persisted) so scripted runs cannot hang on the UI prompt. The
    /// same flag degrades `ask_user` to "proceed on assumptions".
    pub fn set_auto_approve(&self, enabled: bool) {
        *self.gate.auto.write() = enabled;
    }

    /// True while headless auto-approval is on (both modals degrade).
    pub fn auto_mode(&self) -> bool {
        *self.gate.auto.read()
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
            let _ = self
                .events
                .send(ChatEvent::HistoryCommitted(Box::new(item)));
        }
    }

    /// Append a finished message to history + commit it to the transcript.
    pub fn commit(&self, message: Message) {
        self.commit_items(vec![HistoryItem::Message(message)]);
    }

    /// Pin or unpin a turn in the raw history as ground truth (exempt from pruning).
    pub fn set_message_pinned(&self, id: &str, pinned: bool) -> bool {
        let mut history = self.raw_history.write();
        if let Some(msg) = history.iter_mut().find(|m| m.id == id) {
            msg.is_pinned = pinned;
            true
        } else {
            false
        }
    }

    /// Branch the conversation at a user turn ("edit & resend"): truncate
    /// the raw history to just BEFORE that message and return its exact
    /// content so the caller can load it into the composer for editing.
    /// Everything after the branch point — answers, tool calls, the pending
    /// plan, the todo list — is dropped from this session (no separate
    /// branch copy is kept; the pre-branch transcript remains in MongoDB
    /// only until the next save overwrites it, which is exactly the
    /// ChatGPT/Claude edit semantics).
    ///
    /// Returns `None` when the id is unknown or the message is not a user
    /// turn. Callers must not invoke this while a turn is in flight (the
    /// web handler claims the busy latch first).
    pub fn branch_at(self: &Arc<Self>, message_id: &str) -> Option<String> {
        let (idx, prompt) = {
            let history = self.raw_history.read();
            let pos = history.iter().position(|m| m.id == message_id)?;
            if history[pos].role != Role::User {
                return None;
            }
            (pos, history[pos].content.clone())
        };
        {
            let mut history = self.raw_history.write();
            history.truncate(idx);
        }
        // A distillation boundary past the cut would skip live turns when
        // building the model window — reset the digest state instead (the
        // rolled digest text in the system prompt stays valid: those turns
        // are all before the branch point by construction... except turns
        // the digest folded that lived after it. The boundary only ever
        // advances over turns already folded, and folding requires the
        // boundary index to exist in the pre-truncation history; if the
        // boundary sits beyond the cut, some folded turns may be dropped —
        // resetting keeps the model window exact at the cost of one
        // re-distillation later.)
        if *self.distill_boundary.read() != NO_DISTILL_BOUNDARY
            && *self.distill_boundary.read() > idx
        {
            self.reset_distill_state();
        }
        *self.pending_plan.write() = None;
        self.reset_live_turn();
        self.clear_todo_state();
        *self.token_count.write() = self.estimate_model_context_tokens();
        self.persist(*self.model.read(), *self.mode.read());
        Some(prompt)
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
    pub fn restore_stored_session(&self, stored: &crate::types::StoredSession) -> HistoryItem {
        self.raw_history.write().clone_from(&stored.messages);
        *self.session_id.write() = stored.id.clone();
        *self.session_title.write() = stored.title.clone();
        *self.token_count.write() = stored.token_count;
        *self.model.write() = stored.model;
        *self.mode.write() = stored.mode;
        *self.change_info.write() = ChangeInfo::default();
        *self.compact_warned.write() = false;
        *self.compact_summary.write() = None;
        self.reset_distill_state();
        *self.session_start_fired.write() = false;
        *self.pending_plan.write() = None;
        self.reset_live_turn();
        self.clear_todo_state();

        let cfg = get_mode_config(stored.mode);
        HistoryItem::Welcome(crate::types::WelcomeInfo {
            model: stored.model.display_name().to_string(),
            model_id: stored.model.as_str().to_string(),
            has_api_key: get_api_key().is_some(),
            mode: cfg.name.to_string(),
            mode_icon: cfg.icon.to_string(),
            cwd: None,
            git_branch: None,
            context_file: None,
        })
    }

    /// Compatibility helper for callers that need the entire restored
    /// transcript. Browser routes use `restore_stored_session` plus bounded
    /// pages so they do not allocate a second full-history vector.
    pub fn load_stored_session(&self, stored: &crate::types::StoredSession) -> Vec<HistoryItem> {
        once(self.restore_stored_session(stored))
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
        *self.compact_warned.write() = false;
        *self.compact_summary.write() = None;
        self.reset_distill_state();
        *self.session_start_fired.write() = false;
        *self.pending_plan.write() = None;
        self.reset_live_turn();
        self.clear_todo_state();
        id
    }

    pub fn token_count(&self) -> i64 {
        *self.token_count.read()
    }

    /// Percent of the model context window currently in use (status rail).
    pub fn context_usage_pct(&self) -> i64 {
        context_usage_pct(*self.token_count.read())
    }

    /// Tokens reserved for the model's answer (+ round-trip slack) before a
    /// submit is accepted — attachments must fit inside the window minus
    /// this reserve, or the request would come back truncated.
    pub const RESPONSE_RESERVE_TOKENS: i64 = 24_000;

    /// Free input tokens for the NEXT request: window − (already used) −
    /// answer reserve. Never negative.
    pub fn remaining_context_tokens(&self) -> i64 {
        (CONTEXT_WINDOW_TOKENS - Self::RESPONSE_RESERVE_TOKENS - *self.token_count.read()).max(0)
    }

    /// Attachments are budgeted as ONE combined bundle (never per-file):
    /// `allowed = min(bundle cap, remaining window)`. The bundle cap lives
    /// in the attachment module ([`ATTACHMENT_BUNDLE_TOKEN_MAX`]).
    pub fn attachment_bundle_tokens(
        processed: &crate::utils::file_attachments::ProcessedPrompt,
    ) -> usize {
        processed.attachment_tokens.iter().map(|t| t.tokens).sum()
    }

    /// Combined-bundle check for a pending submit: `Ok(())` or the rejection
    /// notice the UI commits. Empty bundles always pass.
    pub fn check_attachment_budget(
        remaining_window_tokens: i64,
        bundle_tokens: usize,
    ) -> Result<(), String> {
        use crate::utils::file_attachments::ATTACHMENT_BUNDLE_TOKEN_MAX;
        if bundle_tokens == 0 {
            return Ok(());
        }
        let allowed = ATTACHMENT_BUNDLE_TOKEN_MAX.min(remaining_window_tokens.max(0) as usize);
        if bundle_tokens <= allowed {
            return Ok(());
        }
        if remaining_window_tokens < ATTACHMENT_BUNDLE_TOKEN_MAX as i64 {
            Err(format!(
                "⚠️ **Attachments won't fit the context window** — the combined attachments need ≈{bundle_tokens} tokens, \
                 but only {remaining_window_tokens} of the 1M-token window are free \
                 ({} reserved for the answer). \
                 Attach fewer/smaller files or run `/compact`, then resubmit.",
                Self::RESPONSE_RESERVE_TOKENS
            ))
        } else {
            Err(format!(
                "⚠️ **Attachments exceed the token budget** — the combined attachments need ≈{bundle_tokens} tokens; \
                 the cap for one submit is 200,000 tokens. Attach fewer/smaller files, then resubmit."
            ))
        }
    }

    // ── Context compaction (`/compact` + auto at ≥85%) ────────────────

    /// True when the recorded context tokens reach the auto-compact line.
    pub fn should_auto_compact(&self) -> bool {
        self.should_auto_compact_at_tokens(*self.token_count.read())
    }

    /// Threshold check for an explicit token count (testable variant).
    pub fn should_auto_compact_at_tokens(&self, tokens: i64) -> bool {
        tokens > 0 && tokens as f64 >= CONTEXT_WINDOW_TOKENS as f64 * AUTO_COMPACT_RATIO
    }

    /// Auto path taken before every prompt turn at the 85% line. Compacts,
    /// then rolls into a fresh session so the turn runs on an empty
    /// transcript with the handoff riding the system prompt. When
    /// compaction could not produce a summary (no API key / too short /
    /// request failed — the method only prints a notice there) the session
    /// is kept and a later turn retries.
    pub async fn auto_compact_if_needed(self: &Arc<Self>) {
        if !self.should_auto_compact() {
            return;
        }
        let tokens = *self.token_count.read();
        self.add_system_message(format!(
            "🗜️ **Auto-compacting context** — {}% of the model window in use ({} tokens). Summarizing the conversation…",
            context_usage_pct(tokens),
            crate::utils::text::format_tokens(tokens),
        ));
        // A failed compaction must never kill the turn: the history is
        // untouched and the notice above explains what happened.
        let _ = self.compact_history().await;
        // Roll only on a real handoff — the no-key / too-short paths above
        // never set the summary.
        let summary = self.compact_summary.read().clone();
        let Some(summary) = summary else {
            return;
        };
        let todos = self.todos.read().clone();
        if let Some(carry) = build_roll_carry(Some(&summary), &todos) {
            self.roll_to_fresh_session(Some(carry));
        }
    }

    /// Roll into a fresh session after auto-compaction: wipe history + new
    /// id, keep the engine todo list (remaining-work detail), swap the
    /// compact handoff for `carry`. Event order to the UI: `SessionReset`
    /// (transcript re-mount) → `TodoUpdated` (carried list) → system
    /// notice. Returns the new session id.
    pub fn roll_to_fresh_session(self: &Arc<Self>, carry: Option<String>) -> String {
        self.raw_history.write().clear();
        let id = uuid::Uuid::new_v4().to_string();
        *self.session_id.write() = id.clone();
        *self.session_title.write() = "New Session".to_string();
        *self.token_count.write() = 0;
        *self.change_info.write() = ChangeInfo::default();
        *self.compact_warned.write() = false;
        // The handoff (summary + remaining work) supplies the fresh session
        // with everything it must know about the rolled one.
        *self.compact_summary.write() = carry;
        self.reset_distill_state();
        *self.pending_plan.write() = None;
        self.reset_live_turn();
        // Todos intentionally survive the roll — they ARE the remaining
        // work; re-broadcast so the panel re-renders on the blank screen.
        let _ = self.events.send(ChatEvent::SessionReset);
        let todos: Arc<Vec<TodoItem>> = Arc::new(self.todos.read().clone());
        let _ = self.events.send(ChatEvent::TodoUpdated(todos));
        self.add_system_message(auto_roll_notice(
            self.todos.read().iter().filter(|t| todo_pending(t)).count(),
        ));
        id
    }

    /// Summarize the conversation via the model and replace raw history
    /// with a structured-handoff carrier. User-facing notices are committed
    /// by this method; the `Result` reports whether compaction succeeded.
    pub async fn compact_history(self: &Arc<Self>) -> Result<()> {
        let cancel = self.turn_cancel.lock().clone();
        self.compact_history_with_cancel(cancel).await
    }

    pub async fn compact_history_with_cancel(
        self: &Arc<Self>,
        cancel: CancellationToken,
    ) -> Result<()> {
        let Some(api_key) = get_api_key() else {
            self.add_system_message(
                "⚠️ **GEMINI_API_KEY not set.** Context compaction needs API access.",
            );
            return Ok(());
        };
        let raw = self.snapshot_history();
        let turns = raw.iter().filter(|m| m.role != Role::System).count();
        if turns < 4 {
            self.add_system_message("Nothing to compact yet — the conversation is too short.");
            return Ok(());
        }

        // `format_previous_context` already budgets the transcript (20k
        // chars / 2k per tool output) — exactly the summarizer input we want.
        let transcript = crate::utils::context_bridge::format_previous_context(&raw);
        let model = *self.model.read();
        let req = GenerateRequest {
            model,
            system_instruction: COMPACT_SYSTEM_PROMPT.to_string(),
            tools: Vec::new(),
            temperature: Some(crate::config::gemini::optimal_temperature(
                model,
                TaskMode::General,
                None,
            )),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
            thinking: Some(crate::types::ThinkingConfig {
                thinking_level: Some(crate::types::ThinkingLevel::Low),
                include_thoughts: Some(false),
            }),
        };
        let client = self.client_for_key(&api_key);
        let mut text = String::new();
        let round = client
            .stream_generate(
                &req,
                &[Content::user_text(format!(
                    "{COMPACT_USER_HEADER}\n\n{transcript}"
                ))],
                &cancel,
                &mut |chunk: StreamChunk| match chunk {
                    StreamChunk::Text(s) | StreamChunk::Thought(s) => text.push_str(s),
                },
            )
            .await
            .map_err(|e| anyhow!("compaction request failed: {e:#}"))?;
        if cancel.is_cancelled() {
            return Ok(());
        }
        let summary = crate::utils::model_text::sanitize_model_text(&text).into_owned();
        if summary.trim().is_empty() {
            return Err(anyhow!("compaction produced an empty summary"));
        }

        // Replace raw history with a display notice carrying the (capped)
        // summary; the full summary rides on `compact_summary` in the
        // system prompt of every subsequent turn (no alternation rules to
        // satisfy, never pruned by the history builder).
        let display_summary = cut_chars_with_marker(&summary, 2_000);
        {
            let mut h = self.raw_history.write();
            h.clear();
            h.push(Message::new(
                Role::System,
                format!("{COMPACT_NOTICE}\n\n{display_summary}"),
            ));
        }
        let _ = self
            .events
            .send(ChatEvent::HistoryCommitted(Box::new(HistoryItem::Message(
                Message::new(
                    Role::System,
                    format!("{COMPACT_NOTICE}\n\n{display_summary}"),
                ),
            ))));
        *self.compact_summary.write() = Some(summary);
        *self.compact_warned.write() = false;
        // A shortened raw history invalidates the old window boundary.
        self.reset_distill_state();
        if let Some(t) = round_total_tokens_opt(&round) {
            *self.token_count.write() = t;
            let _ = self.events.send(ChatEvent::TokensUpdated(t));
        }
        self.persist_model_mode();
        Ok(())
    }

    /// Fire-and-forget persistence after internal history mutations
    /// (compaction) — keeps MongoDB in step without a live turn.
    fn persist_model_mode(self: &Arc<Self>) {
        let model = *self.model.read();
        let mode = *self.mode.read();
        self.persist(model, mode);
    }

    // ── Auto context distillation (rolling digest) ─────────────────────

    /// Clear the distill cadence + window boundary (new session, loaded
    /// session, destructive compaction — points where raw history itself
    /// resets).
    fn reset_distill_state(&self) {
        *self.distill_turns.write() = 0;
        *self.distill_boundary.write() = NO_DISTILL_BOUNDARY;
    }

    /// First raw-history index to send verbatim: the distillation boundary
    /// advanced to the next user turn (a valid alternation start for the
    /// builder). No boundary / no reachable user turn → `0` (the whole
    /// history rides). Appends never invalidate the index; destructive
    /// history resets clear it.
    fn model_window_start(&self, raw: &[Message]) -> usize {
        let boundary = (*self.distill_boundary.read()).min(raw.len());
        if boundary == 0 {
            return 0;
        }
        let mut i = boundary;
        while i < raw.len() && raw[i].role != Role::User {
            i += 1;
        }
        if i < raw.len() { i } else { 0 }
    }

    /// Select the slice for one distillation pass over `raw`: the turns
    /// between the stored boundary and the fresh recent-window cut. The
    /// cut lands on the first user turn at or after
    /// [`DISTILL_KEEP_RECENT_MESSAGES`]'s tail so the builder sees a valid
    /// alternation start. Yields `(new_boundary, transcript)` only when
    /// real undigested turns exist (≥ 2 non-system messages, non-empty
    /// transcript). Already-folded turns stay inside the digest text
    /// itself; `format_previous_context` budgets the input (20k chars /
    /// 2k per tool output).
    fn prepare_distill(&self, raw: &[Message]) -> Option<(usize, String)> {
        let stored = match *self.distill_boundary.read() {
            NO_DISTILL_BOUNDARY => 0, // nothing folded yet: the slice is open-ended
            b => b.min(raw.len()),
        };
        let tail = raw.len().saturating_sub(DISTILL_KEEP_RECENT_MESSAGES);
        let mut fresh_cut = tail;
        while fresh_cut < raw.len() && raw[fresh_cut].role != Role::User {
            fresh_cut += 1;
        }
        if fresh_cut >= raw.len() {
            return None; // no user turn to anchor the kept window
        }
        let slice = &raw[stored.min(fresh_cut)..fresh_cut];
        if slice.iter().filter(|m| m.role != Role::System).count() < 2 {
            return None; // nothing substantial older than the window yet
        }
        let transcript = crate::utils::context_bridge::format_previous_context(slice);
        if transcript.trim().is_empty() {
            return None;
        }
        Some((fresh_cut, transcript))
    }

    /// User payload for the digest merge round: [`DIGEST_USER_HEADER`], the
    /// existing digest (or `(none)`) above the new transcript slice.
    pub fn digest_user_payload(existing: Option<&str>, transcript: &str) -> String {
        let mut s = String::with_capacity(transcript.len() + existing.map_or(0, str::len) + 128);
        s.push_str(DIGEST_USER_HEADER);
        s.push_str("\n\nEXISTING DIGEST (may be empty):\n");
        match existing.filter(|d| !d.trim().is_empty()) {
            Some(d) => s.push_str(d),
            None => s.push_str("(none)"),
        }
        s.push_str("\n\nNEW TRANSCRIPT SLICE (older turns, newest last):\n");
        s.push_str(transcript);
        s
    }

    /// Cheap chars/4 estimate of what the next turn would actually send
    /// (recent-window texts + rolling digest). Refreshed after a digest
    /// lands so a stale pre-distill count can't fire auto-compaction on a
    /// turn whose real context is already small; the next modeled round
    /// reports true usage and takes over.
    pub fn estimate_model_context_tokens(&self) -> i64 {
        let mut chars: usize = {
            let raw = self.raw_history.read();
            let start = self.model_window_start(&raw);
            raw[start.min(raw.len())..]
                .iter()
                // System notices ride the transcript but never the model
                // context (the builder skips them).
                .filter(|m| m.role != Role::System)
                .map(|m| match m.model_prompt.as_deref() {
                    Some(p) if !p.is_empty() => p.len(),
                    _ => m.content.len(),
                })
                .sum()
        };
        if let Some(d) = self.compact_summary.read().as_deref() {
            chars += d.len();
        }
        crate::utils::file_attachments::estimate_tokens(chars) as i64
    }

    /// End-of-turn hook: advance the cadence counter and, every
    /// [`DISTILL_EVERY_N_TURNS`] turns, merge the turns that fell out of
    /// the recent window into the rolling digest (rides the system prompt).
    /// Failures degrade to a notice and retry after the next turn;
    /// plan-internal or interrupted turns reset the cadence (plan/task
    /// state lives in the plan/todos, and a cancelled turn shouldn't shape
    /// what the model will remember).
    pub async fn maybe_run_distill(self: &Arc<Self>, allow: bool, cancel: &CancellationToken) {
        if !allow {
            self.reset_distill_state();
            return;
        }
        let due = {
            let mut turns = self.distill_turns.write();
            *turns = turns.saturating_add(1);
            *turns >= DISTILL_EVERY_N_TURNS
        };
        if !due {
            return;
        }
        self.reset_distill_state();
        let Some(api_key) = get_api_key() else {
            return;
        };
        let Some((boundary, transcript)) = ({
            let history = self.raw_history.read();
            self.prepare_distill(&history)
        }) else {
            return; // history still short of the window cut
        };
        let existing = self.compact_summary.read().clone();
        let model = *self.model.read();
        let req = GenerateRequest {
            model,
            system_instruction: DIGEST_SYSTEM_PROMPT.to_string(),
            tools: Vec::new(),
            temperature: Some(crate::config::gemini::optimal_temperature(
                model,
                TaskMode::General,
                None,
            )),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
            thinking: Some(crate::types::ThinkingConfig {
                thinking_level: Some(crate::types::ThinkingLevel::Low),
                include_thoughts: Some(false),
            }),
        };
        let client = self.client_for_key(&api_key);
        // The digest round obeys the turn's Esc token — a user who pressed
        // stop never waits on (or pays for) an invisible extra round-trip.
        let cancel = cancel.clone();
        let mut text = String::new();
        let merged = match client
            .stream_generate(
                &req,
                &[Content::user_text(Self::digest_user_payload(
                    existing.as_deref(),
                    &transcript,
                ))],
                &cancel,
                &mut |chunk: StreamChunk| match chunk {
                    StreamChunk::Text(s) | StreamChunk::Thought(s) => text.push_str(s),
                },
            )
            .await
        {
            Ok(_) => {
                let summary = crate::utils::model_text::sanitize_model_text(&text).into_owned();
                if summary.trim().is_empty() {
                    Err(anyhow!("distillation produced an empty digest"))
                } else {
                    Ok(summary)
                }
            }
            Err(e) => Err(anyhow!("distillation request failed: {e:#}")),
        };
        match merged {
            Ok(summary) => {
                if cancel.is_cancelled() {
                    return; // Esc won — discard the digest, keep full history
                }
                self.apply_digest(boundary, summary).await
            }
            Err(err) => {
                self.add_system_message(format!(
                    "⚠️ Context distillation failed ({err}) — the full history stays; \
                     retrying after the next turn."
                ));
                // Due again on the very next completed turn.
                *self.distill_turns.write() = DISTILL_EVERY_N_TURNS - 1;
            }
        }
    }

    /// Landing of one digest: swap `compact_summary`, move the send window,
    /// commit the notice, and refresh the token rail with the (approx)
    /// actually-sent estimate.
    async fn apply_digest(self: &Arc<Self>, boundary: usize, summary: String) {
        *self.compact_summary.write() = Some(summary);
        *self.distill_boundary.write() = boundary;
        self.add_system_message(DIGEST_NOTICE);
        let est = self.estimate_model_context_tokens();
        *self.token_count.write() = est;
        let _ = self.events.send(ChatEvent::TokensUpdated(est));
    }

    // ── `!` shell passthrough commit ──────────────────────────────────

    /// Commit a user-run shell command: display content `! cmd`, and a
    /// `model_prompt` carrying the sanitized output so the model can build
    /// on the result in the next turn. A compact system notice shows the
    /// result inline.
    pub fn commit_shell_command(&self, report: &ShellRunReport) {
        let status = report.status_label();
        // `!` output never passes the tool registry — redact here so a
        // pasted key (`! cat .env`) cannot reach the model or the saved
        // transcript either.
        let model_body =
            crate::utils::tool_output::redact_secrets(&report.combined_capped(SHELL_MODEL_CAP_CHARS));
        let mut msg = Message::new(Role::User, format!("! {}", report.command));
        msg.model_prompt = Some(format!(
            "[The user ran this shell command directly via nexus `!` passthrough.]\n\
             Command: `{cmd}` — exit status: {status}.\n\
             ```text\n{model_body}\n```",
            cmd = report.command
        ));
        self.commit(msg);
        let display_body = crate::utils::tool_output::redact_secrets(
            &report.combined_capped(SHELL_DISPLAY_CAP_CHARS),
        );
        self.add_system_message(format!(
            "**`{}`** · {}\n```text\n{}\n```",
            report.command, status, display_body,
        ));
    }

    pub fn session_id_snapshot(&self) -> String {
        self.session_id.read().clone()
    }

    pub fn session_title(&self) -> String {
        self.session_title.read().clone()
    }

    /// Adopt a new title for the active session (`/sessions rename`). Only
    /// Mongo mutations decide the *stored* title for past sessions; the
    /// current session's title is engine state (persisted by the next save).
    pub fn set_session_title(&self, title: String) {
        *self.session_title.write() = title;
    }

    /// Decide which tool surface should be provided for this turn.
    ///
    /// - [`ToolNeed::Workspace`]: full workspace + control + extended tools.
    /// - [`ToolNeed::Compute`]: focused verification tools (`run_code`,
    ///   `calc_eval`, `think_again`, `data_visualize`) for math, unit
    ///   conversions, and logical puzzles without exposing filesystem/shell
    ///   mutation tools.
    /// - [`ToolNeed::Knowledge`]: zero tool declarations (~2k schema tokens
    ///   saved on trivia/general knowledge/creative prose).
    pub(crate) fn tool_need_for_turn(
        &self,
        prompt: &str,
        options: &SendMessageOptions,
    ) -> crate::tools::need::ToolNeed {
        use crate::tools::need::ToolNeed;
        use crate::types::TaskMode;

        let target_mode = options.mode.unwrap_or_else(|| *self.mode.read());

        // 1. User attachments: tools are needed to inspect or process files.
        if !options.attachments.is_empty() {
            return ToolNeed::Workspace;
        }

        // 2. Planning objective: plan mode needs tools for code exploration.
        if options.plan_objective.is_some() {
            return ToolNeed::Workspace;
        }

        // 3. Harness-composed prompts (`/redo`, `/review`, `/plan`, `/go`
        // task rounds) are real work by construction.
        if options.prompt_for_model.is_some() {
            return ToolNeed::Workspace;
        }

        // 4. Slash-style payloads keep full tools.
        if prompt.trim_start().starts_with('/') {
            return ToolNeed::Workspace;
        }

        // 5. An unfinished checklist keeps the workspace tool surface warm for
        // coding/planning turns (or explicit workspace follow-ups in Ask).
        if self
            .todos()
            .iter()
            .any(|t| t.status != crate::types::TodoStatus::Completed)
            && (matches!(
                target_mode,
                TaskMode::Code | TaskMode::Debug | TaskMode::Architect
            ) || crate::tools::need::has_explicit_local_workspace_cues(prompt)
                || crate::tools::need::is_anaphoric_followup(prompt))
        {
            return ToolNeed::Workspace;
        }

        // 6. Workspace engagement earlier in this session keeps tools warm ONLY
        // when this prompt stays on topic (programming/workspace or short follow-up),
        // not when the user pivots to general Q&A or non-coding planning.
        let keep_sticky = match target_mode {
            TaskMode::Code | TaskMode::Debug => {
                crate::tools::need::is_programming_or_workspace_prompt(prompt)
                    || crate::tools::need::is_anaphoric_followup(prompt)
            }
            TaskMode::Architect => {
                crate::tools::need::has_explicit_local_workspace_cues(prompt)
                    || crate::tools::need::is_anaphoric_followup(prompt)
            }
            TaskMode::General | TaskMode::Creative | TaskMode::Medical | TaskMode::Tutor => {
                crate::tools::need::has_explicit_local_workspace_cues(prompt)
                    || crate::tools::need::is_anaphoric_followup(prompt)
            }
        };
        if keep_sticky {
            let raw = self.raw_history.read();
            if crate::tools::need::workspace_context_in(&raw) {
                return ToolNeed::Workspace;
            }
        }

        // 7. Mode-aware classification across Ask / Plan / Build.
        crate::tools::need::classify_tool_need_for_mode(target_mode, prompt)
    }

    #[cfg(test)]
    pub(crate) fn should_supply_tools(&self, prompt: &str, options: &SendMessageOptions) -> bool {
        self.tool_need_for_turn(prompt, options) != crate::tools::need::ToolNeed::Knowledge
    }
}

impl ChatEngine {

    // ── Main entry (port of sendMessage) ─────────────

    pub async fn send_message(self: &Arc<Self>, content: String, options: SendMessageOptions) {
        if let Err(err) = self.send_message_inner(content, options).await {
            self.handle_turn_error(anyhow!("{err}")).await;
        }
        // Stop hooks observe every finalized turn (success or error path).
        // Observe-only by design: a block here cannot un-finalize a turn
        // that already committed; reasons are logged by the hook runner.
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let settings = crate::services::settings::load_effective(&cwd);
        if !settings.hooks.stop.is_empty() {
            let payload = crate::services::hooks::stop_payload(
                &cwd,
                &self.session_id_snapshot(),
            );
            let _ = crate::services::hooks::run_hooks(
                &settings.hooks.stop,
                crate::services::hooks::HookEvent::Stop,
                &payload,
                &cwd,
            )
            .await;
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

        // ── Tool-need decision ──
        // Whether (and which) tool declarations the model sees this turn. Decided
        // BEFORE `auto_compact_if_needed` can roll the session so the
        // workspace-stickiness scan sees the true pre-turn history: Workspace
        // turns keep the full surface, Compute turns get verification-only
        // code/calc tools, and cue-free Knowledge turns receive zero tools.
        let tool_need = self.tool_need_for_turn(&content, &options);
        let supply_tools = tool_need != crate::tools::need::ToolNeed::Knowledge;
        let verify_via_code = tool_need == crate::tools::need::ToolNeed::Compute
            || crate::tools::need::has_compute_cues(&content);

        // ── Lifecycle hooks: SessionStart (first turn of a session,
        // awaited so its context lands in-turn) + UserPromptSubmit
        // (may block the prompt or inject context). Fail-open on errors.
        let hook_cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let studio_settings = crate::services::settings::load_effective(&hook_cwd);
        let mut hook_context = String::new();
        if !*self.session_start_fired.read() {
            *self.session_start_fired.write() = true;
            if !studio_settings.hooks.session_start.is_empty() {
                let source = if self.raw_history.read().is_empty() {
                    "startup"
                } else {
                    "resume"
                };
                let payload = crate::services::hooks::session_payload(
                    crate::services::hooks::HookEvent::SessionStart,
                    &hook_cwd,
                    &self.session_id_snapshot(),
                    source,
                );
                let outcome = crate::services::hooks::run_hooks(
                    &studio_settings.hooks.session_start,
                    crate::services::hooks::HookEvent::SessionStart,
                    &payload,
                    &hook_cwd,
                )
                .await;
                if !outcome.additional_context.is_empty() {
                    hook_context.push_str(&outcome.additional_context);
                }
            }
        }
        if !studio_settings.hooks.user_prompt_submit.is_empty() {
            let payload = crate::services::hooks::prompt_payload(
                &hook_cwd,
                &self.session_id_snapshot(),
                &content,
            );
            let outcome = crate::services::hooks::run_hooks(
                &studio_settings.hooks.user_prompt_submit,
                crate::services::hooks::HookEvent::UserPromptSubmit,
                &payload,
                &hook_cwd,
            )
            .await;
            if outcome.is_blocked() {
                let reason = if outcome.reason.is_empty() {
                    "blocked by a UserPromptSubmit hook".to_string()
                } else {
                    outcome.reason.clone()
                };
                self.commit_items(vec![
                    HistoryItem::Message(Message::new(Role::User, content)),
                    HistoryItem::Message(Message::new(
                        Role::System,
                        format!("**Error:** Prompt blocked — {reason}"),
                    )),
                ]);
                let _ = self.events.send(ChatEvent::TurnFinished);
                return Ok(());
            }
            if !outcome.additional_context.is_empty() {
                if !hook_context.is_empty() {
                    hook_context.push('\n');
                }
                hook_context.push_str(&outcome.additional_context);
            }
        }

        // ── Esc-to-stop token: refreshed synchronously at busy-claim time
        // (`AppState::try_claim_busy`), so a cancel landing between the claim
        // and this point still stops THIS turn. Auto-compaction below is
        // interruptible by the same token. ──
        let cancel = self.turn_cancel.lock().clone();

        // ── Auto-compaction at the 85% line, then a fresh-session roll
        // with the handoff carried over — the turn itself runs on an empty
        // transcript (SOTA behavior — long sessions restart clean instead
        // of silently degrading) ──
        self.auto_compact_if_needed().await;
        if cancel.is_cancelled() {
            // Esc during (or just before) compaction: stop the turn before
            // the model round launches — the stop the user asked for must
            // actually stop, not run anyway.
            let _ = self.events.send(ChatEvent::Thinking(false));
            let _ = self.events.send(ChatEvent::TurnFinished);
            return Ok(());
        }

        // ── Determine active model/mode for this turn ──
        let target_model = options.model_id.unwrap_or_else(|| *self.model.read());
        let target_mode = options.mode.unwrap_or_else(|| *self.mode.read());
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
        let mut forced_contracts: Vec<&str> = Vec::new();
        let router_directive = if content.starts_with("[Router: Interactive Chart]") {
            forced_contracts.push("chart");
            Some("[Router: Interactive Chart] — Prefer `data_visualize` (or validated ```chart / ```kpi / ```finance / ```mermaid fences) with accurate series data and include the validated fenced block in your final markdown response.")
        } else if content.starts_with("[Router: Codex Canvas]") {
            forced_contracts.push("codex");
            Some("[Router: Codex Canvas] — Deliver one complete, self-contained responsive HTML document in ONE code fence. Choose a distinctive visual direction that fits the subject, use a clear type hierarchy and accessible contrast, make interactions work, and avoid generic dashboard layouts.")
        } else if content.starts_with("[Router: Deep Reasoning]") {
            Some("[Router: Deep Reasoning] — Reason carefully from first principles before answering or committing to edits.")
        } else if content.starts_with("[Router: Fast Response]") || content.starts_with("[Router: Fast Path]") {
            Some("[Router: Fast Response] — Answer concisely and directly without redundant ceremony.")
        } else {
            None
        };
        let render_contracts =
            crate::render::turn_contracts(target_mode, &content, &forced_contracts);

        let mut effective_prompt = options
            .prompt_for_model
            .clone()
            .unwrap_or_else(|| content.to_string());
        if should_bridge {
            // Borrow the history behind the read lock instead of deep-cloning
            // every message: the bridge only reads, and on long sessions the
            // clone cost dwarfs the recap it builds.
            let raw_history = self.raw_history.read();
            if !raw_history.is_empty() {
                effective_prompt =
                    crate::utils::context_bridge::compose_prompt_with_previous_context(
                        &effective_prompt,
                        &raw_history,
                        &crate::utils::context_bridge::ContextBridgeOptions {
                            from_model: change.from_model,
                            to_model: target_model,
                            from_mode: change.from_mode,
                            to_mode: target_mode,
                        },
                    );
                *self.change_info.write() = ChangeInfo::default(); // consumed
            }
        }

        // Hook-injected context (SessionStart / UserPromptSubmit) leads the
        // model-facing prompt; the visible content stays verbatim.
        if !hook_context.is_empty() {
            effective_prompt = format!("{hook_context}\n\n{effective_prompt}");
        }

        // ── Commit user message to permanent history ──
        let mut user_msg = Message::new(Role::User, content);
        user_msg.attachments = options.attachments.clone();
        user_msg.model_prompt =
            (effective_prompt != user_msg.content).then(|| effective_prompt.to_string());
        self.commit(user_msg.clone());

        // Smart title from the first user prompt.
        if self.session_title.read().as_str() == "New Session" {
            *self.session_title.write() = smart_title_from(&user_msg.content);
        }
        let turn_started_epoch = now_ms();
        self.persist(target_model, target_mode);
        // A fresh turn owns the live zone; nothing from a previous turn may
        // leak into the reconnect snapshot.
        self.reset_live_turn();

        let _ = self.events.send(ChatEvent::Thinking(true));
        let turn_started = std::time::Instant::now();

        // ── GenerateRequest (port of TS createChat config) ──
        // Project memory (`NEXUS.md` and friends) rides on every turn's
        // system prompt so repo conventions survive session boundaries.
        let cwd_path = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let base_system = get_system_prompt(
            target_mode,
            &EnvironmentContext {
                cwd: cwd_path.to_string_lossy().into_owned(),
                platform: std::env::consts::OS.into(),
                date: chrono::Utc::now().format("%Y-%m-%d").to_string(),
            },
        );
        // A cold memory-cache lookup walks parent directories and reads a
        // file. Run that small but synchronous filesystem path outside the
        // async executor so the streamed chat and web SSE tasks keep running.
        let memory = tokio::task::spawn_blocking({
            let cwd = cwd_path.clone();
            move || crate::services::project_context::load(&cwd)
        })
        .await
        .unwrap_or(None);
        // Suffix sections are generated into locals first so the ~87 KB base
        // prompt grows exactly once (one reserve, no `format!` re-copy of the
        // whole base, no doubling reallocations as sections append). Output
        // text and section order are unchanged.
        let memory_section = memory
            .as_ref()
            .map(|ctx| crate::services::project_context::system_prompt_section(ctx));
        // Compacted-session summary (from `/compact` / auto-compaction)
        // rides on the system prompt — never pruned by the history builder.
        let compact_section = self
            .compact_summary
            .read()
            .clone()
            .map(|summary| compact_summary_section(&summary));
        // `/plan` turns switch to the read-only planning doctrine.
        let plan_section = options
            .plan_objective
            .is_some()
            .then_some(crate::config::modes::PLAN_MODE);
        let turn_context_section = options
            .turn_context
            .as_deref()
            .filter(|context| !context.trim().is_empty());
        let fingerprint = if tool_need == crate::tools::need::ToolNeed::Workspace {
            Some(crate::services::fingerprint::detect_cached(&cwd_path).await)
        } else {
            None
        };
        let runtime_todos = self.todos.read().clone();
        let runtime_pending_plan = self.pending_plan.read().clone();
        let runtime_procs = crate::services::background_process::PROCESS_MANAGER.list();
        let verify_code_edits = tool_need == crate::tools::need::ToolNeed::Workspace
            && options.plan_objective.is_none()
            && matches!(target_mode, TaskMode::Code | TaskMode::Debug);
        let mut studio_runtime = build_studio_runtime_context(
            fingerprint.as_ref(),
            &runtime_todos,
            runtime_pending_plan.as_ref(),
            options.plan_objective.is_some(),
            &runtime_procs,
            target_mode,
            router_directive,
            &render_contracts,
            verify_via_code,
            verify_code_edits,
        );
        if let Some(mode_guidance) = build_mode_behavior_guidance(
            target_mode,
            tool_need,
            &options,
            &user_msg.content,
        ) {
            if !studio_runtime.is_empty() {
                studio_runtime.push_str("\n\n");
            }
            studio_runtime.push_str(mode_guidance);
        }
        // Skills + custom-subagent index: names/descriptions only (bodies
        // load on demand via the `skill` tool / `task(agent=…)`), so this
        // stays a few lines when the workspace defines any.
        {
            let mut studio_index = crate::services::skills::runtime_index(&cwd_path);
            let agents_index = crate::services::agents::runtime_index(&cwd_path);
            if !agents_index.is_empty() {
                if !studio_index.is_empty() {
                    studio_index.push_str("\n\n");
                }
                studio_index.push_str(&agents_index);
            }
            if !studio_index.is_empty() {
                if !studio_runtime.is_empty() {
                    studio_runtime.push_str("\n\n");
                }
                studio_runtime.push_str(&studio_index);
            }
        }
        // Assemble in the original section order with a single exact reserve.
        let mut system_instruction = base_system;
        let suffix_len = memory_section.as_ref().map_or(0, |s| s.len() + 2)
            + compact_section.as_ref().map_or(0, |s| s.len() + 2)
            + plan_section.map_or(0, |s| s.len() + 2)
            + turn_context_section.map_or(0, |s| s.len() + 2)
            + if studio_runtime.is_empty() {
                0
            } else {
                studio_runtime.len() + 2
            };
        system_instruction.reserve(suffix_len);
        if let Some(section) = &memory_section {
            system_instruction.push_str("\n\n");
            system_instruction.push_str(section);
        }
        if let Some(section) = &compact_section {
            system_instruction.push_str("\n\n");
            system_instruction.push_str(section);
        }
        if let Some(section) = plan_section {
            system_instruction.push_str("\n\n");
            system_instruction.push_str(section);
        }
        if let Some(section) = turn_context_section {
            system_instruction.push_str("\n\n");
            system_instruction.push_str(section);
        }
        if !studio_runtime.is_empty() {
            system_instruction.push_str("\n\n");
            system_instruction.push_str(&studio_runtime);
        }

        // Knowledge turns ship zero tool declarations — the model cannot
        // call what it was not offered, and we stop paying the schema
        // tokens on every trivia turn. Compute turns ship verification-only
        // tools (`run_code`, `calc_eval`, ...). Workspace turns keep the full
        // surface. (`tool_need` was decided once at the top, before
        // auto-compaction could roll the session.)
        let tools = match tool_need {
            crate::tools::need::ToolNeed::Workspace => {
                let mut decls =
                    crate::tools::definitions::tool_declarations_for_chat(target_mode);
                // MCP servers configured in settings join the turn surface
                // (lazy connect; failures omit that server's tools only).
                if !studio_settings.mcp_servers.is_empty() {
                    decls.extend(crate::services::mcp::ensure_connected(&cwd_path).await);
                }
                decls
            }
            crate::tools::need::ToolNeed::Compute => {
                crate::tools::definitions::tool_declarations_for_compute(target_mode)
            }
            crate::tools::need::ToolNeed::Knowledge => Vec::new(),
        };
        let mode_temp = get_mode_config(target_mode).temperature;
        let temperature =
            crate::config::gemini::optimal_temperature(target_model, target_mode, mode_temp);
        let thinking = crate::config::gemini::thinking_config_for_turn(
            target_model,
            target_mode,
            &user_msg.content,
            supply_tools,
            options.plan_objective.is_some(),
        );
        let req = GenerateRequest {
            model: target_model,
            system_instruction,
            tools,
            temperature: Some(temperature),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
            thinking: Some(thinking),
        };

        // ── Validated alternating contents (excludes the just-pushed user
        // message — mirrors TS buildGeminiHistory(raw.slice(0, -1))) ──
        // Trailing-user pruning is disabled here: this path immediately
        // appends the fresh user prompt, so carrier turns right before it
        // (compaction markers, `!` shell results) must survive.
        // Borrow the history behind the read lock: `build_gemini_history_opts`
        // only reads, and it produces fresh owned `Content`s — no need to
        // deep-clone the whole transcript first (the clone grew linearly
        // with session length on every turn). The lock is held only for
        // this synchronous build; writers wait, exactly as they waited for
        // the lock during the old clone.
        // (Scoped block: the guard must not be live across the `.await`s
        // below — an explicit `drop()` does not shrink the generator.)
        let mut conversation = {
            let raw = self.raw_history.read();
            // Distilled window: only the recent slice rides verbatim; older
            // turns are carried by the rolling digest on the system prompt.
            let window_start = self
                .model_window_start(&raw)
                .min(raw.len().saturating_sub(1));
            build_gemini_history_opts(&raw[window_start..raw.len() - 1], true)
        };
        append_user_turn_merged(&mut conversation, &effective_prompt);

        let client = self.client_for_key(&api_key);

        // ── First streamed round (with transient retry) ──
        let RoundReport {
            mut round,
            thinking_ms: first_thinking_ms,
        } = self
            .stream_round_with_retry(&client, &req, &conversation)
            .await?;
        conversation.push(round.to_model_content());

        // Token accounting only resets on real usage data — a cancelled turn
        // (no usage chunk streamed) keeps the previous count.
        let mut context_tokens =
            round_total_tokens_opt(&round).unwrap_or_else(|| *self.token_count.read());

        // ── Multi-round tool loop for the draft (port of executeToolCalls) ──
        let env = ToolLoopEnv {
            tool_ctx: crate::types::ToolContext {
                cwd: cwd_path,
                prompt: self.gate.clone(),
                questions: Some(self.question_gate.clone()),
                cancel: Some(cancel.clone()),
            },
            cancel: cancel.clone(),
        };
        let (draft_extra, draft_tokens, loop_thinking_ms) = self
            .continue_with_tools(&client, &req, &mut conversation, &mut round, &env)
            .await?;
        if let Some(t) = draft_tokens {
            context_tokens = t;
        }
        let combined_thinking_ms = match (first_thinking_ms, loop_thinking_ms) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        };

        // Draft chat canvas (TS finalize rule): with tool rounds, the
        // committed draft starts at the first post-tool round (round-1
        // chatter was streamed but never committed); without, the streamed
        // draft text itself.
        let draft_canvas: String = if draft_extra.is_empty() {
            round.text.clone()
        } else {
            draft_extra.concat()
        };
        let sanitized_draft = crate::utils::model_text::sanitize_model_text(&draft_canvas).into_owned();

        // ── Draft assistant bubble (also the Esc-to-stop path: whatever
        // streamed before the interrupt is committed verbatim) ──
        let identity = TurnIdentity {
            epoch: turn_started_epoch,
            model: target_model,
            mode: target_mode,
        };
        if sanitized_draft.is_empty() && cancel.is_cancelled() {
            // Interrupted before any output: a short stop marker instead of
            // an empty bubble.
            self.add_system_message("⏹ Response stopped.");
        } else {
            self.commit_assistant_bubble(
                &draft_canvas,
                &identity,
                turn_started,
                combined_thinking_ms,
                self.live_tools.read().clone(),
                true,
            );
        }

        // ── End-of-turn housekeeping ──
        let _ = self.events.send(ChatEvent::Thinking(false));
        if !self.live_tools.read().is_empty() {
            let _ = self
                .events
                .send(ChatEvent::ToolCallsUpdated(Arc::new(Vec::new())));
        }
        self.reset_live_turn();
        *self.token_count.write() = context_tokens;
        let _ = self.events.send(ChatEvent::TokensUpdated(context_tokens));
        // One-shot 80% hint: amber status rail + a `/compact` suggestion.
        if !*self.compact_warned.read()
            && context_tokens > 0
            && context_tokens as f64 >= CONTEXT_WINDOW_TOKENS as f64 * CONTEXT_WARN_RATIO
            && !self.should_auto_compact()
        {
            *self.compact_warned.write() = true;
            self.add_system_message(format!(
                "⚠️ **Context is {}% full** ({} / 1M tokens). Run `/compact` to summarize the conversation and free space — compaction also runs automatically at {}%.",
                context_usage_pct(context_tokens),
                crate::utils::text::format_tokens(context_tokens),
                (AUTO_COMPACT_RATIO * 100.0) as u32,
            ));
        }
        // ── Auto context distillation (every few completed turns) ──
        // Skipped on plan-internal turns (`/plan` research + `/go` task
        // rounds) and cancelled turns — the cadence resets instead.
        let distill_allowed = !options.plan_objective.is_some()
            && !cancel.is_cancelled()
            && !*self.plan_running.read();
        self.maybe_run_distill(distill_allowed, &cancel).await;

        self.persist(target_model, target_mode);
        let _ = self.events.send(ChatEvent::TurnFinished);
        // `/plan` turns: capture the final answer as the pending plan and
        // invite approval. Emitted AFTER `TurnFinished` so the app opens the
        // approval picker while idle (never over a working spinner).
        if let Some(objective) = options.plan_objective
            && !cancel.is_cancelled()
            && !sanitized_draft.is_empty()
        {
            self.record_plan(objective, sanitized_draft);
        }
        Ok(())
    }

    /// One tool call: status transitions, gating, execution, write-back into
    /// the engine's live tool list, broadcasting snapshots to the UI. `gated`
    /// is the permission request resolved ONCE at batch-partition time (the
    /// engine's `find_permission_request` is pure on `(tool, args)` —
    /// re-deriving it per call site was throwing away the parse work).
    async fn run_tool_entry(
        engine: Arc<ChatEngine>,
        ctx: crate::types::ToolContext,
        idx: usize,
        entry: ToolCallEntry,
        gated: Option<PermissionRequest>,
    ) {
        // Esc before this call could start: never park a prompt or touch the
        // filesystem — report the slot as stopped and let the turn unwind.
        if engine.turn_cancelled() {
            let snapshot = {
                let mut slots = engine.live_tools.write();
                if let Some(slot) = slots.get_mut(idx) {
                    slot.status = ToolStatus::Error;
                    slot.error = Some("Stopped by user before execution.".to_string());
                    slot.duration_ms = Some(0);
                }
                Arc::new(slots.clone())
            };
            let _ = engine.events.send(ChatEvent::ToolCallsUpdated(snapshot));
            return;
        }
        let needs_prompt = gated.as_ref().is_some_and(|r| {
            engine.needs_permission(r)
                && !crate::tools::executor::permission_service().has_grant(&r.tool, &r.target)
        });

        {
            let mut slots = engine.live_tools.write();
            let slot = &mut slots[idx];
            slot.status = if needs_prompt {
                ToolStatus::Awaiting
            } else {
                ToolStatus::Running
            };
            slot.started_at = Some(now_ms());
            let snapshot = Arc::new(slots.clone());
            drop(slots);
            let _ = engine.events.send(ChatEvent::ToolCallsUpdated(snapshot));
        }

        // Enforce Architect Mode read-only gate
        if *engine.mode.read() == crate::types::TaskMode::Architect
            && matches!(entry.name.as_str(), "write_file" | "edit_file")
        {
            let mut slots = engine.live_tools.write();
            let slot = &mut slots[idx];
            slot.status = ToolStatus::Error;
            slot.error = Some("Mutating tools are blocked in Architect mode. Architect mode is strictly read-only for system architecture exploration and planning. Switch to Code mode or run an approved execution plan to apply changes.".to_string());
            slot.duration_ms = Some(0);
            let snapshot = Arc::new(slots.clone());
            drop(slots);
            let _ = engine.events.send(ChatEvent::ToolCallsUpdated(snapshot));
            return;
        }

        // Checkpoint (SOTA `/undo`): snapshot the target before every gated
        // file mutation. Best-effort — a snapshot failure never blocks the
        // tool. The permission service resolves the exact absolute target.
        if matches!(entry.name.as_str(), "write_file" | "edit_file")
            && let Some(req) = gated
        {
            let session = engine.session_id.read().clone();
            let target = req.target;
            let tool = entry.name.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::services::checkpoints::snapshot_file(
                    std::path::Path::new(&target),
                    &tool,
                    &session,
                )
            })
            .await;
        }

        let started = std::time::Instant::now();
        let result = execute_tool(
            &crate::types::ToolCall {
                name: entry.name.clone(),
                args: entry.args.clone(),
            },
            &ctx,
        )
        .await;

        // Project memory hygiene: a successful write to NEXUS.md invalidates
        // the cached context so the next turn picks up the new content.
        if result.success
            && entry.name == "write_file"
            && entry
                .args
                .get("path")
                .and_then(|p| p.as_str())
                .is_some_and(|p| {
                    std::path::Path::new(p)
                        .file_name()
                        .is_some_and(|f| f == crate::services::project_context::CONTEXT_FILE_NAME)
                })
        {
            crate::services::project_context::invalidate(&ctx.cwd);
        }

        {
            let mut slots = engine.live_tools.write();
            let slot = &mut slots[idx];
            slot.status = if result.success {
                ToolStatus::Done
            } else {
                ToolStatus::Error
            };
            slot.output = result.output;
            slot.error = result.error;
            slot.duration_ms = Some(started.elapsed().as_millis() as u64);
            let snapshot = Arc::new(slots.clone());
            drop(slots);
            let _ = engine.events.send(ChatEvent::ToolCallsUpdated(snapshot));
        }
    }

    /// Build + commit one assistant bubble of the active turn (the draft
    /// answer or a self-review pass). Returns `true` when a message was
    /// committed. Empty text suppresses the commit unless `allow_empty`
    /// (draft parity: the TS finalize path landed empty tool-only bubbles).
    fn commit_assistant_bubble(
        &self,
        text: &str,
        identity: &TurnIdentity,
        started: std::time::Instant,
        thinking_ms: Option<i64>,
        tool_calls: Vec<ToolCallEntry>,
        allow_empty: bool,
    ) -> bool {
        let sanitized = crate::utils::model_text::sanitize_model_text(text).into_owned();
        if sanitized.is_empty() && !allow_empty {
            return false;
        }
        let mut message = Message::new(Role::Assistant, sanitized);
        message.turn_started_at = Some(identity.epoch);
        message.thinking_ms = thinking_ms;
        let thought = self.live_thought.read().clone();
        if !thought.trim().is_empty() {
            message.thought = Some(thought);
        }
        message.total_ms = Some(started.elapsed().as_millis() as i64);
        message.model_id = Some(identity.model.as_str().into());
        message.mode_id = Some(identity.mode.as_str().into());
        if !tool_calls.is_empty() {
            message.tool_calls = tool_calls;
        }
        // Run structural validation on committed visual fences for render telemetry.
        for outcome in crate::render::validate_message(&message.content) {
            crate::render::record_render_event(&crate::render::RenderTelemetryEvent {
                provider: "gemini".to_string(),
                model: identity.model.as_str().to_string(),
                kind: outcome.kind.to_string(),
                outcome: crate::render::RenderOutcome::from_validator_code(outcome.outcome),
                ms: 0,
            });
        }
        self.commit(message);
        true
    }

    /// The multi-round tool loop (port of TS `executeToolCalls`), extracted
    /// so the agent cycle stays in one place. Preconditions: `conversation`
    /// already ends with the model turn carrying `round`'s parts, and
    /// `round` may hold function calls. Executes pending calls (ungated
    /// read-only batches concurrently, gated sequential), feeds the
    /// function responses back, and streams follow-up rounds until the
    /// model stops calling tools or Esc interrupts. Returns the follow-up
    /// rounds' texts (chat canvas) and the last non-zero token count
    /// observed.
    async fn continue_with_tools(
        self: &Arc<Self>,
        client: &GeminiClient,
        req: &GenerateRequest,
        conversation: &mut Vec<Content>,
        round: &mut GenerateRound,
        env: &ToolLoopEnv,
    ) -> Result<(Vec<String>, Option<i64>, Option<i64>)> {
        let tool_ctx = env.tool_ctx.clone();
        let cancel = env.cancel.clone();
        let mut extra_texts: Vec<String> = Vec::new();
        let mut tokens: Option<i64> = None;
        let mut extra_thinking_ms: Option<i64> = None;
        let mut fcs = std::mem::take(&mut round.function_calls);
        if fcs.is_empty() {
            return Ok((extra_texts, tokens, extra_thinking_ms));
        }

        let mut iteration = 0usize;

        // Esc-to-stop: `!cancel.is_cancelled()` — once the interrupt
        // lands, no further model rounds start and the caller finalizes
        // with what streamed so far.
        while !fcs.is_empty() && iteration < TOOL_LOOP_MAX_ITERATIONS && !cancel.is_cancelled() {
            iteration += 1;
            let base = self.live_tools.read().len();

            // Register the batch in the model's original call order.
            let mut batch: Vec<(usize, ToolCallEntry)> = Vec::with_capacity(fcs.len());
            for fc in fcs.drain(..) {
                let entry = ToolCallEntry::call(&fc.name, fc.args);
                let idx = {
                    let mut slots = self.live_tools.write();
                    let idx = slots.len();
                    slots.push(entry.clone());
                    idx
                };
                batch.push((idx, entry));
            }
            let snapshot: std::sync::Arc<Vec<ToolCallEntry>> =
                Arc::new(self.live_tools.read().clone());
            let _ = self.events.send(ChatEvent::ToolCallsUpdated(snapshot));

            // Partition: ungated read-only calls run concurrently; gated
            // calls sequential (single-slot permission prompt). The
            // permission request is resolved once here and handed to
            // `run_tool_entry` (derive-once instead of three reads).
            let mut parallel: Vec<(usize, ToolCallEntry, Option<PermissionRequest>)> = Vec::new();
            let mut gated_queue: Vec<(usize, ToolCallEntry, Option<PermissionRequest>)> =
                Vec::new();
            for (idx, entry) in batch {
                let req = self
                    .permission
                    .find_permission_request(&entry.name, &entry.args);
                if req.is_some() {
                    gated_queue.push((idx, entry, req));
                } else {
                    parallel.push((idx, entry, req));
                }
            }

            if parallel.len() > 1 {
                // Independent read-only calls execute concurrently — the
                // biggest latency win on multi-tool agentic turns.
                let futs = parallel.into_iter().map(|(idx, entry, req)| {
                    Self::run_tool_entry(
                        self.clone(),
                        tool_ctx.clone(),
                        idx,
                        entry,
                        req,
                    )
                });
                futures_util::future::join_all(futs).await;
            } else {
                for (idx, entry, req) in parallel {
                    Self::run_tool_entry(
                        self.clone(),
                        tool_ctx.clone(),
                        idx,
                        entry,
                        req,
                    )
                    .await;
                }
            }
            for (idx, entry, req) in gated_queue {
                Self::run_tool_entry(
                    self.clone(),
                    tool_ctx.clone(),
                    idx,
                    entry,
                    req,
                )
                .await;
            }

            // ── `think_again` budget (model-decided rethink): each grant
            // costs one extra agent round; past `RETHINK_MAX_ROUNDS` the
            // ack flips to a finalize directive so the loop cannot run
            // away. Slot output is rewritten so the UI row and the
            // function response stay in agreement.
            let mut grants = {
                let r = self.live_tools.read();
                r[..base].iter().filter(|e| e.name == "think_again").count()
            };
            {
                let mut w = self.live_tools.write();
                for e in w[base..].iter_mut() {
                    if e.name != "think_again" {
                        continue;
                    }
                    grants += 1;
                    let reason = e
                        .args
                        .get("reason")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    e.output = Some(rethink_response(grants, reason));
                }
            }

            // ── `todo_write` interception: settled calls mirror into the
            // harness todo state and broadcast the checklist. The executor
            // has already validated the shape (its ack/error is what the
            // model sees); failures here are silently ignored — the model
            // received the validation error instead.
            {
                let snapshot = self.live_tools.read().clone();
                for e in snapshot.iter().skip(base) {
                    if e.name != "todo_write" || e.status != ToolStatus::Done {
                        continue;
                    }
                    if let Ok(list) = crate::services::todo::parse_todo_args(&e.args) {
                        self.update_todo_state(list);
                    }
                }
            }

            // Function-response turn in the original call order.
            let snapshot = self.live_tools.read().clone();
            let responses: Vec<(String, serde_json::Value)> = snapshot
                .iter()
                .skip(base)
                .map(|e| (e.name.clone(), model_output_value(e)))
                .collect();
            let mut fn_turn = Content::function_responses(responses);
            let at_iteration_cap = iteration >= TOOL_LOOP_MAX_ITERATIONS && !req.tools.is_empty();
            if at_iteration_cap {
                append_iteration_cap_notice(&mut fn_turn);
            }
            conversation.push(fn_turn);

            // Esc-to-stop: skip the next model round once the interrupt
            // landed (tool results stay in the history builder's shape —
            // the conversation vector is dropped at finalize).
            if cancel.is_cancelled() {
                break;
            }

            // Next model round with the tool results fed back. When hitting the
            // iteration cap, disable further function calling (`mode: "NONE"`)
            // while retaining `tools` declarations for valid conversation history.
            let rep = if at_iteration_cap {
                self.stream_round_retry_inner(client, req, conversation, false)
                    .await?
            } else {
                self.stream_round_with_retry(client, req, conversation)
                    .await?
            };
            if let Some(t) = round_total_tokens_opt(&rep.round) {
                tokens = Some(t);
            }
            if let Some(ms) = rep.thinking_ms {
                extra_thinking_ms = Some(extra_thinking_ms.unwrap_or(0) + ms);
            }
            extra_texts.push(rep.round.text.clone());
            conversation.push(rep.round.to_model_content());
            fcs = rep.round.function_calls;
        }
        Ok((extra_texts, tokens, extra_thinking_ms))
    }

    /// Streams one round; forwards chunks to the UI. Answer text flips the
    /// thinking flag off at the FIRST text token; reasoning summaries stream
    /// as `ThoughtDelta` and measure the *actual* thinking phase (first
    /// thought → first text token — not the turn-start timer, which mostly
    /// measures network + queueing). Bound to the engine's per-turn token so
    /// an Esc interrupt reaches the SSE stream (client returns the partial
    /// round; caller sees the cancel).
    async fn stream_round_inner(
        &self,
        client: &GeminiClient,
        req: &GenerateRequest,
        contents: &[Content],
        allow_tool_calls: bool,
    ) -> Result<RoundReport> {
        let cancel = self.turn_cancel.lock().clone();
        let events = self.events.clone();
        let first_text: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
        let first_thought: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
        let started = std::time::Instant::now();
        let text_ref = first_text.clone();
        let thought_ref = first_thought.clone();
        let cancel_cb = cancel.clone();
        let mut on_chunk = move |chunk: StreamChunk| {
            if cancel_cb.is_cancelled() {
                return;
            }
            match chunk {
                StreamChunk::Thought(s) => {
                    let mut t = thought_ref.lock();
                    if t.is_none() {
                        *t = Some(std::time::Instant::now());
                    }
                    drop(t);
                    self.append_live_thought(s);
                    let _ = events.send(ChatEvent::ThoughtDelta(s.to_string()));
                }
                StreamChunk::Text(s) => {
                    let mut f = text_ref.lock();
                    let is_first = f.is_none();
                    if is_first {
                        *f = Some(std::time::Instant::now());
                    }
                    drop(f);
                    if is_first {
                        // First answer token: the thinking phase is over.
                        let _ = events.send(ChatEvent::Thinking(false));
                    }
                    // Mirror the stream into the reconnect snapshot before
                    // handing the delta to the (lossy) presentation queue.
                    self.append_live_delta(s);
                    let _ = events.send(ChatEvent::StreamDelta(s.to_string()));
                }
            }
        };
        let round = if allow_tool_calls {
            client
                .stream_generate(req, contents, &cancel, &mut on_chunk)
                .await?
        } else {
            client
                .stream_generate_text_only(req, contents, &cancel, &mut on_chunk)
                .await?
        };
        let ended = std::time::Instant::now();
        let thinking_ms = match (&*first_thought.lock(), &*first_text.lock()) {
            // Real thinking phase: first reasoning byte → first answer token.
            // (`duration_since` saturates to zero if the instants are out of
            // order — thoughts cannot legitimately trail the first answer.)
            (Some(t), Some(x)) => Some(x.duration_since(*t).as_millis() as i64),
            // Round ended in tool calls only: thinking ran until the round did.
            (Some(t), None) => Some(ended.duration_since(*t).as_millis() as i64),
            // No reasoning summaries streamed → nothing measured as thinking
            // (first-token latency would only echo the network, not thought).
            _ => {
                let _ = started;
                None
            }
        };
        Ok(RoundReport { round, thinking_ms })
    }

    /// stream_round with the TS transient 503/429 retry (max 3 attempts).
    async fn stream_round_with_retry(
        &self,
        client: &GeminiClient,
        req: &GenerateRequest,
        contents: &[Content],
    ) -> Result<RoundReport> {
        self.stream_round_retry_inner(client, req, contents, true)
            .await
    }

    async fn stream_round_retry_inner(
        &self,
        client: &GeminiClient,
        req: &GenerateRequest,
        contents: &[Content],
        allow_tool_calls: bool,
    ) -> Result<RoundReport> {
        let mut attempt = 0usize;
        let mut fallback_req: Option<GenerateRequest> = None;
        loop {
            // A queued interrupt never waits out a retry backoff.
            if self.turn_cancelled() {
                return Ok(RoundReport {
                    round: GenerateRound::default(),
                    thinking_ms: None,
                });
            }
            attempt += 1;
            let active_req = fallback_req.as_ref().unwrap_or(req);
            let draft_len_before = self.live_draft.read().len();
            match self
                .stream_round_inner(client, active_req, contents, allow_tool_calls)
                .await
            {
                Ok(mut r) => {
                    let no_text_emitted = self.live_draft.read().len() == draft_len_before;
                    let empty_malformed = r.round.text.is_empty()
                        && r.round.function_calls.is_empty()
                        && r.round.finish_reason.as_deref() == Some("MALFORMED_FUNCTION_CALL");
                    let empty_stop = attempt == 1
                        && no_text_emitted
                        && r.round.text.is_empty()
                        && r.round.function_calls.is_empty()
                        && r.round.finish_reason.as_deref() == Some("STOP");
                    if (empty_malformed || empty_stop)
                        && !self.turn_cancelled()
                        && attempt <= TRANSIENT_RETRY_ATTEMPTS
                    {
                        let cancel = self.turn_cancel.lock().clone();
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                return Ok(RoundReport {
                                    round: GenerateRound::default(),
                                    thinking_ms: None,
                                });
                            }
                            _ = tokio::time::sleep(std::time::Duration::from_millis(400)) => {}
                        }
                        continue;
                    }
                    if r.round.text.is_empty()
                        && r.round.function_calls.is_empty()
                        && let Some(reason) = r.round.finish_reason.as_deref()
                        && !matches!(reason, "STOP" | "MAX_TOKENS")
                    {
                        r.round.text = format!(
                            "⚠️ Response stopped early (`finishReason: {reason}`)."
                        );
                    }
                    return Ok(r);
                }
                Err(e) => {
                    let msg = format!("{e:#}");
                    if active_req.thinking.is_some()
                        && crate::config::gemini::is_thinking_config_unsupported_error(&msg)
                    {
                        let mut stripped = active_req.clone();
                        stripped.thinking = None;
                        fallback_req = Some(stripped);
                        continue;
                    }
                    let no_text_emitted = self.live_draft.read().len() == draft_len_before;
                    let transient = [
                        "503",
                        "502",
                        "504",
                        "500",
                        "429",
                        "high demand",
                        "Service Unavailable",
                        "RESOURCE_EXHAUSTED",
                        "UNAVAILABLE",
                        "INTERNAL",
                        "DEADLINE_EXCEEDED",
                    ]
                    .iter()
                    .any(|m| msg.contains(m))
                        || (no_text_emitted && msg.contains("Gemini stream error"));
                    if attempt <= TRANSIENT_RETRY_ATTEMPTS && transient {
                        let cancel = self.turn_cancel.lock().clone();
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                return Ok(RoundReport {
                                    round: GenerateRound::default(),
                                    thinking_ms: None,
                                });
                            }
                            _ = tokio::time::sleep(std::time::Duration::from_millis(1000 * attempt as u64)) => {}
                        }
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    async fn handle_turn_error(self: &Arc<Self>, err: anyhow::Error) {
        self.reset_live_turn();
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
/// `Error: …` plus any stderr/stdout diagnostics on failure so the model can
/// inspect Python tracebacks, compiler errors, and failing test output).
fn model_output_value(e: &ToolCallEntry) -> serde_json::Value {
    match e.status {
        ToolStatus::Done => json!({ "output": e.output.clone().unwrap_or_default() }),
        ToolStatus::Error => {
            let err = e.error.as_deref().unwrap_or("unknown error");
            match e.output.as_deref() {
                Some(out) if !out.trim().is_empty() => {
                    json!({ "output": format!("Error: {err}\n\n{out}") })
                }
                _ => json!({ "output": format!("Error: {err}") }),
            }
        }
        _ => json!({ "output": "success" }),
    }
}

struct RoundReport {
    round: GenerateRound,
    thinking_ms: Option<i64>,
}

/// Per-turn assistant-bubble identity (shared by draft/rethink bubbles).
struct TurnIdentity {
    epoch: i64,
    model: GeminiModel,
    mode: TaskMode,
}

/// Shared tool-loop environment: the execution context and the Esc-to-stop
/// token. The call slots live on the engine (`live_tools`) so the reconnect
/// snapshot and the broadcast stream observe the same list.
struct ToolLoopEnv {
    tool_ctx: crate::types::ToolContext,
    cancel: CancellationToken,
}

/// Assemble per-turn dynamic studio guidance for `system_instruction`:
/// detected project tooling, Architect read-only reminder, live UI todos,
/// pending unapproved plan notice, running background processes, cognitive
/// router directive, and on-demand visual contracts.
#[allow(clippy::too_many_arguments)]
fn build_studio_runtime_context(
    fingerprint: Option<&crate::services::fingerprint::ProjectFingerprint>,
    todos: &[TodoItem],
    pending_plan: Option<&PlanProposal>,
    in_plan_turn: bool,
    processes: &[crate::services::background_process::ProcessInfo],
    mode: TaskMode,
    router_directive: Option<&str>,
    render_contracts: &str,
    verify_via_code: bool,
    verify_code_edits: bool,
) -> String {
    let mut blocks: Vec<String> = Vec::new();

    if verify_via_code {
        blocks.push(
            "## Verification Requirement (Math & Logic — Python)\n\
             - This prompt involves calculation, unit conversion, or verifiable logic. Run `run_code` (`language=\"python\"`) — or `calc_eval` for trivial one-line arithmetic — to compute and verify the result BEFORE giving your final answer.\n\
             - Write a self-contained Python script using exact stdlib arithmetic when precision matters (`math`, `fractions.Fraction`, `decimal.Decimal`, `itertools`, `datetime`, `collections`, `statistics`), `assert` key problem constraints/edge cases when appropriate, and `print(...)` clearly labeled checks and final values to `stdout`.\n\
             - Inspect the actual `stdout`/`stderr` returned: if execution fails, fix the Python script and re-run; ground your final answer in the verified output."
                .to_string(),
        );
    }

    if verify_code_edits {
        blocks.push(
            "## Code Generation & Verification Loop\n\
             - Inspect existing symbols, types, callers, and tests before editing; produce complete, runnable code with explicit error handling and zero TODO stubs.\n\
             - After `write_file`/`edit_file`, inspect any `[Automated Post-Edit Verification]` feedback immediately, run targeted tests or checks (`run_command` for project suites; `run_code` for standalone Python logic checks), fix any failures from real diagnostics, and re-verify before finishing."
                .to_string(),
        );
    }

    if let Some(fp) = fingerprint
        && fp.is_known()
    {
        blocks.push(fp.format_prompt_block().trim().to_string());
    }

    if mode == TaskMode::Architect {
        blocks.push(
            "## Mode Constraint (Read-Only)\n\
             - Architect mode disables file mutations (`write_file`, `edit_file`). Use read/search tools to analyze architecture and propose changes without calling mutating file tools."
                .to_string(),
        );
    }

    if !todos.is_empty() {
        let mut s = String::from("## Active Studio Task Checklist\n");
        for item in todos.iter().take(12) {
            let tag = match item.status {
                TodoStatus::Completed => "completed",
                TodoStatus::InProgress => "in_progress",
                TodoStatus::Pending => "pending",
            };
            s.push_str(&format!("- `[{tag}]` {}\n", item.content));
        }
        s.push_str("Keep these tasks synchronized via `todo_write` as work progresses.");
        blocks.push(s);
    }

    if !in_plan_turn
        && let Some(plan) = pending_plan
    {
        blocks.push(format!(
            "## Pending Execution Plan\n\
             A draft plan for **\"{}\"** is currently awaiting user approval in the studio Plan panel. Do not start executing its steps unless the user explicitly instructs you to proceed.",
            plan.objective
        ));
    }

    let running: Vec<_> = processes
        .iter()
        .filter(|p| p.status == crate::services::background_process::ProcessStatus::Running)
        .take(6)
        .collect();
    if !running.is_empty() {
        let mut s = String::from("## Running Background Processes\n");
        for p in running {
            s.push_str(&format!(
                "- id=`{}` pid={} cmd=`{}`\n",
                p.id, p.pid, p.command
            ));
        }
        s.push_str("Inspect output via `manage_process(action=\"logs\", id=...)` or terminate with `manage_process(action=\"stop\", id=...)`.");
        blocks.push(s);
    }

    if let Some(directive) = router_directive {
        blocks.push(format!("## Active Studio Routing\n{directive}"));
    }

    if !render_contracts.trim().is_empty() {
        blocks.push(render_contracts.trim().to_string());
    }

    if blocks.is_empty() {
        String::new()
    } else {
        format!("# Live Studio Runtime Context\n\n{}", blocks.join("\n\n"))
    }
}

/// Provide turn-scoped behavioral differentiation across Ask, Plan, and Build so
/// non-coding planning, general knowledge Q&A, and programming-only builds
/// respond distinctly to the same prompt.
fn build_mode_behavior_guidance(
    mode: TaskMode,
    tool_need: crate::tools::need::ToolNeed,
    options: &SendMessageOptions,
    prompt: &str,
) -> Option<&'static str> {
    if !options.attachments.is_empty()
        || options.plan_objective.is_some()
        || options.prompt_for_model.is_some()
        || prompt.trim_start().starts_with('/')
    {
        return None;
    }

    match mode {
        TaskMode::Code | TaskMode::Debug
            if tool_need != crate::tools::need::ToolNeed::Workspace
                && !crate::tools::need::is_programming_or_workspace_prompt(prompt) =>
        {
            Some(
                "## Mode Boundary (Build — Programming & Coding Only)\n\
                 - Build mode is dedicated strictly to programming, software development, debugging, scripts, and Canvas code deliverables.\n\
                 - This request is outside programming/coding. Do NOT call workspace tools and do NOT answer as a general assistant or travel/house/career planner.\n\
                 - Respond briefly noting that Build is only for programming and coding, suggest switching to **Ask** (general knowledge) or **Plan** (project, tour, house, or career planning), and ask whether they want software or an interactive app built for this topic instead.",
            )
        }
        TaskMode::Architect if tool_need != crate::tools::need::ToolNeed::Workspace => Some(
            "## Mode Focus (Plan — Cross-Domain Planning Turn)\n\
             - This is a non-coding planning turn (project, tour/travel, house, career, or life planning).\n\
             - Deliver a concrete, well-structured domain plan (phases, schedule/itinerary, budget/resources, risks, and immediate next steps) tailored to the prompt — do not inject repository files or code jargon unless asked.\n\
             - If the prompt is purely general factual trivia rather than a plan, answer concisely through a decision lens and mention that **Ask** fits general-knowledge Q&A; if direct code edits are asked, supply a plan first and point to **Build**.",
        ),
        _ => None,
    }
}

/// Append the next user prompt while merging into an immediately preceding
/// `user` turn (e.g. a `!` shell carrier or compaction marker) so the wire
/// `contents` array never contains adjacent same-role entries.
fn append_user_turn_merged(conversation: &mut Vec<Content>, prompt: &str) {
    if let Some(last) = conversation.last_mut()
        && last.role == "user"
    {
        last.parts.push(Part::text(prompt));
        return;
    }
    conversation.push(Content::user_text(prompt));
}

/// Embed the max-iteration wrap-up notice inside the last `functionResponse`
/// payload so `fn_turn` maintains an exact `N functionCalls == N functionResponses`
/// match with zero stray text parts.
fn append_iteration_cap_notice(fn_turn: &mut Content) {
    const NOTICE: &str = "\n\n[Studio Notice: Maximum tool iterations reached for this turn. Do not call additional tools; provide your complete final answer now using only the tool outputs gathered above.]";
    if let Some(last_part) = fn_turn.parts.last_mut()
        && let Some(ref mut fr) = last_part.function_response
    {
        match fr.response.get_mut("output") {
            Some(serde_json::Value::String(s)) => s.push_str(NOTICE),
            _ => {
                fr.response["studioNotice"] =
                    serde_json::Value::String(NOTICE.trim().to_string());
            }
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bounded_event_queue_sheds_deltas_and_reports_the_loss() {
        let (events, queue) = bounded_chat_event_channel(1);
        assert!(events.send(ChatEvent::StreamDelta("a".into())).is_ok());
        assert!(
            events.send(ChatEvent::StreamDelta("b".into())).is_err(),
            "presentation deltas drop once the queue is saturated"
        );
        assert_eq!(queue.take_dropped(), 1);
        tokio::time::timeout(std::time::Duration::from_millis(50), queue.wait())
            .await
            .expect("queued work wakes the pump");
        let batch = queue.pop_batch(8);
        assert!(matches!(&batch[0], ChatEvent::StreamDelta(text) if text == "a"));
        assert!(queue.is_empty());
    }

    #[tokio::test]
    async fn bounded_event_queue_keeps_state_events_in_order() {
        let (events, queue) = bounded_chat_event_channel(1);
        assert!(events.send(ChatEvent::StreamDelta("a".into())).is_ok());
        // Full queue: the turn boundary and a commit must still land, and in
        // send order (the transcript is append-only).
        assert!(events.send(ChatEvent::Thinking(true)).is_ok());
        assert!(events.send(ChatEvent::TurnFinished).is_ok());
        assert!(events.send(ChatEvent::StreamDelta("b".into())).is_err());
        assert_eq!(queue.take_dropped(), 1, "only the delta was dropped");
        assert_eq!(queue.depth(), 3);

        let batch = queue.pop_batch(16);
        assert!(matches!(&batch[0], ChatEvent::StreamDelta(t) if t == "a"));
        assert!(matches!(&batch[1], ChatEvent::Thinking(true)));
        assert!(matches!(&batch[2], ChatEvent::TurnFinished));
        assert!(queue.is_empty());
    }

    #[tokio::test]
    async fn event_queue_evicts_oldest_at_the_hard_cap() {
        // Only droppable events (StreamDelta) can be evicted at the hard cap;
        // state events are always kept. A barrier between deltas prevents
        // producer-side coalescing, so the queue can actually fill.
        let (events, queue) = bounded_chat_event_channel(EVENT_QUEUE_HARD_CAP);
        for i in 0..EVENT_QUEUE_HARD_CAP / 2 {
            let _ = events.send(ChatEvent::StreamDelta(format!("x{i}")));
            let _ = events.send(ChatEvent::Thinking(i % 2 == 0));
        }
        assert_eq!(queue.depth(), EVENT_QUEUE_HARD_CAP);
        // Soft cap reached: one more delta is shed without entering the queue…
        let _ = events.send(ChatEvent::StreamDelta("shed".into()));
        assert_eq!(queue.take_dropped(), 1);
        assert_eq!(queue.depth(), EVENT_QUEUE_HARD_CAP);
        // …while a state event still lands, evicting the oldest droppable delta.
        let _ = events.send(ChatEvent::TurnFinished);
        assert_eq!(queue.take_dropped(), 1);
        assert_eq!(queue.depth(), EVENT_QUEUE_HARD_CAP);
        let batch = queue.pop_batch(EVENT_QUEUE_HARD_CAP);
        assert!(matches!(batch.last(), Some(ChatEvent::TurnFinished)));
    }

    #[tokio::test]
    async fn event_queue_merges_adjacent_presentation_deltas() {
        let (events, queue) = bounded_chat_event_channel(16);
        events.send(ChatEvent::StreamDelta("Hel".into())).unwrap();
        events.send(ChatEvent::StreamDelta("lo".into())).unwrap();
        events.send(ChatEvent::ThoughtDelta("thin".into())).unwrap();
        events.send(ChatEvent::ThoughtDelta("king".into())).unwrap();
        events.send(ChatEvent::Thinking(false)).unwrap();
        events.send(ChatEvent::StreamDelta("!".into())).unwrap();
        // Adjacent same-channel deltas collapse; the barrier splits the rest.
        assert_eq!(queue.depth(), 4);
        let batch = queue.pop_batch(16);
        assert!(matches!(&batch[0], ChatEvent::StreamDelta(t) if t == "Hello"));
        assert!(matches!(&batch[1], ChatEvent::ThoughtDelta(t) if t == "thinking"));
        assert!(matches!(&batch[2], ChatEvent::Thinking(false)));
        assert!(matches!(&batch[3], ChatEvent::StreamDelta(t) if t == "!"));
    }

    #[test]
    fn presentation_deltas_are_the_only_droppable_events() {
        assert!(ChatEvent::StreamDelta("x".into()).is_droppable());
        assert!(ChatEvent::ThoughtDelta("x".into()).is_droppable());
        for event in [
            ChatEvent::Thinking(false),
            ChatEvent::TokensUpdated(1),
            ChatEvent::TurnFinished,
            ChatEvent::SessionReset,
            ChatEvent::TodoUpdated(Arc::new(Vec::new())),
            ChatEvent::ToolCallsUpdated(Arc::new(Vec::new())),
            ChatEvent::HistoryCommitted(Box::new(HistoryItem::Message(Message::new(
                Role::User,
                "x",
            )))),
        ] {
            assert!(!event.is_droppable(), "{event:?} must survive backpressure");
        }
    }

    #[test]
    fn history_pages_are_bounded_and_move_toward_the_start() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        for i in 0..5 {
            engine.commit(Message::new(Role::User, format!("message {i}")));
        }

        let newest = engine.snapshot_history_page(None, 2);
        assert_eq!(
            newest
                .messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>(),
            ["message 3", "message 4"]
        );
        assert_eq!(newest.before, 3);
        assert!(newest.has_more);

        let older = engine.snapshot_history_page(Some(newest.before), 2);
        assert_eq!(
            older
                .messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>(),
            ["message 1", "message 2"]
        );
        assert_eq!(older.before, 1);
        assert!(older.has_more);

        let oldest = engine.snapshot_history_page(Some(older.before), 2);
        assert_eq!(oldest.messages[0].content, "message 0");
        assert_eq!(oldest.before, 0);
        assert!(!oldest.has_more);
    }

    #[tokio::test]
    async fn branch_at_truncates_history_and_returns_the_user_prompt() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        let u1 = Message::new(Role::User, "first question");
        let a1 = Message::new(Role::Assistant, "first answer");
        let u2 = Message::new(Role::User, "second question");
        let a2 = Message::new(Role::Assistant, "second answer");
        let (u1_id, a1_id, u2_id) = (u1.id.clone(), a1.id.clone(), u2.id.clone());
        for m in [u1, a1, u2, a2] {
            engine.commit(m);
        }
        assert_eq!(engine.snapshot_history().len(), 4);

        // Assistant turns and unknown ids cannot be branch points.
        assert!(engine.branch_at(&a1_id).is_none());
        assert!(engine.branch_at("no-such-message").is_none());
        assert_eq!(engine.snapshot_history().len(), 4);

        // Branching at the second user turn drops it and everything after.
        assert_eq!(
            engine.branch_at(&u2_id).as_deref(),
            Some("second question")
        );
        let remaining: Vec<String> = engine
            .snapshot_history()
            .into_iter()
            .map(|m| m.content)
            .collect();
        assert_eq!(remaining, ["first question", "first answer"]);

        // Branching at the first turn empties the transcript.
        assert_eq!(engine.branch_at(&u1_id).as_deref(), Some("first question"));
        assert!(engine.snapshot_history().is_empty());
    }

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
                    thinking: None,
                },
                &[],
            )
            .await
            .expect("cancelled retry returns Ok");
        assert!(rep.round.text.is_empty());
        assert!(rep.thinking_ms.is_none());
        assert!(started.elapsed().as_millis() < 500);
    }

    #[tokio::test]
    async fn cancel_turn_aborts_running_command_via_tool_context() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.refresh_turn_cancel();
        let cancel = engine.turn_cancel.lock().clone();
        let ctx = crate::types::ToolContext {
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            prompt: engine.gate.clone(),
            questions: None,
            cancel: Some(cancel),
        };
        engine.set_auto_approve(true);

        let started = std::time::Instant::now();
        let job = tokio::spawn(async move {
            execute_tool(
                &crate::types::ToolCall {
                    name: "run_command".into(),
                    args: json!({ "command": "sleep 10" }),
                },
                &ctx,
            )
            .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        engine.cancel_turn();
        let res = job.await.expect("tool task completes");
        assert!(!res.success);
        assert!(
            res.error.as_deref().unwrap_or_default().contains("aborted"),
            "unexpected error: {:?}",
            res.error
        );
        assert!(started.elapsed().as_secs() < 4);
    }

    #[tokio::test]
    async fn auto_approve_skips_the_ui_prompt() {
        use crate::types::{PermissionGate, PermissionRequest};
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.set_auto_approve(true);
        // A gated call resolves immediately as a one-shot `Once` — the
        // headless path never parks on the oneshot resolver.
        let decision = engine
            .gate
            .request(PermissionRequest {
                id: "h1".into(),
                tool: "write_file".into(),
                action: "write file".into(),
                target: "/tmp/x".into(),
                preview: None,
            })
            .await;
        assert!(matches!(decision, PermissionDecision::Once));
        // No grant persisted — the decision was per-call only.
        assert!(!engine.permission.has_grant("write_file", "/tmp/x"));
        // UI path back on: the resolver slot stays untouched for prompts.
        engine.set_auto_approve(false);
        assert!(!*engine.gate.auto.read());
    }

    #[tokio::test]
    async fn question_gate_parks_and_resolves_answers() {
        use crate::types::QuestionGate;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        let gate = engine.question_gate.clone();

        // Executor side: park in the question gate like `ask_user` does.
        let parked = tokio::spawn(async move {
            gate.ask(QuestionRequest {
                id: "q1".into(),
                questions: vec![crate::types::UserQuestion {
                    header: "Stack".into(),
                    question: "Which database?".into(),
                    options: vec![
                        crate::types::QuestionOption {
                            label: "SQLite".into(),
                            description: None,
                        },
                        crate::types::QuestionOption {
                            label: "Postgres".into(),
                            description: None,
                        },
                    ],
                    multi_select: false,
                }],
            })
            .await
        });
        // UI side: the QuestionAsked event arrives, then answers resolve it.
        match rx.recv().await {
            Some(ChatEvent::QuestionAsked(req)) => {
                assert_eq!(req.questions.len(), 1);
                assert_eq!(req.questions[0].header, "Stack");
            }
            other => panic!("expected QuestionAsked, got {other:?}"),
        }
        assert!(engine.resolve_question(None, vec!["SQLite".into()]));
        assert_eq!(parked.await.unwrap(), Some(vec!["SQLite".into()]));
        // Nothing pending afterwards.
        assert!(!engine.resolve_question(None, vec!["late".into()]));
    }

    #[tokio::test]
    async fn question_gate_auto_mode_degrades_without_parking() {
        use crate::types::QuestionGate;
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.set_auto_approve(true);
        assert!(engine.auto_mode());
        // Headless: ask never parks — dismisses immediately (None → the
        // executor tells the model to proceed on assumptions).
        let answer = engine
            .question_gate
            .ask(QuestionRequest {
                id: "q".into(),
                questions: Vec::new(),
            })
            .await;
        assert!(answer.is_none());
        assert!(!engine.resolve_question(None, vec![]), "no resolver was parked");
    }

    #[tokio::test]
    async fn todo_state_updates_broadcast_mark_and_clear() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.update_todo_state(vec![
            TodoItem {
                content: "Fix the parser".into(),
                active_form: "Fixing the parser".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "Add tests".into(),
                active_form: "Adding tests".into(),
                status: TodoStatus::Pending,
            },
        ]);
        assert!(matches!(rx.recv().await, Some(ChatEvent::TodoUpdated(_))));
        // Content-based completion marks the live row.
        assert!(engine.mark_todo_completed("Add tests"));
        let todos = engine.todos();
        assert_eq!(todos[1].status, TodoStatus::Completed);
        // Unknown content (model restructured) reports false, changes nothing.
        assert!(!engine.mark_todo_completed("vanished task"));
        assert_eq!(engine.todos()[1].status, TodoStatus::Completed);
        // Clear broadcasts an empty list (drain the two earlier broadcasts).
        while rx.try_recv().is_ok() {}
        engine.clear_todo_state();
        match rx.try_recv() {
            Ok(ChatEvent::TodoUpdated(t)) => assert!(t.is_empty()),
            other => panic!("expected empty TodoUpdated, got {other:?}"),
        }
        assert!(engine.todos().is_empty());
    }

    #[tokio::test]
    async fn plan_state_lifecycle_record_cancel_clear() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        assert!(engine.pending_plan().is_none());

        // Record → PlanReady broadcast + retrievable proposal.
        engine.record_plan("Port the CLI".into(), "### Tasks\n1. Do it".into());
        match rx.recv().await {
            Some(ChatEvent::PlanReady(p)) => {
                assert_eq!(p.objective, "Port the CLI");
                assert!(p.plan_text.contains("### Tasks"));
            }
            other => panic!("expected PlanReady, got {other:?}"),
        }
        assert!(engine.pending_plan().is_some());

        // Plan execution flag drives app Esc routing.
        engine.set_plan_running(true);
        assert!(engine.plan_running());
        engine.cancel_plan();
        assert!(!engine.plan_running());
        assert!(engine.cancel_plan_token().is_cancelled());

        // Clear drops the proposal.
        engine.clear_pending_plan();
        assert!(engine.pending_plan().is_none());
    }

    #[test]
    fn plan_prompt_builders_shape_the_model_prompts() {
        let plan_prompt = build_plan_prompt("Add dark mode");
        assert!(
            plan_prompt.contains("## Objective\nAdd dark mode"),
            "{plan_prompt}"
        );
        assert!(plan_prompt.contains("plan mode"));

        let proposal = PlanProposal {
            objective: "Add dark mode".into(),
            plan_text: "### Tasks\n1. Add the theme flag\n2. Wire the toggle".into(),
        };
        let todo_prompt = build_plan_todo_prompt(&proposal, Some("keep tests"));
        assert!(todo_prompt.contains("APPROVED for execution"));
        assert!(todo_prompt.contains("Execution focus (user)"));
        assert!(todo_prompt.contains("todo_write"));

        let queue = crate::services::todo::todos_from_plan(&proposal.plan_text, "x");
        let task_prompt = build_task_prompt(&proposal.objective, &proposal.plan_text, &queue, 0);
        assert!(
            task_prompt.contains("## Now executing task 1 of"),
            "{task_prompt}"
        );
        assert!(task_prompt.contains("[in_progress]"));
        assert!(task_prompt.contains("Never print this working plan"));
    }

    // ── Context-window management (SOTA) ─────────────────────────────

    #[test]
    fn context_usage_pct_boundaries() {
        assert_eq!(context_usage_pct(0), 0);
        assert_eq!(context_usage_pct(-5), 0);
        assert_eq!(context_usage_pct(CONTEXT_WINDOW_TOKENS / 2), 50);
        assert_eq!(context_usage_pct(CONTEXT_WINDOW_TOKENS), 100);
        assert_eq!(context_usage_pct(CONTEXT_WINDOW_TOKENS * 2), 200);
    }

    #[test]
    fn auto_compact_threshold_matches_ratio() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        assert!(
            !engine.should_auto_compact(),
            "empty session never auto-compacts"
        );
        assert!(!engine.should_auto_compact_at_tokens(0));
        assert!(
            !engine.should_auto_compact_at_tokens((CONTEXT_WINDOW_TOKENS as f64 * 0.84) as i64)
        );
        assert!(engine.should_auto_compact_at_tokens((CONTEXT_WINDOW_TOKENS as f64 * 0.86) as i64));
    }

    #[test]
    fn compacted_summary_section_carries_the_handoff() {
        let section = compact_summary_section("## Objectives\nship it");
        assert!(section.starts_with("---\n# Compacted Session Summary"));
        assert!(section.contains("## Objectives\nship it"));
        assert!(section.contains("authoritative record"));
    }

    #[tokio::test]
    async fn start_new_session_clears_compaction_state() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        *engine.compact_summary.write() = Some("old summary".into());
        *engine.compact_warned.write() = true;
        engine.start_new_session();
        assert!(engine.compact_summary.read().is_none());
        assert!(!*engine.compact_warned.read());
    }

    // ── 85% auto-roll: compact → fresh session carrying remaining work ──

    #[test]
    fn build_roll_carry_appends_remaining_work() {
        let todos = vec![
            TodoItem {
                content: "Kick off auth".into(),
                active_form: "Kicking off auth".into(),
                status: TodoStatus::Completed,
            },
            TodoItem {
                content: "Wire the toggle".into(),
                active_form: "Wiring the toggle".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "Add tests".into(),
                active_form: "Adding tests".into(),
                status: TodoStatus::Pending,
            },
        ];
        let carry = build_roll_carry(Some("## Objectives\nship it"), &todos).unwrap();
        assert!(carry.starts_with("## Objectives\nship it"), "{carry}");
        assert!(
            carry.contains("### Remaining work (session was auto-rolled"),
            "{carry}"
        );
        assert!(
            carry.contains("1. [in_progress] Wire the toggle"),
            "{carry}"
        );
        assert!(carry.contains("2. [pending] Add tests"), "{carry}");
        assert!(
            !carry.contains("Kick off auth"),
            "completed work is dropped: {carry}"
        );
        // Summary only → no tasks section.
        assert_eq!(build_roll_carry(Some("digest"), &[]).unwrap(), "digest");
        // Summary whitespace-only but pending work → tasks alone still carry.
        let tasks_only = build_roll_carry(Some("   "), &[todos[1].clone()]).unwrap();
        assert!(tasks_only.starts_with("### Remaining work"), "{tasks_only}");
        // Completed-only todos: the digest alone still carries (no task
        // section) — the summary is context to resume from regardless.
        let done = vec![todos[0].clone()];
        assert_eq!(build_roll_carry(Some("digest"), &done).unwrap(), "digest");
        assert!(build_roll_carry(None, &[]).is_none());
    }

    #[test]
    fn auto_roll_notice_counts_remaining_tasks() {
        assert!(auto_roll_notice(0).contains("handoff now rides"));
        assert!(auto_roll_notice(1).contains("the 1 remaining task"));
        assert!(auto_roll_notice(3).contains("**3 remaining tasks**"));
    }

    #[test]
    fn roll_to_fresh_session_carries_handoff_and_pending_tasks() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.commit(Message::new(Role::User, "old session work"));
        *engine.compact_summary.write() = Some("## Objectives\nbe early".into());
        engine.update_todo_state(vec![
            TodoItem {
                content: "Fix the parser".into(),
                active_form: "Fixing the parser".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "Add tests".into(),
                active_form: "Adding tests".into(),
                status: TodoStatus::Pending,
            },
        ]);
        while rx.try_recv().is_ok() {} // drain earlier broadcasts
        *engine.pending_plan.write() = Some(PlanProposal {
            objective: "stale plan".into(),
            plan_text: "never executed".into(),
        });
        let old_id = engine.session_id.read().clone();
        let carry = build_roll_carry(Some("## Objectives\nbe early"), &engine.todos()).unwrap();
        let new_id = engine.roll_to_fresh_session(Some(carry.clone()));

        assert_ne!(new_id, old_id);
        assert_eq!(engine.session_id.read().as_str(), new_id);
        assert_eq!(engine.session_title.read().as_str(), "New Session");
        // Only the fresh-session notice lands in raw history.
        let raw = engine.snapshot_history();
        assert_eq!(raw.len(), 1);
        assert_eq!(raw[0].role, Role::System);
        assert!(raw[0].content.contains("85%"), "{}", raw[0].content);
        assert_eq!(engine.token_count(), 0, "fresh session starts cold");
        assert_eq!(
            engine.compact_summary.read().as_deref(),
            Some(carry.as_str())
        );
        assert!(engine.pending_plan().is_none(), "pending plan discarded");
        // Todos are the remaining-work detail — they ride the roll.
        assert!(
            engine
                .todos()
                .iter()
                .any(|t| t.status == TodoStatus::Pending)
        );
        assert!(
            !engine.should_auto_compact(),
            "fresh session never re-triggers"
        );

        // Event order: `SessionReset` → carried `TodoUpdated` → notice.
        assert!(matches!(rx.try_recv(), Ok(ChatEvent::SessionReset)));
        match rx.try_recv() {
            Ok(ChatEvent::TodoUpdated(t)) => assert_eq!(t.len(), 2),
            other => panic!("expected carried TodoUpdated, got {other:?}"),
        }
        match rx.try_recv() {
            Ok(ChatEvent::HistoryCommitted(item)) => {
                let HistoryItem::Message(m) = *item else {
                    panic!("expected the roll notice as a message");
                };
                assert_eq!(m.role, Role::System);
                assert!(m.content.contains("85%"), "{}", m.content);
            }
            other => panic!("expected the roll notice, got {other:?}"),
        }
    }

    // ── Auto context distillation (rolling digest) ─────────────────────

    #[test]
    fn distill_window_starts_only_at_user_turns() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        let raw = vec![
            Message::new(Role::User, "turn 1"),
            Message::new(Role::Assistant, "ans 1"),
            Message::new(Role::System, "notice"),
            Message::new(Role::User, "turn 2"),
            Message::new(Role::Assistant, "ans 2"),
        ];
        // No boundary yet → the whole history rides.
        assert_eq!(engine.model_window_start(&raw), 0);
        // Boundary pointing at a user turn → verbatim from there.
        *engine.distill_boundary.write() = 3;
        assert_eq!(engine.model_window_start(&raw), 3);
        // Boundary on a system/assistant turn advances to the next user.
        *engine.distill_boundary.write() = 2;
        assert_eq!(engine.model_window_start(&raw), 3);
        // Boundary beyond the history (or unreachable) degrades to send-all.
        *engine.distill_boundary.write() = 50;
        assert_eq!(engine.model_window_start(&raw), 0);
        *engine.distill_boundary.write() = 4; // assistant at the tail, no user after
        assert_eq!(engine.model_window_start(&raw), 0);
    }

    #[test]
    fn prepare_distill_requires_undigested_older_turns() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        // 8 recent messages make the cut land at 0 → nothing older.
        let mut raw: Vec<Message> = Vec::new();
        for i in 0..8 {
            raw.push(Message::new(
                if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                },
                format!("m{i}"),
            ));
        }
        assert!(
            engine.prepare_distill(&raw).is_none(),
            "nothing older than the window"
        );
        // Two older exchanges ahead of the recent window → a real slice.
        raw.insert(0, Message::new(Role::User, "turn -2"));
        raw.insert(1, Message::new(Role::Assistant, "ans -2"));
        raw.insert(2, Message::new(Role::User, "turn -1"));
        raw.insert(3, Message::new(Role::Assistant, "ans -1"));
        // raw.len() = 12 → tail 4 lands on `m0` (a user turn) → cut there.
        let (boundary, transcript) = engine.prepare_distill(&raw).expect("digested slice");
        assert_eq!(boundary, 4, "cut at the first user turn of the kept window");
        assert!(transcript.contains("turn -2"), "{transcript}");
        assert!(transcript.contains("ans -1"), "{transcript}");
        assert!(
            !transcript.contains("m0"),
            "recent window stays out of the fold: {transcript}"
        );
        assert!(!transcript.contains("m7"), "{transcript}");

        // Already-folded turns stay in the digest: only the fresh span
        // between the stored boundary and the new cut is summarized.
        *engine.distill_boundary.write() = 4; // raw[..4] already folded
        let mut raw2 = raw.clone();
        raw2.push(Message::new(Role::User, "m8"));
        // len 13 → tail 5 (assistant) → cut lands at 6 (`m2`, user).
        let (boundary2, transcript2) = engine.prepare_distill(&raw2).expect("fresh span");
        assert_eq!(boundary2, 6);
        assert!(
            transcript2.contains("m0") && transcript2.contains("m1"),
            "{transcript2}"
        );
        assert!(
            !transcript2.contains("turn -2"),
            "already-digested turns stay out: {transcript2}"
        );
    }

    #[test]
    fn digest_payload_carries_existing_or_none() {
        let payload = ChatEngine::digest_user_payload(Some("## Objectives\nship it"), "SLICE");
        assert!(payload.starts_with(DIGEST_USER_HEADER));
        assert!(payload.contains("EXISTING DIGEST (may be empty):"));
        assert!(payload.contains("## Objectives\nship it"));
        assert!(payload.contains("NEW TRANSCRIPT SLICE (older turns, newest last):"));
        assert!(payload.contains("SLICE"));
        // Whitespace-only digests degrade to `(none)`.
        let fresh = ChatEngine::digest_user_payload(None, "SLICE");
        assert!(fresh.contains("(none)"), "{fresh}");
        assert!(ChatEngine::digest_user_payload(Some("  \n"), "SLICE").contains("(none)"));
    }

    #[tokio::test]
    async fn distill_cadence_counts_and_resets() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        // A short history stays below the window cut forever → the due pass
        // runs but finds nothing to fold (the missing API key stops it
        // before the network, and prepare_distill rejects the slice before
        // anything could be sent even with one).
        engine.raw_history.write().extend([
            Message::new(Role::User, "hello"),
            Message::new(Role::Assistant, "hi"),
        ]);
        engine.maybe_run_distill(false, &CancellationToken::new()).await; // cancelled/plan turn → reset
        assert_eq!(*engine.distill_turns.read(), 0);
        engine.maybe_run_distill(true, &CancellationToken::new()).await; // 1
        engine.maybe_run_distill(true, &CancellationToken::new()).await; // 2
        assert!(*engine.distill_turns.read() > 0);
        engine.maybe_run_distill(true, &CancellationToken::new()).await; // 3 → due → finds nothing → reset
        assert_eq!(*engine.distill_turns.read(), 0);
        // Nothing was distilled: no events whatsoever.
        assert!(
            rx.try_recv().is_err(),
            "no HistoryCommitted/TokensUpdated events"
        );
        assert!(engine.compact_summary.read().is_none());
    }

    #[tokio::test]
    async fn apply_digest_sets_boundary_summary_notice_and_estimate() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.raw_history.write().extend([
            Message::new(Role::User, "early ask"),
            Message::new(Role::Assistant, "early answer"),
            Message::new(Role::System, "notice"),
            Message::new(Role::User, "kept ask"),
            Message::new(Role::Assistant, "kept answer"),
        ]);
        engine
            .apply_digest(0, "## Objectives\nbe early".into())
            .await;
        assert_eq!(
            engine.compact_summary.read().as_deref(),
            Some("## Objectives\nbe early")
        );
        // Boundary 0 → the whole (short) history rides: window stays 0.
        assert_eq!(engine.model_window_start(&engine.snapshot_history()), 0);
        assert_eq!(*engine.distill_boundary.read(), 0);
        // The token rail was refreshed with the chars/4 estimate incl. digest
        // (System notices never ride the model context, so no "notice").
        let expected = crate::utils::file_attachments::estimate_tokens(
            "early ask".len()
                + "early answer".len()
                + "kept ask".len()
                + "kept answer".len()
                + "## Objectives\nbe early".len(),
        ) as i64;
        assert_eq!(engine.token_count(), expected, "{expected}");
        // Notice + token event broadcast.
        let mut saw_notice = false;
        let mut saw_tokens = false;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                ChatEvent::HistoryCommitted(item) => {
                    if let HistoryItem::Message(m) = *item
                        && m.role == Role::System {
                            assert!(m.content.contains("🫧"), "{}", m.content);
                            assert!(m.content.contains("rolling digest"), "{}", m.content);
                            saw_notice = true;
                        }
                }
                ChatEvent::TokensUpdated(_) => saw_tokens = true,
                _ => {}
            }
        }
        assert!(saw_notice && saw_tokens);
    }

    #[test]
    fn estimate_model_context_tokens_skips_digested_prefix() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        engine.raw_history.write().extend([
            Message::new(Role::User, "AAAAAAAAAAAAAAAA"),
            Message::new(Role::Assistant, "BBBBBBBBBBBBBBBB"),
            Message::new(Role::User, "CCCCCCCCCCCCCCCC"),
            Message::new(Role::Assistant, "DDDDDDDDDDDDDDDD"),
        ]);
        // No digest → estimate over the whole history (16×4 chars).
        assert_eq!(
            engine.estimate_model_context_tokens(),
            64 / crate::utils::file_attachments::CHARS_PER_TOKEN_ESTIMATE as i64
        );
        // Distilled at index 2 → only the kept window + digest count.
        *engine.distill_boundary.write() = 2;
        *engine.compact_summary.write() = Some("digest!".into());
        let window_chars = "CCCCCCCCCCCCCCCC".len() + "DDDDDDDDDDDDDDDD".len();
        let expected =
            crate::utils::file_attachments::estimate_tokens(window_chars + "digest!".len()) as i64;
        assert_eq!(
            engine.estimate_model_context_tokens(),
            expected,
            "window + digest only"
        );
    }

    #[tokio::test]
    async fn distill_state_resets_on_new_and_loaded_sessions() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = ChatEngine::new(tx);
        *engine.distill_boundary.write() = 2;
        *engine.distill_turns.write() = 2;
        engine.start_new_session();
        assert_eq!(*engine.distill_boundary.read(), NO_DISTILL_BOUNDARY);
        assert_eq!(*engine.distill_turns.read(), 0);
        // Loading a session starts its cadence fresh, too.
        *engine.distill_boundary.write() = 2;
        *engine.distill_turns.write() = 2;
        engine.load_stored_session(&crate::types::StoredSession {
            id: "s".into(),
            title: "t".into(),
            model: GeminiModel::default(),
            mode: TaskMode::default(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            token_count: 5,
            message_count: 1,
            messages: vec![Message::new(Role::User, "old")],
        });
        assert_eq!(*engine.distill_boundary.read(), NO_DISTILL_BOUNDARY);
        assert_eq!(*engine.distill_turns.read(), 0);
    }

    // ── Attachment bundle budget (combined, never per-file) ────────────
    // Contract: `allowed = min(200k tokens, remaining window)` — the whole
    // bundle of one submit must fit within the 200k cap, or the remaining
    // window when that is smaller.

    use crate::utils::file_attachments::{AttachmentTokens, ProcessedPrompt};

    fn bundle(tokens: &[usize]) -> ProcessedPrompt {
        ProcessedPrompt {
            clean_text: String::new(),
            prompt_for_model: None,
            attachments: Vec::new(),
            errors: Vec::new(),
            attachment_tokens: tokens
                .iter()
                .enumerate()
                .map(|(i, t)| AttachmentTokens {
                    file_name: format!("f{i}"),
                    tokens: *t,
                })
                .collect(),
        }
    }

    #[test]
    fn attachment_bundle_tokens_sums_every_file() {
        assert_eq!(ChatEngine::attachment_bundle_tokens(&bundle(&[])), 0);
        assert_eq!(
            ChatEngine::attachment_bundle_tokens(&bundle(&[1_000, 2_500, 400])),
            3_900
        );
    }

    #[test]
    fn attachment_budget_allows_bundles_within_the_combined_cap() {
        // 200k ≈ combined cap; anything at or below with a roomy window → ok.
        assert_eq!(
            ChatEngine::check_attachment_budget(900_000, 200_000),
            Ok(())
        );
        assert_eq!(
            ChatEngine::check_attachment_budget(900_000, 199_999),
            Ok(())
        );
        // Empty bundles always pass (no attachments = no opinion).
        assert_eq!(ChatEngine::check_attachment_budget(-100, 0), Ok(()));
    }

    #[test]
    fn attachment_budget_binds_to_the_cap_when_the_window_is_roomy() {
        let err = ChatEngine::check_attachment_budget(900_000, 200_001)
            .expect_err("above the combined cap must be rejected");
        assert!(err.contains("Attachments exceed the token budget"), "{err}");
        assert!(err.contains("200001"), "{err}");
        assert!(
            err.contains("the cap for one submit is 200,000 tokens"),
            "{err}"
        );
    }

    #[test]
    fn attachment_budget_binds_to_the_remaining_window_when_tighter() {
        // remaining < cap: the window is the effective cap — success at the
        // boundary, rejection the token past it, message quoting both sizes.
        assert_eq!(
            ChatEngine::check_attachment_budget(150_000, 150_000),
            Ok(())
        );
        let window_err =
            ChatEngine::check_attachment_budget(100_000, 150_000).expect_err("exceeds remaining");
        assert!(
            window_err.contains("won't fit the context window"),
            "{window_err}"
        );
        assert!(window_err.contains("150000"), "{window_err}");
        assert!(window_err.contains("100000"), "{window_err}");
        // A fully-committed window leaves no room for anything.
        let none_left =
            ChatEngine::check_attachment_budget(0, 1).expect_err("0 remaining rejects any bundle");
        assert!(
            none_left.contains("won't fit the context window"),
            "{none_left}"
        );
        // Negative remaining (over-window) treated as 0 room, same flavor.
        let neg = ChatEngine::check_attachment_budget(-10, 1).expect_err("negative remainder");
        assert!(neg.contains("won't fit the context window"), "{neg}");
    }

    #[test]
    fn token_estimate_ceil_is_charwise() {
        use crate::utils::file_attachments::estimate_tokens;
        assert_eq!(estimate_tokens(0), 0);
        assert_eq!(estimate_tokens(1), 1);
        assert_eq!(estimate_tokens(4), 1);
        assert_eq!(estimate_tokens(5), 2);
        assert_eq!(estimate_tokens(800_000), 200_000, "cap ≈ 800 KB of text");
    }

    // ── `!` shell passthrough commit ─────────────────────────────────

    #[test]
    fn shell_report_combines_streams_and_caps() {
        let report = ShellRunReport {
            command: "cargo test".into(),
            stdout: "all green".into(),
            stderr: "warning: something".into(),
            exit_code: 0,
            timed_out: false,
            duration_ms: 12,
        };
        let body = report.combined_capped(1000);
        assert!(body.contains("all green"));
        assert!(body.contains("--- stderr ---"));
        assert!(body.contains("warning: something"));

        // Cap hits the marker, char-wise.
        let long_report = ShellRunReport {
            command: "yes".into(),
            stdout: "y".repeat(3000),
            stderr: String::new(),
            exit_code: 0,
            timed_out: false,
            duration_ms: 1,
        };
        let capped = long_report.combined_capped(100);
        assert_eq!(
            capped.chars().count(),
            100 + "… [output truncated]".chars().count()
        );
        assert!(capped.ends_with("[output truncated]"));
        assert!(!capped.contains('\u{FFFD}'), "never splits a codepoint");
    }

    #[test]
    fn shell_report_status_label() {
        let ok = ShellRunReport {
            command: "ls".into(),
            stdout: String::new(),
            stderr: String::new(),
            exit_code: 0,
            timed_out: false,
            duration_ms: 1,
        };
        assert_eq!(ok.status_label(), "exit 0");
        let to = ShellRunReport {
            timed_out: true,
            exit_code: 124,
            ..ok
        };
        assert_eq!(to.status_label(), "timed out");
    }

    #[tokio::test]
    async fn commit_shell_command_enters_model_context() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        engine.commit_shell_command(&ShellRunReport {
            command: "echo hi".into(),
            stdout: "hi\n".into(),
            stderr: String::new(),
            exit_code: 0,
            timed_out: false,
            duration_ms: 2,
        });
        // Two commits: the carrier user message + the display system notice.
        let user = match rx.recv().await {
            Some(ChatEvent::HistoryCommitted(item)) => match *item {
                HistoryItem::Message(m) => m,
                HistoryItem::Welcome(_) => panic!("expected a user message commit first"),
            },
            _ => panic!("expected user message commit first"),
        };
        assert_eq!(user.role, Role::User);
        assert_eq!(user.content, "! echo hi");
        let prompt = user
            .model_prompt
            .as_deref()
            .expect("model prompt carries output");
        assert!(prompt.contains("echo hi"));
        assert!(prompt.contains("hi\n"));
        assert!(prompt.contains("exit status: exit 0"));
        let _ = match rx.recv().await {
            Some(ChatEvent::HistoryCommitted(item)) => match *item {
                HistoryItem::Message(m) => m,
                HistoryItem::Welcome(_) => panic!("expected a system notice second"),
            },
            _ => panic!("expected system notice second"),
        };
        // The send-message path builds history from raw minus the fresh
        // prompt with trailing-user pruning off — the shell carrier must
        // survive so the model sees the output next turn.
        let history =
            crate::gemini::history::build_gemini_history_opts(&engine.snapshot_history(), true);
        assert_eq!(history.len(), 1);
        assert!(
            history[0].parts[0]
                .text
                .as_deref()
                .unwrap()
                .contains("hi\n")
        );
    }

    // ── `think_again` budget (model-decided rethink) ─────────────────

    #[test]
    fn rethink_grant_includes_budget_and_focus() {
        let ack = rethink_response(1, "verify edge cases in the parser");
        assert!(ack.contains("♻ Rethink round granted (1/4)"));
        assert!(ack.contains("Focus for this round: verify edge cases in the parser"));
        assert!(ack.contains("COMPLETE corrected solution"));
        assert!(ack.contains("VERIFIED"));
        // Focus is optional.
        assert!(!rethink_response(2, "   ").contains("Focus for this round"));
    }

    #[test]
    fn rethink_grant_denies_past_the_cap() {
        let deny = rethink_response(RETHINK_MAX_ROUNDS + 1, "more");
        assert!(deny.contains("budget exhausted"));
        assert!(deny.contains("Do NOT call think_again again"));
    }

    #[test]
    fn last_exchange_pairs_recent_answer_with_its_prompt() {
        let raw = vec![
            Message::new(Role::User, "first ask"),
            Message::new(Role::Assistant, "first answer"),
            Message::new(Role::System, "noise"),
            Message::new(Role::User, "second ask"),
            Message::new(Role::Assistant, "second answer"),
        ];
        let (u, a) = last_exchange(&raw).expect("paired exchange");
        assert_eq!(u, "second ask");
        assert_eq!(a, "second answer");
    }

    #[test]
    fn last_exchange_none_without_answer() {
        let raw = vec![
            Message::new(Role::User, "asked"),
            Message::new(Role::System, "notice"),
        ];
        assert!(last_exchange(&raw).is_none());
        assert!(last_exchange(&[]).is_none());
    }

    #[test]
    fn redo_prompt_marks_previous_answer_and_feedback() {
        let p = build_redo_prompt("fix the parser", "wrong attempt", "tests fail with 429");
        assert!(p.contains("## Original request"));
        assert!(p.contains("fix the parser"));
        assert!(p.contains("## Previous answer"));
        assert!(p.contains("wrong attempt"));
        assert!(p.contains("RE-SOLVE from scratch"));
        assert!(p.contains("## User feedback"));
        assert!(p.contains("tests fail with 429"));

        // Without feedback the section is absent.
        let bare = build_redo_prompt("q", "a", "");
        assert!(!bare.contains("## User feedback"));
    }

    #[test]
    fn redo_prompt_truncates_long_previous_answer() {
        let long = "x".repeat(12_500);
        let p = build_redo_prompt("q", &long, "");
        assert!(p.contains("[output truncated]"));
        // 12k chars + marker — never the full 12.5k.
        assert!(p.chars().count() < 12_500 + 600);
    }

    // ── Tool calling optimization & avoidance ────────────────────────

    #[test]
    fn cue_free_knowledge_queries_get_no_tools() {
        use crate::tools::need::{ToolNeed, classify_tool_need};
        for q in [
            "what is the capital of bangladesh",
            "what is the capital of bangladesh?",
            "what is the capital of France",
            "who was Albert Einstein?",
            "who is the president of the US?",
            "why is the sky blue?",
            "how far is the moon from earth?",
            "hello nexus",
            "hi",
            "thank you very much",
            "tell me a joke",
            "write a poem about the sunrise",
            "what is the difference between TCP and UDP?",
            "can you explain how quicksort works?",
            "explain why the earth is round",
            "what is photosynthesis?",
        ] {
            assert_eq!(classify_tool_need(q), ToolNeed::Knowledge, "{q}");
        }
    }

    #[test]
    fn workspace_queries_keep_tools() {
        use crate::tools::need::{ToolNeed, classify_tool_need};
        for q in [
            // Paths & directories (user example)
            "create a HTML file from the data in /Documents dir",
            "create an html file from data in Documents folder",
            "look inside /tmp/data",
            // File extensions
            "read package.json",
            "what is in index.ts",
            "delete temp.txt",
            "open main.py",
            // Package management
            "install express",
            "npm install axios",
            "cargo add tokio",
            "pip install numpy",
            // Mutation & execution
            "edit src/main.rs",
            "run cargo test",
            "run the tests",
            "git status",
            "what git branch am I on?",
            "fix the failing test",
            "search for auth token in the project",
            "list all files in the directory",
        ] {
            assert_eq!(classify_tool_need(q), ToolNeed::Workspace, "{q}");
        }
    }

    #[tokio::test]
    async fn should_supply_tools_gates_on_options_and_todos() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));

        // 1. General knowledge query -> false (tools omitted)
        assert!(!engine.should_supply_tools(
            "what is the capital of bangladesh",
            &SendMessageOptions::default()
        ));

        // 2. Same query with attachment -> true (tools supplied)
        let with_attach = SendMessageOptions {
            attachments: vec![crate::types::AttachedFileInfo {
                file_name: "notes.txt".into(),
                file_path: "/path/notes.txt".into(),
                formatted_size: "100 B".into(),
                line_count: 5,
                extension: "txt".into(),
                language: "text".into(),
                icon: None,
                is_truncated: None,
            }],
            ..Default::default()
        };
        assert!(engine.should_supply_tools("what is the capital of bangladesh", &with_attach));

        // 3. Same query with plan objective -> true (tools supplied)
        let with_plan = SendMessageOptions {
            plan_objective: Some("Plan something".into()),
            ..Default::default()
        };
        assert!(engine.should_supply_tools("what is the capital of bangladesh", &with_plan));

        // 4. Same query with active todos in engine state -> true (tools supplied)
        engine.update_todo_state(vec![crate::types::TodoItem {
            content: "Pending task".into(),
            active_form: "Working".into(),
            status: crate::types::TodoStatus::Pending,
        }]);
        assert!(engine.should_supply_tools(
            "what is the capital of bangladesh",
            &SendMessageOptions::default()
        ));

        // 5. Clear todos -> false again
        engine.clear_todo_state();
        assert!(!engine.should_supply_tools(
            "what is the capital of bangladesh",
            &SendMessageOptions::default()
        ));

        // 6. Workspace file creation ask -> true (tools supplied)
        assert!(engine.should_supply_tools(
            "create a HTML file from the data in /Documents dir",
            &SendMessageOptions::default()
        ));

        // 7. Math, unit conversion, and logic prompts -> ToolNeed::Compute (tools supplied)
        use crate::tools::need::ToolNeed;
        assert_eq!(
            engine.tool_need_for_turn(
                "what is convert into 77.4 ft to meter?",
                &SendMessageOptions::default()
            ),
            ToolNeed::Compute
        );
        assert_eq!(
            engine.tool_need_for_turn(
                "what is 347 * 892?",
                &SendMessageOptions::default()
            ),
            ToolNeed::Compute
        );
        assert_eq!(
            engine.tool_need_for_turn(
                "truth table for (P and Q) -> R",
                &SendMessageOptions::default()
            ),
            ToolNeed::Compute
        );
        assert!(engine.should_supply_tools(
            "what is convert into 77.4 ft to meter?",
            &SendMessageOptions::default()
        ));
    }

    #[test]
    fn studio_runtime_context_surfaces_todos_plan_processes_and_architect_gate() {
        let todos = vec![
            TodoItem {
                content: "Wire manage_process".into(),
                active_form: "Wiring manage_process".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "Add schema tests".into(),
                active_form: "Adding schema tests".into(),
                status: TodoStatus::Pending,
            },
        ];
        let pending = PlanProposal {
            objective: "Refactor SSE pump".into(),
            plan_text: "1. Audit\n2. Implement".into(),
        };
        let procs = vec![crate::services::background_process::ProcessInfo {
            id: "proc-123".into(),
            command: "bun run dev".into(),
            pid: 4242,
            started_at: chrono::Utc::now(),
            status: crate::services::background_process::ProcessStatus::Running,
        }];
        let rendered = build_studio_runtime_context(
            None,
            &todos,
            Some(&pending),
            false,
            &procs,
            TaskMode::Architect,
            Some("[Router: Deep Reasoning] — Reason carefully."),
            "",
            true,
            false,
        );
        assert!(rendered.contains("Architect mode disables file mutations"));
        assert!(rendered.contains("`[in_progress]` Wire manage_process"));
        assert!(rendered.contains("Refactor SSE pump"));
        assert!(rendered.contains("id=`proc-123`"));
        assert!(rendered.contains("bun run dev"));
        assert!(rendered.contains("[Router: Deep Reasoning]"));
        assert!(rendered.contains("Verification Requirement (Math & Logic"));
        assert!(rendered.contains("run_code"));

        let coding_rendered = build_studio_runtime_context(
            None,
            &[],
            None,
            false,
            &[],
            TaskMode::Code,
            None,
            "",
            false,
            true,
        );
        assert!(coding_rendered.contains("Code Generation & Verification Loop"));
    }

    #[tokio::test]
    async fn ask_plan_and_build_behave_differently_by_prompt_domain() {
        use crate::tools::need::ToolNeed;

        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));

        // Seed workspace history from an earlier coding turn.
        engine.commit(Message::new(
            Role::Assistant,
            "Updated module:\n```rust\nfn demo() {}\n```",
        ));

        // 1. Ask (General): pure conceptual / general-knowledge prompt gets zero workspace tools
        // even after workspace turns or generic words like "database" / "server".
        let ask_opts = SendMessageOptions {
            mode: Some(TaskMode::General),
            ..Default::default()
        };
        assert_eq!(
            engine.tool_need_for_turn("How do database B-tree indexes work?", &ask_opts),
            ToolNeed::Knowledge
        );
        // Yet explicit local repo paths still get Workspace inspection in Ask.
        assert_eq!(
            engine.tool_need_for_turn("Explain src/chat.rs in this repo", &ask_opts),
            ToolNeed::Workspace
        );

        // 2. Plan (Architect): tour, house, career planning stay clean of repo tools & Build boundary,
        // while codebase architecture planning gets read-only Workspace tools.
        let plan_opts = SendMessageOptions {
            mode: Some(TaskMode::Architect),
            ..Default::default()
        };
        assert_eq!(
            engine.tool_need_for_turn("Plan a 5-day tour of Tokyo", &plan_opts),
            ToolNeed::Knowledge
        );
        assert_eq!(
            engine.tool_need_for_turn("Plan how to build a 2-story house", &plan_opts),
            ToolNeed::Knowledge
        );
        assert_eq!(
            engine.tool_need_for_turn("Analyze src/web/state.rs and plan caching", &plan_opts),
            ToolNeed::Workspace
        );
        let plan_guidance = build_mode_behavior_guidance(
            TaskMode::Architect,
            ToolNeed::Knowledge,
            &plan_opts,
            "Plan a 5-day tour of Tokyo",
        )
        .expect("Plan non-coding guidance");
        assert!(plan_guidance.contains("non-coding"));

        // 3. Build (Code): non-programming prompts stay off tools and emit the Coding-Only boundary;
        // coding tasks remain Workspace-enabled.
        let build_opts = SendMessageOptions {
            mode: Some(TaskMode::Code),
            ..Default::default()
        };
        assert_eq!(
            engine.tool_need_for_turn("Plan a 5-day tour of Tokyo", &build_opts),
            ToolNeed::Knowledge
        );
        let build_boundary = build_mode_behavior_guidance(
            TaskMode::Code,
            ToolNeed::Knowledge,
            &build_opts,
            "Plan a 5-day tour of Tokyo",
        )
        .expect("Build off-domain guidance");
        assert!(build_boundary.contains("Build — Programming & Coding Only"));
        assert_eq!(
            engine.tool_need_for_turn("Write an auth middleware in Rust", &build_opts),
            ToolNeed::Workspace
        );
        assert!(
            build_mode_behavior_guidance(
                TaskMode::Code,
                ToolNeed::Workspace,
                &build_opts,
                "Write an auth middleware in Rust",
            )
            .is_none()
        );
    }

    #[test]
    fn model_output_value_preserves_failure_diagnostics() {
        let mut tc = ToolCallEntry::call("run_code", json!({ "language": "python", "code": "x" }));
        tc.status = ToolStatus::Error;
        tc.error = Some("Code exited with code 1".into());
        tc.output = Some("Language: python (python3)\nExit code: 1\n\n--- stderr ---\nNameError: name 'x' is not defined".into());

        let v = model_output_value(&tc);
        let out = v["output"].as_str().unwrap();
        assert!(out.contains("Error: Code exited with code 1"));
        assert!(out.contains("NameError: name 'x' is not defined"));
    }

    #[test]
    fn append_user_turn_merged_coalesces_consecutive_user_entries() {
        let mut conv = vec![Content::user_text("[Command output from `! echo hi`: hi]")];
        append_user_turn_merged(&mut conv, "what did it print?");
        assert_eq!(conv.len(), 1);
        assert_eq!(conv[0].role, "user");
        assert_eq!(conv[0].parts.len(), 2);
        assert_eq!(
            conv[0].parts[1].text.as_deref(),
            Some("what did it print?")
        );
    }

    #[test]
    fn append_iteration_cap_notice_preserves_strict_function_response_parts() {
        let mut fn_turn = Content::function_responses(vec![(
            "read_file".to_string(),
            json!({ "output": "file body" }),
        )]);
        append_iteration_cap_notice(&mut fn_turn);
        assert_eq!(fn_turn.parts.len(), 1);
        assert!(fn_turn.parts[0].function_response.is_some());
        let out = fn_turn.parts[0]
            .function_response
            .as_ref()
            .unwrap()
            .response["output"]
            .as_str()
            .unwrap();
        assert!(out.contains("file body"));
        assert!(out.contains("Maximum tool iterations reached"));
    }
}
