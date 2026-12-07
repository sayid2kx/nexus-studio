use super::routes::ConsoleResult;
use super::state::AppState;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
};
use std::sync::Arc;

// ─────────────────────────────────────────────
// Plan approval card (execute / discard)
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
pub(crate) struct PlanBody {
    pub(crate) action: String,
    #[serde(default)]
    pub(crate) focus: Option<String>,
}

pub(crate) async fn post_plan(State(st): State<Arc<AppState>>, Json(body): Json<PlanBody>) -> ConsoleResult {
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

