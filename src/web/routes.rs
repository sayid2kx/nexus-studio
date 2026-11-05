//! HTTP surface — REST for actions, SSE for the live event stream.
//!
//! Wire philosophy: `GET /api/events` is the one long-lived stream carrying
//! every engine envelope (`conv::event_to_json` shapes) plus the server's
//! own synthetic envelopes (`state`, `sessionStarted`, `historyBatch`).
//! Every mutation is a small idempotent POST, so reconnects are trivial:
//! re-open SSE, re-`GET /api/state`, done.

use super::state::{self, AppState};
use crate::chat::SendMessageOptions;
use crate::types::{GeminiModel, TaskMode};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response, Sse},
    routing::{delete, get, post},
};
use futures_util::{Stream, StreamExt as _, stream};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::cors::{AllowOrigin, CorsLayer};

// Router
// ─────────────────────────────────────────────

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/health", get(get_health))
        .route("/api/events", get(get_events))
        .route("/api/history", get(get_history))
        .route("/api/sessions", get(list_sessions))
        .route("/api/session/new", post(session_new))
        .route("/api/session/load", post(session_load))
        .route("/api/session/rename", post(session_rename))
        .route("/api/session/{id}", delete(session_delete))
        .route("/api/message", post(post_message))
        .route("/api/cancel", post(post_cancel))
        .route("/api/permission", post(post_permission))
        .route("/api/question", post(post_question))
        .route("/api/plan", post(post_plan))
        .route("/api/model", post(post_model))
        .route("/api/mode", post(post_mode))
        .route("/api/title", post(post_title))
        .layer(cors_layer())
        .with_state(state)
}

/// Origins allowed to call the API from a browser.
///
/// This backend is a localhost sidecar: it has no authentication of its own
/// and every request runs with the user's filesystem access and API key. A
/// permissive CORS policy would let any web page the user visits drive it, so
/// only loopback origins (Next dev on `:3000`, preview on `:3001`, …) and the
/// exact origins listed in `NEXUS_CORS_ORIGINS` are accepted.
fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            let Ok(origin) = origin.to_str() else {
                return false;
            };
            is_loopback_origin(origin) || extra_origins().iter().any(|o| o == origin)
        }))
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE])
}

/// Parsed `NEXUS_CORS_ORIGINS` (comma-separated exact origins).
fn extra_origins() -> &'static [String] {
    static EXTRA: once_cell::sync::Lazy<Vec<String>> = once_cell::sync::Lazy::new(|| {
        std::env::var("NEXUS_CORS_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    });
    EXTRA.as_slice()
}

/// `http(s)://<loopback host>[:port]` — the host must be exactly `localhost`,
/// an IPv4 loopback or `[::1]`. User-info, paths and other schemes are
/// rejected (`http://localhost.evil.com` and `http://127.0.0.1@evil.com` both
/// fail the host check).
fn is_loopback_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    if rest.is_empty() || rest.contains('/') || rest.contains('@') {
        return false;
    }
    let host = if let Some(after) = rest.strip_prefix('[') {
        match after.split_once(']') {
            Some((host, tail)) if tail.is_empty() || tail.starts_with(':') => host,
            _ => return false,
        }
    } else {
        match rest.split_once(':') {
            Some((host, port)) if !port.is_empty() => host,
            Some(_) => return false,
            None => rest,
        }
    };
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.is_loopback())
}

// ─────────────────────────────────────────────
// Reads
// ─────────────────────────────────────────────

async fn get_state(State(st): State<Arc<AppState>>) -> Json<Value> {
    Json(state::build_state(&st).await)
}

