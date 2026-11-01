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
    extract::{Query, Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response, Sse},
    routing::{delete, get, post},
    Json, Router,
};
use futures_util::{stream, Stream, StreamExt as _};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::broadcast;

// ─────────────────────────────────────────────
// Auth middleware
// ─────────────────────────────────────────────

/// Checker for EventSource-over-query (headers impossible), cookie and
/// bearer forms — any one match authorizes.
pub fn token_ok(st: &AppState, req: &Request) -> bool {
    let Some(token) = &st.token else {
        return true; // no token configured → open (localhost bind)
    };
    // 1. Authorization: Bearer <token>
    if let Some(v) = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        let mut it = v.splitn(2, ' ');
        if let (Some("Bearer"), Some(t)) = (it.next(), it.next().map(str::trim)) {
            if t == token {
                return true;
            }
        }
    }
    // 2. Cookie: nexus_token=<token>
    if let Some(cookies) = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for pair in cookies.split(';') {
            let mut kv = pair.trim().splitn(2, '=');
            if kv.next() == Some("nexus_token") && kv.next() == Some(token) {
                return true;
            }
        }
    }
    // 3. ?token=<token> (EventSource)
    if let Some(qs) = req.uri().query() {
        for pair in qs.split('&') {
            let mut kv = pair.splitn(2, '=');
            if kv.next() == Some("token") && kv.next() == Some(token) {
                return true;
            }
        }
    }
    false
}

