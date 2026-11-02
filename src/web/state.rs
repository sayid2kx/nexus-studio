//! Web server state — the single `ChatEngine` this process serves, the event
//! bus that fans engine events out to every connected browser, and the
//! snapshot builders (`/api/state` + `sessionStarted` welcome).

use crate::chat::ChatEngine;
use crate::config::gemini::{get_api_key, get_model_detail};
use crate::config::modes::get_mode_config;
use crate::services::{git_review::get_current_branch_raw, project_context};
use crate::types::{GoalState, HistoryItem, StoredSessionSummary, TaskMode, WelcomeInfo};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

/// Default bind address (`NEXUS_WEB_ADDR` overrides).
pub const DEFAULT_ADDR: &str = "127.0.0.1:7421";
/// Event bus capacity — roomy enough that a fast turn cannot lag a live SSE
/// subscriber during normal streaming; lags still degrade gracefully.
pub const BUS_CAPACITY: usize = 512;
/// Keep browser state and session-load payloads bounded while allowing the
/// transcript to fetch older messages on demand.
pub const HISTORY_PAGE_SIZE: usize = 100;

/// Shared server state.
pub struct AppState {
    /// The engine this server exposes to connected browsers.
    pub engine: Arc<ChatEngine>,
    /// Pre-serialized JSON envelopes (fan-out to SSE subscribers).
    pub bus: broadcast::Sender<String>,
    /// Workspace root: the cwd the server booted in.
    pub cwd: PathBuf,
    /// Turn latch: one in-flight user turn at a time, expressed as a 409 for
    /// concurrent browser submissions.
    pub busy: AtomicBool,
    /// Latest autonomous-goal snapshot shown in the browser.
    pub goal: parking_lot::RwLock<Option<GoalState>>,
    /// Cancellation handle for a running autonomous goal.
    pub goal_cancel: parking_lot::Mutex<Option<CancellationToken>>,
}

impl AppState {
    pub fn new(engine: Arc<ChatEngine>, bus: broadcast::Sender<String>, cwd: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            engine,
            bus,
            cwd,
            busy: AtomicBool::new(false),
            goal: parking_lot::RwLock::new(None),
            goal_cancel: parking_lot::Mutex::new(None),
        })
    }

    /// Publish one already-serialized envelope to every subscriber.
    pub fn publish(&self, envelope: String) {
        // Sending only fails when no subscriber exists — normal while
        // nothing has the SSE stream open.
        let _ = self.bus.send(envelope);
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
        if self.busy.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        if let Some(cancel) = goal_cancel {
            *self.goal_cancel.lock() = Some(cancel);
        }
        self.publish(json!({ "type": "busy", "busy": true }).to_string());
        true
    }

    pub fn release_busy(&self) {
        if self.busy.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.publish(json!({ "type": "busy", "busy": false }).to_string());
        }
    }

    pub fn publish_goal(&self, goal: GoalState) {
        let payload = json!({ "type": "goal", "state": super::conv::goal_to_json(&goal) });
        *self.goal.write() = Some(goal);
        self.publish(payload.to_string());
    }

    pub fn clear_goal(&self) {
        *self.goal.write() = None;
        self.publish(json!({ "type": "goal", "state": null }).to_string());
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
/// cached, while the branch lookup intentionally stays fresh.
async fn workspace_facts(cwd: &Path) -> (Option<String>, Option<String>) {
    let cwd = cwd.to_path_buf();
    tokio::task::spawn_blocking(move || {
        (
            get_current_branch_raw(&cwd),
            project_context::load(&cwd).map(|context| context.file_name.clone()),
        )
    })
    .await
    .unwrap_or_default()
}

// ─────────────────────────────────────────────
// Event pump — engine receiver → broadcast bus
// ─────────────────────────────────────────────

/// Drive the engine's event receiver into the fan-out bus. Runs for the
/// whole process lifetime (the engine keeps its own sender clone alive).
pub fn spawn_pump(
    mut rx: mpsc::Receiver<crate::chat::ChatEvent>,
    overflow: Arc<crate::chat::ChatEventOverflow>,
    bus: broadcast::Sender<String>,
) {
    tokio::spawn(async move {
        loop {
            let missed = overflow.take_dropped();
            if missed > 0 {
                let lagged = json!({ "type": "lagged", "missed": missed }).to_string();
                let _ = bus.send(lagged);
            }
            let event = tokio::select! {
                event = rx.recv() => event,
                _ = overflow.notified() => continue,
            };
            let Some(ev) = event else { break };
            let payload = super::conv::event_to_json_string(&ev);
            // Sending fails only when nobody is listening — fine.
            let _ = bus.send(payload);
        }
    });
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
    json!({
        "sessionId": engine.session_id_snapshot(),
        "sessionTitle": engine.session_title(),
        "model": model.as_str(),
        "modelName": get_model_detail(model).name,
        "mode": mode.as_str(),
        "modeName": get_mode_config(mode).name,
        "tokensUsed": engine.token_count(),
        "contextWindow": crate::chat::CONTEXT_WINDOW_TOKENS,
        "busy": state.busy.load(std::sync::atomic::Ordering::SeqCst),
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
        "todos": engine.todos(),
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
    // This is a browser sidebar, not an export API. Keep a caller-supplied
    // query from making a reconnect snapshot load an unbounded session list.
    state.engine.store.list_sessions(limit.min(100)).await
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
