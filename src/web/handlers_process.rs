use super::routes::ConsoleResult;
use super::state::AppState;
use axum::{
    Json,
    extract::{Query, State},
};
use serde_json::json;
use std::sync::Arc;

#[derive(serde::Deserialize)]
pub(crate) struct ProcessStartBody {
    pub(crate) command: String,
    pub(crate) cwd: Option<String>,
}

#[derive(serde::Deserialize)]
pub(crate) struct ProcessStopBody {
    pub(crate) id: String,
}

#[derive(serde::Deserialize)]
pub(crate) struct ProcessLogsQuery {
    pub(crate) id: String,
    pub(crate) tail: Option<usize>,
}

pub(crate) async fn post_process_start(
    State(st): State<Arc<AppState>>,
    Json(body): Json<ProcessStartBody>,
) -> ConsoleResult {
    let cwd = body
        .cwd
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| st.cwd.clone());
    match crate::services::background_process::PROCESS_MANAGER
        .spawn(&body.command, &cwd)
        .await
    {
        Ok(info) => ConsoleResult::json(json!({ "ok": true, "process": info })),
        Err(e) => ConsoleResult::err(e),
    }
}

pub(crate) async fn get_process_logs(
    Query(q): Query<ProcessLogsQuery>,
) -> ConsoleResult {
    match crate::services::background_process::PROCESS_MANAGER.get_logs(&q.id, q.tail) {
        Some(lines) => ConsoleResult::json(json!({ "ok": true, "id": q.id, "lines": lines })),
        None => ConsoleResult::err(format!("Process '{}' not found", q.id)),
    }
}

pub(crate) async fn post_process_stop(
    Json(body): Json<ProcessStopBody>,
) -> ConsoleResult {
    match crate::services::background_process::PROCESS_MANAGER
        .stop(&body.id)
        .await
    {
        Ok(_) => ConsoleResult::json(json!({ "ok": true })),
        Err(e) => ConsoleResult::err(e),
    }
}

pub(crate) async fn get_process_list() -> ConsoleResult {
    let list = crate::services::background_process::PROCESS_MANAGER.list();
    ConsoleResult::json(json!({ "ok": true, "processes": list }))
}

pub(crate) async fn get_project_fingerprint(
    State(st): State<Arc<AppState>>,
) -> ConsoleResult {
    let fp = crate::services::fingerprint::load_or_detect(&st.cwd).await;
    ConsoleResult::json(json!({ "ok": true, "fingerprint": fp }))
}

