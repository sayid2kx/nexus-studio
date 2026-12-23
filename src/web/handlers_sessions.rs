use super::routes::ConsoleResult;
use super::state::{self, AppState};
use axum::{
    Json,
    extract::State,
    http::StatusCode,
};
use serde_json::{json, Value};
use std::sync::Arc;

// ─────────────────────────────────────────────
// Sessions
// ─────────────────────────────────────────────

pub(crate) async fn session_new(State(st): State<Arc<AppState>>) -> ConsoleResult {
    new_session_flow(&st).await
}

/// Fresh session flow shared by `POST /api/session/new` and the `/new`
/// slash arm — id/tokens/plan/todos reset, the previous id drains to Mongo
/// (fire-and-forget) inside the engine, then `sessionStarted` fans out so
/// every connected browser resets to the welcome view.
pub(crate) async fn new_session_flow(st: &Arc<AppState>) -> ConsoleResult {
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running".into());
    }
    let _latch = st.busy_guard();
    let id = st.engine.start_new_session();
    st.clear_goal();
    // Same fan-out shape as the load flow (reset → started): connected
    // browsers clear confidently on `sessionReset` and `sessionStarted`
    // carries only the fresh welcome.
    st.publish(json!({ "type": "sessionReset" }).to_string());
    broadcast_session_started(st).await;
    ConsoleResult::json(json!({ "sessionId": id }))
}

/// `sessionStarted` envelope with a fresh engine welcome (server synthetic).
pub(crate) async fn broadcast_session_started(st: &AppState) {
    let welcome = state::welcome_for_engine(&st.cwd, &st.engine).await;
    st.publish(
        json!({ "type": "sessionStarted", "welcome": serde_json::to_value(welcome).unwrap_or(Value::Null) })
            .to_string(),
    );
}

#[derive(serde::Deserialize)]
pub(crate) struct LoadBody {
    pub(crate) id: String,
}

pub(crate) async fn session_load(
    State(st): State<Arc<AppState>>,
    Json(body): Json<LoadBody>,
) -> ConsoleResult {
    load_session_flow(&st, &body.id).await
}

/// Load flow shared by `POST /api/session/load` and `/sessions load <id>`
/// (slash) — engine swap, then `sessionReset` → `historyBatch` →
/// `sessionStarted` fan-out.
pub(crate) async fn load_session_flow(st: &Arc<AppState>, id: &str) -> ConsoleResult {
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running".into());
    }
    let _latch = st.busy_guard();
    let load = st.engine.store.load_session(id).await;
    let stored = match load {
        Ok(Some(s)) => s,
        Ok(None) => return ConsoleResult::err(format!("Could not find session {id}")),
        Err(e) => return ConsoleResult::err(format!("Could not load session: {e}")),
    };
    let welcome = st.engine.restore_stored_session(&stored);
    let page = st
        .engine
        .snapshot_history_page(None, state::HISTORY_PAGE_SIZE);
    st.clear_goal();
    st.publish(json!({ "type": "sessionReset" }).to_string());
    let mut items = Vec::with_capacity(page.messages.len() + 1);
    items.push(welcome);
    items.extend(
        page.messages
            .into_iter()
            .map(crate::types::HistoryItem::Message),
    );
    st.publish(
        json!({
            "type": "historyBatch",
            "sessionId": st.engine.session_id_snapshot(),
            "items": items,
            "before": page.before,
            "hasMore": page.has_more,
        })
        .to_string(),
    );
    // Welcome chip follows the loaded session's choices.
    broadcast_session_started(st).await;
    ConsoleResult::ok()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BranchBody {
    pub(crate) message_id: String,
}

