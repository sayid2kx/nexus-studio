//! HTTP surface — REST for actions, SSE for the live event stream.
//!
//! Wire philosophy: `GET /api/events` is the one long-lived stream carrying
//! every engine envelope (`conv::event_to_json` shapes) plus the server's
//! own synthetic envelopes (`state`, `sessionStarted`, `historyBatch`).
//! Every mutation is a small idempotent POST, so reconnects are trivial:
//! re-open SSE, re-`GET /api/state`, done.

use super::handlers_auth::*;
use super::handlers_plan::*;
use super::handlers_pqc::*;
use super::handlers_process::*;
use super::handlers_sessions::*;
use super::handlers_settings::*;
use super::handlers_sse::*;
use super::handlers_turn::*;
use super::handlers_workspace::*;
use super::rate_limit::RateLimiter;
use super::state::AppState;
use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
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
        .route("/api/session/branch", post(session_branch))
        .route("/api/session/rename", post(session_rename))
        .route("/api/session/{id}", delete(session_delete))
        .route("/api/message", post(post_message))
        .route("/api/cancel", post(post_cancel))
        .route("/api/permission", post(post_permission))
        .route("/api/question", post(post_question))
        .route("/api/plan", post(post_plan))
        .route("/api/model", post(post_model))
        .route("/api/mode", post(post_mode))
        .route("/api/settings", get(get_settings).post(post_settings))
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
        .route("/api/pqc/status", get(get_pqc_status))
        .route("/api/pqc/hash", post(post_pqc_hash))
        .route("/api/pqc/keys/generate", post(post_pqc_key_generate))
        .route("/api/pqc/keys/rotate", post(post_pqc_key_rotate))
        .route("/api/pqc/kem/encapsulate", post(post_pqc_kem_encapsulate))
        .route("/api/pqc/kem/decapsulate", post(post_pqc_kem_decapsulate))
        .route("/api/pqc/hybrid/encrypt", post(post_pqc_hybrid_encrypt))
        .route("/api/pqc/hybrid/decrypt", post(post_pqc_hybrid_decrypt))
        .route("/api/pqc/dsa/sign", post(post_pqc_dsa_sign))
        .route("/api/pqc/dsa/verify", post(post_pqc_dsa_verify))
        .route("/api/pqc/vault/seal", post(post_pqc_vault_seal))
        .route("/api/pqc/vault/unseal", post(post_pqc_vault_unseal))
        .route("/api/pqc/vault/{id}", delete(delete_pqc_vault_secret))
        .layer(middleware::from_fn_with_state(state.clone(), security_middleware))
        .layer(cors_layer())
        .layer(middleware::from_fn(log_requests))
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

    // 0b. Per-IP rate limiting. This API can run shell commands with the
    // server's privileges; a runaway client must not saturate it. The peer
    // address rides ConnectInfo in production; embedded/test routers fall
    // back to loopback so no request is ever exempt from a bucket.
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |ci| ci.0.ip());
    if !rate_limiter().check(peer) {
        tracing::warn!(
            target: "nexus_rs::web",
            peer = %peer,
            path = %req.uri().path(),
            "rate limit exceeded"
        );
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "1")],
            Json(json!({
                "ok": false,
                "error": "Too many requests: per-IP rate limit exceeded, retry shortly"
            })),
        )
            .into_response());
    }

    // 1. Host header validation (DNS rebinding attack protection)
    if let Some(host_val) = req.headers().get(header::HOST)
        && let Ok(host_str) = host_val.to_str()
            && !is_loopback_host(host_str) && !is_allowed_host(host_str) {
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!("Forbidden: Host '{}' is not permitted (DNS rebinding protection)", host_str)
                    })),
                ));
            }

    // 2. Origin validation on state-changing requests (CSRF protection)
    let method = req.method();
    if (method == Method::POST || method == Method::DELETE || method == Method::PUT || method == Method::PATCH)
        && let Some(origin_val) = req.headers().get(header::ORIGIN)
            && let Ok(origin_str) = origin_val.to_str()
                && !is_loopback_origin(origin_str) && !extra_origins().iter().any(|o| o == origin_str) {
                    return Err((
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "ok": false,
                            "error": format!("Forbidden: Cross-origin mutation request from '{}' rejected", origin_str)
                        })),
                    ));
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
        // When the token arrived via the URL query, echo it back as an
        // HttpOnly cookie so subsequent requests do not need it in the URL.
        let mut cookie_to_set: Option<String> = None;
        let mut from_query = false;

        if let Some(auth_val) = req.headers().get(header::AUTHORIZATION)
            && let Ok(auth_str) = auth_val.to_str()
                && let Some(token) = auth_str.strip_prefix("Bearer ").or_else(|| auth_str.strip_prefix("bearer ")) {
                    token_candidate = Some(token.trim().to_string());
                }

        if token_candidate.is_none()
            && let Some(tok_val) = req.headers().get("x-nexus-auth").or_else(|| req.headers().get("X-Nexus-Auth"))
                && let Ok(tok_str) = tok_val.to_str() {
                    token_candidate = Some(tok_str.trim().to_string());
                }

        // Cookie set by an earlier `?token=` page load (see below).
        if token_candidate.is_none()
            && let Some(cookie) = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok())
                && let Some(tok) = token_from_cookie_header(cookie) {
                    token_candidate = Some(tok.to_string());
                }

        // Query-string token: GET/HEAD only. The URL lands in browser
        // history, server logs and referrers, so it may bootstrap a read-only
        // page load (and the SSE stream, which cannot set headers) but must
        // never authorize a mutation.
        if token_candidate.is_none()
            && matches!(*req.method(), Method::GET | Method::HEAD)
            && let Some(query) = req.uri().query() {
                for pair in query.split('&') {
                    if let Some((k, v)) = pair.split_once('=')
                        && (k == "token" || k == "auth") && !v.is_empty() {
                            token_candidate = Some(v.trim().to_string());
                            from_query = true;
                            break;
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
            if authorized && from_query {
                cookie_to_set = cookie_header_value(tok);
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

        let mut response = next.run(req).await;
        if let Some(cookie) = cookie_to_set
            && let Ok(value) = HeaderValue::from_str(&cookie) {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
        return Ok(response);
    }

    Ok(next.run(req).await)
}

/// Extract `nexus_auth` from a `Cookie` header value.
fn token_from_cookie_header(cookie: &str) -> Option<&str> {
    cookie.split(';').find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == "nexus_auth" && !value.is_empty()).then_some(value)
    })
}

