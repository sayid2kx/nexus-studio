//! Web server state — the single `ChatEngine` this process serves, the event
//! bus that fans engine events out to every connected browser, and the
//! snapshot builders (`/api/state` + `sessionStarted` welcome).

use crate::chat::ChatEngine;
use crate::config::gemini::{get_api_key, get_model_detail};
use crate::config::modes::get_mode_config;
use crate::services::{git_review::get_current_branch_raw, project_context};
use crate::types::{GoalState, HistoryItem, StoredSessionSummary, TaskMode, WelcomeInfo};
use once_cell::sync::Lazy;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

/// Default bind address (`NEXUS_WEB_ADDR` overrides).
pub const DEFAULT_ADDR: &str = "127.0.0.1:7421";
/// Event bus capacity — roomy enough that a fast turn cannot lag a live SSE
/// subscriber during normal streaming; lags still degrade gracefully.
///
/// Payloads are `Arc<str>`: a fan-out to N tabs clones N refcounts, never N
/// copies of the JSON body, and the ring retains one shared payload per frame.
pub const BUS_CAPACITY: usize = 512;
/// Keep browser state and session-load payloads bounded while allowing the
/// transcript to fetch older messages on demand.
pub const HISTORY_PAGE_SIZE: usize = 100;
/// Maximum events the pump drains per wake-up. Batching is what turns a burst
/// of stream chunks into one SSE frame and collapses superseded snapshots.
const PUMP_BATCH_MAX: usize = 256;
/// Workspace facts (git branch + project memory file) change rarely but cost
/// two filesystem probes and a git process per snapshot. Cache them briefly:
/// reconnects and resyncs arrive in bursts and must not fork a process each.
const WORKSPACE_FACTS_TTL: Duration = Duration::from_secs(5);

/// Shared server state.
pub struct AppState {
    /// The engine this server exposes to connected browsers.
    pub engine: Arc<ChatEngine>,
    /// Pre-serialized JSON envelopes (fan-out to SSE subscribers).
    pub bus: broadcast::Sender<Arc<str>>,
    /// Workspace root: the cwd the server booted in.
    pub cwd: PathBuf,
    /// Turn latch: one in-flight user turn at a time, expressed as a 409 for
    /// concurrent browser submissions.
    pub busy: AtomicBool,
    /// Latest autonomous-goal snapshot shown in the browser.
    pub goal: parking_lot::RwLock<Option<GoalState>>,
    /// Cancellation handle for a running autonomous goal.
    pub goal_cancel: parking_lot::Mutex<Option<CancellationToken>>,
    /// Optional bearer auth token required to access the API.
    pub auth_token: Option<String>,
    /// Active authenticated session tokens.
    pub session_tokens: Arc<parking_lot::RwLock<std::collections::HashSet<String>>>,
}

impl AppState {
    pub fn new(
        engine: Arc<ChatEngine>,
        bus: broadcast::Sender<Arc<str>>,
        cwd: PathBuf,
    ) -> Arc<Self> {
        let auth_token = std::env::var("NEXUS_AUTH_TOKEN").ok().filter(|s| !s.trim().is_empty());
        Self::with_auth(engine, bus, cwd, auth_token)
    }