/// Lightweight boot probe; the initial SSE frame carries the actual state.
async fn get_health() -> Json<Value> {
    Json(json!({ "ok": true }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryQuery {
    session_id: String,
    before: usize,
    #[serde(default)]
    limit: Option<usize>,
}

async fn get_history(
    State(st): State<Arc<AppState>>,
    Query(query): Query<HistoryQuery>,
) -> ConsoleResult {
    let active_id = st.engine.session_id_snapshot();
    if query.session_id != active_id {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "The active session changed while loading history".into(),
        );
    }
    let page = st.engine.snapshot_history_page(
        Some(query.before),
        query.limit.unwrap_or(state::HISTORY_PAGE_SIZE),
    );
    if st.engine.session_id_snapshot() != active_id {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "The active session changed while loading history".into(),
        );
    }
    ConsoleResult::json(state::history_page_value(active_id, page))
}

async fn list_sessions(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ConsoleResult {
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(20);
    match state::session_summaries(&st, limit).await {
        Ok(sessions) => ConsoleResult::Json(json!({ "sessions": sessions })),
        Err(e) => ConsoleResult::err(format!("Could not list sessions: {e}")),
    }
}

// ─────────────────────────────────────────────
// SSE — the one live stream
// ─────────────────────────────────────────────

/// Subscribe to the fan-out bus; prepend one `state` snapshot so a fresh
/// connection renders immediately without a second round-trip.
async fn get_events(
    State(st): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>> {
    // Subscribe before the asynchronous snapshot work. Any events produced
    // during that work stay buffered and replay after the state frame, so a
    // reconnect cannot miss an active turn's stream deltas.
    let rx = st.bus.subscribe();
    let mut boot = state::build_state(&st).await;
    boot["type"] = json!("state");
    let initial = Ok(axum::response::sse::Event::default().data(boot.to_string()));

    let tail = stream::unfold(rx, move |mut rx| async move {
        match rx.recv().await {
            Ok(payload) => Some((Ok(axum::response::sse::Event::default().data(payload)), rx)),
            Err(broadcast::error::RecvError::Lagged(n)) => {
                // Subscriber fell behind — nudge a resync, keep going.
                let warning = axum::response::sse::Event::default()
                    .data(json!({ "type": "lagged", "missed": n }).to_string());
                Some((Ok(warning), rx))
            }
            Err(broadcast::error::RecvError::Closed) => None,
        }
    });

    let chained = stream::iter([initial]).chain(tail);
    sse_response(chained)
}

fn sse_response(
    s: impl Stream<Item = Result<axum::response::sse::Event, Infallible>> + Send + 'static,
) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>> {
    Sse::new(s).keep_alive(axum::response::sse::KeepAlive::default())
}

// ─────────────────────────────────────────────
// Turn lifecycle
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageBody {
    content: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    /// Wire name is `planObjective` (camelCase like the rest of the surface;
    /// the browser REST client sends that — snake_case used to silently
    /// deserialize to `None`).
    #[serde(default)]
    plan_objective: Option<String>,
}

async fn post_message(
    State(st): State<Arc<AppState>>,
    Json(body): Json<MessageBody>,
) -> ConsoleResult {
    let content = body.content.trim().to_string();
    if content.is_empty() {
        return ConsoleResult::err("Message is empty".into());
    }
    // Slash ladder first: `/`-prefixed submits never reach the model as
    // chat text — they resolve to notices or engine turns server-side
    // (parity with the CLI's handle_submit ladder).
    if let Some(action) = super::slash::classify(&content) {
        return super::slash::handle(&st, action).await;
    }
    // Mode/model overrides ride the request (the composer's pickers) — but
    // a busy turn keeps the running model/mode: validate first, switch only
    // after the latch is ours, or a racy caller changes the model of a turn
    // that already started (and its 409 would come with the switch stuck).
    let model = body.model.as_deref().map(|model_id| match GeminiModel::parse(model_id) {
        Some(m) => Ok(m),
        None => Err(format!("Unknown model: {model_id}")),
    }).transpose();
    let mode = body.mode.as_deref().map(|mode_id| match TaskMode::parse(mode_id) {
        Some(m) => Ok(m),
        None => Err(format!("Unknown mode: {mode_id}")),
    }).transpose();
    let (model, mode) = match (model, mode) {
        (Ok(model), Ok(mode)) => (model, mode),
        (Err(e), _) | (_, Err(e)) => return ConsoleResult::err(e),
    };
    if st.engine.plan_running() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A plan is executing".into());
    }
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is already running".into());
    }
    if let Some(model) = model {
        st.engine.switch_model(model);
    }
    if let Some(mode) = mode {
        st.engine.switch_mode(mode);
    }

    let plan_objective = body
        .plan_objective
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let engine = st.engine.clone();
    // The turn is over (permission pauses included) — the composer turns
    // back on. A graceful cancel finalizes the same way; a panic still drops
    // the guard and clears the latch instead of leaving the input disabled.
    let latch = st.busy_guard();
    tokio::spawn(async move {
        let _latch = latch;
        engine
            .send_message(
                content,
                SendMessageOptions {
                    plan_objective,
                    ..Default::default()
                },
            )
            .await;
    });
    ConsoleResult::ok()
}

async fn post_cancel(State(st): State<Arc<AppState>>) -> ConsoleResult {
    if st.cancel_goal() {
        return ConsoleResult::ok();
    }
    // Esc priority parity: a running plan stops the whole task loop; a
    // plain turn interrupts gracefully (partial text committed).
    if st.engine.plan_running() {
        st.engine.cancel_plan();
    } else {
        st.engine.cancel_turn();
    }
    ConsoleResult::ok()
}

async fn post_permission(
    State(st): State<Arc<AppState>>,
    Json(body): Json<DecisionBody>,
) -> ConsoleResult {
    match super::conv::parse_decision(&body.decision) {
        Some(d) => {
            // The decision is bound to the prompt the user actually saw —
            // a stale dialog (turn aborted, second tab) resolves nothing.
            if st.engine.resolve_permission(body.id.as_deref(), d) {
                ConsoleResult::ok()
            } else {
                ConsoleResult::err_code(StatusCode::CONFLICT, "No matching permission is pending".into())
            }
        }
        None => ConsoleResult::err("decision must be once|always|no".into()),
    }
}

#[derive(serde::Deserialize)]
struct DecisionBody {
    decision: String,
    #[serde(default)]
    id: Option<String>,
}

async fn post_question(
    State(st): State<Arc<AppState>>,
    Json(body): Json<QuestionBody>,
) -> ConsoleResult {
    let answered = st.engine.resolve_question(body.id.as_deref(), body.answers);
    if answered {
        ConsoleResult::ok()
    } else {
        // No matching prompt pending — the turn moved on; never a hard failure.
        ConsoleResult::err_code(StatusCode::CONFLICT, "No question is pending".into())
    }
}

#[derive(serde::Deserialize)]
struct QuestionBody {
    #[serde(default)]
    answers: Vec<String>,
    #[serde(default)]
    id: Option<String>,
}

// ─────────────────────────────────────────────
// Plan approval card (execute / discard)
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct PlanBody {
    action: String,
    #[serde(default)]
    focus: Option<String>,
}

async fn post_plan(State(st): State<Arc<AppState>>, Json(body): Json<PlanBody>) -> ConsoleResult {
    match body.action.as_str() {
        "execute" => {
            if st.engine.pending_plan().is_none() {
                return ConsoleResult::err("No pending plan".into());
            }
            if st.engine.plan_running() || !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            // `/go` semantics: the engine consumes the recorded plan itself
            // (converts it into the todo list, then runs one dedicated
            // round per task). The busy latch stays held until the whole
            // loop unwinds.
            let engine = st.engine.clone();
            let focus = body.focus.filter(|f| !f.trim().is_empty());
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine.execute_plan(focus).await;
            });
            ConsoleResult::ok()
        }
        "discard" => {
            st.engine.clear_pending_plan();
            ConsoleResult::ok()
        }
        other => ConsoleResult::err(format!("action must be execute|discard, got: {other}")),
    }
}

