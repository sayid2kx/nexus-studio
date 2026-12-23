use super::routes::ConsoleResult;
use crate::chat::SendMessageOptions;
use crate::types::{GeminiModel, TaskMode};
use super::state::AppState;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
};
use std::sync::Arc;

// ─────────────────────────────────────────────
// Turn lifecycle
// ─────────────────────────────────────────────

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MessageBody {
    pub(crate) content: String,
    /// Per-turn instructions/data that should reach the model but stay out of
    /// the visible and persisted conversation transcript.
    #[serde(default)]
    pub(crate) turn_context: Option<String>,
    #[serde(default)]
    pub(crate) model: Option<String>,
    #[serde(default)]
    pub(crate) mode: Option<String>,
    /// Wire name is `planObjective` (camelCase like the rest of the surface;
    /// the browser REST client sends that — snake_case used to silently
    /// deserialize to `None`).
    #[serde(default)]
    pub(crate) plan_objective: Option<String>,
}

pub(crate) async fn post_message(
    State(st): State<Arc<AppState>>,
    Json(body): Json<MessageBody>,
) -> ConsoleResult {
    let content = body.content.trim().to_string();
    if content.is_empty() {
        return ConsoleResult::err("Message is empty".into());
    }
    // Slash ladder first: `/`-prefixed submits never reach the model as
    // chat text — they resolve to notices or engine turns server-side
    // (parity with the CLI's handle_submit ladder). Unknown commands fall
    // through to user-defined `.nexus/commands/*.md` templates before the
    // ladder's unknown-command notice.
    let mut custom_prompt_for_model: Option<String> = None;
    let mut custom_model: Option<GeminiModel> = None;
    let mut custom_mode: Option<TaskMode> = None;
    match super::slash::classify(&content) {
        Some(super::slash::Action::Unknown(name)) => {
            match crate::services::custom_commands::resolve(&name, &content, &st.cwd) {
                Some((expanded, m, md)) => {
                    custom_prompt_for_model = Some(expanded);
                    custom_model = m;
                    custom_mode = md;
                }
                None => {
                    return super::slash::handle(
                        &st,
                        super::slash::Action::Unknown(name),
                    )
                    .await;
                }
            }
        }
        Some(action) => return super::slash::handle(&st, action).await,
        None => {}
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
    // Custom-command frontmatter overrides apply when the request itself
    // carries no explicit model/mode.
    let model = model.or(custom_model);
    let mode = mode.or(custom_mode);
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
                    prompt_for_model: custom_prompt_for_model,
                    ..Default::default()
                },
            )
            .await;
    });
    ConsoleResult::ok()
}

pub(crate) async fn post_cancel(State(st): State<Arc<AppState>>) -> ConsoleResult {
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

pub(crate) async fn post_permission(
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
pub(crate) struct DecisionBody {
    pub(crate) decision: String,
    #[serde(default)]
    pub(crate) id: Option<String>,
}

pub(crate) async fn post_question(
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
pub(crate) struct QuestionBody {
    #[serde(default)]
    pub(crate) answers: Vec<String>,
    #[serde(default)]
    pub(crate) id: Option<String>,
}