/// Branch flow (`POST /api/session/branch`): edit-and-resend fork. Claims
/// the busy latch (a truncation must never race a running turn), truncates
/// the engine history at the target user turn, then replays the same
/// reset → batch → started fan-out as the load flow so every connected
/// client converges on the branched transcript. The response carries the
/// original prompt text for the composer to edit.
pub(crate) async fn session_branch(
    State(st): State<Arc<AppState>>,
    Json(body): Json<BranchBody>,
) -> ConsoleResult {
    if st.engine.plan_running() {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "A plan execution is running — branch after it finishes".into(),
        );
    }
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running".into());
    }
    let _latch = st.busy_guard();
    let Some(prompt) = st.engine.branch_at(&body.message_id) else {
        return ConsoleResult::err(
            "Could not branch: message not found or not a user turn".into(),
        );
    };
    let welcome = state::welcome_for_engine(&st.cwd, &st.engine).await;
    let page = st
        .engine
        .snapshot_history_page(None, state::HISTORY_PAGE_SIZE);
    st.publish(json!({ "type": "sessionReset" }).to_string());
    let mut items = Vec::with_capacity(page.messages.len() + 1);
    items.push(crate::types::HistoryItem::Welcome(welcome));
    items.extend(
        page.messages
            .into_iter()
            .map(crate::types::HistoryItem::Message),
    );
    st.publish(
        json!({
            "type": "historyBatch",
            "sessionId": st.engine.session_id_snapshot(),
            "items": items,
            "before": page.before,
            "hasMore": page.has_more,
        })
        .to_string(),
    );
    broadcast_session_started(&st).await;
    ConsoleResult::json(json!({ "ok": true, "prompt": prompt }))
}

#[derive(serde::Deserialize)]
pub(crate) struct RenameBody {
    pub(crate) id: String,
    pub(crate) title: String,
}

pub(crate) async fn session_rename(
    State(st): State<Arc<AppState>>,
    Json(body): Json<RenameBody>,
) -> ConsoleResult {
    let title = body.title.trim().to_string();
    if title.is_empty() {
        return ConsoleResult::err("Title is empty".into());
    }
    match st.engine.store.rename_session(&body.id, &title).await {
        Ok(true) => {
            // Rename the live engine too when it hosts this session.
            if st.engine.session_id_snapshot() == body.id {
                st.engine.set_session_title(title);
            }
            ConsoleResult::ok()
        }
        Ok(false) => ConsoleResult::err(format!("Could not find session {}", body.id)),
        Err(e) => ConsoleResult::err(format!("Rename failed: {e}")),
    }
}

pub(crate) async fn session_delete(
    State(st): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ConsoleResult {
    // Don't yank a session out from under a running turn or the live one —
    // the engine's next auto-save would resurrect the deleted doc.
    if st.engine.plan_running() || st.busy.load(std::sync::atomic::Ordering::Acquire) {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running — delete sessions after it finishes".into());
    }
    if id == st.engine.session_id_snapshot() {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "That session is active — start a new chat first".into(),
        );
    }
    match st.engine.store.delete_session(&id).await {
        Ok(true) => {
            // The session's checkpointed file snapshots are useless without it.
            crate::services::checkpoints::delete_all(&id);
            ConsoleResult::ok()
        }
        Ok(false) => ConsoleResult::err(format!("Could not find session {id}")),
        Err(e) => ConsoleResult::err(format!("Delete failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct BatchDeleteBody {
    pub(crate) ids: Vec<String>,
}

pub(crate) async fn sessions_batch_delete(
    State(st): State<Arc<AppState>>,
    Json(body): Json<BatchDeleteBody>,
) -> ConsoleResult {
    if st.engine.plan_running() || st.busy.load(std::sync::atomic::Ordering::Acquire) {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "A turn is running — delete sessions after it finishes".into(),
        );
    }
    let active_id = st.engine.session_id_snapshot();
    let contains_active = body.ids.iter().any(|id| id == &active_id);
    if contains_active {
        let _ = new_session_flow(&st).await;
    }
    let mut deleted_count: u64 = 0;
    for id in &body.ids {
        if let Ok(true) = st.engine.store.delete_session(id).await {
            crate::services::checkpoints::delete_all(id);
            deleted_count += 1;
        }
    }
    ConsoleResult::json(json!({ "deleted": deleted_count, "ok": true }))
}

pub(crate) async fn sessions_clear_all(State(st): State<Arc<AppState>>) -> ConsoleResult {
    if st.engine.plan_running() || st.busy.load(std::sync::atomic::Ordering::Acquire) {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "A turn is running — clear history after it finishes".into(),
        );
    }
    match st.engine.store.clear_all_sessions().await {
        Ok(count) => {
            let _ = new_session_flow(&st).await;
            ConsoleResult::json(json!({ "deleted": count, "ok": true }))
        }
        Err(e) => ConsoleResult::err(format!("Clear history failed: {e}")),
    }
}

