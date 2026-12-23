//! Autonomous goal engine (port of `services/goal-engine.ts`).
//!
//! Runs a multi-turn autonomous loop: plan → execute (function-calling rounds,
//! ungated like the TS goal engine) → detect `[GOAL_COMPLETE]` /
//! `[GOAL_BLOCKED]` markers → report. History is rebuilt explicitly each round
//! with strict turn alternation (`user → model(+functionCalls) →
//! user(functionResponses)`), since the Rust client is a stateless streaming
//! call instead of the TS SDK's stateful `Chat`.

use crate::gemini::client::{GeminiClient, StreamChunk};
use crate::gemini::types::{Content, GenerateRequest, GenerateRound};
use crate::types::{
    GeminiModel, GoalState, GoalStatus, GoalStep, PermissionDecision, PermissionGate,
    PermissionRequest, StepStatus, TaskMode, ToolCall, ToolCallEntry, ToolContext, ToolStatus,
};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

pub const GOAL_SYSTEM_PROMPT: &str = "You are Nexus Autonomous Goal Agent — a senior autonomous software engineer.\n\
You are tasked with executing a long-running, multi-step goal in the user's workspace.\n\n\
## Autonomous Rules:\n\
1. Be proactive: Use tools directly to inspect the project, write code, run builds, and run tests.\n\
2. Verify before finishing: Always verify your changes (run `cargo test`, `npm test`, `bun test`, etc.) before concluding.\n\
3. Handle errors autonomously: If a command fails or a file cannot be found, inspect the error output and fix the issue.\n\
4. Language rule: All user-facing output and completion reports must be strictly in English. Multilingual content is permitted within files (i18n, translations) when requested, but assistant messages must be in English.\n\
5. When you have completely achieved the goal and verified it:\n\
   Call the `complete_goal` tool with structured evidence and the verification command you executed, or include the marker `[GOAL_COMPLETE]` in your response along with a structured completion report summarizing what was done.\n\
6. If the goal is impossible or blocked, explain why clearly in English and include `[GOAL_BLOCKED]`.";

pub const MARKER_COMPLETE: &str = "[GOAL_COMPLETE]";
pub const MARKER_BLOCKED: &str = "[GOAL_BLOCKED]";

/// Max chained function-response rounds within one iteration (port of the TS
/// `MAX_TOOL_ROUNDS` guard against infinite tool ping-pong).
const MAX_TOOL_ROUNDS: u32 = 25;

/// Keep the log bounded — a 15-iteration goal with many tool rounds must not
/// grow `state.logs` unbounded (TS `updates.logs.slice(-50)`).
const MAX_LOG_LINES: usize = 50;

static RE_PLAN_STEP: Lazy<Regex> = Lazy::new(|| {
    // "1. Step title" / "- [ ] Step title" / "* Step" / "• Step"
    Regex::new(r"^(?:(?:\d+\.|\*|-|•)\s*(?:\[[ xX]\]\s*)?)(.+)$").unwrap()
});
static RE_GOAL_COMPLETE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\[GOAL_COMPLETE\]").unwrap());
static RE_GOAL_BLOCKED: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\[GOAL_BLOCKED\]").unwrap());

/// Tool-call progress callback (start / completion of one `ToolCallEntry`).
pub type ToolCallCallback = Option<Box<dyn FnMut(&ToolCallEntry) + Send>>;
/// Text-stream callback (one incremental model chunk).
pub type ChunkCallback = Option<Box<dyn FnMut(&str) + Send>>;

/// Callbacks invoked as the loop progresses (UI subscribes a channel sender).
pub struct GoalRunnerCallbacks {
    pub on_state_change: Option<Box<dyn FnMut(GoalState) + Send>>,
    pub on_tool_call_start: ToolCallCallback,
    pub on_tool_call_done: ToolCallCallback,
    pub on_log: Option<Box<dyn FnMut(String) + Send>>,
    pub on_chunk: ChunkCallback,
}

pub struct RunGoalOptions {
    pub objective: String,
    pub client: GeminiClient,
    pub model_id: GeminiModel,
    pub mode: TaskMode,
    pub max_iterations: u32,
    pub cancel: CancellationToken,
    pub callbacks: GoalRunnerCallbacks,
}

