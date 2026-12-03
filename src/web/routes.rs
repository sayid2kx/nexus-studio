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
    extract::{Query, Request, State},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response, Sse},
    routing::{delete, get, post},
};
use futures_util::{Stream, StreamExt as _, stream};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::cors::{AllowOrigin, CorsLayer};

// Router
// ─────────────────────────────────────────────

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/health", get(get_health))
        .route("/api/auth/login", post(post_auth_login))
        .route("/api/login", post(post_auth_login))
        .route("/api/auth/logout", post(post_auth_logout))
        .route("/api/logout", post(post_auth_logout))
        .route("/api/auth/status", get(get_auth_status))
        .route("/api/events", get(get_events))
        .route("/api/history", get(get_history))
        .route("/api/sessions", get(list_sessions))
        .route("/api/sessions/clear", post(sessions_clear_all))
        .route("/api/sessions/batch-delete", post(sessions_batch_delete))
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
        .route("/api/export", get(get_export))
        .route("/api/stats", get(get_stats))
        .route("/api/tree", get(get_tree))
        .route("/api/file/read", get(get_file_read))
        .route("/api/templates", get(get_templates))
        .route("/api/tools", get(get_tools))
        .route("/api/commands", get(get_commands))
        .route("/api/render/config", get(get_render_config))
        .route(
            "/api/telemetry/render",
            get(get_render_telemetry).post(post_render_telemetry),
        )
        .route("/api/content/analyze", post(post_content_analyze))
        .route("/api/calc/eval", post(post_calc_eval))
        .route("/api/clinical/lookup", get(get_clinical_lookup))
        .route("/api/education/quiz", post(post_education_quiz))
        .route("/api/blast", get(get_blast_radius))
        .route("/api/symbols", get(get_symbols))
        .route("/api/undo", post(post_undo))
        .route("/api/message/pin", post(post_message_pin))
        .route("/api/git/diff", get(get_git_diff))
        .route("/api/git/status", get(get_git_status))
        .route("/api/git/commit", post(post_git_commit))
        .route("/api/git/discard", post(post_git_discard))
        .route("/api/checkpoints", get(get_checkpoints))
        .route("/api/search", get(get_search))
        .route("/api/compute/analyze", post(post_compute_analyze))
        .route("/api/compute/complexity", post(post_compute_complexity))
        .route("/api/compute/diff", post(post_compute_diff))
        .route("/api/compute/csv2md", post(post_compute_csv2md))
        .route("/api/compute/base64", post(post_compute_base64))
        .route("/api/process/start", post(post_process_start))
        .route("/api/process/logs", get(get_process_logs))
        .route("/api/process/stop", post(post_process_stop))
        .route("/api/process/list", get(get_process_list))
        .route("/api/project/fingerprint", get(get_project_fingerprint))
        .layer(middleware::from_fn_with_state(state.clone(), security_middleware))
        .layer(cors_layer())
        .with_state(state)
}

/// Security middleware enforcing:
/// 1. Host header validation (DNS rebinding protection)
/// 2. Origin header validation for state-changing operations (CSRF protection)
/// 3. Ephemeral / configured Bearer auth token validation
async fn security_middleware(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Result<Response, (StatusCode, Json<Value>)> {
    // 0. CORS preflight OPTIONS requests are unauthenticated per W3C specification
    if req.method() == Method::OPTIONS {
        return Ok(next.run(req).await);
    }

    // 1. Host header validation (DNS rebinding attack protection)
    if let Some(host_val) = req.headers().get(header::HOST) {
        if let Ok(host_str) = host_val.to_str() {
            if !is_loopback_host(host_str) && !is_allowed_host(host_str) {
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!("Forbidden: Host '{}' is not permitted (DNS rebinding protection)", host_str)
                    })),
                ));
            }
        }
    }

    // 2. Origin validation on state-changing requests (CSRF protection)
    let method = req.method();
    if method == Method::POST || method == Method::DELETE || method == Method::PUT || method == Method::PATCH {
        if let Some(origin_val) = req.headers().get(header::ORIGIN) {
            if let Ok(origin_str) = origin_val.to_str() {
                if !is_loopback_origin(origin_str) && !extra_origins().iter().any(|o| o == origin_str) {
                    return Err((
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "ok": false,
                            "error": format!("Forbidden: Cross-origin mutation request from '{}' rejected", origin_str)
                        })),
                    ));
                }
            }
        }
    }

    // 3. Bearer and session authentication token validation
    let path = req.uri().path();
    let is_public_path = path == "/api/health"
        || path == "/api/auth/login"
        || path == "/api/login"
        || path == "/api/auth/status";

    if !is_public_path {
        let mut authorized = false;
        let mut token_candidate: Option<String> = None;

        if let Some(auth_val) = req.headers().get(header::AUTHORIZATION) {
            if let Ok(auth_str) = auth_val.to_str() {
                if let Some(token) = auth_str.strip_prefix("Bearer ").or_else(|| auth_str.strip_prefix("bearer ")) {
                    token_candidate = Some(token.trim().to_string());
                }
            }
        }

        if token_candidate.is_none() {
            if let Some(tok_val) = req.headers().get("x-nexus-auth").or_else(|| req.headers().get("X-Nexus-Auth")) {
                if let Ok(tok_str) = tok_val.to_str() {
                    token_candidate = Some(tok_str.trim().to_string());
                }
            }
        }

        if token_candidate.is_none() {
            if let Some(query) = req.uri().query() {
                for pair in query.split('&') {
                    if let Some((k, v)) = pair.split_once('=') {
                        if (k == "token" || k == "auth") && !v.is_empty() {
                            token_candidate = Some(v.trim().to_string());
                            break;
                        }
                    }
                }
            }
        }

        if let Some(ref tok) = token_candidate {
            if state.is_token_valid(tok) {
                authorized = true;
            } else if state.engine.store.is_session_token_valid_in_db(tok).await {
                state.add_session_token(tok.clone());
                authorized = true;
            }
        }

        // If no auth is configured anywhere (e.g. NEXUS_NO_AUTH=1)
        if !authorized && state.auth_token.is_none() && state.session_tokens.read().is_empty() {
            authorized = true;
        }

        if !authorized {
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "ok": false,
                    "error": "Unauthorized: Valid authentication token required"
                })),
            ));
        }
    }

    Ok(next.run(req).await)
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
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::PUT, Method::OPTIONS])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            HeaderName::from_static("x-nexus-auth"),
        ])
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

