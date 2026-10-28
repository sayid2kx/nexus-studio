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
use crate::gemini::client::{GeminiClient, StreamChunk};
use crate::gemini::history::build_gemini_history_opts;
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
use tokio_util::sync::CancellationToken;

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
    TurnFinished,
    /// A `!` shell-passthrough run finished (app-side task → UI loop).
    PassthroughDone,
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
    /// Headless/scripted runs have no UI to answer prompts — when set,
    /// every request is auto-approved once (never persisted as a grant).
    auto_approve: RwLock<bool>,
}

#[async_trait::async_trait]
impl crate::types::PermissionGate for UiGate {
    async fn request(&self, req: PermissionRequest) -> PermissionDecision {
        if *self.auto_approve.read() {
            return PermissionDecision::Once;
        }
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
    /// `/compact` 80% hint emitted at most once per session.
    compact_warned: RwLock<bool>,
    /// Structured handoff produced by `/compact` (rides on every turn's
    /// system prompt — no alternation constraints apply there).
    compact_summary: RwLock<Option<String>>,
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

/// Both supported Flash models expose a 1M-token context window.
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

const COMPACT_NOTICE: &str =
    "🗜️ **Context compacted** — the earlier conversation was replaced with the structured summary below (the model sees the summary on every turn). Run `/compact` again at any time.";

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
    if s.chars().count() <= cap {
        return s.to_string();
    }
    let cut: String = s.chars().take(cap).collect();
    format!("{cut}… [output truncated]")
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
        s.push_str(" rethink rounds). Do NOT call think_again again — finalize your best solution now.");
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
    pub fn new(events: mpsc::UnboundedSender<ChatEvent>) -> Self {
        Self {
            events: events.clone(),
            permission: Arc::new(PermissionService::new()),
            store: Arc::new(SessionStore::new()),
            gate: Arc::new(UiGate {
                events,
                resolver: Mutex::new(None),
                auto_approve: RwLock::new(false),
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
            turn_cancel: Mutex::new(tokio_util::sync::CancellationToken::new()),
            compact_warned: RwLock::new(false),
            compact_summary: RwLock::new(None),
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

    /// Headless mode: auto-approve every gated call (session-scoped `Once`,
    /// never persisted) so scripted runs cannot hang on the UI prompt.
    pub fn set_auto_approve(&self, enabled: bool) {
        *self.gate.auto_approve.write() = enabled;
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
        *self.compact_warned.write() = false;
        *self.compact_summary.write() = None;

        let cfg = get_mode_config(stored.mode);
        let welcome = HistoryItem::Welcome(crate::types::WelcomeInfo {
            model: stored.model.display_name().to_string(),
            model_id: stored.model.as_str().to_string(),
            has_api_key: get_api_key().is_some(),
            mode: cfg.name.to_string(),
            mode_icon: cfg.icon.to_string(),
            cwd: None,
            git_branch: None,
            context_file: None,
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
        *self.compact_warned.write() = false;
        *self.compact_summary.write() = None;
        id
    }

    pub fn token_count(&self) -> i64 {
        *self.token_count.read()
    }

    /// Percent of the model context window currently in use (status rail).
    pub fn context_usage_pct(&self) -> i64 {
        context_usage_pct(*self.token_count.read())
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

    /// Summarize the conversation via the model and replace raw history
    /// with a structured-handoff carrier. User-facing notices are committed
    /// by this method; the `Result` reports whether compaction succeeded.
    pub async fn compact_history(self: &Arc<Self>) -> Result<()> {
        let Some(api_key) = get_api_key() else {
            self.add_system_message(
                "⚠️ **GEMINI_API_KEY not set.** Context compaction needs API access.",
            );
            return Ok(());
        };
        let raw = self.snapshot_history();
        let turns = raw.iter().filter(|m| m.role != Role::System).count();
        if turns < 4 {
            self.add_system_message(
                "Nothing to compact yet — the conversation is too short.",
            );
            return Ok(());
        }

        // `format_previous_context` already budgets the transcript (20k
        // chars / 2k per tool output) — exactly the summarizer input we want.
        let transcript = crate::utils::context_bridge::format_previous_context(&raw);
        let req = GenerateRequest {
            model: *self.model.read(),
            system_instruction: COMPACT_SYSTEM_PROMPT.to_string(),
            tools: Vec::new(),
            temperature: Some(0.2),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
        };
        let client = self.client_for_key(&api_key);
        let cancel = CancellationToken::new();
        let mut text = String::new();
        let round = client
            .stream_generate(
                &req,
                &[Content::user_text(&format!("{COMPACT_USER_HEADER}\n\n{transcript}"))],
                &cancel,
                &mut |chunk: StreamChunk| match chunk {
                    StreamChunk::Text(s) | StreamChunk::Thought(s) => text.push_str(s),
                },
            )
            .await
            .map_err(|e| anyhow!("compaction request failed: {e:#}"))?;
        let summary = crate::utils::model_text::sanitize_model_text(&text);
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
        let _ = self.events.send(ChatEvent::HistoryCommitted(HistoryItem::Message(
            Message::new(Role::System, format!("{COMPACT_NOTICE}\n\n{display_summary}")),
        )));
        *self.compact_summary.write() = Some(summary);
        *self.compact_warned.write() = false;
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

    // ── `!` shell passthrough commit ──────────────────────────────────

    /// Commit a user-run shell command: display content `! cmd`, and a
    /// `model_prompt` carrying the sanitized output so the model can build
    /// on the result in the next turn. A compact system notice shows the
    /// result inline.
    pub fn commit_shell_command(&self, report: &ShellRunReport) {
        let status = report.status_label();
        let model_body = report.combined_capped(SHELL_MODEL_CAP_CHARS);
        let mut msg = Message::new(Role::User, format!("! {}", report.command));
        msg.model_prompt = Some(format!(
            "[The user ran this shell command directly via nexus `!` passthrough.]\n\
             Command: `{cmd}` — exit status: {status}.\n\
             ```text\n{model_body}\n```",
            cmd = report.command
        ));
        self.commit(msg);
        self.add_system_message(format!(
            "**`{}`** · {}\n```text\n{}\n```",
            report.command,
            status,
            report.combined_capped(SHELL_DISPLAY_CAP_CHARS),
        ));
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

        // ── Auto-compaction: summarize & free context before the window
        // chokes (SOTA behavior — long sessions never silently degrade) ──
        if self.should_auto_compact() {
            let tokens = *self.token_count.read();
            self.add_system_message(format!(
                "🗜️ **Auto-compacting context** — {}% of the model window in use ({} tokens). Summarizing the conversation…",
                context_usage_pct(tokens),
                crate::ui::status_bar::format_tokens(tokens),
            ));
            // A failed compaction must never kill the turn: the history is
            // untouched and the notice above explains what happened.
            let _ = self.compact_history().await;
        }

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
        let system_instruction = match crate::services::project_context::load(&cwd_path) {
            Some(ctx) => format!(
                "{base_system}\n\n{}",
                crate::services::project_context::system_prompt_section(&ctx)
            ),
            None => base_system,
        };
        // Compacted-session summary (from `/compact` / auto-compaction)
        // rides on the system prompt — never pruned by the history builder.
        let system_instruction = match self.compact_summary.read().clone() {
            Some(summary) => format!("{system_instruction}\n\n{}", compact_summary_section(&summary)),
            None => system_instruction,
        };
        let req = GenerateRequest {
            model: target_model,
            system_instruction,
            tools: crate::tools::definitions::tool_declarations_with_control(),
            temperature: get_mode_config(target_mode).temperature.or(Some(DEFAULT_TEMPERATURE)),
            top_p: Some(DEFAULT_TOP_P),
            max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
        };

        // ── Validated alternating contents (excludes the just-pushed user
        // message — mirrors TS buildGeminiHistory(raw.slice(0, -1))) ──
        // Trailing-user pruning is disabled here: this path immediately
        // appends the fresh user prompt, so carrier turns right before it
        // (compaction markers, `!` shell results) must survive.
        let raw = self.snapshot_history();
        let mut conversation = build_gemini_history_opts(&raw[..raw.len() - 1], true);
        conversation.push(Content::user_text(&effective_prompt));

        let client = self.client_for_key(&api_key);

        // ── First streamed round (with transient retry) ──
        let RoundReport { mut round, thinking_ms: first_thinking_ms } =            self.stream_round_with_retry(&client, &req, &conversation).await?;
        conversation.push(model_turn_content(&round));

        // Token accounting only resets on real usage data — a cancelled turn
        // (no usage chunk streamed) keeps the previous count.
        let mut context_tokens =
            round_total_tokens_opt(&round).unwrap_or_else(|| *self.token_count.read());

        // ── Multi-round tool loop for the draft (port of executeToolCalls) ──
        let env = ToolLoopEnv {
            slots: Arc::new(RwLock::new(Vec::new())),
            tool_ctx: crate::types::ToolContext {
                cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
                prompt: self.gate.clone(),
            },
            cancel: cancel.clone(),
        };
        let (draft_extra, draft_tokens) = self
            .continue_with_tools(&client, &req, &mut conversation, &mut round, &env)
            .await?;
        if let Some(t) = draft_tokens {
            context_tokens = t;
        }

        // Draft chat canvas (TS finalize rule): with tool rounds, the
        // committed draft starts at the first post-tool round (round-1
        // chatter was streamed but never committed); without, the streamed
        // draft text itself.
        let draft_canvas: String = if draft_extra.is_empty() {
            round.text.clone()
        } else {
            draft_extra.concat()
        };
        let sanitized_draft = crate::utils::model_text::sanitize_model_text(&draft_canvas);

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
                first_thinking_ms,
                env.slots.read().clone(),
                true,
            );
        }

        // ── End-of-turn housekeeping ──
        let _ = self.events.send(ChatEvent::Thinking(false));
        if !env.slots.read().is_empty() {
            let _ = self.events.send(ChatEvent::ToolCallsUpdated(Arc::new(Vec::new())));
        }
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
                crate::ui::status_bar::format_tokens(context_tokens),
                (AUTO_COMPACT_RATIO * 100.0) as u32,
            ));
        }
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
        let _ = engine.events.send(ChatEvent::ToolCallsUpdated(Arc::new(slots.read().clone())));

        // Checkpoint (SOTA `/undo`): snapshot the target before every gated
        // file mutation. Best-effort — a snapshot failure never blocks the
        // tool. The permission service resolves the exact absolute target.
        if matches!(entry.name.as_str(), "write_file" | "edit_file") {
            if let Some(req) = engine.permission.find_permission_request(&entry.name, &entry.args) {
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
        }

        let started = std::time::Instant::now();
        let result = execute_tool(
            &crate::types::ToolCall { name: entry.name.clone(), args: entry.args.clone() },
            &ctx,
        )
        .await;

        // Project memory hygiene: a successful write to NEXUS.md invalidates
        // the cached context so the next turn picks up the new content.
        if result.success
            && entry.name == "write_file"
            && entry.args.get("path").and_then(|p| p.as_str()).is_some_and(|p| {
                std::path::Path::new(p)
                    .file_name()
                    .is_some_and(|f| f == crate::services::project_context::CONTEXT_FILE_NAME)
            })
        {
            crate::services::project_context::invalidate(&ctx.cwd);
        }

        {
            let mut w = slots.write();
            let slot = &mut w[idx];
            slot.status =
                if result.success { ToolStatus::Done } else { ToolStatus::Error };
            slot.output = result.output.clone();
            slot.error = result.error.clone();
            slot.duration_ms = Some(started.elapsed().as_millis() as u64);
        }
        let _ = engine.events.send(ChatEvent::ToolCallsUpdated(Arc::new(slots.read().clone())));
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
        let sanitized = crate::utils::model_text::sanitize_model_text(text);
        if sanitized.is_empty() && !allow_empty {
            return false;
        }
        let mut message = Message::new(Role::Assistant, sanitized);
        message.turn_started_at = Some(identity.epoch);
        message.thinking_ms = thinking_ms;
        message.total_ms = Some(started.elapsed().as_millis() as i64);
        message.model_id = Some(identity.model.as_str().into());
        message.mode_id = Some(identity.mode.as_str().into());
        if !tool_calls.is_empty() {
            message.tool_calls = tool_calls;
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
    ) -> Result<(Vec<String>, Option<i64>)> {
        let slots = &env.slots;
        let tool_ctx = env.tool_ctx.clone();
        let cancel = env.cancel.clone();
        let mut extra_texts: Vec<String> = Vec::new();
        let mut tokens: Option<i64> = None;
        let mut fcs = std::mem::take(&mut round.function_calls);
        if fcs.is_empty() {
            return Ok((extra_texts, tokens));
        }

        let mut iteration = 0usize;

        // Esc-to-stop: `!cancel.is_cancelled()` — once the interrupt
        // lands, no further model rounds start and the caller finalizes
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
            let snapshot: std::sync::Arc<Vec<ToolCallEntry>> =
                Arc::new(slots.read().clone());
            let _ = self.events.send(ChatEvent::ToolCallsUpdated(snapshot));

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

            // ── `think_again` budget (model-decided rethink): each grant
            // costs one extra agent round; past `RETHINK_MAX_ROUNDS` the
            // ack flips to a finalize directive so the loop cannot run
            // away. Slot output is rewritten so the UI row and the
            // function response stay in agreement.
            let mut grants = {
                let r = slots.read();
                r[..base].iter().filter(|e| e.name == "think_again").count()
            };
            {
                let mut w = slots.write();
                for e in w[base..].iter_mut() {
                    if e.name != "think_again" {
                        continue;
                    }
                    grants += 1;
                    let reason =
                        e.args.get("reason").and_then(serde_json::Value::as_str).unwrap_or("");
                    e.output = Some(rethink_response(grants, reason));
                }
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
            let rep = self.stream_round_with_retry(client, req, conversation).await?;
            if let Some(t) = round_total_tokens_opt(&rep.round) {
                tokens = Some(t);
            }
            extra_texts.push(rep.round.text.clone());
            conversation.push(model_turn_content(&rep.round));
            fcs = rep.round.function_calls;
        }
        Ok((extra_texts, tokens))
    }

    /// Streams one round; forwards chunks to the UI. Answer text flips the
    /// thinking flag off at the FIRST text token; reasoning summaries stream
    /// as `ThoughtDelta` and measure the *actual* thinking phase (first
    /// thought → first text token — not the turn-start timer, which mostly
    /// measures network + queueing). Bound to the engine's per-turn token so
    /// an Esc interrupt reaches the SSE stream (client returns the partial
    /// round; caller sees the cancel).
    async fn stream_round(
        &self,
        client: &GeminiClient,
        req: &GenerateRequest,
        contents: &[Content],
    ) -> Result<RoundReport> {
        let cancel = self.turn_cancel.lock().clone();
        let events = self.events.clone();
        let first_text: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
        let first_thought: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
        let started = std::time::Instant::now();
        let text_ref = first_text.clone();
        let thought_ref = first_thought.clone();
        let round = client
            .stream_generate(req, contents, &cancel, &mut move |chunk: StreamChunk| {
                match chunk {
                    StreamChunk::Thought(s) => {
                        let mut t = thought_ref.lock();
                        if t.is_none() {
                            *t = Some(std::time::Instant::now());
                        }
                        drop(t);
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
                        let _ = events.send(ChatEvent::StreamDelta(s.to_string()));
                    }
                }
            })
            .await?;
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

/// Per-turn assistant-bubble identity (shared by draft/rethink bubbles).
struct TurnIdentity {
    epoch: i64,
    model: GeminiModel,
    mode: TaskMode,
}

/// Shared tool-loop environment: the call slots the UI observes, the
/// execution context, and the Esc-to-stop token.
struct ToolLoopEnv {
    slots: Arc<RwLock<Vec<ToolCallEntry>>>,
    tool_ctx: crate::types::ToolContext,
    cancel: CancellationToken,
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
        assert!(!*engine.gate.auto_approve.read());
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
        assert!(!engine.should_auto_compact(), "empty session never auto-compacts");
        assert!(!engine.should_auto_compact_at_tokens(0));
        assert!(!engine.should_auto_compact_at_tokens((CONTEXT_WINDOW_TOKENS as f64 * 0.84) as i64));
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
        assert_eq!(capped.chars().count(), 100 + "… [output truncated]".chars().count());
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
        let to = ShellRunReport { timed_out: true, exit_code: 124, ..ok };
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
            Some(ChatEvent::HistoryCommitted(HistoryItem::Message(m))) => m,
            _ => panic!("expected user message commit first"),
        };
        assert_eq!(user.role, Role::User);
        assert_eq!(user.content, "! echo hi");
        let prompt = user.model_prompt.as_deref().expect("model prompt carries output");
        assert!(prompt.contains("echo hi"));
        assert!(prompt.contains("hi\n"));
        assert!(prompt.contains("exit status: exit 0"));
        let _ = match rx.recv().await {
            Some(ChatEvent::HistoryCommitted(HistoryItem::Message(m))) => m,
            _ => panic!("expected system notice second"),
        };
        // The send-message path builds history from raw minus the fresh
        // prompt with trailing-user pruning off — the shell carrier must
        // survive so the model sees the output next turn.
        let history = crate::gemini::history::build_gemini_history_opts(
            &engine.snapshot_history(),
            true,
        );
        assert_eq!(history.len(), 1);
        assert!(history[0].parts[0].text.as_deref().unwrap().contains("hi\n"));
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
        let raw = vec![Message::new(Role::User, "asked"), Message::new(Role::System, "notice")];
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