    pub fn with_auth(
        engine: Arc<ChatEngine>,
        bus: broadcast::Sender<Arc<str>>,
        cwd: PathBuf,
        auth_token: Option<String>,
    ) -> Arc<Self> {
        let mut initial_tokens = std::collections::HashSet::new();
        if let Some(ref tok) = auth_token {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                initial_tokens.insert(trimmed.to_string());
            }
        }
        Arc::new(Self {
            engine,
            bus,
            cwd,
            busy: AtomicBool::new(false),
            goal: parking_lot::RwLock::new(None),
            goal_cancel: parking_lot::Mutex::new(None),
            auth_token,
            session_tokens: Arc::new(parking_lot::RwLock::new(initial_tokens)),
        })
    }

    /// Checks if a given auth token matches either the static token or an active session token.
    pub fn is_token_valid(&self, token: &str) -> bool {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return false;
        }
        if self
            .session_tokens
            .read()
            .iter()
            .any(|candidate| crate::crypto::pqc::constant_time_str_eq(candidate, trimmed))
        {
            return true;
        }
        if let Some(ref root_tok) = self.auth_token
            && crate::crypto::pqc::constant_time_str_eq(root_tok.trim(), trimmed)
        {
            return true;
        }
        false
    }

    /// Adds a newly authenticated session token.
    pub fn add_session_token(&self, token: String) {
        let trimmed = token.trim().to_string();
        if !trimmed.is_empty() {
            self.session_tokens.write().insert(trimmed);
        }
    }

    /// Removes/revokes a session token.
    pub fn remove_session_token(&self, token: &str) {
        self.session_tokens.write().remove(token.trim());
    }

    /// Publish one already-serialized envelope to every subscriber.
    pub fn publish(&self, envelope: impl Into<Arc<str>>) {
        // Sending only fails when no subscriber exists — normal while
        // nothing has the SSE stream open.
        let _ = self.bus.send(envelope.into());
    }

    /// Publish [`crate::chat::ChatEvent`] as JSON.
    pub fn publish_event(&self, ev: crate::chat::ChatEvent) {
        self.publish(super::conv::event_to_json_string(&ev));
    }

    /// Busy latch helpers (single-turn invariant).
    pub fn try_claim_busy(&self) -> bool {
        self.claim_busy(None)
    }

    pub fn try_claim_goal(&self, cancel: CancellationToken) -> bool {
        self.claim_busy(Some(cancel))
    }

    fn claim_busy(&self, goal_cancel: Option<CancellationToken>) -> bool {
        // Serialize the claim against `cancel_goal`: the goal token must be
        // stored before any cancel can observe the claimed latch, so an Esc
        // in the start-up window can never fall through to a dead path.
        let mut slot = self.goal_cancel.lock();
        if self.busy.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return false;
        }
        // A fresh Esc-to-stop token exists from the moment the turn is
        // claimed — a cancel landing before the spawned turn starts still
        // stops THIS turn (never the previous one).
        self.engine.refresh_turn_cancel();
        *slot = goal_cancel;
        drop(slot);
        self.publish(r#"{"type":"busy","busy":true}"#);
        true
    }

    pub fn release_busy(&self) {
        *self.goal_cancel.lock() = None;
        if self
            .busy
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            self.publish(r#"{"type":"busy","busy":false}"#);
        }
    }

    /// RAII busy latch: a spawned turn (or plan loop) that panics still
    /// releases the latch when its task unwinds, so the composer can never
    /// stay disabled forever.
    pub fn busy_guard(self: &Arc<Self>) -> BusyGuard {
        BusyGuard(self.clone())
    }

    pub fn publish_goal(&self, goal: GoalState) {
        let payload = json!({ "type": "goal", "state": super::conv::goal_to_json(&goal) });
        *self.goal.write() = Some(goal);
        self.publish(payload.to_string());
    }

    pub fn clear_goal(&self) {
        *self.goal.write() = None;
        self.publish(r#"{"type":"goal","state":null}"#);
    }

    pub fn cancel_goal(&self) -> bool {
        let guard = self.goal_cancel.lock();
        let Some(cancel) = guard.as_ref() else {
            return false;
        };
        cancel.cancel();
        true
    }
}

/// Releases the turn latch on drop (normal completion, cancellation, panic).
pub struct BusyGuard(Arc<AppState>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.release_busy();
    }
}

// ─────────────────────────────────────────────
// Welcome card (App.push_welcome parity, browser edition)
// ─────────────────────────────────────────────