async fn auth_middleware(
    State(st): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    if token_ok(&st, &req) {
        next.run(req).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

/// Print one line on route entry and one when its HTTP response is ready.
/// Log only the path, never the query string: EventSource auth tokens can be
/// supplied as `?token=...` and must not leak into terminal logs.
async fn request_log(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let started = Instant::now();
    eprintln!(
        "[web {}] → {} {}",
        chrono::Local::now().format("%H:%M:%S"),
        method,
        path,
    );

    let response = next.run(req).await;
    let status = response.status();
    let marker = if status.is_success() {
        "✓"
    } else if status.is_redirection() {
        "↪"
    } else if status.is_client_error() {
        "⚠"
    } else {
        "✗"
    };
    let reason = status.canonical_reason().unwrap_or("Unknown");
    eprintln!(
        "[web {}] {marker} {} {} · {} {} · {}ms",
        chrono::Local::now().format("%H:%M:%S"),
        method,
        path,
        status.as_u16(),
        reason,
        started.elapsed().as_millis(),
    );
    response
}

// ─────────────────────────────────────────────
// Router
// ─────────────────────────────────────────────

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/events", get(get_events))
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
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .layer(tower_http::cors::CorsLayer::permissive())
        .layer(middleware::from_fn(request_log))
        .with_state(state)
}

// ─────────────────────────────────────────────
// Reads
// ─────────────────────────────────────────────

async fn get_state(State(st): State<Arc<AppState>>) -> Json<Value> {
    Json(state::build_state(&st).await)
}

async fn list_sessions(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ConsoleResult {
    let limit = q.get("limit").and_then(|v| v.parse::<u32>().ok()).unwrap_or(20);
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
async fn get_events(State(st): State<Arc<AppState>>) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>> {
    let mut boot = state::build_state(&st).await;
    boot["type"] = json!("state");
    let initial = Ok(axum::response::sse::Event::default().data(boot.to_string()));

    let rx = st.bus.subscribe();
    let tail = stream::unfold(rx, move |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(payload) => {
                    return Some((Ok(axum::response::sse::Event::default().data(payload)), rx));
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    // Subscriber fell behind — nudge a resync, keep going.
                    let warning = axum::response::sse::Event::default()
                        .data(json!({ "type": "lagged", "missed": n }).to_string());
                    return Some((Ok(warning), rx));
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    let chained = stream::iter([initial]).chain(tail);
    sse_response(chained)
}

fn sse_response(s: impl Stream<Item = Result<axum::response::sse::Event, Infallible>> + Send + 'static) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>> {
    Sse::new(s).keep_alive(axum::response::sse::KeepAlive::default())
}

// ─────────────────────────────────────────────
// Turn lifecycle
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct MessageBody {
    content: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    mode: Option<String>,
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
    // Mode/model overrides ride the request (the composer's pickers).
    if let Some(model_id) = body.model.as_deref() {
        match GeminiModel::parse(model_id) {
            Some(m) => st.engine.switch_model(m),
            None => return ConsoleResult::err(format!("Unknown model: {model_id}")),
        }
    }
    if let Some(mode_id) = body.mode.as_deref() {
        match TaskMode::parse(mode_id) {
            Some(m) => st.engine.switch_mode(m),
            None => return ConsoleResult::err(format!("Unknown mode: {mode_id}")),
        }
    }
    if st.engine.plan_running() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A plan is executing".into());
    }
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is already running".into());
    }

    let plan_objective = body
        .plan_objective
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let engine = st.engine.clone();
    let latch = st.clone();
    tokio::spawn(async move {
        engine
            .send_message(
                content,
                SendMessageOptions {
                    plan_objective,
                    ..Default::default()
                },
            )
            .await;
        // The turn is over (permission pauses included) — the composer
        // turns back on. A graceful cancel finalizes the same way, so the
        // latch clears identically.
        latch.release_busy();
    });
    ConsoleResult::ok()
}

async fn post_cancel(State(st): State<Arc<AppState>>) -> ConsoleResult {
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
            st.engine.resolve_permission(d);
            ConsoleResult::ok()
        }
        None => ConsoleResult::err("decision must be once|always|no".into()),
    }
}

#[derive(serde::Deserialize)]
struct DecisionBody {
    decision: String,
}

async fn post_question(
    State(st): State<Arc<AppState>>,
    Json(body): Json<QuestionBody>,
) -> ConsoleResult {
    let answered = st.engine.resolve_question(body.answers);
    if answered {
        ConsoleResult::ok()
    } else {
        // No prompt pending — the turn moved on; never a hard failure.
        ConsoleResult::err_code(StatusCode::CONFLICT, "No question is pending".into())
    }
}

#[derive(serde::Deserialize)]
struct QuestionBody {
    #[serde(default)]
    answers: Vec<String>,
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
            let latch = st.clone();
            tokio::spawn(async move {
                engine.execute_plan(focus).await;
                latch.release_busy();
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
pub(crate) async fn new_session_flow(st: &AppState) -> ConsoleResult {
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running".into());
    }
    let id = st.engine.start_new_session();
    st.release_busy();
    // Same fan-out shape as the load flow (reset → started): connected
    // browsers clear confidently on `sessionReset` and `sessionStarted`
    // carries only the fresh welcome.
    st.publish(json!({ "type": "sessionReset" }).to_string());
    broadcast_session_started(st);
    ConsoleResult::json(json!({ "sessionId": id }))
}

/// `sessionStarted` envelope with a fresh engine welcome (server synthetic).
fn broadcast_session_started(st: &AppState) {
    let welcome = state::welcome_for_engine(&st.cwd, &st.engine);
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
pub(crate) async fn load_session_flow(st: &AppState, id: &str) -> ConsoleResult {
    if !st.try_claim_busy() {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is running".into());
    }
    let load = st.engine.store.load_session(id).await;
    let stored = match load {
        Ok(Some(s)) => s,
        Ok(None) => {
            st.release_busy();
            return ConsoleResult::err(format!("Could not find session {id}"));
        }
        Err(e) => {
            st.release_busy();
            return ConsoleResult::err(format!("Could not load session: {e}"));
        }
    };
    let items = st.engine.load_stored_session(&stored);
    st.release_busy();
    st.publish(json!({ "type": "sessionReset" }).to_string());
    st.publish(
        json!({ "type": "historyBatch", "items": state::history_batch_value(items) }).to_string(),
    );
    // Welcome chip follows the loaded session's choices.
    broadcast_session_started(st);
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
    match st.engine.store.delete_session(&id).await {
        Ok(true) => ConsoleResult::ok(),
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
    pub(crate) fn ok() -> Self {
        Self::Ok
    }
    pub(crate) fn json(v: Value) -> Self {
        Self::Json(v)
    }
    pub(crate) fn err(msg: String) -> Self {
        Self::Err(msg)
    }
    pub(crate) fn err_code(code: StatusCode, msg: String) -> Self {
        Self::ErrWithStatus(code, msg)
    }
    /// Slash arms re-run shared flows (`/new`, `/sessions load`) and need to
    /// tell success apart from conflict to decide whether the CLI-parity
    /// system notice should follow.
    pub(crate) fn is_ok(&self) -> bool {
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
            Self::ErrWithStatus(code, msg) => (
                code,
                Json(json!({ "ok": false, "error": msg })),
            )
                .into_response(),
        }
    }
}

// ─────────────────────────────────────────────
// Tests (offline — handlers that never touch the engine internals)
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    #[test]
    fn decision_bodies_reject_unknown_verbs() {
        // route-level shape test lives here as a doc contract: unknown
        // decisions map to 400s via parse_decision, not panics.
        assert!(super::super::conv::parse_decision("once").is_some());
        assert!(super::super::conv::parse_decision("sometimes").is_none());
    }
}