// ─────────────────────────────────────────────
// Settings
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct ModelBody {
    model: String,
}

async fn post_model(State(st): State<Arc<AppState>>, Json(body): Json<ModelBody>) -> ConsoleResult {
    match GeminiModel::parse(&body.model) {
        Some(m) => {
            if st.engine.plan_running() || st.busy.load(std::sync::atomic::Ordering::Acquire) {
                // Don't mutate the model underneath a running turn.
                return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running — switch model after it finishes".into());
            }
            st.engine.switch_model(m);
            ConsoleResult::ok()
        }
        None => ConsoleResult::err(format!("Unknown model: {}", body.model)),
    }
}

#[derive(serde::Deserialize)]
struct ModeBody {
    mode: String,
}

async fn post_mode(State(st): State<Arc<AppState>>, Json(body): Json<ModeBody>) -> ConsoleResult {
    match TaskMode::parse(&body.mode) {
        Some(m) => {
            if st.engine.plan_running() || st.busy.load(std::sync::atomic::Ordering::Acquire) {
                return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running — switch mode after it finishes".into());
            }
            st.engine.switch_mode(m);
            ConsoleResult::ok()
        }
        None => ConsoleResult::err(format!("Unknown mode: {}", body.mode)),
    }
}

#[derive(serde::Deserialize)]
struct TitleBody {
    title: String,
}

