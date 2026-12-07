use super::routes::ConsoleResult;
use crate::types::{GeminiModel, TaskMode};
use super::state::AppState;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
};
use std::sync::Arc;

// ─────────────────────────────────────────────
// Settings
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
pub(crate) struct ModelBody {
    pub(crate) model: String,
}

pub(crate) async fn post_model(State(st): State<Arc<AppState>>, Json(body): Json<ModelBody>) -> ConsoleResult {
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
pub(crate) struct ModeBody {
    pub(crate) mode: String,
}

pub(crate) async fn post_mode(State(st): State<Arc<AppState>>, Json(body): Json<ModeBody>) -> ConsoleResult {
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
pub(crate) struct TitleBody {
    pub(crate) title: String,
}

pub(crate) async fn post_title(State(st): State<Arc<AppState>>, Json(body): Json<TitleBody>) -> ConsoleResult {
    let title = body.title.trim().to_string();
    if title.is_empty() {
        return ConsoleResult::err("Title is empty".into());
    }
    st.engine.set_session_title(title);
    ConsoleResult::ok()
}

