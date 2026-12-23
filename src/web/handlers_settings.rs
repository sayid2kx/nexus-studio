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

/// Effective studio settings (layered: user → workspace → local), with
/// MCP env values withheld and live connection status merged in.
pub(crate) async fn get_settings(
    State(st): State<Arc<AppState>>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let payload = tokio::task::spawn_blocking(move || {
        use serde_json::json;
        let settings = crate::services::settings::load_effective(&cwd);
        let statuses = crate::services::mcp::server_status(&cwd);
        let status_by_name: std::collections::HashMap<String, crate::services::mcp::McpServerStatus> =
            statuses.into_iter().map(|s| (s.name.clone(), s)).collect();
        let mcp_servers: Vec<serde_json::Value> = settings
            .mcp_servers
            .iter()
            .map(|cfg| {
                let status = status_by_name.get(&cfg.name);
                json!({
                    "name": cfg.name,
                    "command": cfg.command,
                    "args": cfg.args,
                    "enabled": cfg.enabled,
                    "envKeys": cfg.env.keys().collect::<Vec<_>>(),
                    "connected": status.is_some_and(|s| s.connected),
                    "tools": status.map(|s| s.tools.clone()).unwrap_or_default(),
                    "error": status.and_then(|s| s.error.clone()),
                })
            })
            .collect();
        json!({
            "ok": true,
            "permissionMode": settings.permission_mode.as_str(),
            "formatOnEdit": settings.format_on_edit,
            "toolPermissions": settings.tool_permissions,
            "hooks": {
                "sessionStart": settings.hooks.session_start.len(),
                "userPromptSubmit": settings.hooks.user_prompt_submit.len(),
                "preToolUse": settings.hooks.pre_tool_use.len(),
                "postToolUse": settings.hooks.post_tool_use.len(),
                "stop": settings.hooks.stop.len(),
            },
            "mcpServers": mcp_servers,
            "skills": crate::services::skills::discover_skills(&cwd).iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
            "agents": crate::services::agents::discover_agents(&cwd).iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
            "customCommands": crate::services::custom_commands::discover_custom_commands(&cwd).iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
        })
    })
    .await
    .unwrap_or_else(|_| serde_json::json!({ "ok": false, "error": "settings task failed" }));
    ConsoleResult::json(payload)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsBody {
    pub(crate) permission_mode: Option<String>,
    pub(crate) format_on_edit: Option<bool>,
}

/// Persist scalar settings into the local (highest-precedence) layer.
pub(crate) async fn post_settings(
    State(st): State<Arc<AppState>>,
    Json(body): Json<SettingsBody>,
) -> ConsoleResult {
    let mode = match &body.permission_mode {
        Some(raw) => match crate::services::settings::PermissionMode::parse(raw) {
            Some(m) => Some(m),
            None => {
                return ConsoleResult::err(format!(
                    "Unknown permissionMode `{raw}` (use default, accept-edits, plan, or bypass-permissions)"
                ));
            }
        },
        None => None,
    };
    let cwd = st.cwd.clone();
    let fmt = body.format_on_edit;
    let write = tokio::task::spawn_blocking(move || {
        crate::services::settings::write_local_overrides(&cwd, mode, fmt)
    })
    .await;
    match write {
        Ok(Ok(())) => ConsoleResult::json(serde_json::json!({
            "ok": true,
            "permissionMode": mode.map(|m| m.as_str()),
            "formatOnEdit": fmt,
        })),
        Ok(Err(err)) => ConsoleResult::err_code(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to write settings: {err}"),
        ),
        Err(_) => ConsoleResult::err_code(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to write settings: task failed".into(),
        ),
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

