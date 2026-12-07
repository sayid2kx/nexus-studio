use super::routes::ConsoleResult;
use axum::extract::Request;
use axum::http::header;
use super::state::AppState;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
};
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, serde::Deserialize)]
pub struct AuthLoginBody {
    pub username: Option<String>,
    pub password: Option<String>,
}

pub(crate) async fn post_auth_login(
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

    let token = crate::crypto::pqc::generate_csprng_token_hex(32)
        .unwrap_or_else(|_| uuid::Uuid::new_v4().to_string().replace('-', ""));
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

pub(crate) async fn post_auth_logout(
    State(st): State<Arc<AppState>>,
    req: Request,
) -> ConsoleResult {
    let mut tok_opt = None;
    if let Some(auth_val) = req.headers().get(header::AUTHORIZATION)
        && let Ok(auth_str) = auth_val.to_str()
            && let Some(t) = auth_str.strip_prefix("Bearer ").or_else(|| auth_str.strip_prefix("bearer ")) {
                tok_opt = Some(t.trim().to_string());
            }
    if tok_opt.is_none()
        && let Some(tok_val) = req.headers().get("x-nexus-auth").or_else(|| req.headers().get("X-Nexus-Auth"))
            && let Ok(tok_str) = tok_val.to_str() {
                tok_opt = Some(tok_str.trim().to_string());
            }
    if let Some(tok) = tok_opt {
        st.remove_session_token(&tok);
        st.engine.store.revoke_session_token(&tok).await;
    }
    ConsoleResult::ok()
}

pub(crate) async fn get_auth_status(
    State(st): State<Arc<AppState>>,
    req: Request,
) -> ConsoleResult {
    let mut token_found = None;
    if let Some(auth_val) = req.headers().get(header::AUTHORIZATION)
        && let Ok(auth_str) = auth_val.to_str()
            && let Some(tok) = auth_str.strip_prefix("Bearer ").or_else(|| auth_str.strip_prefix("bearer ")) {
                token_found = Some(tok.trim().to_string());
            }
    if token_found.is_none()
        && let Some(tok_val) = req.headers().get("x-nexus-auth").or_else(|| req.headers().get("X-Nexus-Auth"))
            && let Ok(tok_str) = tok_val.to_str() {
                token_found = Some(tok_str.trim().to_string());
            }
    if token_found.is_none()
        && let Some(query) = req.uri().query() {
            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=')
                    && (k == "token" || k == "auth") && !v.is_empty() {
                        token_found = Some(v.trim().to_string());
                        break;
                    }
            }
        }

    if let Some(tok) = token_found
        && (st.is_token_valid(&tok) || st.engine.store.is_session_token_valid_in_db(&tok).await) {
            st.add_session_token(tok);
            return ConsoleResult::json(json!({
                "ok": true,
                "authenticated": true,
                "user": { "username": "admin", "role": "admin" }
            }));
        }

    ConsoleResult::err_code(
        StatusCode::UNAUTHORIZED,
        "Not authenticated".into(),
    )
}