/// `executeTool` is called WITHOUT an interactive gate in the TS goal engine
/// (`options.requestPermission ? … : 'once'`) — the internal gate mirrors that
/// default: every permission request is auto-granted for this single call.
struct AllowAllGate;

#[async_trait::async_trait]
impl PermissionGate for AllowAllGate {
    async fn request(&self, _req: PermissionRequest) -> PermissionDecision {
        PermissionDecision::Once
    }
}

fn now_ts() -> String {
    // TS `new Date().toLocaleTimeString()` (en-US, hour-12).
    format!("{}", chrono::Local::now().format("%I:%M:%S %p"))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn emit_state(state: &GoalState, callbacks: &mut GoalRunnerCallbacks) {
    if let Some(f) = callbacks.on_state_change.as_mut() {
        f(state.clone());
    }
}

fn push_log(state: &mut GoalState, line: String) {
    state.logs.push(line);
    if state.logs.len() > MAX_LOG_LINES {
        let overflow = state.logs.len() - MAX_LOG_LINES;
        state.logs.drain(..overflow);
    }
}

fn call_log(callbacks: &mut GoalRunnerCallbacks, line: &str) {
    if let Some(f) = callbacks.on_log.as_mut() {
        f(line.to_string());
    }
}

/// `[${s.status}] ${s.title}` lines (`1. …` prefixed) as the TS state prompts.
fn steps_status_lines(steps: &[GoalStep]) -> String {
    steps
        .iter()
        .enumerate()
        .map(|(idx, s)| format!("{}. [{}] {}", idx + 1, s.status.as_str(), s.title))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Parses initial plan steps from model output (bullets/checkboxes/numbers).
pub fn parse_goal_plan(plan_text: &str) -> Vec<GoalStep> {
    let mut steps: Vec<GoalStep> = Vec::new();

    for line in plan_text.split('\n') {
        let trimmed = line.trim();
        if let Some(caps) = RE_PLAN_STEP.captures(trimmed) {
            let step_title = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
            if step_title.chars().count() > 3 && !step_title.to_lowercase().starts_with("plan:") {
                steps.push(GoalStep {
                    id: format!("step-{}", steps.len() + 1),
                    title: step_title.to_string(),
                    status: StepStatus::Pending,
                    summary: None,
                });
            }
        }
    }

    // Fallback default steps if model gave unformatted response.
    if steps.is_empty() {
        return vec![
            GoalStep {
                id: "step-1".into(),
                title: "Inspect workspace and existing files".into(),
                status: StepStatus::Pending,
                summary: None,
            },
            GoalStep {
                id: "step-2".into(),
                title: "Implement required modifications".into(),
                status: StepStatus::Pending,
                summary: None,
            },
            GoalStep {
                id: "step-3".into(),
                title: "Verify changes with build & tests".into(),
                status: StepStatus::Pending,
                summary: None,
            },
            GoalStep {
                id: "step-4".into(),
                title: "Final review and summary".into(),
                status: StepStatus::Pending,
                summary: None,
            },
        ];
    }

    steps.truncate(7); // Cap at 7 milestones for clarity
    steps
}

/// `status: 'pending' | 'running' | 'completed' | 'failed'` wire strings as
/// shown inside the TS prompt brackets.
impl StepStatus {
    const fn as_str(self) -> &'static str {
        match self {
            StepStatus::Pending => "pending",
            StepStatus::Running => "running",
            StepStatus::Completed => "completed",
            StepStatus::Failed => "failed",
        }
    }
}

/// The per-mode generate request configured with model-optimal temperature,
/// full thinking budget, and full output token headroom so thinking tokens
/// never starve final answers or tool arguments.
fn make_request(model_id: GeminiModel, mode: TaskMode) -> GenerateRequest {
    let mode_temp = crate::config::modes::get_mode_config(mode).temperature;
    let temperature = crate::config::gemini::optimal_temperature(model_id, mode, mode_temp);
    let thinking = crate::config::gemini::thinking_config_for_turn(
        model_id,
        mode,
        "[Router: Deep Reasoning]",
        true,
        true,
    );
    let mut tools = crate::tools::definitions::tool_declarations_with_control();
    // MCP tools connected earlier in the session join goal rounds too
    // (sync cache only — connecting is the chat path's job).
    tools.extend(crate::services::mcp::cached_declarations());
    GenerateRequest {
        model: model_id,
        system_instruction: GOAL_SYSTEM_PROMPT.to_string(),
        // `think_again` available to goal rounds too — the model can spend
        // an extra self-review round on a milestone it is unsure about.
        tools,
        temperature: Some(temperature),
        top_p: Some(crate::config::gemini::DEFAULT_TOP_P),
        max_output_tokens: Some(crate::config::gemini::DEFAULT_MAX_OUTPUT_TOKENS),
        thinking: Some(thinking),
    }
}

/// One streamed round: accumulate text + forward chunks (TS `collectStream`
/// with onChunk).
async fn stream_once(
    client: &GeminiClient,
    req: &GenerateRequest,
    history: &[Content],
    cancel: &CancellationToken,
    callbacks: &mut GoalRunnerCallbacks,
    iteration_text: &mut String,
) -> anyhow::Result<GenerateRound> {
    stream_once_mode(client, req, history, cancel, callbacks, iteration_text, true).await
}

async fn stream_once_mode(
    client: &GeminiClient,
    req: &GenerateRequest,
    history: &[Content],
    cancel: &CancellationToken,
    callbacks: &mut GoalRunnerCallbacks,
    iteration_text: &mut String,
    allow_tool_calls: bool,
) -> anyhow::Result<GenerateRound> {
    let mut on_chunk = |chunk: StreamChunk| match chunk {
        StreamChunk::Text(text) => {
            iteration_text.push_str(text);
            if let Some(f) = callbacks.on_chunk.as_mut() {
                f(text);
            }
        }
        // Reasoning summaries are never aggregated into the iteration text
        // (mirrors the chat engine's Text/Thought split).
        StreamChunk::Thought(_) => {}
    };
    if allow_tool_calls {
        client
            .stream_generate(req, history, cancel, &mut on_chunk)
            .await
    } else {
        client
            .stream_generate_text_only(req, history, cancel, &mut on_chunk)
            .await
    }
}

/// Append the model's turn (text part + one functionCall part per call) so the
/// history stays strictly alternating. Streamed `thoughtSignature`s are
/// echoed verbatim via [`GenerateRound::to_model_content`].
fn record_model_turn(history: &mut Vec<Content>, round: &GenerateRound) {
    let content = round.to_model_content();
    if !content.parts.is_empty() {
        history.push(content);
    }
}

/// TS `buildToolResponseParts`: one `{ output }` response per call, in order.
fn tool_responses(
    calls: &[(String, Value)],
    results: &[(bool, Option<String>, Option<String>)],
) -> Vec<(String, Value)> {
    calls
        .iter()
        .zip(results.iter())
        .map(|((name, _), (success, output, error))| {
            let text = if *success {
                output.clone().unwrap_or_else(|| "success".into())
            } else {
                let err = error.as_deref().unwrap_or("unknown error");
                match output.as_deref() {
                    Some(out) if !out.trim().is_empty() => format!("Error: {err}\n\n{out}"),
                    _ => format!("Error: {err}"),
                }
            };
            (name.clone(), json!({ "output": text }))
        })
        .collect()
}

/// Runs the autonomous multi-turn goal execution loop.
/// Ends with GoalStatus::{Completed, Failed, Aborted} and a final summary.
pub async fn run_goal_engine(options: RunGoalOptions) -> GoalState {
    let RunGoalOptions {
        objective,
        client,
        model_id,
        mode,
        max_iterations,
        cancel,
        mut callbacks,
    } = options;

    let mut state = GoalState {
        goal_id: uuid::Uuid::new_v4().to_string(),
        objective: objective.clone(),
        status: GoalStatus::Planning,
        iteration: 0,
        max_iterations,
        current_step_index: 0,
        current_action: "Decomposing goal into execution milestones...".into(),
        steps: Vec::new(),
        active_tool_calls: Vec::new(),
        logs: vec![format!("[{}] Goal started: \"{}\"", now_ts(), objective)],
        start_time: chrono::Utc::now(),
        end_time: None,
        final_summary: None,
    };

    call_log(
        &mut callbacks,
        &format!("🎯 Starting Goal: \"{objective}\""),
    );
    emit_state(&state, &mut callbacks);

    let cwd_path = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut req = make_request(model_id, mode);
    if let Some(mem) = tokio::task::spawn_blocking({
        let cwd = cwd_path.clone();
        move || crate::services::project_context::load(&cwd)
    })
    .await
    .unwrap_or(None)
    {
        req.system_instruction.push_str("\n\n");
        req.system_instruction
            .push_str(&crate::services::project_context::system_prompt_section(&mem));
    }
    let fp = crate::services::fingerprint::detect_cached(&cwd_path).await;
    if fp.is_known() {
        req.system_instruction.push_str("\n\n");
        req.system_instruction.push_str(&fp.format_prompt_block());
    }

    // Step 1: Formulate execution plan
    {
        let plan_prompt = format!(
            "Formulate a concrete, step-by-step milestone plan (3 to 6 numbered steps) to achieve this goal:\n\
             \"{objective}\"\n\n\
             Format your response strictly as a numbered list of action steps, followed by the immediate first action you will take."
        );
        let mut plan_text = String::new();
        let contents = [Content::user_text(plan_prompt)];
        let plan_res = if cancel.is_cancelled() {
            anyhow::Result::<GenerateRound>::Err(anyhow::anyhow!("goal was cancelled"))
        } else {
            stream_once(
                &client,
                &req,
                &contents,
                &cancel,
                &mut callbacks,
                &mut plan_text,
            )
            .await
        };

        match plan_res {
            Ok(round) => {
                let mut steps = parse_goal_plan(&round.text);
                if !steps.is_empty() {
                    steps[0].status = StepStatus::Running;
                }
                state.status = GoalStatus::Running;
                state.current_action = format!(
                    "Executing Step 1: {}",
                    steps
                        .first()
                        .map(|s| s.title.as_str())
                        .unwrap_or("Starting implementation")
                );
                state.steps = steps;
                let milestone_count = state.steps.len();
                push_log(
                    &mut state,
                    format!("Plan created with {milestone_count} milestones."),
                );
                emit_state(&state, &mut callbacks);
            }
            Err(e) => {
                state.status = GoalStatus::Failed;
                state.final_summary = Some(format!("Failed during planning phase: {e}"));
                emit_state(&state, &mut callbacks);
                return state;
            }
        }
    }

    // Step 2: Autonomous Multi-Turn Execution Loop. The Rust client is a
    // stateless streaming call, so the full user/model turn history is
    // rebuilt for every round (the TS SDK Chat recorded it internally).
    let mut history: Vec<Content> = Vec::new();

    let mut next_prompt = format!(
        "The execution plan for the goal \"{objective}\" is:\n{}\n\nBegin executing Step 1 immediately. Use the available tools (`read_file`, `write_file`, `edit_file`, `run_command`, `list_directory`, `search_files`, `grep`, `glob`, `complete_goal`) to perform the work.",
        steps_status_lines(&state.steps)
    );

    let mut consecutive_failures: u32 = 0;
    let mut last_failed_sig = String::new();

    'iterations: while state.iteration < max_iterations {
        if cancel.is_cancelled() {
            state.status = GoalStatus::Aborted;
            state.current_action = "Goal aborted by user.".into();
            state.end_time = Some(chrono::Utc::now());
            state.final_summary = Some("Goal execution was cancelled by the user.".into());
            emit_state(&state, &mut callbacks);
            call_log(&mut callbacks, "🛑 Goal aborted by user.");
            return state;
        }

        state.iteration += 1;
        state.current_action = format!(
            "Iteration {}/{}: Contacting model...",
            state.iteration, max_iterations
        );
        emit_state(&state, &mut callbacks);

        // Iteration try/catch (TS): on failure, history rolls back to the
        // pre-iteration point so a later retry can't submit a corrupt tail.
        let history_base = history.len();

        history.push(Content::user_text(next_prompt.clone()));
        let mut iteration_text = String::new();

        let round = match stream_once(
            &client,
            &req,
            &history,
            &cancel,
            &mut callbacks,
            &mut iteration_text,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                history.truncate(history_base);
                push_log(&mut state, format!("[{}] Iteration error: {e}", now_ts()));
                emit_state(&state, &mut callbacks);
                next_prompt = format!(
                    "An error occurred: {e}. Please adjust approach and continue toward the goal."
                );
                continue;
            }
        };
        // Esc abort check runs FIRST — `stream_generate` returns the partial
        // round with `Ok` when cancelled (graceful break), so the generic
        // error path above must not swallow the abort.
        if cancel.is_cancelled() {
            state.status = GoalStatus::Aborted;
            state.end_time = Some(chrono::Utc::now());
            emit_state(&state, &mut callbacks);
            return state;
        }

        record_model_turn(&mut history, &round);

        // Completion/blocked detection: only the explicit bracketed markers
        // from the system prompt count. Loose substring matching (bare
        // 'GOAL_COMPLETE' or "goal completed successfully" in narration)
        // caused premature completions in the TS original.

        let mut current_calls: Vec<(String, Value)> = round
            .function_calls
            .iter()
            .map(|fc| (fc.name.clone(), fc.args.clone()))
            .collect();

        let had_tool_calls = !current_calls.is_empty();

        // If tools were requested, execute them and keep answering the model's
        // function calls round-by-round until it returns plain text (the API
        // rejects ANY turn other than function responses after an unanswered
        // function-call turn).
        if had_tool_calls {
            state.current_action = format!("Executing {} tool action(s)...", current_calls.len());
            emit_state(&state, &mut callbacks);

            let mut tool_rounds: u32 = 0;
            let ctx = ToolContext {
                cwd: cwd_path.clone(),
                prompt: Arc::new(AllowAllGate) as Arc<dyn PermissionGate>,
                // Autonomous goal rounds have no browser question gate — `ask_user` degrades
                // to "proceed on assumptions" instead of hanging.
                questions: None,
                cancel: Some(cancel.clone()),
            };

            while !current_calls.is_empty() && tool_rounds < MAX_TOOL_ROUNDS {
                tool_rounds += 1;
                let mut round_results: Vec<(bool, Option<String>, Option<String>)> =
                    Vec::with_capacity(current_calls.len());

                for (name, args) in &current_calls {
                    if cancel.is_cancelled() {
                        break;
                    }

                    let started_ms = now_ms();
                    let entry = ToolCallEntry {
                        id: uuid::Uuid::new_v4().to_string(),
                        name: name.clone(),
                        args: args.clone(),
                        status: ToolStatus::Running,
                        output: None,
                        error: None,
                        duration_ms: None,
                        started_at: Some(started_ms as i64),
                    };

                    state.active_tool_calls.push(entry.clone());
                    emit_state(&state, &mut callbacks);
                    if let Some(f) = callbacks.on_tool_call_start.as_mut() {
                        f(&entry);
                    }

                    let tool_result = crate::tools::executor::execute_tool(
                        &ToolCall {
                            name: name.clone(),
                            args: args.clone(),
                        },
                        &ctx,
                    )
                    .await;
                    let duration_ms = now_ms().saturating_sub(started_ms);

                    let updated_entry = ToolCallEntry {
                        status: if tool_result.success {
                            ToolStatus::Done
                        } else {
                            ToolStatus::Error
                        },
                        output: tool_result.output.clone(),
                        error: tool_result.error.clone(),
                        duration_ms: Some(duration_ms),
                        ..entry.clone()
                    };
                    for tc in state.active_tool_calls.iter_mut() {
                        if tc.id == entry.id {
                            *tc = updated_entry.clone();
                        }
                    }
                    push_log(
                        &mut state,
                        format!(
                            "[{}] {} → {} ({}ms)",
                            now_ts(),
                            name,
                            if tool_result.success {
                                "success"
                            } else {
                                "failed"
                            },
                            duration_ms
                        ),
                    );
                    emit_state(&state, &mut callbacks);
                    if let Some(f) = callbacks.on_tool_call_done.as_mut() {
                        f(&updated_entry);
                    }

                    if !tool_result.success {
                        let sig = format!("{name}:{:?}", tool_result.error);
                        if sig == last_failed_sig {
                            consecutive_failures += 1;
                        } else {
                            consecutive_failures = 1;
                            last_failed_sig = sig;
                        }
                    } else {
                        consecutive_failures = 0;
                    }

                    round_results.push((
                        tool_result.success,
                        tool_result.output,
                        tool_result.error,
                    ));
                }

                if cancel.is_cancelled() {
                    break;
                }

                // Check for structured completion tool call
                for ((name, _), res) in current_calls.iter().zip(round_results.iter()) {
                    if name == "complete_goal" && res.0 {
                        state
                            .steps
                            .iter_mut()
                            .for_each(|s| s.status = StepStatus::Completed);
                        state.status = GoalStatus::Completed;
                        state.current_action = "Goal accomplished and verified successfully!".into();
                        state.end_time = Some(chrono::Utc::now());
                        state.final_summary = Some(
                            res.1.clone().unwrap_or_else(|| "Goal verified and completed.".into()),
                        );
                        emit_state(&state, &mut callbacks);
                        call_log(&mut callbacks, "🎉 Goal completed and verified successfully!");
                        return state;
                    }
                }

                // Advance milestone only when this round's tools all
                // succeeded — a failed read/command must not complete a step.
                let all_succeeded = !round_results.is_empty() && round_results.iter().all(|r| r.0);
                let current_idx = state.current_step_index;
                if all_succeeded
                    && state.steps.get(current_idx).map(|s| s.status) == Some(StepStatus::Running)
                {
                    state.steps[current_idx].status = StepStatus::Completed;
                    let next_idx = (current_idx + 1).min(state.steps.len().saturating_sub(1));
                    if next_idx != current_idx
                        && state.steps[next_idx].status == StepStatus::Pending
                    {
                        state.steps[next_idx].status = StepStatus::Running;
                    }
                    state.current_step_index = next_idx;
                    emit_state(&state, &mut callbacks);
                }

                // Prune completed/failed tool entries after each round so
                // activeToolCalls never accumulates forever across iterations.
                // (GoalDisplay renders running-only entries live.)
                if state
                    .active_tool_calls
                    .iter()
                    .any(|t| t.status != ToolStatus::Running)
                {
                    state
                        .active_tool_calls
                        .retain(|t| t.status == ToolStatus::Running);
                    emit_state(&state, &mut callbacks);
                }

                // Send the function responses back as the next user turn.
                let mut responses = tool_responses(&current_calls, &round_results);
                let at_tool_cap = tool_rounds >= MAX_TOOL_ROUNDS;
                if at_tool_cap
                    && let Some((_, last_val)) = responses.last_mut()
                    && let Some(out) = last_val.get_mut("output").and_then(|v| v.as_str().map(str::to_string))
                {
                    last_val["output"] = Value::String(format!(
                        "{out}\n\n[Studio Notice: Maximum tool rounds reached for this iteration. Do not call more tools; summarize your progress and either output [GOAL_COMPLETE] if verified or state your next milestone.]"
                    ));
                }
                history.push(Content::function_responses(responses));

                let round = match stream_once_mode(
                    &client,
                    &req,
                    &history,
                    &cancel,
                    &mut callbacks,
                    &mut iteration_text,
                    !at_tool_cap,
                )
                .await
                {
                    Ok(r) => r,
                    Err(e) => {
                        // TS: the whole iteration body is inside try/catch —
                        // roll this iteration's turns back and retry with the
                        // error-adjustment prompt.
                        history.truncate(history_base);
                        push_log(&mut state, format!("[{}] Iteration error: {e}", now_ts()));
                        emit_state(&state, &mut callbacks);
                        next_prompt = format!(
                            "An error occurred: {e}. Please adjust approach and continue toward the goal."
                        );
                        continue 'iterations;
                    }
                };

                if cancel.is_cancelled() {
                    state.status = GoalStatus::Aborted;
                    state.end_time = Some(chrono::Utc::now());
                    emit_state(&state, &mut callbacks);
                    return state;
                }

                record_model_turn(&mut history, &round);

                // The model may chain more tool calls within the same iteration.
                current_calls = round
                    .function_calls
                    .iter()
                    .map(|fc| (fc.name.clone(), fc.args.clone()))
                    .collect();
            }
        }

        if cancel.is_cancelled() {
            state.status = GoalStatus::Aborted;
            state.end_time = Some(chrono::Utc::now());
            emit_state(&state, &mut callbacks);
            return state;
        }

        // Completion markers can also appear inside tool-round responses —
        // the final round is text-only, so the marker must be honored now.
        if RE_GOAL_COMPLETE.is_match(&iteration_text) {
            // Quality Gate: verify before declaring complete if automated tests exist
            let fp_check = crate::services::fingerprint::detect_cached(&cwd_path).await;
            let verify_cmd = fp_check.test_command.as_deref().or_else(|| {
                if cwd_path.join("Cargo.toml").exists() {
                    Some("cargo test")
                } else if cwd_path.join("package.json").exists() {
                    Some("npm test")
                } else {
                    None
                }
            });
            if let Some(cmd) = verify_cmd {
                let mut parts = cmd.split_whitespace();
                let prog = parts.next().unwrap();
                let args: Vec<&str> = parts.collect();
                if let Ok(out) = tokio::process::Command::new(prog)
                    .args(&args)
                    .current_dir(&cwd_path)
                    .output()
                    .await
                    && !out.status.success() {
                        let stdout = String::from_utf8_lossy(&out.stdout);
                        let stderr = String::from_utf8_lossy(&out.stderr);
                        push_log(&mut state, format!("[{}] Automated verification `{cmd}` failed before completion.", now_ts()));
                        emit_state(&state, &mut callbacks);
                        next_prompt = format!(
                            "Completion rejected by verification gate: Command `{cmd}` failed with exit code {:?}.\nSTDOUT:\n{}\nSTDERR:\n{}\nPlease resolve these test failures before concluding the goal.",
                            out.status.code(),
                            stdout,
                            stderr
                        );
                        continue 'iterations;
                    }
            }

            state
                .steps
                .iter_mut()
                .for_each(|s| s.status = StepStatus::Completed);
            state.status = GoalStatus::Completed;
            state.current_action = "Goal accomplished successfully!".into();
            state.end_time = Some(chrono::Utc::now());
            state.final_summary = Some(
                RE_GOAL_COMPLETE
                    .replace_all(&iteration_text, "")
                    .trim()
                    .to_string(),
            );
            emit_state(&state, &mut callbacks);
            call_log(&mut callbacks, "🎉 Goal completed successfully!");
            return state;
        }
        if RE_GOAL_BLOCKED.is_match(&iteration_text) {
            state.status = GoalStatus::Failed;
            state.current_action = "Goal blocked.".into();
            state.end_time = Some(chrono::Utc::now());
            state.final_summary = Some(
                RE_GOAL_BLOCKED
                    .replace_all(&iteration_text, "")
                    .trim()
                    .to_string(),
            );
            emit_state(&state, &mut callbacks);
            call_log(&mut callbacks, "⚠️ Goal was blocked.");
            return state;
        }

        if had_tool_calls {
            // Tool work delivered; nudge the model toward the next milestone
            // (TS sets this unconditionally after the tool branch).
            next_prompt = format!(
                "Function results were delivered above. Current milestones status:\n{}\n\nContinue executing the next step toward the goal. If everything is verified and done, output [GOAL_COMPLETE] or call complete_goal.",
                steps_status_lines(&state.steps)
            );
        } else {
            // No tool calls returned by model — instruct it to proceed with
            // tools (TS else-branch; isComplete/isBlocked handled above).
            next_prompt = format!(
                "Please proceed with concrete actions using the available tools to complete the goal: \"{objective}\".\nCurrent steps: {}",
                state
                    .steps
                    .iter()
                    .map(|s| format!("[{}] {}", s.status.as_str(), s.title))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }

        if consecutive_failures >= 3 {
            next_prompt.push_str("\n\n⚠️ SYSTEM INTERVENTION: The same tool operation has failed 3 times in a row. Stop repeating this exact command. Try an alternative approach or inspect the project configuration.");
            consecutive_failures = 0;
        }
    }

    // Max iterations reached without a completion marker — report honestly
    // instead of faking success.
    state.status = GoalStatus::Failed;
    state.current_action = format!("Reached max iteration limit ({max_iterations}).");
    state.end_time = Some(chrono::Utc::now());
    state.final_summary = Some(format!(
        "Executed {} iterations toward goal: \"{}\" without a [GOAL_COMPLETE] confirmation. Some steps may be done — review the log and re-run if needed.",
        state.iteration, objective
    ));
    emit_state(&state, &mut callbacks);

    state
}