/// Check whether the Host header represents a legitimate loopback address.
pub fn is_loopback_host(host_header: &str) -> bool {
    let host = host_header.trim();
    if host.is_empty() {
        return false;
    }
    let host_only = if let Some(after) = host.strip_prefix('[') {
        match after.split_once(']') {
            Some((h, _)) => h,
            None => return false,
        }
    } else {
        match host.split_once(':') {
            Some((h, _)) => h,
            None => host,
        }
    };

    if host_only.eq_ignore_ascii_case("localhost") || host_only == "::1" {
        return true;
    }
    if let Ok(ip) = host_only.parse::<std::net::IpAddr>() {
        return ip.is_loopback();
    }
    false
}

/// Check if a host is explicitly allowed via NEXUS_ALLOWED_HOSTS.
fn is_allowed_host(host_header: &str) -> bool {
    static ALLOWED: once_cell::sync::Lazy<Vec<String>> = once_cell::sync::Lazy::new(|| {
        std::env::var("NEXUS_ALLOWED_HOSTS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    });
    let host = host_header.split(':').next().unwrap_or(host_header).trim();
    ALLOWED.iter().any(|allowed| allowed.eq_ignore_ascii_case(host))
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportQuery {
    #[serde(default)]
    format: Option<String>,
}

async fn get_export(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ExportQuery>,
) -> ConsoleResult {
    let fmt_str = q.format.unwrap_or_else(|| "md".to_string());
    let export_format = match fmt_str.to_lowercase().as_str() {
        "html" => crate::utils::export::ExportFormat::Html,
        "json" => crate::utils::export::ExportFormat::Json,
        _ => crate::utils::export::ExportFormat::Markdown,
    };

    let history = st.engine.snapshot_history();
    let session = crate::types::StoredSession {
        id: st.engine.session_id_snapshot(),
        title: st.engine.session_title(),
        messages: history.clone(),
        model: *st.engine.model.read(),
        mode: *st.engine.mode.read(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        token_count: st.engine.token_count(),
        message_count: history.len() as i64,
    };

    let exported = crate::utils::export::export_stored_session(&session, export_format);
    ConsoleResult::json(json!({
        "ok": true,
        "format": fmt_str,
        "title": session.title,
        "content": exported,
    }))
}

async fn get_stats(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let history = st.engine.snapshot_history();
    let total_messages = history.len();
    let mut user_messages = 0;
    let mut assistant_messages = 0;
    let mut system_messages = 0;
    let mut tool_calls_count = 0;
    let mut tool_breakdown: HashMap<String, usize> = HashMap::new();
    let mut total_latency_ms: u64 = 0;
    let mut turns_with_latency: u64 = 0;
    let mut total_thinking_ms: u64 = 0;
    let mut turns_with_thinking: u64 = 0;

    for m in &history {
        match m.role {
            crate::types::Role::User => user_messages += 1,
            crate::types::Role::Assistant => {
                assistant_messages += 1;
                if let Some(t) = m.total_ms {
                    if t > 0 {
                        total_latency_ms += t as u64;
                        turns_with_latency += 1;
                    }
                }
                if let Some(th) = m.thinking_ms {
                    if th > 0 {
                        total_thinking_ms += th as u64;
                        turns_with_thinking += 1;
                    }
                }
            }
            crate::types::Role::System => system_messages += 1,
        }
        for tc in &m.tool_calls {
            tool_calls_count += 1;
            *tool_breakdown.entry(tc.name.clone()).or_insert(0) += 1;
        }
    }

    let avg_latency_ms = if turns_with_latency > 0 {
        total_latency_ms / turns_with_latency
    } else {
        0
    };
    let avg_thinking_ms = if turns_with_thinking > 0 {
        total_thinking_ms / turns_with_thinking
    } else {
        0
    };

    ConsoleResult::json(json!({
        "ok": true,
        "sessionId": st.engine.session_id_snapshot(),
        "title": st.engine.session_title(),
        "mode": st.engine.mode.read().as_str(),
        "model": st.engine.model.read().as_str(),
        "tokenCount": st.engine.token_count(),
        "contextUsagePct": st.engine.context_usage_pct(),
        "totalMessages": total_messages,
        "userMessages": user_messages,
        "assistantMessages": assistant_messages,
        "systemMessages": system_messages,
        "toolCallsCount": tool_calls_count,
        "toolBreakdown": tool_breakdown,
        "avgLatencyMs": avg_latency_ms,
        "avgThinkingMs": avg_thinking_ms,
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct TreeQuery {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    max_depth: Option<usize>,
}

async fn get_tree(
    State(st): State<Arc<AppState>>,
    Query(q): Query<TreeQuery>,
) -> ConsoleResult {
    let target_path = if let Some(p) = q.path.as_deref() {
        if Path::new(p).is_absolute() {
            PathBuf::from(p)
        } else {
            st.cwd.join(p)
        }
    } else {
        st.cwd.clone()
    };

    let opts = crate::utils::tree::TreeOptions {
        max_depth: q.max_depth.unwrap_or(3).min(5),
        include_hidden: false,
        max_entries_per_dir: 100,
    };

    let build_res = tokio::task::spawn_blocking(move || {
        crate::utils::tree::build_tree(&target_path, &opts)
    })
    .await;

    match build_res {
        Ok(Ok(tree)) => ConsoleResult::json(json!({
            "ok": true,
            "tree": tree,
            "ascii": crate::utils::tree::render_ascii_tree(&tree),
        })),
        Ok(Err(e)) => ConsoleResult::err(format!("Failed to build directory tree: {e}")),
        Err(e) => ConsoleResult::err(format!("Tree task failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileReadQuery {
    path: String,
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default)]
    limit: Option<usize>,
}

async fn get_file_read(
    State(st): State<Arc<AppState>>,
    Query(q): Query<FileReadQuery>,
) -> ConsoleResult {
    let file_path = if Path::new(&q.path).is_absolute() {
        PathBuf::from(&q.path)
    } else {
        st.cwd.join(&q.path)
    };

    // Cap preview file size at 1MB to prevent memory exhaustion
    const MAX_PREVIEW_BYTES: u64 = 1_048_576;
    if let Ok(meta) = tokio::fs::metadata(&file_path).await {
        if meta.len() > MAX_PREVIEW_BYTES {
            return ConsoleResult::err(format!(
                "File too large for preview ({:.1}MB). Maximum allowed is 1MB.",
                meta.len() as f64 / (1024.0 * 1024.0)
            ));
        }
    }

    match tokio::fs::read_to_string(&file_path).await {
        Ok(content) => {
            let lines: Vec<&str> = content.lines().collect();
            let total_lines = lines.len();
            let offset = q.offset.unwrap_or(1).max(1);
            let limit = q.limit.unwrap_or(total_lines);

            let start_idx = (offset - 1).min(total_lines);
            let end_idx = (start_idx + limit).min(total_lines);
            let slice = &lines[start_idx..end_idx];

            ConsoleResult::json(json!({
                "ok": true,
                "path": q.path,
                "content": slice.join("\n"),
                "totalLines": total_lines,
                "offset": offset,
                "limit": limit,
            }))
        }
        Err(e) => ConsoleResult::err(format!("Failed to read file '{}': {e}", q.path)),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct TemplatesQuery {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    query: Option<String>,
}

async fn get_templates(Query(q): Query<TemplatesQuery>) -> ConsoleResult {
    let templates = crate::utils::templates::search_templates(q.category.as_deref(), q.query.as_deref());
    ConsoleResult::json(json!({ "ok": true, "templates": templates }))
}

async fn get_commands() -> ConsoleResult {
    let commands: Vec<serde_json::Value> = crate::config::commands::SLASH_COMMANDS
        .iter()
        .map(|cmd| {
            json!({
                "id": cmd.id.trim_start_matches('/'),
                "name": cmd.name,
                "syntax": cmd.syntax,
                "icon": cmd.icon,
                "description": cmd.description,
                "detailedHelp": cmd.detailed_help,
                "aliases": cmd.aliases,
                "showInPicker": cmd.show_in_picker,
            })
        })
        .collect();
    ConsoleResult::json(json!({ "ok": true, "commands": commands }))
}

async fn get_render_config() -> ConsoleResult {
    let kinds: Vec<serde_json::Value> = crate::render::REGISTRY
        .iter()
        .map(|k| {
            json!({
                "id": k.id,
                "fences": k.fences,
                "holdDuringStream": k.hold_during_stream,
            })
        })
        .collect();
    let libraries: Vec<serde_json::Value> = crate::render::LIBRARIES
        .iter()
        .map(|l| {
            json!({
                "name": l.name,
                "category": l.category,
                "host": l.host,
                "tag": l.tag,
                "description": l.description,
            })
        })
        .collect();
    ConsoleResult::json(json!({
        "ok": true,
        "kinds": kinds,
        "visualFences": crate::render::visual_holdback_fences(),
        "libraries": libraries,
    }))
}

#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
enum RenderTelemetryPayload {
    Batch {
        events: Vec<crate::render::RenderTelemetryEvent>,
    },
    Single(crate::render::RenderTelemetryEvent),
}

async fn post_render_telemetry(Json(payload): Json<RenderTelemetryPayload>) -> ConsoleResult {
    let events = match payload {
        RenderTelemetryPayload::Batch { events } => events,
        RenderTelemetryPayload::Single(ev) => vec![ev],
    };
    let mut accepted = 0usize;
    for ev in events.into_iter().take(50) {
        crate::render::record_render_event(&ev);
        accepted += 1;
    }
    ConsoleResult::json(json!({ "ok": true, "accepted": accepted }))
}

async fn get_render_telemetry() -> ConsoleResult {
    ConsoleResult::json(json!({
        "ok": true,
        "summary": crate::render::telemetry_snapshot(),
    }))
}

async fn get_tools() -> ConsoleResult {
    let decls = crate::tools::definitions::tool_declarations_with_control();
    let mut tools = Vec::new();

    for d in decls {
        let info = crate::tools::definitions::get_tool_info(&d.name);
        tools.push(json!({
            "name": d.name,
            "description": d.description,
            "icon": info.as_ref().map(|i| i.icon).unwrap_or("🛠️"),
            "category": info.as_ref().map(|i| match i.category {
                crate::tools::definitions::ToolCategory::Filesystem => "filesystem",
                crate::tools::definitions::ToolCategory::Code => "code",
                crate::tools::definitions::ToolCategory::System => "system",
                crate::tools::definitions::ToolCategory::Web => "web",
            }).unwrap_or("system"),
            "dangerLevel": info.as_ref().map(|i| match i.danger_level {
                crate::tools::definitions::DangerLevel::Safe => "safe",
                crate::tools::definitions::DangerLevel::Moderate => "moderate",
                crate::tools::definitions::DangerLevel::Dangerous => "dangerous",
            }).unwrap_or("safe"),
            "parameters": d.parameters,
        }));
    }

    ConsoleResult::json(json!({ "ok": true, "tools": tools }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContentAnalyzeBody {
    text: String,
}

async fn post_content_analyze(Json(body): Json<ContentAnalyzeBody>) -> ConsoleResult {
    let metrics = crate::utils::content::analyze_content(&body.text);
    let report = crate::utils::content::format_content_report(&metrics);
    ConsoleResult::json(json!({
        "ok": true,
        "metrics": metrics,
        "report": report,
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalcEvalBody {
    expression: String,
}

async fn post_calc_eval(Json(body): Json<CalcEvalBody>) -> ConsoleResult {
    match crate::utils::calc::evaluate_expression(&body.expression) {
        Ok(res) => ConsoleResult::json(json!({ "ok": true, "result": res })),
        Err(e) => ConsoleResult::err(e),
    }
}

#[derive(serde::Deserialize)]
struct ComputeAnalyzeBody {
    text: String,
}

async fn post_compute_analyze(Json(body): Json<ComputeAnalyzeBody>) -> ConsoleResult {
    let stats = crate::utils::compute::analyze_text(&body.text);
    let checksum = crate::utils::compute::compute_simple_checksum(&body.text);
    let crc32 = crate::utils::compute::compute_crc32(body.text.as_bytes());
    ConsoleResult::json(json!({
        "ok": true,
        "stats": stats,
        "checksum": checksum,
        "crc32": format!("{:08x}", crc32)
    }))
}

#[derive(serde::Deserialize)]
struct ComputeComplexityBody {
    code: String,
}

async fn post_compute_complexity(Json(body): Json<ComputeComplexityBody>) -> ConsoleResult {
    let report = crate::utils::compute::analyze_code_complexity(&body.code);
    ConsoleResult::json(json!({ "ok": true, "report": report }))
}

#[derive(serde::Deserialize)]
struct ComputeDiffBody {
    a: String,
    b: String,
}

async fn post_compute_diff(Json(body): Json<ComputeDiffBody>) -> ConsoleResult {
    let dist = crate::utils::compute::levenshtein_distance(&body.a, &body.b);
    let sim = crate::utils::compute::similarity_ratio(&body.a, &body.b);
    ConsoleResult::json(json!({ "ok": true, "distance": dist, "similarity": sim }))
}

#[derive(serde::Deserialize)]
struct ComputeCsvBody {
    csv: String,
}

async fn post_compute_csv2md(Json(body): Json<ComputeCsvBody>) -> ConsoleResult {
    let md = crate::utils::compute::csv_to_markdown_table(&body.csv);
    ConsoleResult::json(json!({ "ok": true, "markdown": md }))
}

#[derive(serde::Deserialize)]
struct ComputeBase64Body {
    data: String,
    mode: String,
}

async fn post_compute_base64(Json(body): Json<ComputeBase64Body>) -> ConsoleResult {
    if body.mode == "decode" {
        match crate::utils::compute::decode_base64(&body.data) {
            Ok(bytes) => {
                let text = String::from_utf8(bytes.clone())
                    .unwrap_or_else(|_| format!("<binary: {} bytes>", bytes.len()));
                ConsoleResult::json(json!({ "ok": true, "text": text, "bytes": bytes.len() }))
            }
            Err(e) => ConsoleResult::err(e),
        }
    } else {
        let enc = crate::utils::compute::encode_base64(body.data.as_bytes());
        ConsoleResult::json(json!({ "ok": true, "encoded": enc }))
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClinicalLookupQuery {
    #[serde(default)]
    lab: Option<String>,
    #[serde(default)]
    abbr: Option<String>,
    #[serde(default)]
    meds: Option<String>,
}

async fn get_clinical_lookup(Query(q): Query<ClinicalLookupQuery>) -> ConsoleResult {
    let abbr_result = q.abbr.as_deref().and_then(|a| {
        crate::utils::medical::lookup_medical_abbreviation(a).map(|m| json!({ "abbreviation": a, "meaning": m }))
    });

    let lab_results = q.lab.as_deref().map(|l| crate::utils::medical::search_lab_references(l));

    let drug_alerts = q.meds.as_deref().map(|m| {
        let list: Vec<&str> = m.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        crate::utils::medical::check_drug_interactions(&list)
    });

    ConsoleResult::json(json!({
        "ok": true,
        "abbreviation": abbr_result,
        "labs": lab_results,
        "drugAlerts": drug_alerts,
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuizGenerateBody {
    topic: String,
    #[serde(default)]
    difficulty: Option<String>,
}

async fn post_education_quiz(Json(body): Json<QuizGenerateBody>) -> ConsoleResult {
    let diff = body.difficulty.unwrap_or_else(|| "Intermediate".to_string());
    let deck = crate::utils::education::QuizDeck {
        title: format!("Interactive Mastery Quiz: {}", body.topic),
        topic: body.topic.clone(),
        questions: vec![
            crate::utils::education::QuizQuestion {
                id: "q1".to_string(),
                question: format!("Which of the following describes a foundational concept of {}?", body.topic),
                question_type: crate::utils::education::QuizQuestionType::MultipleChoice,
                options: vec![
                    format!("Core mechanism of {}", body.topic),
                    format!("Common misunderstanding in {}", body.topic),
                    format!("An outdated deprecated pattern"),
                    format!("Irrelevant peripheral detail"),
                ],
                correct_index: 0,
                explanation: format!("Option A correctly states the core mechanism for {}.", body.topic),
                distractor_rationales: vec![
                    "Option B represents a common misconception.".to_string(),
                    "Option C and D are not current best practices.".to_string(),
                ],
                difficulty: diff,
                topic: body.topic,
            }
        ],
    };
    let md = crate::utils::education::format_quiz_markdown(&deck);
    ConsoleResult::json(json!({
        "ok": true,
        "quiz": deck,
        "markdown": md,
    }))
}

#[derive(serde::Deserialize)]
struct BlastQuery {
    file: String,
    #[serde(default)]
    symbol: Option<String>,
}

async fn get_blast_radius(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BlastQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let target = if Path::new(&q.file).is_absolute() {
        PathBuf::from(&q.file)
    } else {
        st.cwd.join(&q.file)
    };

    let sym_filter = q.symbol.clone();
    let res = tokio::task::spawn_blocking(move || {
        let sym_slice: Option<Vec<&str>> = sym_filter.as_deref().map(|s| vec![s]);
        crate::utils::symbols::calculate_blast_radius(
            &cwd,
            &target,
            sym_slice.as_deref(),
        )
    })
    .await;

    match res {
        Ok(report) => ConsoleResult::json(json!({
            "ok": true,
            "report": report,
            "summary": report.summary_line(),
            "markdown": report.markdown_report(),
        })),
        Err(e) => ConsoleResult::err(format!("Blast radius failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
struct SymbolsQuery {
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(serde::Serialize)]
struct WorkspaceSymbolItem {
    name: String,
    kind: String,
    file: String,
    line: usize,
    signature: String,
}

async fn get_symbols(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SymbolsQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let query_filter = q.q.map(|s| s.to_lowercase());
    let max_limit = q.limit.unwrap_or(50).min(100);

    let res = tokio::task::spawn_blocking(move || {
        let mut symbols = Vec::new();
        for entry in walkdir::WalkDir::new(&cwd)
            .max_depth(6)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if e.file_type().is_dir() {
                    !matches!(
                        name.as_ref(),
                        ".git"
                            | "target"
                            | "node_modules"
                            | "dist"
                            | ".next"
                            | "build"
                            | "venv"
                            | ".venv"
                    )
                } else {
                    true
                }
            })
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(
                ext.to_lowercase().as_str(),
                "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go"
            ) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.len() > 256 * 1024 {
                    continue;
                }
            }
            let Ok(content) = std::fs::read_to_string(p) else {
                continue;
            };
            let rel_path = p.strip_prefix(&cwd).unwrap_or(p).to_string_lossy().to_string();
            let file_symbols = crate::utils::symbols::extract_symbols(&content, ext);
            for s in file_symbols {
                if let Some(ref qf) = query_filter {
                    if !s.name.to_lowercase().contains(qf) {
                        continue;
                    }
                }
                let kind_str = match s.kind {
                    crate::utils::symbols::SymbolKind::Function
                    | crate::utils::symbols::SymbolKind::Method => "function",
                    crate::utils::symbols::SymbolKind::Struct => "struct",
                    crate::utils::symbols::SymbolKind::Class => "class",
                    crate::utils::symbols::SymbolKind::Interface => "interface",
                    crate::utils::symbols::SymbolKind::Trait => "trait",
                    crate::utils::symbols::SymbolKind::Enum => "enum",
                    crate::utils::symbols::SymbolKind::Type => "type",
                    crate::utils::symbols::SymbolKind::Constant => "constant",
                };
                symbols.push(WorkspaceSymbolItem {
                    name: s.name,
                    kind: kind_str.to_string(),
                    file: rel_path.clone(),
                    line: s.line,
                    signature: s.signature,
                });
                if symbols.len() >= max_limit {
                    break;
                }
            }
            if symbols.len() >= max_limit {
                break;
            }
        }
        symbols
    })
    .await;

    match res {
        Ok(syms) => ConsoleResult::json(json!({ "symbols": syms })),
        Err(e) => ConsoleResult::err(format!("Symbol scan failed: {e}")),
    }
}

#[derive(serde::Deserialize, Default)]
struct UndoBody {
    #[serde(default)]
    file: Option<String>,
}

async fn post_undo(
    State(st): State<Arc<AppState>>,
    body: Option<Json<UndoBody>>,
) -> ConsoleResult {
    let session_id = st.engine.session_id_snapshot();
    let target_file = body.and_then(|b| b.file.clone());
    let cp_opt = match target_file {
        Some(ref f) => {
            let list = crate::services::checkpoints::list(&session_id);
            list.into_iter().find(|cp| cp.original.ends_with(f) || &cp.original == f)
        }
        None => crate::services::checkpoints::pop_latest(&session_id),
    };
    match cp_opt {
        None => ConsoleResult::json(json!({
            "ok": false,
            "message": "No file edit checkpoints found to restore for this session."
        })),
        Some(cp) => match crate::services::checkpoints::restore(&cp, &session_id) {
            Ok(msg) => {
                st.engine.add_system_message(format!(
                    "⏪ **File Restored From Checkpoint**\n\n- File: `{}`\n- Tool: `{}`\n- Timestamp: {}\n- {msg}",
                    cp.original,
                    cp.tool,
                    cp.at.format("%H:%M:%S UTC")
                ));
                ConsoleResult::json(json!({
                    "ok": true,
                    "message": format!("Restored {}", cp.original),
                    "file": cp.original
                }))
            }
            Err(err) => ConsoleResult::err(format!("Failed to restore checkpoint: {err}")),
        },
    }
}

#[derive(serde::Deserialize)]
struct GitDiffQuery {
    #[serde(default)]
    path: Option<String>,
}

async fn get_git_diff(
    State(st): State<Arc<AppState>>,
    Query(q): Query<GitDiffQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let subpath = q.path.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::get_working_tree_diff(&cwd, subpath.as_deref())
    })
    .await;

    match res {
        Ok(Ok(diff_info)) => ConsoleResult::json(json!({
            "ok": true,
            "isRepo": diff_info.is_repo,
            "branch": diff_info.branch,
            "hasChanges": diff_info.has_changes,
            "statSummary": diff_info.stat_summary,
            "diff": diff_info.diff,
            "filesChanged": diff_info.files_changed,
        })),
        Ok(Err(err)) => ConsoleResult::json(json!({
            "ok": false,
            "error": format!("{err}"),
            "hasChanges": false,
            "isRepo": false,
        })),
        Err(e) => ConsoleResult::err(format!("Git diff task failed: {e}")),
    }
}

async fn get_git_status(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::get_git_status_report(&cwd)
    })
    .await;

    match res {
        Ok(Ok(report)) => ConsoleResult::json(json!({
            "ok": true,
            "status": report,
        })),
        Ok(Err(err)) => ConsoleResult::json(json!({
            "ok": false,
            "error": format!("{err}"),
        })),
        Err(e) => ConsoleResult::err(format!("Git status task failed: {e}")),
    }
}

#[derive(serde::Deserialize, Default)]
struct GitCommitBody {
    #[serde(default)]
    message: Option<String>,
}

async fn post_git_commit(
    State(st): State<Arc<AppState>>,
    Json(body): Json<GitCommitBody>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let msg = body.message.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::create_git_commit(&cwd, msg.as_deref())
    })
    .await;

    match res {
        Ok(Ok(result)) => ConsoleResult::json(json!({
            "ok": true,
            "result": result,
        })),
        Ok(Err(err)) => ConsoleResult::err(format!("{err}")),
        Err(e) => ConsoleResult::err(format!("Git commit task failed: {e}")),
    }
}

#[derive(serde::Deserialize, Default)]
struct GitDiscardBody {
    #[serde(default)]
    path: Option<String>,
}

async fn post_git_discard(
    State(st): State<Arc<AppState>>,
    Json(body): Json<GitDiscardBody>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let path = body.path.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::discard_working_tree_changes(&cwd, path.as_deref())
    })
    .await;

    match res {
        Ok(Ok(msg)) => ConsoleResult::json(json!({
            "ok": true,
            "message": msg,
        })),
        Ok(Err(err)) => ConsoleResult::err(format!("{err}")),
        Err(e) => ConsoleResult::err(format!("Git discard task failed: {e}")),
    }
}

async fn get_checkpoints(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let session_id = st.engine.session_id_snapshot();
    let cps = crate::services::checkpoints::list(&session_id);
    ConsoleResult::json(json!({
        "ok": true,
        "checkpoints": cps,
    }))
}

#[derive(serde::Deserialize)]
struct SearchQuery {
    q: String,
    #[serde(default)]
    content: bool,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchMatchItem {
    file: String,
    line: Option<usize>,
    text: Option<String>,
}

async fn get_search(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SearchQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let query_lower = q.q.to_lowercase();
    let search_content = q.content;
    let max_limit = q.limit.unwrap_or(50).min(100);

    if query_lower.trim().is_empty() {
        return ConsoleResult::json(json!({
            "ok": true,
            "query": q.q,
            "matches": Vec::<SearchMatchItem>::new(),
        }));
    }

    let res = tokio::task::spawn_blocking(move || {
        let mut matches = Vec::new();
        for entry in walkdir::WalkDir::new(&cwd)
            .max_depth(8)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if e.file_type().is_dir() {
                    !matches!(
                        name.as_ref(),
                        ".git"
                            | "target"
                            | "node_modules"
                            | "dist"
                            | ".next"
                            | "build"
                            | "venv"
                            | ".venv"
                            | ".cache"
                    )
                } else {
                    true
                }
            })
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let rel = p.strip_prefix(&cwd).unwrap_or(p).to_string_lossy().to_string();

            if !search_content {
                if rel.to_lowercase().contains(&query_lower) {
                    matches.push(SearchMatchItem {
                        file: rel,
                        line: None,
                        text: None,
                    });
                    if matches.len() >= max_limit {
                        break;
                    }
                }
            } else {
                if let Ok(meta) = entry.metadata() {
                    if meta.len() > 512 * 1024 {
                        continue;
                    }
                }
                let Ok(content) = std::fs::read_to_string(p) else {
                    continue;
                };
                for (idx, line) in content.lines().enumerate() {
                    if line.to_lowercase().contains(&query_lower) {
                        matches.push(SearchMatchItem {
                            file: rel.clone(),
                            line: Some(idx + 1),
                            text: Some(line.trim().to_string()),
                        });
                        if matches.len() >= max_limit {
                            break;
                        }
                    }
                }
                if matches.len() >= max_limit {
                    break;
                }
            }
        }
        matches
    })
    .await;

    match res {
        Ok(m) => ConsoleResult::json(json!({
            "ok": true,
            "query": q.q,
            "matches": m,
        })),
        Err(e) => ConsoleResult::err(format!("Search task failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
struct PinMessageBody {
    id: String,
    pinned: bool,
}

async fn post_message_pin(
    State(st): State<Arc<AppState>>,
    Json(body): Json<PinMessageBody>,
) -> ConsoleResult {
    let updated = st.engine.set_message_pinned(&body.id, body.pinned);
    ConsoleResult::json(json!({
        "ok": updated,
        "id": body.id,
        "pinned": body.pinned
    }))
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
    /// Per-turn instructions/data that should reach the model but stay out of
    /// the visible and persisted conversation transcript.
    #[serde(default)]
    turn_context: Option<String>,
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
                    turn_context: body.turn_context,
                    ..Default::default()
                },
            )
            .await;
    });
    ConsoleResult::ok()
}

async fn post_cancel(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let _ = st.cancel_goal();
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

#[derive(serde::Deserialize)]
struct BatchDeleteBody {
    ids: Vec<String>,
}

async fn sessions_batch_delete(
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

async fn sessions_clear_all(State(st): State<Arc<AppState>>) -> ConsoleResult {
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

#[derive(serde::Deserialize)]
struct ProcessStartBody {
    command: String,
    cwd: Option<String>,
}

#[derive(serde::Deserialize)]
struct ProcessStopBody {
    id: String,
}

#[derive(serde::Deserialize)]
struct ProcessLogsQuery {
    id: String,
    tail: Option<usize>,
}

async fn post_process_start(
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

async fn get_process_logs(
    Query(q): Query<ProcessLogsQuery>,
) -> ConsoleResult {
    match crate::services::background_process::PROCESS_MANAGER.get_logs(&q.id, q.tail) {
        Some(lines) => ConsoleResult::json(json!({ "ok": true, "id": q.id, "lines": lines })),
        None => ConsoleResult::err(format!("Process '{}' not found", q.id)),
    }
}

async fn post_process_stop(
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

async fn get_process_list() -> ConsoleResult {
    let list = crate::services::background_process::PROCESS_MANAGER.list();
    ConsoleResult::json(json!({ "ok": true, "processes": list }))
}

async fn get_project_fingerprint(
    State(st): State<Arc<AppState>>,
) -> ConsoleResult {
    let fp = crate::services::fingerprint::load_or_detect(&st.cwd).await;
    ConsoleResult::json(json!({ "ok": true, "fingerprint": fp }))
}

#[derive(Debug, serde::Deserialize)]
pub struct AuthLoginBody {
    pub username: Option<String>,
    pub password: Option<String>,
}

async fn post_auth_login(
    State(st): State<Arc<AppState>>,
    Json(body): Json<AuthLoginBody>,
) -> ConsoleResult {
    let username = body.username.unwrap_or_default().trim().to_string();
    let password = body.password.unwrap_or_default();

    if username.is_empty() || password.is_empty() {
        return ConsoleResult::err_code(
            StatusCode::BAD_REQUEST,
            "Username and password are required".into(),
        );
    }

    let valid = st.engine.store.verify_user(&username, &password).await;
    if !valid {
        return ConsoleResult::err_code(
            StatusCode::UNAUTHORIZED,
            "Invalid username or password".into(),
        );
    }

    let token = uuid::Uuid::new_v4().to_string().replace('-', "");
    st.add_session_token(token.clone());
    st.engine.store.save_session_token(&token, &username).await;

    ConsoleResult::json(json!({
        "ok": true,
        "token": token,
        "user": {
            "username": username,
            "role": "admin"
        }
    }))
}

async fn post_auth_logout(
    State(st): State<Arc<AppState>>,
    req: Request,
) -> ConsoleResult {
    let mut tok_opt = None;
    if let Some(auth_val) = req.headers().get(header::AUTHORIZATION) {
        if let Ok(auth_str) = auth_val.to_str() {
            if let Some(t) = auth_str.strip_prefix("Bearer ").or_else(|| auth_str.strip_prefix("bearer ")) {
                tok_opt = Some(t.trim().to_string());
            }
        }
    }
    if tok_opt.is_none() {
        if let Some(tok_val) = req.headers().get("x-nexus-auth").or_else(|| req.headers().get("X-Nexus-Auth")) {
            if let Ok(tok_str) = tok_val.to_str() {
                tok_opt = Some(tok_str.trim().to_string());
            }
        }
    }
    if let Some(tok) = tok_opt {
        st.remove_session_token(&tok);
        st.engine.store.revoke_session_token(&tok).await;
    }
    ConsoleResult::ok()
}

async fn get_auth_status(
    State(st): State<Arc<AppState>>,
    req: Request,
) -> ConsoleResult {
    let mut token_found = None;
    if let Some(auth_val) = req.headers().get(header::AUTHORIZATION) {
        if let Ok(auth_str) = auth_val.to_str() {
            if let Some(tok) = auth_str.strip_prefix("Bearer ").or_else(|| auth_str.strip_prefix("bearer ")) {
                token_found = Some(tok.trim().to_string());
            }
        }
    }
    if token_found.is_none() {
        if let Some(tok_val) = req.headers().get("x-nexus-auth").or_else(|| req.headers().get("X-Nexus-Auth")) {
            if let Ok(tok_str) = tok_val.to_str() {
                token_found = Some(tok_str.trim().to_string());
            }
        }
    }
    if token_found.is_none() {
        if let Some(query) = req.uri().query() {
            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    if (k == "token" || k == "auth") && !v.is_empty() {
                        token_found = Some(v.trim().to_string());
                        break;
                    }
                }
            }
        }
    }

    if let Some(tok) = token_found {
        if st.is_token_valid(&tok) || st.engine.store.is_session_token_valid_in_db(&tok).await {
            st.add_session_token(tok);
            return ConsoleResult::json(json!({
                "ok": true,
                "authenticated": true,
                "user": { "username": "admin", "role": "admin" }
            }));
        }
    }

    ConsoleResult::err_code(
        StatusCode::UNAUTHORIZED,
        "Not authenticated".into(),
    )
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
    fn host_validation_accepts_loopback_hosts_only() {
        for ok in [
            "localhost",
            "localhost:7421",
            "127.0.0.1",
            "127.0.0.1:7421",
            "[::1]:7421",
            "[::1]",
            "127.0.0.9:3000",
        ] {
            assert!(super::is_loopback_host(ok), "{ok} should be allowed loopback host");
        }
        for bad in [
            "evil.com",
            "evil.com:7421",
            "localhost.evil.com",
            "192.168.1.1:7421",
            "10.0.0.1",
            "169.254.169.254",
            "",
            "[::2]:7421",
        ] {
            assert!(!super::is_loopback_host(bad), "{bad} must be refused by host check");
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

    #[tokio::test]
    async fn gets_tools_catalog() {
        let res = super::get_tools().await;
        if let super::ConsoleResult::Json(v) = res {
            let tools = v.get("tools").and_then(serde_json::Value::as_array).unwrap();
            assert_eq!(tools.len(), 24);
            assert!(tools.iter().any(|t| t["name"] == "read_file"));
            assert!(tools.iter().any(|t| t["name"] == "content_metrics"));
            assert!(tools.iter().any(|t| t["name"] == "clinical_reference"));
            assert!(tools.iter().any(|t| t["name"] == "data_visualize"));
            assert!(tools.iter().any(|t| t["name"] == "manage_process"));
            assert!(tools.iter().any(|t| t["name"] == "run_code"));
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn gets_templates_catalog() {
        let res = super::get_templates(axum::extract::Query(super::TemplatesQuery {
            category: Some("coding".to_string()),
            query: None,
        }))
        .await;
        if let super::ConsoleResult::Json(v) = res {
            let tmpl = v.get("templates").and_then(serde_json::Value::as_array).unwrap();
            assert!(!tmpl.is_empty());
            assert!(tmpl.iter().all(|t| t["category"] == "coding"));
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn posts_calc_eval() {
        let res = super::post_calc_eval(axum::Json(super::CalcEvalBody {
            expression: "2 + 2 * 3".to_string(),
        }))
        .await;
        if let super::ConsoleResult::Json(v) = res {
            assert_eq!(v["result"]["value"], 8.0);
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn posts_compute_endpoints() {
        let res = super::post_compute_analyze(axum::Json(super::ComputeAnalyzeBody {
            text: "Hello Rust Workspace".to_string(),
        }))
        .await;
        if let super::ConsoleResult::Json(v) = res {
            assert_eq!(v["ok"], true);
            assert_eq!(v["stats"]["word_count"], 3);
        } else {
            panic!("Expected Json result");
        }

        let diff_res = super::post_compute_diff(axum::Json(super::ComputeDiffBody {
            a: "cat".to_string(),
            b: "car".to_string(),
        }))
        .await;
        if let super::ConsoleResult::Json(v) = diff_res {
            assert_eq!(v["ok"], true);
            assert_eq!(v["distance"], 1);
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn posts_content_analyze() {
        let res = super::post_content_analyze(axum::Json(super::ContentAnalyzeBody {
            text: "Nexus workspace is lightning fast and production ready.".to_string(),
        }))
        .await;
        if let super::ConsoleResult::Json(v) = res {
            assert!(v["metrics"]["wordCount"].as_u64().unwrap() >= 8);
            assert!(v["report"].as_str().unwrap().contains("Content Analysis Report"));
        } else {
            panic!("Expected Json result");
        }
    }

    fn test_state() -> std::sync::Arc<super::AppState> {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let engine = std::sync::Arc::new(crate::chat::ChatEngine::new(tx));
        let (bus, _) = tokio::sync::broadcast::channel(16);
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        super::AppState::new(engine, bus, cwd)
    }

    #[tokio::test]
    async fn gets_git_diff_and_status() {
        let st = test_state();
        let status_res = super::get_git_status(axum::extract::State(st.clone())).await;
        if let super::ConsoleResult::Json(v) = status_res {
            assert!(v.get("ok").is_some());
        } else {
            panic!("Expected Json result");
        }

        let diff_res = super::get_git_diff(
            axum::extract::State(st),
            axum::extract::Query(super::GitDiffQuery { path: None }),
        )
        .await;
        if let super::ConsoleResult::Json(v) = diff_res {
            assert!(v.get("ok").is_some());
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn gets_search_matches() {
        let st = test_state();
        let res = super::get_search(
            axum::extract::State(st),
            axum::extract::Query(super::SearchQuery {
                q: "routes".to_string(),
                content: false,
                limit: Some(10),
            }),
        )
        .await;
        if let super::ConsoleResult::Json(v) = res {
            assert_eq!(v["ok"], true);
            let matches = v["matches"].as_array().unwrap();
            assert!(!matches.is_empty());
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn batch_delete_and_clear_sessions() {
        let st = test_state();
        let batch_res = super::sessions_batch_delete(
            axum::extract::State(st.clone()),
            axum::Json(super::BatchDeleteBody {
                ids: vec!["non-existent-session-id".to_string()],
            }),
        )
        .await;
        if let super::ConsoleResult::Json(v) = batch_res {
            assert_eq!(v["ok"], true);
            assert_eq!(v["deleted"], 0);
        } else {
            panic!("Expected Json result");
        }

        let clear_res = super::sessions_clear_all(axum::extract::State(st)).await;
        if let super::ConsoleResult::Json(v) = clear_res {
            assert_eq!(v["ok"], true);
        } else {
            panic!("Expected Json result");
        }
    }

    #[tokio::test]
    async fn gets_commands_catalog_and_render_config() {
        if let super::ConsoleResult::Json(v) = super::get_commands().await {
            assert_eq!(v["ok"], true);
            let cmds = v["commands"].as_array().unwrap();
            assert!(cmds.iter().any(|c| c["id"] == "chart"));
            assert!(cmds.iter().any(|c| c["id"] == "diagram"));
        } else {
            panic!("Expected Json result for get_commands");
        }

        if let super::ConsoleResult::Json(v) = super::get_render_config().await {
            assert_eq!(v["ok"], true);
            let fences = v["visualFences"].as_array().unwrap();
            assert!(fences.iter().any(|f| f == "chart"));
            assert!(fences.iter().any(|f| f == "mermaid"));
        } else {
            panic!("Expected Json result for get_render_config");
        }
    }

    #[tokio::test]
    async fn posts_and_gets_render_telemetry() {
        let payload = super::RenderTelemetryPayload::Batch {
            events: vec![crate::render::RenderTelemetryEvent {
                provider: "gemini".into(),
                model: "gemini-flash-lite-latest".into(),
                kind: "chart".into(),
                outcome: crate::render::RenderOutcome::Ok,
                ms: 15,
            }],
        };
        if let super::ConsoleResult::Json(v) = super::post_render_telemetry(axum::Json(payload)).await {
            assert_eq!(v["ok"], true);
            assert_eq!(v["accepted"], 1);
        } else {
            panic!("Expected Json result for post_render_telemetry");
        }

        if let super::ConsoleResult::Json(v) = super::get_render_telemetry().await {
            assert_eq!(v["ok"], true);
            assert!(v["summary"].is_array());
        } else {
            panic!("Expected Json result for get_render_telemetry");
        }
    }
}