/// Build the default session-start welcome info.
///
/// Mirrors the browser-facing fields of `App::push_welcome`: model, mode,
/// API-key state, home-abbreviated cwd, git branch, and project memory.
pub async fn welcome_info(cwd: &Path) -> WelcomeInfo {
    let model = crate::config::gemini::DEFAULT_MODEL;
    let mode = TaskMode::default();
    let cfg = get_mode_config(mode);
    let (git_branch, context_file) = workspace_facts(cwd).await;
    WelcomeInfo {
        model: get_model_detail(model).name.to_string(),
        model_id: model.as_str().to_string(),
        has_api_key: get_api_key().is_some(),
        mode: cfg.name.to_string(),
        mode_icon: cfg.icon.to_string(),
        cwd: Some(crate::utils::path::abbreviate_home(cwd)),
        git_branch,
        context_file,
    }
}

/// Live variant: reads the engine's current model/mode (after a session
/// load, the welcome card must show the session's choices, not defaults).
pub async fn welcome_for_engine(cwd: &Path, engine: &ChatEngine) -> WelcomeInfo {
    let model = *engine.model.read();
    let mode = *engine.mode.read();
    let cfg = get_mode_config(mode);
    let (git_branch, context_file) = workspace_facts(cwd).await;
    WelcomeInfo {
        model: get_model_detail(model).name.to_string(),
        model_id: model.as_str().to_string(),
        has_api_key: get_api_key().is_some(),
        mode: cfg.name.to_string(),
        mode_icon: cfg.icon.to_string(),
        cwd: Some(crate::utils::path::abbreviate_home(cwd)),
        git_branch,
        context_file,
    }
}

/// Both lookups can touch the filesystem and the git executable. Keep cold
/// workspace reads off Tokio worker threads; the project-memory loader is
/// cached itself, while the branch lookup stays fresh but short-TTL cached
/// here (a reconnect burst used to fork `git` once per snapshot).
async fn workspace_facts(cwd: &Path) -> (Option<String>, Option<String>) {
    struct Cached {
        at: Instant,
        cwd: PathBuf,
        facts: (Option<String>, Option<String>),
    }
    static CACHE: Lazy<parking_lot::Mutex<Option<Cached>>> =
        Lazy::new(|| parking_lot::Mutex::new(None));

    if let Some(hit) = CACHE.lock().as_ref()
        && hit.cwd == cwd
        && hit.at.elapsed() < WORKSPACE_FACTS_TTL
    {
        return hit.facts.clone();
    }
    let owned = cwd.to_path_buf();
    let facts = tokio::task::spawn_blocking(move || {
        (
            get_current_branch_raw(&owned),
            project_context::load(&owned).map(|context| context.file_name.clone()),
        )
    })
    .await
    .unwrap_or_default();
    *CACHE.lock() = Some(Cached {
        at: Instant::now(),
        cwd: cwd.to_path_buf(),
        facts: facts.clone(),
    });
    facts
}

// ─────────────────────────────────────────────
// Event pump — engine receiver → broadcast bus
// ─────────────────────────────────────────────

/// Drive the engine's event queue into the fan-out bus. Runs for the whole
/// process lifetime.
///
/// `pop_batch` hands over a burst in one lock; [`coalesce`] then turns that
/// burst into as few SSE frames as possible: adjacent stream deltas merge,
/// superseded full snapshots (tool calls, tokens, todos) collapse to the last
/// one. One ordered queue means the frames the browser receives keep engine
/// order — the transcript is append-only, so reordering would corrupt it.
pub fn spawn_pump(queue: Arc<crate::chat::ChatEventQueue>, bus: broadcast::Sender<Arc<str>>) {
    tokio::spawn(async move {
        loop {
            report_drops(&queue, &bus);
            if queue.is_empty() {
                queue.wait().await;
                // New events land between the emptiness check and the wait:
                // `Notify` keeps a permit, so this cannot miss them, and the
                // next loop iteration reports any lost deltas first.
                continue;
            }
            let batch = queue.pop_batch(PUMP_BATCH_MAX);
            if batch.is_empty() {
                continue;
            }
            for event in coalesce(batch) {
                let _ = bus.send(Arc::from(super::conv::event_to_json_string(&event)));
            }
        }
    });
}