async fn post_title(State(st): State<Arc<AppState>>, Json(body): Json<TitleBody>) -> ConsoleResult {
    let title = body.title.trim().to_string();
    if title.is_empty() {
        return ConsoleResult::err("Title is empty".into());
    }
    st.engine.set_session_title(title);
    ConsoleResult::ok()
}

// ─────────────────────────────────────────────
// Sessions
// ─────────────────────────────────────────────

async fn session_new(State(st): State<Arc<AppState>>) -> ConsoleResult {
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
async fn broadcast_session_started(st: &AppState) {
    let welcome = state::welcome_for_engine(&st.cwd, &st.engine).await;
    st.publish(
        json!({ "type": "sessionStarted", "welcome": serde_json::to_value(welcome).unwrap_or(Value::Null) })
            .to_string(),
    );
}

#[derive(serde::Deserialize)]
struct LoadBody {
    id: String,
}

async fn session_load(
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
struct RenameBody {
    id: String,
    title: String,
}

async fn session_rename(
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

async fn session_delete(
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

// ─────────────────────────────────────────────
// Response shim
// ─────────────────────────────────────────────

/// Uniform JSON responses: `{}` / `{ "error": "…" }` with status codes the
/// browser can toast about.
pub enum ConsoleResult {
    Json(Value),
    Ok,
    Err(String),
    ErrWithStatus(StatusCode, String),
}

impl ConsoleResult {
    pub(crate) const fn ok() -> Self {
        Self::Ok
    }
    pub(crate) const fn json(v: Value) -> Self {
        Self::Json(v)
    }
    pub(crate) const fn err(msg: String) -> Self {
        Self::Err(msg)
    }
    pub(crate) const fn err_code(code: StatusCode, msg: String) -> Self {
        Self::ErrWithStatus(code, msg)
    }
    /// Slash arms re-run shared flows (`/new`, `/sessions load`) and need to
    /// tell success apart from conflict to decide whether the CLI-parity
    /// system notice should follow.
    pub(crate) const fn is_ok(&self) -> bool {
        !matches!(self, Self::Err(_) | Self::ErrWithStatus(_, _))
    }
}

impl IntoResponse for ConsoleResult {
    fn into_response(self) -> Response {
        match self {
            Self::Json(v) => (StatusCode::OK, Json(v)).into_response(),
            Self::Ok => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
            Self::Err(msg) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": msg })),
            )
                .into_response(),
            Self::ErrWithStatus(code, msg) => {
                (code, Json(json!({ "ok": false, "error": msg }))).into_response()
            }
        }
    }
}

// ─────────────────────────────────────────────
// Tests (offline — handlers that never touch the engine internals)
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    #[test]
    fn cors_accepts_loopback_origins_only() {
        for ok in [
            "http://localhost:3000",
            "http://localhost",
            "http://127.0.0.1:7421",
            "https://[::1]:3000",
            "http://127.0.0.5",
        ] {
            assert!(super::is_loopback_origin(ok), "{ok} should be allowed");
        }
        for bad in [
            "https://app.example.com",
            "http://localhost.evil.com",
            "http://127.0.0.1@evil.com",
            "http://127.0.0.1:3000/path",
            "http://localhost:",
            "null",
            "file://localhost",
        ] {
            assert!(!super::is_loopback_origin(bad), "{bad} must be refused");
        }
    }

    #[test]
    fn decision_bodies_reject_unknown_verbs() {
        // route-level shape test lives here as a doc contract: unknown
        // decisions map to 400s via parse_decision, not panics.
        assert!(super::super::conv::parse_decision("once").is_some());
        assert!(super::super::conv::parse_decision("sometimes").is_none());
    }

    #[test]
    fn message_body_accepts_camel_case_plan_objective() {
        // The browser REST client sends camelCase (`planObjective`); the
        // snake_case field name used to silently deserialize to `None`,
        // dropping the plan objective from browser-driven /plan turns.
        let body: super::MessageBody = serde_json::from_str(
            r#"{ "content": "hi", "planObjective": "Build a thing" }"#,
        )
        .expect("camelCase planObjective deserializes");
        assert_eq!(body.plan_objective.as_deref(), Some("Build a thing"));
        let bare: super::MessageBody =
            serde_json::from_str(r#"{ "content": "hi" }"#).expect("bare body deserializes");
        assert!(bare.plan_objective.is_none());
    }
}