// ─────────────────────────────────────────────
// Tests (port of goal-engine.test.ts)
// ─────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbered_list_into_structured_goal_steps() {
        let raw_text = "
Here is the plan to achieve the goal:
1. Search workspace for existing auth files
2. Create jwt helper utility
3. Update login route
4. Run bun test to verify authentication"
            .trim();

        let steps = parse_goal_plan(raw_text);
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[0].title, "Search workspace for existing auth files");
        assert_eq!(steps[0].status, StepStatus::Pending);
        assert_eq!(steps[1].title, "Create jwt helper utility");
        assert_eq!(steps[3].title, "Run bun test to verify authentication");
    }

    #[test]
    fn parses_bullet_list_with_checkboxes() {
        let raw_text = "
- [ ] Inspect existing API routes
- [ ] Implement database connection pooling
- [ ] Add unit tests"
            .trim();

        let steps = parse_goal_plan(raw_text);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].title, "Inspect existing API routes");
        assert_eq!(steps[1].title, "Implement database connection pooling");
        assert_eq!(steps[2].title, "Add unit tests");
    }

    #[test]
    fn provides_fallback_milestones_for_plain_text() {
        let raw_text = "I will execute this goal directly without bullet points.";
        let steps = parse_goal_plan(raw_text);
        assert!(!steps.is_empty());
        assert!(!steps[0].title.is_empty());
        assert_eq!(steps[0].title, "Inspect workspace and existing files");
    }

    #[test]
    fn caps_at_seven_milestones_and_skips_plan_label() {
        let raw_text = "
1. Step one is to begin
2. Step two is to begin
3. Step three is to begin
4. Step four is to begin
5. Step five is to begin
6. Step six is to begin
7. Step seven is to begin
8. Step eight is to begin
Plan: the plan header itself must not become a step"
            .trim();
        let steps = parse_goal_plan(raw_text);
        assert_eq!(steps.len(), 7);
        assert!(steps.iter().all(|s| !s.title.starts_with("Plan:")));
    }

    #[test]
    fn steps_status_lines_render_pending_brackets() {
        let steps = parse_goal_plan("1. First concrete step to run");
        assert_eq!(
            steps_status_lines(&steps),
            "1. [pending] First concrete step to run"
        );
    }

    #[test]
    fn marker_regexes_only_match_bracketed_markers() {
        assert!(RE_GOAL_COMPLETE.is_match("[GOAL_COMPLETE]"));
        assert!(RE_GOAL_COMPLETE.is_match("done [goal_complete] now"));
        assert!(!RE_GOAL_COMPLETE.is_match("the goal complete was reached"));
        assert!(RE_GOAL_BLOCKED.is_match("[GOAL_BLOCKED]"));
        assert!(!RE_GOAL_BLOCKED.is_match("making progress, never blocked"));
    }

    #[test]
    fn tool_responses_wrap_output_and_errors() {
        let calls = vec![
            ("read_file".to_string(), json!({})),
            ("run_command".to_string(), json!({})),
        ];
        let results = vec![
            (true, Some("file body".to_string()), None),
            (false, None, Some("exit 1".to_string())),
        ];
        let out = tool_responses(&calls, &results);
        assert_eq!(out[0].0, "read_file");
        assert_eq!(out[0].1["output"], json!("file body"));
        assert_eq!(out[1].0, "run_command");
        assert_eq!(out[1].1["output"], json!("Error: exit 1"));

        let diag_calls = vec![("run_code".to_string(), json!({}))];
        let diag_results = vec![(
            false,
            Some("--- stderr ---\nZeroDivisionError: division by zero".to_string()),
            Some("Code exited with code 1".to_string()),
        )];
        let diag_out = tool_responses(&diag_calls, &diag_results);
        let text = diag_out[0].1["output"].as_str().unwrap();
        assert!(text.contains("Error: Code exited with code 1"));
        assert!(text.contains("ZeroDivisionError"));
    }
}