fn report_drops(queue: &crate::chat::ChatEventQueue, bus: &broadcast::Sender<Arc<str>>) {
    let missed = queue.take_dropped();
    if missed > 0 {
        let _ = bus.send(Arc::from(
            json!({ "type": "lagged", "missed": missed }).to_string(),
        ));
    }
}

/// Merge a burst of engine events without changing observable state:
/// adjacent deltas concatenate (same text, one frame), adjacent full
/// snapshots keep the newest (each supersedes the previous wholesale).
/// Everything else is an ordering barrier and stays exactly where it was.
pub fn coalesce(batch: Vec<crate::chat::ChatEvent>) -> Vec<crate::chat::ChatEvent> {
    use crate::chat::ChatEvent;

    let mut out: Vec<ChatEvent> = Vec::with_capacity(batch.len());
    for event in batch {
        match event {
            ChatEvent::StreamDelta(text) => match out.last_mut() {
                Some(ChatEvent::StreamDelta(prev)) => prev.push_str(&text),
                _ => out.push(ChatEvent::StreamDelta(text)),
            },
            ChatEvent::ThoughtDelta(text) => match out.last_mut() {
                Some(ChatEvent::ThoughtDelta(prev)) => prev.push_str(&text),
                _ => out.push(ChatEvent::ThoughtDelta(text)),
            },
            ChatEvent::ToolCallsUpdated(calls) => match out.last_mut() {
                Some(slot @ ChatEvent::ToolCallsUpdated(_)) => {
                    *slot = ChatEvent::ToolCallsUpdated(calls);
                }
                _ => out.push(ChatEvent::ToolCallsUpdated(calls)),
            },
            ChatEvent::TokensUpdated(used) => match out.last_mut() {
                Some(slot @ ChatEvent::TokensUpdated(_)) => {
                    *slot = ChatEvent::TokensUpdated(used);
                }
                _ => out.push(ChatEvent::TokensUpdated(used)),
            },
            ChatEvent::Thinking(active) => match out.last_mut() {
                Some(slot @ ChatEvent::Thinking(_)) => {
                    *slot = ChatEvent::Thinking(active);
                }
                _ => out.push(ChatEvent::Thinking(active)),
            },
            ChatEvent::TodoUpdated(todos) => match out.last_mut() {
                Some(slot @ ChatEvent::TodoUpdated(_)) => {
                    *slot = ChatEvent::TodoUpdated(todos);
                }
                _ => out.push(ChatEvent::TodoUpdated(todos)),
            },
            ChatEvent::GoalUpdated(goal) => match out.last_mut() {
                Some(slot @ ChatEvent::GoalUpdated(_)) => {
                    *slot = ChatEvent::GoalUpdated(goal);
                }
                _ => out.push(ChatEvent::GoalUpdated(goal)),
            },
            other => out.push(other),
        }
    }
    out
}

// ─────────────────────────────────────────────
// Snapshot builders
// ─────────────────────────────────────────────