/// `Set-Cookie` value for an authenticated token, or `None` when the token is
/// not cookie-safe (cookies are unquoted, so restrict to token characters).
fn cookie_header_value(token: &str) -> Option<String> {
    let safe = token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !safe || token.is_empty() {
        return None;
    }
    // 8h: one work session. HttpOnly keeps it away from page scripts;
    // SameSite=Strict keeps other sites from riding it.
    Some(format!(
        "nexus_auth={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=28800"
    ))
}

fn rate_limiter() -> &'static RateLimiter {
    static LIMITER: once_cell::sync::Lazy<RateLimiter> =
        once_cell::sync::Lazy::new(RateLimiter::from_env);
    &LIMITER
}

/// Request logger: one line per request (debug), warnings for failures.
async fn log_requests(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let started = std::time::Instant::now();
    let response = next.run(req).await;
    let status = response.status();
    let ms = started.elapsed().as_millis() as u64;
    if status.is_client_error() || status.is_server_error() {
        tracing::warn!(
            target: "nexus_rs::web",
            %method, path = %path, status = status.as_u16(), ms,
            "request failed"
        );
    } else {
        tracing::debug!(
            target: "nexus_rs::web",
            %method, path = %path, status = status.as_u16(), ms,
            "request"
        );
    }
    response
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
    fn cookie_header_round_trips_the_auth_token() {
        let set = super::cookie_header_value("abc123DEF-_.").expect("token-safe");
        assert!(set.starts_with("nexus_auth=abc123DEF-_."));
        assert!(set.contains("HttpOnly"));
        assert!(set.contains("SameSite=Strict"));
        // Parse it back the way the middleware does.
        let cookie_pair = set.split(';').next().unwrap();
        assert_eq!(
            super::token_from_cookie_header(cookie_pair),
            Some("abc123DEF-_.")
        );
    }

    #[test]
    fn cookie_helpers_reject_unsafe_or_absent_tokens() {
        assert_eq!(super::cookie_header_value(""), None);
        assert_eq!(super::cookie_header_value("has space"), None);
        assert_eq!(super::cookie_header_value("semi;colon"), None);
        assert_eq!(super::token_from_cookie_header(""), None);
        assert_eq!(super::token_from_cookie_header("other=1; nexus_auth="), None);
        assert_eq!(
            super::token_from_cookie_header("other=1; nexus_auth=tok; more=2"),
            Some("tok")
        );
    }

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
            assert_eq!(tools.len(), 29);
            assert!(tools.iter().any(|t| t["name"] == "read_file"));
            assert!(tools.iter().any(|t| t["name"] == "content_metrics"));
            assert!(tools.iter().any(|t| t["name"] == "clinical_reference"));
            assert!(tools.iter().any(|t| t["name"] == "data_visualize"));
            assert!(tools.iter().any(|t| t["name"] == "manage_process"));
            assert!(tools.iter().any(|t| t["name"] == "run_code"));
            assert!(tools.iter().any(|t| t["name"] == "pqc_crypto"));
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
    async fn session_branch_truncates_and_returns_prompt() {
        use crate::types::{Message, Role};
        let st = test_state();
        let u1 = Message::new(Role::User, "branch me please");
        let a1 = Message::new(Role::Assistant, "answer one");
        let u2 = Message::new(Role::User, "keep me");
        let (u1_id, a1_id) = (u1.id.clone(), a1.id.clone());
        for m in [u1, a1, u2] {
            st.engine.commit(m);
        }

        // Assistant message cannot be a branch point.
        let bad = super::session_branch(
            axum::extract::State(st.clone()),
            axum::Json(super::BranchBody { message_id: a1_id }),
        )
        .await;
        assert!(!bad.is_ok());
        assert_eq!(st.engine.snapshot_history().len(), 3);

        let res = super::session_branch(
            axum::extract::State(st.clone()),
            axum::Json(super::BranchBody { message_id: u1_id }),
        )
        .await;
        if let super::ConsoleResult::Json(v) = res {
            assert_eq!(v["ok"], true);
            assert_eq!(v["prompt"], "branch me please");
        } else {
            panic!("Expected Json result for session_branch");
        }
        assert!(st.engine.snapshot_history().is_empty());
    }

    #[tokio::test]
    async fn gets_commands_catalog_and_render_config() {
        if let super::ConsoleResult::Json(v) =
            super::get_commands(axum::extract::State(test_state())).await
        {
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

    #[tokio::test]
    async fn pqc_endpoints_hash_encrypt_decrypt_sign_verify_roundtrip() {
        // Hash endpoint
        let hash_res = super::post_pqc_hash(axum::Json(super::PqcHashBody {
            text: "".to_string(),
            algorithm: Some("SHA3-256".to_string()),
        }))
        .await;
        if let super::ConsoleResult::Json(v) = hash_res {
            assert_eq!(v["ok"], true);
            assert_eq!(
                v["sha3_256"],
                "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
            );
        } else {
            panic!("Expected Json result for post_pqc_hash");
        }

        // Ephemeral keygen -> Hybrid encrypt -> Hybrid decrypt -> Sign -> Verify
        let status_res = super::get_pqc_status().await;
        assert!(matches!(status_res, super::ConsoleResult::Json(ref v) if v["ok"] == true && v["tls"]["postQuantumKexEnabled"] == true));

        let enc_res = super::post_pqc_hybrid_encrypt(axum::Json(super::PqcHybridEncryptBody {
            plaintext: "Nexus PQC payload".to_string(),
            public_bundle: None,
            key_id: None,
            aad: Some("unit-test".to_string()),
        }))
        .await;
        let env_val = match enc_res {
            super::ConsoleResult::Json(v) => {
                assert_eq!(v["ok"], true);
                v["envelope"].clone()
            }
            _ => panic!("Expected Json result for hybrid encrypt"),
        };

        let dec_res = super::post_pqc_hybrid_decrypt(axum::Json(super::PqcHybridDecryptBody {
            envelope: env_val,
            x25519_secret_b64: None,
            mlkem768_seed_b64: None,
        }))
        .await;
        match dec_res {
            super::ConsoleResult::Json(v) => {
                assert_eq!(v["ok"], true);
                assert_eq!(v["plaintext"], "Nexus PQC payload");
                assert_eq!(v["aad"], "unit-test");
            }
            _ => panic!("Expected Json result for hybrid decrypt"),
        }

        let sign_res = super::post_pqc_dsa_sign(axum::Json(super::PqcDsaSignBody {
            message: "Attest this artifact".to_string(),
            context: Some("test-ctx".to_string()),
            key_id: None,
        }))
        .await;
        let sig_env = match sign_res {
            super::ConsoleResult::Json(v) => {
                assert_eq!(v["ok"], true);
                v["envelope"].clone()
            }
            _ => panic!("Expected Json result for dsa sign"),
        };

        let verify_ok = super::post_pqc_dsa_verify(axum::Json(super::PqcDsaVerifyBody {
            message: "Attest this artifact".to_string(),
            envelope: Some(sig_env.clone()),
            algorithm: None,
            verifying_key: None,
            signature: None,
            context: None,
        }))
        .await;
        assert!(matches!(verify_ok, super::ConsoleResult::Json(ref v) if v["valid"] == true));

        let verify_tampered = super::post_pqc_dsa_verify(axum::Json(super::PqcDsaVerifyBody {
            message: "Tampered artifact".to_string(),
            envelope: Some(sig_env),
            algorithm: None,
            verifying_key: None,
            signature: None,
            context: None,
        }))
        .await;
        assert!(matches!(verify_tampered, super::ConsoleResult::Json(ref v) if v["valid"] == false));
    }
}