/// Bounded session snapshot for boot / reconnect. Older transcript pages are
/// fetched on demand by the browser.
pub async fn build_state(state: &AppState) -> Value {
    let engine = &state.engine;
    let model = *engine.model.read();
    let mode = *engine.mode.read();
    let sessions = session_summaries(state, 30).await.unwrap_or_default();
    let (git_branch, context_file) = workspace_facts(&state.cwd).await;
    let history_page = engine.snapshot_history_page(None, HISTORY_PAGE_SIZE);
    let history_before = history_page.before;
    let history_has_more = history_page.has_more;
    let history = serde_json::to_value(history_page.messages).unwrap_or_default();
    // In-flight turn: SSE has no replay, so a reconnect (or a second tab)
    // would otherwise show a bare spinner mid-answer. The browser merges
    // these into its live zone; they are empty while idle.
    let live = engine.live_turn();
    json!({
        "sessionId": engine.session_id_snapshot(),
        "sessionTitle": engine.session_title(),
        "model": model.as_str(),
        "modelName": get_model_detail(model).name,
        "mode": mode.as_str(),
        "modeName": get_mode_config(mode).name,
        "tokensUsed": engine.token_count(),
        "contextWindow": crate::chat::CONTEXT_WINDOW_TOKENS,
        "busy": state.busy.load(std::sync::atomic::Ordering::Acquire),
        "planRunning": engine.plan_running(),
        "goal": state.goal.read().as_ref().map(super::conv::goal_to_json),
        "autoMode": engine.auto_mode(),
        "hasApiKey": get_api_key().is_some(),
        "cwd": crate::utils::path::abbreviate_home(&state.cwd),
        "gitBranch": git_branch,
        "contextFile": context_file,
        "history": history,
        "historyBefore": history_before,
        "historyHasMore": history_has_more,
        "liveDraft": live.draft,
        "liveThought": live.thought,
        "liveTools": serde_json::to_value(live.tools).unwrap_or_default(),
        "todos": super::conv::todos_to_json(&engine.todos()),
        // A refreshed/again-connected tab re-attaches the open dialogs —
        // the snapshot is their only source of truth (SSE has no replay).
        "pendingPermission": engine.pending_permission().map(|p| json!({
            "id": p.id, "tool": p.tool, "action": p.action, "target": p.target, "preview": p.preview,
        })),
        "pendingQuestion": engine.pending_question().map(|q| json!({
            "id": q.id,
            "questions": q.questions,
        })),
        "pendingPlan": engine.pending_plan().map(|p| json!({
            "objective": p.objective,
            "planText": p.plan_text,
        })),
        "sessions": serde_json::to_value(sessions).unwrap_or_default(),
    })
}

/// Current sessions (most recently updated first — `SessionStore` order).
pub async fn session_summaries(
    state: &AppState,
    limit: u32,
) -> anyhow::Result<Vec<StoredSessionSummary>> {
    // This is a browser sidebar, not an export API — clamp the page size.
    // (`limit=0` used to mean "no limit" in Mongo and dumped everything.)
    let limit = limit.clamp(1, 100);
    // Reconnects arrive in bursts; cache the sidebar for a few seconds so a
    // stale Mongo never stalls every resync behind the server-selection
    // timeout.
    struct Cached {
        at: Instant,
        value: Vec<StoredSessionSummary>,
    }
    static CACHE: Lazy<parking_lot::Mutex<Option<Cached>>> = Lazy::new(|| parking_lot::Mutex::new(None));
    if let Some(hit) = CACHE.lock().as_ref()
        && hit.at.elapsed() < WORKSPACE_FACTS_TTL
    {
        return Ok(hit.value.clone());
    }
    let fetched = {
        let engine = state.engine.clone();
        let fetch = async move { engine.store.list_sessions(limit).await };
        match tokio::time::timeout(Duration::from_millis(500), fetch).await {
            Ok(Ok(sessions)) => sessions,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Ok(CACHE.lock().as_ref().map(|c| c.value.clone()).unwrap_or_default()),
        }
    };
    *CACHE.lock() = Some(Cached {
        at: Instant::now(),
        value: fetched.clone(),
    });
    Ok(fetched)
}

/// `historyBatch` payload — the engine returns the welcome + messages that
/// replace the browser transcript wholesale (session load semantics).
pub fn history_batch_value(items: Vec<HistoryItem>) -> Value {
    serde_json::to_value(items).unwrap_or_default()
}

/// Bounded message page for a scrollback request.
pub fn history_page_value(session_id: String, page: crate::chat::HistoryPage) -> Value {
    json!({
        "sessionId": session_id,
        "before": page.before,
        "hasMore": page.has_more,
        "items": page.messages,
    })
}

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;
    use crate::types::{HistoryItem, Message, Role, TodoStatus, WelcomeInfo};

    fn test_state() -> Arc<AppState> {
        let (tx, _rx) = mpsc::unbounded_channel(); // engine keeps its own clone alive
        let engine = Arc::new(ChatEngine::new(tx));
        let (bus, _) = broadcast::channel(BUS_CAPACITY);
        AppState::new(engine, bus, PathBuf::from("/tmp/opencode"))
    }

    #[tokio::test]
    async fn busy_latch_gates_a_single_turn() {
        let st = test_state();
        assert!(st.try_claim_busy(), "first claim wins");
        assert!(
            !st.try_claim_busy(),
            "second claim during a turn is rejected"
        );
        st.release_busy();
        assert!(st.try_claim_busy(), "release re-arms the latch");
        st.release_busy();
    }

    #[tokio::test]
    async fn snapshot_shape_is_complete() {
        let st = test_state();
        st.engine.update_todo_state(vec![crate::types::TodoItem {
            content: "t".into(),
            active_form: "t".into(),
            status: TodoStatus::Pending,
        }]);
        let v = build_state(&st).await;
        assert!(v["sessionId"].as_str().unwrap().len() >= 16);
        assert_eq!(v["sessionTitle"], "New Session");
        assert_eq!(v["model"], "gemini-flash-lite-latest");
        assert_eq!(v["mode"], "code");
        assert_eq!(v["contextWindow"], 1_048_576);
        assert_eq!(v["busy"], false);
        assert_eq!(v["todos"][0]["content"], "t");
        // No pending plan on a fresh engine.
        assert_eq!(v["pendingPlan"], serde_json::Value::Null);
        // cwd is abbreviation-tested further in welcome tests.
        assert_eq!(v["cwd"], "/tmp/opencode");
    }

    #[tokio::test]
    async fn reconnect_snapshot_carries_the_in_flight_turn() {
        let st = test_state();
        let engine = &st.engine;
        engine.append_live_delta("partial ");
        engine.append_live_delta("answer");
        engine.append_live_thought("pondering");
        engine.push_live_tool(crate::types::ToolCallEntry::call(
            "read_file",
            json!({ "path": "src/lib.rs" }),
        ));

        let snapshot = build_state(&st).await;
        assert_eq!(snapshot["liveDraft"], "partial answer");
        assert_eq!(snapshot["liveThought"], "pondering");
        assert_eq!(snapshot["liveTools"][0]["name"], "read_file");
        assert_eq!(snapshot["liveTools"][0]["status"], "pending");

        engine.reset_live_turn();
        let idle = build_state(&st).await;
        assert_eq!(idle["liveDraft"], "");
        assert_eq!(idle["liveThought"], "");
        assert_eq!(idle["liveTools"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn coalesce_merges_deltas_and_keeps_the_newest_snapshot() {
        use crate::chat::ChatEvent;
        let batch = vec![
            ChatEvent::StreamDelta("Hel".into()),
            ChatEvent::StreamDelta("lo".into()),
            ChatEvent::ThoughtDelta("thi".into()),
            ChatEvent::ThoughtDelta("nk".into()),
            ChatEvent::TokensUpdated(10),
            ChatEvent::TokensUpdated(20),
            ChatEvent::Thinking(true),
            ChatEvent::Thinking(false),
            ChatEvent::TurnFinished,
            ChatEvent::StreamDelta("after".into()),
        ];
        let out = coalesce(batch);
        assert_eq!(out.len(), 6, "two delta runs + three collapsed snapshots");
        assert!(matches!(&out[0], ChatEvent::StreamDelta(text) if text == "Hello"));
        assert!(matches!(&out[1], ChatEvent::ThoughtDelta(text) if text == "think"));
        assert!(matches!(&out[2], ChatEvent::TokensUpdated(20)));
        assert!(matches!(&out[3], ChatEvent::Thinking(false)));
        assert!(matches!(&out[4], ChatEvent::TurnFinished));
        assert!(matches!(&out[5], ChatEvent::StreamDelta(text) if text == "after"));
    }

    #[test]
    fn coalesce_never_merges_across_ordering_barriers() {
        use crate::chat::ChatEvent;
        let out = coalesce(vec![
            ChatEvent::StreamDelta("a".into()),
            ChatEvent::ToolCallsUpdated(Arc::new(Vec::new())),
            ChatEvent::StreamDelta("b".into()),
            ChatEvent::ToolCallsUpdated(Arc::new(vec![crate::types::ToolCallEntry::call(
                "read_file",
                json!({ "path": "a" }),
            )])),
        ]);
        assert_eq!(out.len(), 4, "nothing merges across the tool snapshots");
        assert!(matches!(&out[0], ChatEvent::StreamDelta(t) if t == "a"));
        assert!(matches!(&out[1], ChatEvent::ToolCallsUpdated(calls) if calls.is_empty()));
        assert!(matches!(&out[2], ChatEvent::StreamDelta(t) if t == "b"));
        assert!(matches!(&out[3], ChatEvent::ToolCallsUpdated(calls) if calls.len() == 1));
    }

    #[tokio::test]
    async fn reconnect_snapshot_contains_only_latest_history_page() {
        let st = test_state();
        for i in 0..105 {
            st.engine
                .commit(Message::new(Role::User, format!("message {i}")));
        }

        let snapshot = build_state(&st).await;
        assert_eq!(
            snapshot["history"].as_array().unwrap().len(),
            HISTORY_PAGE_SIZE
        );
        assert_eq!(snapshot["historyBefore"], 5);
        assert_eq!(snapshot["historyHasMore"], true);
        assert_eq!(snapshot["history"][0]["content"], "message 5");
        assert_eq!(snapshot["history"][99]["content"], "message 104");
    }

    #[test]
    fn history_batch_serializes_welcome_then_messages() {
        let items = vec![
            HistoryItem::Welcome(WelcomeInfo {
                model: "Gemini Flash Lite Latest".into(),
                model_id: "gemini-flash-lite-latest".into(),
                has_api_key: true,
                mode: "Coding".into(),
                mode_icon: "⚡".into(),
                cwd: Some("~".into()),
                git_branch: Some("main".into()),
                context_file: Some("NEXUS.md".into()),
            }),
            HistoryItem::Message(Message::new(Role::User, "hello")),
        ];
        let v = history_batch_value(items);
        assert_eq!(v[0]["type"], "welcome");
        assert_eq!(v[0]["gitBranch"], "main");
        assert_eq!(v[1]["type"], "message");
        assert_eq!(v[1]["content"], "hello");
    }

    #[tokio::test]
    async fn welcome_info_reports_workspace_fields() {
        let w = welcome_info(Path::new("/tmp/opencode")).await;
        assert_eq!(w.model_id, "gemini-flash-lite-latest");
        assert_eq!(w.has_api_key, get_api_key().is_some());
        assert_eq!(w.cwd.as_deref(), Some("/tmp/opencode"));
        // Mode chip always present (mode catalog is static and total).
        assert!(!w.mode.is_empty());
        assert!(!w.mode_icon.is_empty());
    }

    #[tokio::test]
    async fn welcome_for_engine_reflects_loaded_model() {
        let st = test_state();
        let w = welcome_for_engine(&st.cwd, &st.engine).await;
        assert_eq!(w.model_id, "gemini-flash-lite-latest");
    }

    #[test]
    fn default_addr_is_localhost() {
        assert_eq!(DEFAULT_ADDR, "127.0.0.1:7421");
    }
}
