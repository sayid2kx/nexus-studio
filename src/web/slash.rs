//! Server-side slash ladder for browser composer submissions. Preserve
//! established command wording where it fits the browser surface; turn
//! commands spawn the same engine calls with the same `SendMessageOptions`.
//!
//! Notices go through `engine.add_system_message`, so they land in the
//! engine history AND stream to every browser via the SSE pump — reload
//! keeps them in the browser conversation history.
//!
//! Deliberate web-arm differences (documented in docs/WEB_UI.md §7.5):
//! bare `/sessions` and `/commands` render the text list/help instead of
//! native terminal pickers.

use std::sync::Arc;

use axum::http::StatusCode;
use chrono::Local;

use super::handlers_sessions::{load_session_flow, new_session_flow};
use super::routes::ConsoleResult;
use super::state::AppState;
use crate::chat::{SendMessageOptions, build_plan_prompt, build_redo_prompt, last_exchange};
use crate::config::commands::{command_requirement, find_command};
use crate::config::gemini::{MODEL_DETAILS, get_api_key, get_model_detail};
use crate::config::modes::get_mode_config;
use crate::gemini::client::GeminiClient;
use crate::services::goal_engine::{GoalRunnerCallbacks, RunGoalOptions, run_goal_engine};
use crate::types::{GitReviewData, TaskMode, TodoStatus};
use tokio_util::sync::CancellationToken;

/// What a `/`-prefixed submit resolves to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    New,
    Clear,
    /// `/plan` with no argument (status report), or with an objective.
    Plan(Option<String>),
    /// `/go [focus]` (alias `/implement`).
    Go(Option<String>),
    Model(String),
    Mode(String),
    Compact,
    /// `/todo` with no argument, or `/todo clear`.
    Todo(Option<String>),
    Sessions(String),
    /// `/help` (full text) or `/help <command>` (card).
    Help(String),
    Commands,
    Doctor,
    Mcp,
    Memory,
    Init,
    Redo(String),
    Goal(String),
    Review(String),
    Undo(String),
    Quiz(String),
    Soap(String),
    Script(String),
    Export(String),
    Stats,
    Tree(String),
    Calc(String),
    Templates(String),
    Commit(String),
    Diff(String),
    Context,
    Permissions(String),
    Prompt(String),
    Chart(String),
    Diagram(String),
    Blast(String),
    Router(String),
    Exit,
    Unknown(String),
}

/// Resolve a submitted string into an [`Action`] — `None` for plain chat.
pub fn classify(content: &str) -> Option<Action> {
    let trimmed = content.trim();
    let head = trimmed.split_whitespace().next()?;
    if head.len() < 2 || !head.starts_with('/') {
        return None;
    }
    let (cmd, arg) = match trimmed.find(' ') {
        Some(i) => (
            trimmed[1..i].to_ascii_lowercase(),
            trimmed[i + 1..].trim().to_string(),
        ),
        None => (trimmed[1..].to_ascii_lowercase(), String::new()),
    };
    let action = match cmd.as_str() {
        "new" => Action::New,
        "clear" | "cls" => Action::Clear,
        "plan" => Action::Plan((!arg.is_empty()).then_some(arg)),
        "go" | "implement" => Action::Go((!arg.is_empty()).then_some(arg)),
        "model" => Action::Model(arg),
        "mode" => Action::Mode(arg),
        "compact" => Action::Compact,
        "todo" => Action::Todo((!arg.is_empty()).then_some(arg)),
        "sessions" | "session" => Action::Sessions(arg),
        "help" | "h" | "?" => Action::Help(arg),
        "commands" => Action::Commands,
        "doctor" | "diag" => Action::Doctor,
        "mcp" => Action::Mcp,
        "memory" => Action::Memory,
        "init" => Action::Init,
        "redo" | "retry" => Action::Redo(arg),
        "goal" => Action::Goal(arg),
        "review" => Action::Review(arg),
        "undo" => Action::Undo(arg),
        "quiz" | "study" => Action::Quiz(arg),
        "soap" | "clinical" => Action::Soap(arg),
        "script" | "content" => Action::Script(arg),
        "export" | "download" => Action::Export(arg),
        "stats" | "analytics" => Action::Stats,
        "tree" => Action::Tree(arg),
        "calc" | "eval" => Action::Calc(arg),
        "templates" | "template" => Action::Templates(arg),
        "commit" => Action::Commit(arg),
        "diff" => Action::Diff(arg),
        "context" | "tokens" => Action::Context,
        "permissions" | "permission" | "yolo" | "auto" => {
            let mode_arg = if cmd == "yolo" && arg.is_empty() {
                "on".to_string()
            } else {
                arg
            };
            Action::Permissions(mode_arg)
        }
        "prompt" | "skill" => Action::Prompt(arg),
        "chart" | "visualize" | "viz" => Action::Chart(arg),
        "diagram" | "mermaid" | "flowchart" => Action::Diagram(arg),
        "blast" | "impact" => Action::Blast(arg),
        "router" | "route" => Action::Router(arg),
        "exit" | "quit" | "q" => Action::Exit,
        other => Action::Unknown(other.to_string()),
    };
    Some(action)
}

/// Dispatch a resolved command against the shared [`AppState`].
///
/// Turn-driving arms claim the busy latch first (409 otherwise, mirroring
/// `post_message`); notice-only arms never claim.
pub async fn handle(st: &Arc<AppState>, action: Action) -> ConsoleResult {
    match action {
        Action::New => {
            let flow = new_session_flow(st).await;
            if flow.is_ok() {
                st.engine
                    .add_system_message("✨ Started a **new chat session**.");
            }
            flow
        }
        Action::Clear => {
            let flow = new_session_flow(st).await;
            if flow.is_ok() {
                st.engine
                    .add_system_message("🧹 Cleared the conversation and started a new session.");
            }
            flow
        }
        Action::Plan(objective) => match objective {
            None => {
                match st.engine.pending_plan() {
                    Some(plan) => st.engine.add_system_message(format!(
                        "🧭 **Pending plan** for \u{201c}{}\u{201d} — run `/go` to execute it task-by-task, or `/plan <objective>` to research a new one.",
                        plan.objective
                    )),
                    None => st.engine.add_system_message(
                        "Usage: `/plan <objective>` — research the codebase read-only and propose an implementation plan, then approve it and `/go`.",
                    ),
                }
                ConsoleResult::ok()
            }
            Some(objective) => {
                if st.engine.plan_running() {
                    st.engine.add_system_message(
                        "⚠️ A plan is currently executing — press `Esc` to stop it before planning another.",
                    );
                    return ConsoleResult::ok();
                }
                if !st.try_claim_busy() {
                    return ConsoleResult::err_code(
                        StatusCode::CONFLICT,
                        "A turn is already running".into(),
                    );
                }
                let prompt = build_plan_prompt(&objective);
                st.engine.add_system_message(format!(
                    "🧭 **Planning mode** — researching the codebase for \u{201c}{objective}\u{201d} (read-only; nothing changes)."
                ));
                let engine = st.engine.clone();
                let latch = st.busy_guard();
                tokio::spawn(async move {
                    let _latch = latch;
                    engine
                        .send_message(
                            format!("🧭 /plan: {objective}"),
                            SendMessageOptions {
                                prompt_for_model: Some(prompt),
                                plan_objective: Some(objective),
                                ..Default::default()
                            },
                        )
                        .await;

                });
                ConsoleResult::ok()
            }
        },
        Action::Go(focus) => {
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine.execute_plan(focus).await;

            });
            ConsoleResult::ok()
        }
        Action::Model(arg) => {
            if arg.is_empty() {
                // The composer's ⚙ popover is the browser model selector.
                st.engine.add_system_message(format!(
                    "Pick a model from the ⚙ chip in the composer, or run `/model {{lite|hydrogen|helium}} [prompt]`. Allowed models: {}.",
                    model_list()
                ));
                return ConsoleResult::ok();
            }
            let Some((id, prompt)) = crate::utils::context_bridge::resolve_model_and_prompt(&arg)
            else {
                st.engine.add_system_message(format!(
                    "Unknown model: `{arg}`. Allowed models: {}. Run `/model` to choose interactively.",
                    model_list()
                ));
                return ConsoleResult::ok();
            };
            let prompt = prompt.filter(|p| !p.trim().is_empty());
            // Claim before mutating so a busy conflict leaves no surprise
            // switch behind (the actual scene change happens right after).
            if prompt.is_some() && !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let prev = *st.engine.model.read();
            let name = get_model_detail(id).name.to_string();
            st.engine.switch_model(id);
            st.engine
                .add_system_message(format!("Switched model to **{name}** (`{}`)", id.as_str()));
            if let Some(p) = prompt {
                let engine = st.engine.clone();
                let latch = st.busy_guard();
                tokio::spawn(async move {
                    let _latch = latch;
                    engine
                        .send_message(
                            p,
                            SendMessageOptions {
                                model_id: Some(id),
                                from_model: Some(prev),
                                to_model: Some(id),
                                force_context_bridge: true,
                                ..Default::default()
                            },
                        )
                        .await;

                });
            }
            ConsoleResult::ok()
        }
        Action::Mode(arg) => {
            if arg.is_empty() {
                st.engine.add_system_message(
                    "Pick a mode from the ⚡ chip in the composer, or run `/mode <code|debug|creative|architect|general> [prompt]`.",
                );
                return ConsoleResult::ok();
            }
            let Some((mode, prompt)) = crate::utils::context_bridge::resolve_mode_and_prompt(&arg)
            else {
                let names = TaskMode::ALL
                    .iter()
                    .map(|m| format!("`{}` ({})", m.as_str(), get_mode_config(*m).name))
                    .collect::<Vec<_>>()
                    .join(", ");
                st.engine.add_system_message(format!(
                    "Unknown mode: `{arg}`. Available: {names}. Run `/mode` to choose interactively."
                ));
                return ConsoleResult::ok();
            };
            let prompt = prompt.filter(|p| !p.trim().is_empty());
            if prompt.is_some() && !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let prev = *st.engine.mode.read();
            let cfg = get_mode_config(mode);
            st.engine.switch_mode(mode);
            st.engine.add_system_message(format!(
                "Switched to **{} {}** mode — {}",
                cfg.icon, cfg.name, cfg.description
            ));
            if let Some(p) = prompt {
                let engine = st.engine.clone();
                let latch = st.busy_guard();
                tokio::spawn(async move {
                    let _latch = latch;
                    engine
                        .send_message(
                            p,
                            SendMessageOptions {
                                mode: Some(mode),
                                from_mode: Some(prev),
                                to_mode: Some(mode),
                                force_context_bridge: true,
                                ..Default::default()
                            },
                        )
                        .await;

                });
            }
            ConsoleResult::ok()
        }
        Action::Compact => {
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let engine = st.engine.clone();
            let cancel = engine.begin_cancelable_task();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                // compact_history commits its own user-facing notices
                // (nothing to compact / failure reasons included).
                if let Err(e) = engine.compact_history_with_cancel(cancel).await {
                    engine.add_system_message(format!("⚠️ **Compaction failed:** {e:#}"));
                }

            });
            ConsoleResult::ok()
        }
        Action::Todo(None) | Action::Todo(Some(_)) => {
            if matches!(&action, Action::Todo(Some(c)) if c.eq_ignore_ascii_case("clear")) {
                st.engine.clear_todo_state();
                st.engine.add_system_message("🧹 Todo list cleared.");
                return ConsoleResult::ok();
            }
            let todos = st.engine.todos();
            if todos.is_empty() {
                st.engine.add_system_message(
                    "📋 No todo list yet — the model maintains one via `todo_write` during multi-step work, or `/plan` + `/go` for planned execution.",
                );
            } else {
                let (done, total) = crate::services::todo::done_ratio(&todos);
                let mut body = format!("### 📋 Todo list — {done}/{total} done\n");
                for t in &todos {
                    use std::fmt::Write as _;
                    let _ = writeln!(
                        body,
                        "- {} {} — _{}_",
                        match t.status {
                            TodoStatus::Completed => "✅",
                            TodoStatus::InProgress => "🔄",
                            TodoStatus::Pending => "⬜",
                        },
                        t.content,
                        t.active_form
                    );
                }
                body.push_str("\n`/todo clear` resets the list.");
                st.engine.add_system_message(body);
            }
            ConsoleResult::ok()
        }
        Action::Sessions(sub) => {
            let mut parts = sub.splitn(2, ' ');
            let sub_cmd = parts.next().unwrap_or("").to_ascii_lowercase();
            let rest = parts.next().unwrap_or("").trim().to_string();
            match sub_cmd.as_str() {
                "new" => {
                    let flow = new_session_flow(st).await;
                    if flow.is_ok() {
                        st.engine
                            .add_system_message("✨ Started a **new chat session**.");
                    }
                    return flow;
                }
                "load" if !rest.is_empty() => return load_session_flow(st, &rest).await,
                "delete" if !rest.is_empty() => {
                    st.engine.add_system_message(
                        "🗑️ Session deletion lives in the left rail — hover a session row and use its trash icon (with a confirm step).",
                    );
                }
                // Bare `/sessions` and unknown sub-arms return a compact list
                // that the rail links to the interactive browser.
                _ => {
                    let list = st.engine.store.list_sessions(15).await.unwrap_or_default();
                    let text = format_sessions_list(&list);
                    st.engine.add_system_message(text);
                }
            }
            ConsoleResult::ok()
        }
        Action::Help(query) => {
            if query.is_empty() {
                st.engine.add_system_message(help_text());
            } else {
                match find_command(&query) {
                    Some(cmd) => {
                        let usage = cmd.detailed_help.unwrap_or(cmd.syntax);
                        let mut s = format!(
                            "### {} `{}`\n**Syntax:** `{usage}`",
                            cmd.icon, cmd.id, usage = usage
                        );
                        if !cmd.aliases.is_empty() {
                            s.push_str(&format!(
                                " · **Aliases:** {}",
                                cmd.aliases.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(" ")
                            ));
                        }
                        s.push_str(&format!("\n{}\n", cmd.description));
                        // The readiness probe spawns `git`/reads the fs — keep
                        // it off the async worker.
                        let readiness = tokio::task::spawn_blocking({
                            let st = st.clone();
                            let requirement = command_requirement(cmd.id);
                            move || readiness_line(&st, requirement)
                        })
                        .await
                        .unwrap_or_else(|_| "**Ready:** ⚠️ readiness check failed\n".to_string());
                        s.push_str(&readiness);
                        st.engine.add_system_message(s);
                    }
                    None => st.engine.add_system_message(format!(
                        "No command named `{query}` — `/help` lists all {} commands, `/commands` opens the picker with descriptions.",
                        crate::config::commands::SLASH_COMMANDS.len()
                    )),
                }
            }
            ConsoleResult::ok()
        }
        Action::Commands => {
            st.engine.add_system_message(help_text());
            let custom = crate::services::custom_commands::discover_custom_commands(&st.cwd);
            if !custom.is_empty() {
                let list: Vec<String> = custom
                    .iter()
                    .map(|c| format!("`/{}` — {}", c.name, c.description))
                    .collect();
                st.engine.add_system_message(format!(
                    "**Custom commands** (`.nexus/commands/*.md`):\n{}",
                    list.join("\n")
                ));
            }
            ConsoleResult::ok()
        }
        Action::Doctor => {
            let text = tokio::task::spawn_blocking({
                let st = st.clone();
                move || doctor_text(&st)
            })
            .await
            .unwrap_or_else(|_| "🩺 Doctor failed to run.".to_string());
            st.engine.add_system_message(text);
            ConsoleResult::ok()
        }
        Action::Mcp => {
            // Connect configured servers lazily, then report status.
            let _ = crate::services::mcp::ensure_connected(&st.cwd).await;
            let statuses = crate::services::mcp::server_status(&st.cwd);
            if statuses.is_empty() {
                st.engine.add_system_message(
                    "🔌 **No MCP servers configured.** Add `mcpServers` to `.nexus/settings.json` (or a workspace `.mcp.json`) — e.g. `{ \"name\": \"docs\", \"command\": \"npx\", \"args\": [\"-y\", \"@modelcontextprotocol/server-filesystem\", \".\"] }`.",
                );
            } else {
                let mut text = String::from("🔌 **MCP servers**\n");
                for status in &statuses {
                    let state = if status.connected {
                        format!("connected — {} tool(s)", status.tools.len())
                    } else if let Some(err) = &status.error {
                        format!("unavailable ({err})")
                    } else {
                        "not connected yet".to_string()
                    };
                    text.push_str(&format!("- `{}` — {state}\n", status.name));
                    if !status.tools.is_empty() {
                        text.push_str(&format!(
                            "  tools: {}\n",
                            status
                                .tools
                                .iter()
                                .map(|t| format!("`{t}`"))
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                }
                st.engine.add_system_message(text.trim_end().to_string());
            }
            ConsoleResult::ok()
        }
        Action::Memory => {
            let ctx = tokio::task::spawn_blocking({
                let cwd = st.cwd.clone();
                move || crate::services::project_context::load(&cwd)
            })
            .await
            .ok()
            .flatten();
            st.engine
                .add_system_message(crate::services::project_context::memory_report(
                    ctx.as_deref(),
                ));
            ConsoleResult::ok()
        }
        Action::Init => {
            let Some(_api_key) = get_api_key() else {
                st.engine.add_system_message(
                    "⚠️ **GEMINI_API_KEY not set.** Configure it in your `.env` to run `/init`.",
                );
                return ConsoleResult::ok();
            };
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let prompt = crate::services::project_context::init_prompt(&st.cwd);
            st.engine.add_system_message(format!(
                "🌱 **Initializing project memory** — analyzing the repository and writing `{}`…",
                crate::services::project_context::CONTEXT_FILE_NAME
            ));
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        "/init".to_string(),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            ..Default::default()
                        },
                    )
                    .await;

            });
            ConsoleResult::ok()
        }
        Action::Redo(focus) => {
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                redo_task(engine, focus).await;

            });
            ConsoleResult::ok()
        }
        Action::Goal(objective) => start_goal(st, objective),
        Action::Review(arg) => {
            if arg.is_empty() {
                st.engine.add_system_message(
                    "🔍 Choose a review scope in the browser with `/review <targets> [focus]`: `staged`, `commit <ref>`, `last <n>`, `branch <name>`, or a raw ref.",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let engine = st.engine.clone();
            let cwd = st.cwd.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                review_task(engine, cwd, arg).await;

            });
            ConsoleResult::ok()
        }
        Action::Undo(arg) => {
            let session_id = st.engine.session_id_snapshot();
            let trimmed = arg.trim();
            if trimmed.eq_ignore_ascii_case("list") {
                let list = crate::services::checkpoints::list(&session_id);
                if list.is_empty() {
                    st.engine.add_system_message("ℹ️ No file edit checkpoints saved for the current chat session.");
                } else {
                    let mut out = format!(
                        "⏪ **File Checkpoints for Active Session** ({} saved)\n\n\
                        | # | File | Tool | Size | Snapshot Time |\n\
                        |---|---|---|---|---|\n",
                        list.len()
                    );
                    for (i, cp) in list.iter().enumerate().take(15) {
                        out.push_str(&format!(
                            "| {} | `{}` | `{}` | {} bytes | {} |\n",
                            i + 1,
                            cp.original,
                            cp.tool,
                            cp.bytes,
                            cp.at.format("%H:%M:%S UTC")
                        ));
                    }
                    out.push_str("\n*Run `/undo` to restore the most recent checkpoint.*");
                    st.engine.add_system_message(out);
                }
            } else {
                match crate::services::checkpoints::pop_latest(&session_id) {
                    None => {
                        st.engine.add_system_message(
                            "ℹ️ No file edit checkpoints found to restore for this session. Checkpoints are automatically recorded before `edit_file` and `write_file` tool actions."
                        );
                    }
                    Some(cp) => {
                        match crate::services::checkpoints::restore(&cp, &session_id) {
                            Ok(msg) => {
                                st.engine.add_system_message(format!(
                                    "⏪ **File Restored From Checkpoint**\n\n\
                                    - **Target File**: `{}`\n\
                                    - **Reverted Tool**: `{}`\n\
                                    - **Content Size**: {} bytes\n\
                                    - **Status**: {}\n\n\
                                    *Note: An undo snapshot of the replaced version was created — run `/undo` again if you wish to toggle back.*",
                                    cp.original, cp.tool, cp.bytes, msg
                                ));
                            }
                            Err(err) => {
                                st.engine.add_system_message(format!(
                                    "⚠️ Failed to restore checkpoint `{}`: {err}",
                                    cp.original
                                ));
                            }
                        }
                    }
                }
            }
            ConsoleResult::ok()
        }
        Action::Blast(target) => {
            let target_str = target.trim();
            if target_str.is_empty() {
                st.engine.add_system_message(
                    "⚡ **Usage**: `/blast <file_path>` (alias `/impact <file_path>`)\n\n\
                    Performs an instant AST caller and reference scan across the workspace to determine the semantic blast radius before editing a file.",
                );
                return ConsoleResult::ok();
            }
            let target_path = if std::path::Path::new(target_str).is_absolute() {
                std::path::PathBuf::from(target_str)
            } else {
                st.cwd.join(target_str)
            };
            let report = crate::utils::symbols::calculate_blast_radius(&st.cwd, &target_path, None);
            st.engine.add_system_message(report.markdown_report());
            ConsoleResult::ok()
        }
        Action::Quiz(topic) => {
            if topic.trim().is_empty() {
                st.engine.add_system_message(
                    "🎓 **Usage**: `/quiz <topic>` (alias `/study <topic>`)\n\n\
                    Generates an interactive active-recall diagnostic quiz, flashcard set, and progressive-hint challenge on any STEM, humanities, or technical concept.",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            st.engine.switch_mode(TaskMode::Tutor);
            let prompt = format!(
                "Generate a high-yield, interactive active-recall diagnostic quiz and flashcard review on the following topic:\n\n\
                **Topic**: {topic}\n\n\
                ### Structure Requirements:\n\
                1. **Conceptual Brief** (2–3 sentences defining core mechanism/principle).\n\
                2. **3 Diagnostic Questions** with multiple-choice options (A, B, C, D) ranging from fundamental recall to analytical application.\n\
                3. **Progressive Hint Ladder** for the trickiest question (Hint 1 Conceptual, Hint 2 Structural, Hint 3 Worked step).\n\
                4. **Detailed Explanations & Distractor Analysis** (why the correct option holds and why common trap answers fail).\n\
                5. **Summary Flashcard Cheat-Sheet** (key formula, law, or takeaway table)."
            );
            st.engine.add_system_message(format!(
                "🎓 **Quiz & Learn**: Preparing diagnostic active-recall module for \u{201c}{topic}\u{201d} (switched to Tutor mode)..."
            ));
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("🎓 /quiz: {topic}"),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            mode: Some(TaskMode::Tutor),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Soap(case_notes) => {
            if case_notes.trim().is_empty() {
                st.engine.add_system_message(
                    "🩺 **Usage**: `/soap <case notes>` (alias `/clinical <case>`)\n\n\
                    Transforms clinical case facts into a standardized, evidence-based SOAP note with ranked differential diagnoses and pharmacovigilance checks.",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            st.engine.switch_mode(TaskMode::Medical);
            let prompt = format!(
                "Format and synthesize the following clinical case notes into a rigorous, evidence-based clinical summary following the SOAP standard:\n\n\
                **Clinical Case Data**:\n{case_notes}\n\n\
                ### Required Clinical Sections:\n\
                - **Subjective (S)**: Chief Complaint (CC), History of Present Illness (HPI in OLDCARTS format), pertinent Review of Systems, relevant PMHx/SurgHx, current medications & allergies.\n\
                - **Objective (O)**: Vital signs, physical exam findings, labs with reference ranges, diagnostic imaging.\n\
                - **Assessment (A)**: Ranked differential diagnoses: Primary Diagnosis, Plausible Secondary Differentials, Critical \"Can't-Miss\" Life Threats (ruled in/out with clinical justification).\n\
                - **Plan (P)**: Confirmatory diagnostics, tiered therapeutics (first-line agents with dosing cautions and contraindications), patient education, red-flag return precautions.\n\
                - **Pharmacovigilance Alert**: CYP450 interactions, renal/hepatic clearance cautions, and allergy safety.\n\
                - Conclude with the mandatory Clinical Advisory footnote."
            );
            st.engine.add_system_message(
                "🩺 **Clinical Synthesis**: Structuring clinical observations into standardized SOAP note (switched to Medical mode)...",
            );
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("🩺 /soap: {case_notes}"),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            mode: Some(TaskMode::Medical),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Script(topic) => {
            if topic.trim().is_empty() {
                st.engine.add_system_message(
                    "🎬 **Usage**: `/script <topic>` (alias `/content <topic>`)\n\n\
                    Scaffolds a high-retention multi-platform script (Hook, Retention Spikes, Payoff, Call-To-Action) formatted for video, podcasts, or social threads.",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            st.engine.switch_mode(TaskMode::Creative);
            let prompt = format!(
                "Create a high-impact, high-retention content script and multi-channel asset package for the following topic:\n\n\
                **Concept / Topic**: {topic}\n\n\
                ### Deliverable Architecture:\n\
                1. **3 Hook Variations** (First 3 seconds: Curated Curiosity Gap, Contrarian Hot Take, Quantifiable Stakes Statement).\n\
                2. **Production Script**: Two-column format `[Visuals / B-Roll / Graphics]` alongside spoken `[Voiceover / Audio Dialogue]`. Clearly indicate pacing and retention spike moments.\n\
                3. **Multi-Channel Adaptation**:\n\
                   - A viral 5-part social thread (X / LinkedIn) with bold header and bulleted insights.\n\
                   - A Substack/newsletter introductory section with personal narrative opening.\n\
                4. **Actionable Call-To-Action (CTA)** (natural, high-conversion conclusion)."
            );
            st.engine.add_system_message(format!(
                "🎬 **Content Scripting**: Developing high-retention script for \u{201c}{topic}\u{201d} (switched to Creative mode)..."
            ));
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("🎬 /script: {topic}"),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            mode: Some(TaskMode::Creative),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Export(fmt) => {
            let fmt_str = if fmt.is_empty() { "md".to_string() } else { fmt };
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
            st.engine.add_system_message(format!(
                "💾 **Session Export Ready ({fmt_str})**\n\n\
                *Exported {} messages from \u{201c}{}\u{201d}. You can also use the Export modal in the header to download standalone files directly.*\n\n\
                ```{}\n{}\n```",
                history.len(),
                session.title,
                export_format.file_extension(),
                if exported.len() > 1500 {
                    format!("{}...\n[Truncated — open Export dialog or use GET /api/export to download full document]", &exported[..1500])
                } else {
                    exported
                }
            ));
            ConsoleResult::ok()
        }
        Action::Stats => {
            let history = st.engine.snapshot_history();
            let total = history.len();
            let mut user_n = 0;
            let mut assistant_n = 0;
            let mut tool_n = 0;
            for m in &history {
                match m.role {
                    crate::types::Role::User => user_n += 1,
                    crate::types::Role::Assistant => assistant_n += 1,
                    _ => {}
                }
                tool_n += m.tool_calls.len();
            }

            let tokens = st.engine.token_count();
            let pct = st.engine.context_usage_pct();
            let mode = st.engine.mode.read().as_str().to_string();
            let model = st.engine.model.read().display_name().to_string();

            st.engine.add_system_message(format!(
                "📊 **Session Analytics & Telemetry**\n\n\
                | Metric | Value | Reference |\n\
                |---|---|---|\n\
                | **Active Session** | `{title}` | ID: `{id}` |\n\
                | **Model & Mode** | `{model}` | Mode: `{mode}` |\n\
                | **Context Usage** | **{tokens}** tokens ({pct}%) | 1,000,000 token window |\n\
                | **Message Turns** | **{total}** total | {user_n} user / {assistant_n} assistant |\n\
                | **Tool Executions** | **{tool_n}** calls | Monitored with timing & permissions |\n\n\
                *Click the 📊 icon in the header for real-time visual charts and tool breakdowns.*",
                title = st.engine.session_title(),
                id = st.engine.session_id_snapshot(),
            ));
            ConsoleResult::ok()
        }
        Action::Tree(path_arg) => {
            let target_path = if path_arg.is_empty() {
                st.cwd.clone()
            } else if std::path::Path::new(&path_arg).is_absolute() {
                std::path::PathBuf::from(&path_arg)
            } else {
                st.cwd.join(&path_arg)
            };

            let opts = crate::utils::tree::TreeOptions {
                max_depth: 3,
                include_hidden: false,
                max_entries_per_dir: 50,
            };

            match crate::utils::tree::build_tree(&target_path, &opts) {
                Ok(tree) => {
                    let rendered = crate::utils::tree::render_ascii_tree(&tree);
                    st.engine.add_system_message(format!(
                        "🌳 **Workspace Directory Tree**: `{}`\n\n```\n{}\n```",
                        target_path.display(),
                        rendered
                    ));
                }
                Err(e) => {
                    st.engine.add_system_message(format!("⚠️ Failed to read directory tree: {e}"));
                }
            }
            ConsoleResult::ok()
        }
        Action::Calc(expr) => {
            if expr.trim().is_empty() {
                st.engine.add_system_message(
                    "🔢 **Usage**: `/calc <expression>`\n\n\
                    **Examples**:\n\
                    - `/calc 2 + 2 * (10 - 4)`\n\
                    - `/calc crcl(65, 70, 1.2, false)` (Creatinine Clearance)\n\
                    - `/calc bmi(75, 180)` (Body Mass Index)\n\
                    - `/calc map(120, 80)` (Mean Arterial Pressure)\n\
                    - `/calc c_to_f(37)` (Temperature Conversion)"
                );
                return ConsoleResult::ok();
            }

            match crate::utils::calc::evaluate_expression(&expr) {
                Ok(res) => {
                    let mut s = format!("🔢 **Calculation Result**: **{}**\n", res.formatted);
                    if let Some(exp) = res.explanation {
                        s.push_str(&format!("\n*Details*: {exp}\n"));
                    }
                    st.engine.add_system_message(s);
                }
                Err(err) => {
                    st.engine.add_system_message(format!("⚠️ Calculation error: {err}"));
                }
            }
            ConsoleResult::ok()
        }
        Action::Templates(cat) => {
            let cat_filter = if cat.is_empty() { None } else { Some(cat.as_str()) };
            let templates = crate::utils::templates::search_templates(cat_filter, None);
            let mut s = format!("📑 **Domain Prompt Templates Library** ({} available)\n\n", templates.len());
            s.push_str("| Category | Template Title | Description |\n");
            s.push_str("|---|---|---|\n");
            for t in templates {
                s.push_str(&format!("| `{}` | **{}** | {} |\n", t.category, t.title, t.description));
            }
            s.push_str("\n*Click the 📑 Templates button on the composer bar to view full prompts and insert with 1-click.*");
            st.engine.add_system_message(s);
            ConsoleResult::ok()
        }
        Action::Commit(msg) => {
            let cwd = st.cwd.clone();
            let user_msg = (!msg.trim().is_empty()).then_some(msg.trim().to_string());
            match crate::services::git_review::create_git_commit(&cwd, user_msg.as_deref()) {
                Ok(res) => {
                    st.engine.add_system_message(format!(
                        "✅ **Git Commit Created** [`{}` on `{}`]\n\n\
                        **Message**: `{}`\n\
                        **Files**: {} files committed\n\n\
                        ```\n{}\n```",
                        res.commit_sha, res.branch, res.message, res.files_count, res.stat_summary
                    ));
                }
                Err(err) => {
                    st.engine.add_system_message(format!("⚠️ Git commit failed: {err}"));
                }
            }
            ConsoleResult::ok()
        }
        Action::Diff(path_arg) => {
            let cwd = st.cwd.clone();
            let subpath = (!path_arg.trim().is_empty()).then_some(path_arg.trim().to_string());
            match crate::services::git_review::get_working_tree_diff(&cwd, subpath.as_deref()) {
                Ok(diff_info) => {
                    if !diff_info.has_changes {
                        st.engine.add_system_message("ℹ️ Working tree clean — no unstaged or staged git changes.");
                    } else {
                        let path_label = subpath.map(|p| format!(" for `{p}`")).unwrap_or_default();
                        st.engine.add_system_message(format!(
                            "📊 **Working Tree Git Changes**{} [`{}`]\n\n\
                            **Changed Files** ({}):\n{}\n\n\
                            **Diff Stats**:\n```\n{}\n```\n\n\
                            ```diff\n{}\n```",
                            path_label,
                            diff_info.branch,
                            diff_info.files_changed.len(),
                            diff_info.files_changed.iter().take(10).map(|f| format!("- `{f}`")).collect::<Vec<_>>().join("\n"),
                            diff_info.stat_summary,
                            diff_info.diff
                        ));
                    }
                }
                Err(err) => {
                    st.engine.add_system_message(format!("⚠️ Failed to inspect git diff: {err}"));
                }
            }
            ConsoleResult::ok()
        }
        Action::Context => {
            let history = st.engine.snapshot_history();
            let total_tokens = st.engine.token_count();
            let pct = st.engine.context_usage_pct();
            let remaining = st.engine.remaining_context_tokens();
            let model = st.engine.model.read().display_name().to_string();
            let mode = st.engine.mode.read().as_str().to_string();

            let mut user_turns = 0;
            let mut assistant_turns = 0;
            let mut tool_calls = 0;
            for m in &history {
                match m.role {
                    crate::types::Role::User => user_turns += 1,
                    crate::types::Role::Assistant => assistant_turns += 1,
                    _ => {}
                }
                tool_calls += m.tool_calls.len();
            }

            let todos = st.engine.todos();
            let todos_count = todos.len();

            // Progress bar calculation (20 blocks)
            let filled = ((pct as f64 / 100.0) * 20.0).round().clamp(0.0, 20.0) as usize;
            let empty = 20 - filled;
            let bar = format!("{}{}", "█".repeat(filled), "░".repeat(empty));

            let status_note = if pct > 75 {
                "⚠️ **High Usage**: Context is >75% full. Run `/compact` to distill conversation history into a persistent summary."
            } else if pct > 50 {
                "🟡 **Moderate Usage**: Context is in healthy working range. Multi-step tasks will auto-roll if needed."
            } else {
                "🟢 **Healthy Capacity**: Ample headroom remaining for deep code reading, file edits, and tool rounds."
            };

            st.engine.add_system_message(format!(
                "🔍 **Active Context Window Inspector**\n\n\
                **Model**: `{model}` (1,000,000 token maximum capacity)\n\
                **Task Mode**: `{mode}` | **Session**: `{id}`\n\n\
                ### Capacity & Headroom:\n\
                `[{bar}] {pct}% ({total_tokens} / 1,000,000 tokens)`\n\
                - **Available Headroom**: **{remaining}** tokens\n\
                - **Usage Status**: {status_note}\n\n\
                ### Context Composition:\n\
                | Layer | Metric | Scope |\n\
                |---|---|---|\n\
                | 📋 **System Rules & Tone** | ~1,850 tokens | Response discipline & web workspace rules |\n\
                | ⚡ **Mode Persona** | ~450 tokens | Active `{mode}` operational guidelines |\n\
                | 💬 **Transcript History** | {total_turns} turns | {user_turns} user, {assistant_turns} assistant |\n\
                | 🛠️ **Tool Traces** | {tool_calls} executions | Gated bash commands, file diffs, and inspects |\n\
                | 📋 **Active Tasks** | {todos_count} items | In-flight checklist & plan progress |\n\n\
                *Tip: Use `/compact` to free space while preserving key architectural decisions.*",
                id = st.engine.session_id_snapshot(),
                total_turns = history.len()
            ));
            ConsoleResult::ok()
        }
        Action::Permissions(arg) => {
            let trimmed = arg.trim();
            if trimmed.eq_ignore_ascii_case("on") {
                st.engine.set_auto_approve(true);
                st.engine.add_system_message(
                    "⚡ **Auto-Approval Enabled (YOLO Mode)**\n\n\
                    All gated tool executions (file edits, file writes, shell commands) will now run automatically without blocking for manual confirmation.\n\n\
                    *To restore interactive confirmation, run `/permissions off`.*"
                );
            } else if trimmed.eq_ignore_ascii_case("off") {
                st.engine.set_auto_approve(false);
                st.engine.add_system_message(
                    "🛡️ **Auto-Approval Disabled (Safe Mode)**\n\n\
                    Destructive shell commands and file mutations will require interactive confirmation in the browser before execution."
                );
            } else if trimmed.eq_ignore_ascii_case("clear") {
                st.engine.permission.reset_session_grants();
                st.engine.add_system_message("🧹 **Cleared all active session permission grants**.");
            } else {
                let auto = st.engine.auto_mode();
                let persistent = st.engine.permission.list_persistent_grants();
                st.engine.add_system_message(format!(
                    "🛡️ **Tool Permissions & Security Profile**\n\n\
                    | Setting | Status | Mode Description |\n\
                    |---|---|---|\n\
                    | **Auto-Approval (YOLO)** | **{}** | {} |\n\
                    | **Always-Granted Rules** | **{}** active | Saved in `~/.nexus-cli/permissions.json` |\n\n\
                    **Available Actions**:\n\
                    - `/permissions on` (or `/yolo`) — Allow tools to run autonomously without modal pauses\n\
                    - `/permissions off` — Require interactive browser confirmation\n\
                    - `/permissions clear` — Clear all active permission grants",
                    if auto { "⚡ ENABLED" } else { "🛡️ DISABLED (Safe)" },
                    if auto { "Gated calls run without modal interruptions" } else { "Gated actions prompt for browser approval" },
                    persistent.len()
                ));
            }
            ConsoleResult::ok()
        }
        Action::Prompt(arg) => {
            let trimmed = arg.trim();
            if trimmed.is_empty() {
                let templates = crate::utils::templates::get_all_templates_with_workspace(Some(&st.cwd));
                let mut out = format!("🧩 **Prompt Catalog & Skills** ({} templates)\n\n", templates.len());
                let ws_templates: Vec<_> = templates.iter().filter(|t| t.category == "workspace").collect();
                if !ws_templates.is_empty() {
                    out.push_str("### 📁 Workspace Prompts (`.nexus/prompts/`):\n");
                    for t in ws_templates {
                        out.push_str(&format!("- `/prompt {}` — **{}**: {}\n", t.id, t.title, t.description));
                    }
                    out.push('\n');
                }
                out.push_str("### 📑 Built-in Domain Templates:\n");
                for t in templates.iter().filter(|t| t.category != "workspace").take(8) {
                    out.push_str(&format!("- `/prompt {}` — **{}** (`{}`)\n", t.id, t.title, t.category));
                }
                out.push_str("\n*Usage: `/prompt <id> [arguments]` to run a template directly in conversation.*");
                st.engine.add_system_message(out);
                return ConsoleResult::ok();
            }

            let (name, extra_args) = match trimmed.find(' ') {
                Some(i) => (trimmed[..i].to_string(), trimmed[i + 1..].trim().to_string()),
                None => (trimmed.to_string(), String::new()),
            };

            let Some(template) = crate::utils::templates::find_template(Some(&st.cwd), &name) else {
                st.engine.add_system_message(format!(
                    "⚠️ Template `{name}` not found. Run `/prompt` to see available templates, or create one in `.nexus/prompts/{name}.md`."
                ));
                return ConsoleResult::ok();
            };

            if !st.try_claim_busy() {
                return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is already running".into());
            }

            let mut final_prompt = template.template.clone();
            if !extra_args.is_empty() {
                final_prompt = final_prompt
                    .replace("<PASTE_CODE_HERE>", &extra_args)
                    .replace("<PASTE_CODE_OR_DIFF_HERE>", &extra_args)
                    .replace("<TOPIC>", &extra_args)
                    .replace("<CONCEPT_NAME>", &extra_args);
                if !final_prompt.contains(&extra_args) {
                    final_prompt.push_str(&format!("\n\n**Additional Input**:\n{extra_args}"));
                }
            }

            st.engine.add_system_message(format!(
                "🧩 **Loaded Template**: **{}** (`{}`)",
                template.title, template.id
            ));

            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("🧩 /prompt {name}"),
                        SendMessageOptions {
                            prompt_for_model: Some(final_prompt),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Chart(spec) => {
            if spec.trim().is_empty() {
                st.engine.add_system_message(
                    "📊 **Usage**: `/chart <topic, data or business query>` (alias `/visualize`)\n\n\
                    Generates an interactive visual chart (Bar, Line, Area, Donut, KPI grid, or Financial sensitivity model) rendered dynamically in the Nexus Studio UI.",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let contract = crate::render::find_kind("chart")
                .map(|k| k.prompt_full)
                .unwrap_or_default();
            let prompt = format!(
                "Generate a high-value, interactive visual analytical response on the following topic or data:\n\n\
                **Query**: {spec}\n\n\
                {contract}\n\n\
                Include: (1) Executive Insight & Context, (2) Interactive Chart JSON, (3) Structured Data Table, and (4) Key Takeaways."
            );
            st.engine.add_system_message(format!(
                "📊 Generating interactive chart for **{spec}**…"
            ));
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("📊 /chart: {spec}"),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Diagram(topic) => {
            if topic.trim().is_empty() {
                st.engine.add_system_message(
                    "📐 **Usage**: `/diagram <architecture, system flow, or process>` (alias `/mermaid`)\n\n\
                    Generates an interactive Mermaid diagram (Flowchart, Sequence, Architecture, or State diagram) rendered directly in the Nexus Studio UI.",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            let contract = crate::render::find_kind("mermaid")
                .map(|k| k.prompt_full)
                .unwrap_or_default();
            let prompt = format!(
                "Design a clear, comprehensive Mermaid architecture or flow diagram for the following system or process:\n\n\
                **Topic**: {topic}\n\n\
                {contract}\n\n\
                Include: (1) System Overview, (2) Mermaid Diagram Code, and (3) Component & Flow Breakdown."
            );
            st.engine.add_system_message(format!(
                "📐 Generating Mermaid diagram for **{topic}**…"
            ));
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("📐 /diagram: {topic}"),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Router(spec) => {
            let trimmed = spec.trim();
            if trimmed.is_empty() {
                st.engine.add_system_message(
                    "🧭 **Nexus Cognitive Router & Strategy Guide**\n\n\
                    The Cognitive Router dynamically analyzes query complexity, domain, and presentation needs:\n\n\
                    - ⚡ **Fast / Instant Route**: For simple syntax, factual lookups, brief commands → Direct, concise, zero-fluff answer.\n\
                    - 🧠 **Deep Reasoning Route**: For architecture, concurrency, refactoring, algorithms → In-depth breakdown, edge cases, trade-offs.\n\
                    - 💻 **Codex Canvas Route**: For coding & full modules (HTML/Web, Python, Rust, TS, Go, etc.) → Opens the dedicated Codex IDE pane with complete code and live browser preview for HTML.\n\
                    - 📊 **Visual / Chart Route**: For benchmarks, metrics, Big-O comparisons → Generates interactive charts and data tables.\n\n\
                    **Usage**: `/router [auto|fast|deep|codex|chart] <query>` (alias `/route`)",
                );
                return ConsoleResult::ok();
            }
            if !st.try_claim_busy() {
                return ConsoleResult::err_code(
                    StatusCode::CONFLICT,
                    "A turn is already running".into(),
                );
            }
            // Parse mode and query: e.g. "/router fast explain let vs var" or "/router deep design cache"
            let (route_mode, subquery): (String, String) = if let Some(first_space) = trimmed.find(' ') {
                let m = &trimmed[..first_space];
                let rest = trimmed[first_space + 1..].trim();
                let mode = match m.to_ascii_lowercase().as_str() {
                    "fast" | "quick" | "instant" => "fast",
                    "deep" | "think" | "reason" => "deep",
                    "codex" | "code" | "canvas" => "codex",
                    "chart" | "viz" | "visual" => "chart",
                    "auto" => "auto",
                    _ => "auto",
                };
                (mode.to_string(), rest.to_string())
            } else {
                let mode = match trimmed.to_ascii_lowercase().as_str() {
                    "fast" | "quick" | "instant" => "fast",
                    "deep" | "think" | "reason" => "deep",
                    "codex" | "code" | "canvas" => "codex",
                    "chart" | "viz" | "visual" => "chart",
                    "auto" => "auto",
                    _ => "auto",
                };
                (mode.to_string(), String::new())
            };

            if subquery.is_empty() {
                let desc = match route_mode.as_str() {
                    "fast" => "⚡ **Fast / Instant Route Activated**: Subsequent queries will be answered with concise, zero-fluff brevity.",
                    "deep" => "🧠 **Deep Reasoning Route Activated**: Subsequent queries will undergo deep multi-phase reasoning and trade-off analysis.",
                    "codex" => "💻 **Codex Canvas Route Activated**: Coding queries will open and populate the Codex dual-pane IDE workspace.",
                    "chart" => "📊 **Visual / Chart Route Activated**: Analytical queries will include rich interactive charts and structured tables.",
                    _ => "🧭 **Auto Cognitive Router Activated**: Query complexity and domain will automatically dictate cognitive depth and tool activation.",
                };
                st.engine.add_system_message(desc);
                st.release_busy();
                return ConsoleResult::ok();
            }

            let prompt = match route_mode.as_str() {
                "fast" => format!(
                    "[ROUTER DIRECTIVE: FAST PATH]\n\
                    The user has explicitly selected the FAST/INSTANT route for this question.\n\
                    - Provide a direct, highly concise answer in the very first sentence.\n\
                    - Zero unsolicited historical narrative or conversational filler.\n\
                    - Deliver clean code, exact command, or factual definition with minimal essential explanation.\n\n\
                    Question: {subquery}"
                ),
                "deep" => format!(
                    "[ROUTER DIRECTIVE: DEEP REASONING PATH]\n\
                    The user has explicitly selected the DEEP REASONING route for this problem.\n\
                    - Methodically decompose the architectural problem before proposing solutions.\n\
                    - Explicitly evaluate trade-offs (latency vs throughput, memory vs CPU, consistency vs availability).\n\
                    - Analyze edge cases, failure modes, and security/concurrency implications.\n\
                    - Present a structured, phased implementation roadmap.\n\n\
                    Question: {subquery}"
                ),
                "codex" => {
                    let contract = crate::render::find_kind("codex")
                        .map(|k| k.prompt_full)
                        .unwrap_or_default();
                    format!(
                        "[ROUTER DIRECTIVE: CODEX CANVAS PATH]\n\
                        The user has selected the CODEX coding route for this request.\n\
                        - Activate the Codex dual-pane workspace.\n\
                        {contract}\n\n\
                        Coding Task: {subquery}"
                    )
                }
                "chart" => {
                    let contract = crate::render::find_kind("chart")
                        .map(|k| k.prompt_full)
                        .unwrap_or_default();
                    format!(
                        "[ROUTER DIRECTIVE: INTERACTIVE CHART PATH]\n\
                        The user has requested visual analytical routing for this question.\n\
                        {contract}\n\n\
                        Analysis Query: {subquery}"
                    )
                }
                _ => subquery.to_string(),
            };

            st.engine.add_system_message(format!(
                "🧭 Cognitive Router executing [{route_mode} route]: **{subquery}**…"
            ));
            let engine = st.engine.clone();
            let latch = st.busy_guard();
            tokio::spawn(async move {
                let _latch = latch;
                engine
                    .send_message(
                        format!("🧭 /router {route_mode}: {subquery}"),
                        SendMessageOptions {
                            prompt_for_model: Some(prompt),
                            ..Default::default()
                        },
                    )
                    .await;
            });
            ConsoleResult::ok()
        }
        Action::Exit => {
            st.engine.add_system_message(
                "👋 Close this browser tab to leave Nexus. The backend server keeps running.",
            );
            ConsoleResult::ok()
        }
        Action::Unknown(cmd) => {
            st.engine.add_system_message(format!(
                "Unknown command: `{cmd}`. Type `/help` for available commands or `/model` to select a model."
            ));
            ConsoleResult::ok()
        }
    }
}

fn start_goal(st: &Arc<AppState>, objective: String) -> ConsoleResult {
    let objective = objective.trim().to_string();
    if objective.is_empty() {
        st.engine
            .add_system_message("Usage: `/goal <objective>` — run an autonomous multi-step task.");
        return ConsoleResult::ok();
    }
    let Some(api_key) = get_api_key() else {
        st.engine.add_system_message(
            "⚠️ **GEMINI_API_KEY not set.** Configure it in your `.env` to run `/goal`.",
        );
        return ConsoleResult::ok();
    };
    let cancel = CancellationToken::new();
    if !st.try_claim_goal(cancel.clone()) {
        return ConsoleResult::err_code(StatusCode::CONFLICT, "A turn is already running".into());
    }

    st.clear_goal();
    let model_id = *st.engine.model.read();
    let mode = *st.engine.mode.read();
    let goal_sink = st.clone();
    // Keep a second handle for the terminal goal snapshot: `goal_sink` is
    // moved into the progress callback.
    let goal_done = st.clone();
    let latch = st.busy_guard();
    tokio::spawn(async move {
        let _latch = latch;
        let callbacks = GoalRunnerCallbacks {
            on_state_change: Some(Box::new(move |goal| goal_sink.publish_goal(goal))),
            on_tool_call_start: None,
            on_tool_call_done: None,
            on_log: None,
            on_chunk: None,
        };
        let goal = run_goal_engine(RunGoalOptions {
            objective,
            client: GeminiClient::new(api_key),
            model_id,
            mode,
            max_iterations: 15,
            cancel,
            callbacks,
        })
        .await;
        goal_done.publish_goal(goal);
        *goal_done.goal_cancel.lock() = None;
    });
    ConsoleResult::ok()
}

// ─────────────────────────────────────────────
// Shared text helpers
// ─────────────────────────────────────────────

fn model_list() -> String {
    MODEL_DETAILS
        .iter()
        .map(|d| format!("`{}`", d.id.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `/sessions list` body with local dates, a 15-entry cap, and shortened ids.
pub(crate) fn format_sessions_list(list: &[crate::types::StoredSessionSummary]) -> String {
    if list.is_empty() {
        return "No previous sessions found in MongoDB.".to_string();
    }
    let mut body = String::from("### 🗂️ Stored Chat Sessions in MongoDB\n");
    for (i, s) in list.iter().enumerate() {
        use std::fmt::Write as _;
        let date = s.updated_at.with_timezone(&Local).format("%b %e, %l:%M %p");
        let _ = writeln!(
            body,
            "- **#{}** `{}` — **{}** ({} msgs · {})",
            i + 1,
            &s.id[..s.id.len().min(8)],
            s.title,
            s.message_count,
            date
        );
    }
    body.push_str("\nRun `/sessions` to select interactively, or `/sessions load <id>`.");
    body
}

/// Browser `/help` text (modes appended live).
pub(crate) fn help_text() -> String {
    let mut help = String::from(
        "### ⚡ Available Slash Commands\n\
         - `/new` — Start a fresh chat conversation and reset screen\n\
         - `/review [targets] [focus]` — Review staged changes, commits, branches, or a raw ref\n\
         - `/review [commit|last|branch|staged] [focus text]` — Review a specific scope, with optional focus:\n\
           e.g. `/review last 3 keep tests in mind` or `/review focus on the auth module`\n\
         - `/goal <objective>` — Run an autonomous multi-step task with live milestones and tool progress\n\
         - `/plan <objective>` — Plan mode: read-only codebase research → implementation plan → approve\n\
         - `/go [focus]` — Execute the approved plan task-by-task (todo checklist live; `Esc` stops)\n\
         - `/todo [clear]` — Show the current todo checklist (`clear` resets it)\n\
         - `/doctor` — Command readiness check: full catalog + environment diagnostics (API key, MongoDB, git, checkpoints, project memory)\n\
         - `/redo [what was wrong]` — Re-solve the last prompt from scratch with a corrected approach (spot a bug → re-solve)\n\
         - `/compact` — Summarize the conversation to free context-window space (auto-runs at 85%)\n\
         - `/init` — Analyze the repository and generate `NEXUS.md` project memory\n\
         - `/memory` — Show the auto-loaded project memory file\n\
         - `/undo [list]` — Checkpoint restore is not available in the browser yet\n\
         - `/sessions` — Interactive session browser (stored in MongoDB)\n\
         - `/sessions [new|list|load|delete|clear]` — Manage persistent chat sessions\n\
         - `/commands` or `/` — Browse commands in the composer suggestions\n\
         - `/model` — Interactive model selector (choose **gemini-flash-lite-latest**, **gemini-4-hydrogen**, or **gemini-helium**)\n\
         - `/model [lite|hydrogen|helium] [prompt]` — Switch model directly and optionally run prompt with session context preserved\n\
         - `/mode` — Interactive task harness selector\n\
         - `/mode [code|debug|creative|architect|general|medical|tutor]` — Switch mode directly and optionally run prompt with session context preserved\n\
         - `/quiz <topic>` — Interactive active-recall diagnostic quiz, flashcard deck, and progressive hints\n\
         - `/soap <case>` — Clinical case synthesis following SOAP standards with differential diagnoses\n\
         - `/script <topic>` — High-retention content script scaffolding (Hook, Value, CTA) for video & social\n\
         - `/router [mode] <query>` — Adaptive cognitive router (`auto`, `fast`, `deep`, `codex`, `chart`)\n\
         - `/clear` — Start a clean conversation\n\
         - `/help` — Show this help message · `/help <command>` — focused card for one command (syntax, aliases, readiness)\n\
         - `/exit` — Close this browser tab; the backend server keeps running\n\n\
         ### Composer\n\
         - Press `Enter` to send and `Shift+Enter` to add a new line\n\
         - Use `@` to attach a text file from the workspace\n\n\
         ### 📎 File Attachments (@ operator)\n\
         Attach any file on this device by prefixing its path with `@`:\n\
         - **Supported formats**: `.md`, `.json`, `.txt`, `.csv`, code files (`.ts`, `.py`, `.js`, etc.), and any text file\n\
         - **Relative paths**: `@README.md`, `@src/App.tsx`, `@./data.json`\n\
         - **Absolute paths**: `@/home/sayid2kx/data.csv`, `@/tmp/output.txt`\n\
         - **Home directory**: `@~/Documents/notes.md`\n\
         - **Paths with spaces**: `@\"data/my report.csv\"`\n\
         - Type `@` or `/` in the composer to see matching files or commands\n\n\
         ### 🧠 Project Memory\n\
         - Nexus auto-loads `NEXUS.md` (fallbacks: `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`) from this directory or its parents into every turn\n\
         - Run `/init` to generate one, `/memory` to inspect the loaded file\n\n\
         ### ♊ Gemini Models\n\
         - **gemini-flash-lite-latest** — Ultra-lightweight, lowest latency & maximum throughput (Default)\n\
         - **gemini-4-hydrogen** — High-efficiency workhorse with adaptive depth (up to `xhigh`) for coding & agentic tasks\n\n",
    );
    for mode in TaskMode::ALL {
        let cfg = get_mode_config(mode);
        use std::fmt::Write as _;
        let _ = writeln!(
            help,
            "- **{} {}** (`{}`) — {}",
            cfg.icon,
            cfg.name,
            mode.as_str(),
            cfg.description
        );
    }
    help.push_str("\n### 📊 Visual & Diagram Commands\n");
    for kind in crate::render::REGISTRY {
        if let Some(slash) = kind.slash {
            use std::fmt::Write as _;
            let _ = writeln!(help, "- `{}` — {}", slash.syntax, slash.description);
        }
    }
    help.push_str(
        "\n### 🛠️ Built-in Tools\n\
         Nexus can autonomously call tools: `read_file`, `write_file`, `edit_file`, `list_directory`, `search_files`, `run_command`, `grep`, `glob`, `pqc_crypto`.\n\
         Harness control tools: `ask_user` (structured clarification prompts), `todo_write` (live task checklist), `think_again` (model self-review).",
    );
    help
}

/// `/help <command>` readiness tail — live environment checks.
fn readiness_line(st: &Arc<AppState>, requirement: &str) -> String {
    match requirement {
        "GEMINI_API_KEY" => {
            if get_api_key().is_some() {
                "**Ready:** ✅ (GEMINI_API_KEY set)\n".to_string()
            } else {
                "**Ready:** ⚠️ blocked — GEMINI_API_KEY missing (set it in `.env`)\n".to_string()
            }
        }
        "MONGODB_URI" => {
            if std::env::var("MONGODB_URI").is_ok() {
                "**Ready:** ✅ (MONGODB_URI configured)\n".to_string()
            } else {
                "**Ready:** ⚠️ MONGODB_URI unset — falls back to `mongodb://localhost:27017` (needs a local mongod)\n".to_string()
            }
        }
        "git repository" => {
            if crate::services::git_review::is_git_repository(&st.cwd) {
                "**Ready:** ✅ (git repository detected)\n".to_string()
            } else {
                "**Ready:** ⚠️ not a git repository\n".to_string()
            }
        }
        _ => "**Ready:** ✅ (no environment requirements)\n".to_string(),
    }
}

/// `/doctor` — environment-readiness report.
fn doctor_text(st: &Arc<AppState>) -> String {
    use crate::services::git_review::is_git_repository;
    let total = crate::config::commands::SLASH_COMMANDS.len();
    let mut s = format!(
        "### 🩺 Doctor — {total} slash commands registered, all wired to the ladder\n\n\
         Browse them: type `/` for live suggestions · `/commands` for the picker with descriptions · \
         `/help <command>` for one command's card · `/doctor` re-runs this check.\n"
    );
    let mut ready: Vec<&'static str> = Vec::new();
    let mut blocked: Vec<String> = Vec::new();

    match get_api_key() {
        Some(_) => {
            ready.push("/plan");
            ready.push("/go");
            ready.push("/goal");
            ready.push("/init");
            ready.push("/redo");
            s.push_str("- ✅ **GEMINI_API_KEY set** — model turns, `/plan`, `/go`, `/goal`, `/init`, `/redo` ready\n");
        }
        None => {
            blocked.push("`/plan` `/go` `/goal` `/init` `/redo` — blocked (GEMINI_API_KEY missing; set it in `.env`)".into());
            s.push_str("- ⚠️ **GEMINI_API_KEY missing** — `/plan`, `/go`, `/goal`, `/init`, `/redo` blocked; plain prompts show the setup hint\n");
        }
    }

    match std::env::var("MONGODB_URI") {
        Ok(uri) => s.push_str(&format!("- ✅ **MONGODB_URI configured** — `/sessions` persists to {uri}\n")),
        Err(_) => s.push_str(
            "- ⚠️ **MONGODB_URI not set** — `/sessions` falls back to `mongodb://localhost:27017` (needs a local mongod; offline runs degrade gracefully instead of crashing)\n",
        ),
    }

    if is_git_repository(&st.cwd) {
        ready.push("/review");
        ready.push("/undo");
        let checkpoints = crate::services::checkpoints::list(&st.engine.session_id_snapshot());
        if checkpoints.is_empty() {
            s.push_str(
                "- ✅ **Git repository detected** — `/review` ready; `/undo` activates after the first gated file write/edit (no checkpoints yet)\n",
            );
        } else {
            s.push_str(&format!(
                "- ✅ **Git repository detected** — `/review` ready; `{n}` checkpoint snapshot(s) stored → `/undo [list]` restores\n",
                n = checkpoints.len()
            ));
        }
    } else {
        blocked.push("`/review` `/undo` — unavailable (not a git repository)".into());
        s.push_str(
            "- ⚠️ **Not a git repository** — `/review` and `/undo` unavailable in this directory\n",
        );
    }

    match crate::services::project_context::load(&st.cwd) {
        Some(ctx) => s.push_str(&format!(
            "- ✅ **Project memory** — `{}` auto-loads every turn → `/memory` inspects it, `/init` regenerates\n",
            ctx.file_name
        )),
        None => s.push_str(
            "- ⚠️ **Project memory missing** — runs without it; `/init` generates `NEXUS.md`\n",
        ),
    }

    let rt = crate::tools::executor::detect_code_runtimes();
    let py_label = rt
        .python
        .as_ref()
        .map(|p| format!("✅ `{}`", p.display()))
        .unwrap_or_else(|| "⚠️ missing".to_string());
    s.push_str(&format!(
        "- 🧪 **Code verification runtime (`run_code`)** — Python: {py_label}\n"
    ));

    let tls = crate::crypto::tls::tls_posture();
    let keystore_present = dirs::home_dir()
        .map(|h| h.join(".nexus-cli/pqc_keystore.json").exists())
        .unwrap_or(false);
    let tls_badge = if tls.post_quantum_kex_enabled { "✅" } else { "⚠️" };
    let ks_state = if keystore_present {
        "initialized (`~/.nexus-cli/pqc_keystore.json`)"
    } else {
        "initializes on first Security Studio / keystore call"
    };
    s.push_str(&format!(
        "- 🔐 **Post-Quantum Cryptography (FIPS 203 / 204)** — {tls_badge} Outbound TLS: `{}` ({}) · Keystore: {ks_state}\n",
        tls.preferred_kx_group, tls.provider
    ));

    // Studio standard layer: settings, permissions, hooks, MCP, skills,
    // subagents, custom commands (all layered from ~/.nexus + .nexus/).
    {
        let settings = crate::services::settings::load_effective(&st.cwd);
        let hook_counts = format!(
            "sessionStart {}, userPromptSubmit {}, preToolUse {}, postToolUse {}, stop {}",
            settings.hooks.session_start.len(),
            settings.hooks.user_prompt_submit.len(),
            settings.hooks.pre_tool_use.len(),
            settings.hooks.post_tool_use.len(),
            settings.hooks.stop.len(),
        );
        s.push_str(&format!(
            "- ⚙️ **Studio settings** — permissionMode `{}` · formatOnEdit `{}` · toolPermission rules {} · hooks [{}]\n",
            settings.permission_mode.as_str(),
            settings.format_on_edit,
            settings.tool_permissions.len(),
            hook_counts,
        ));
        let mcp_statuses = crate::services::mcp::server_status(&st.cwd);
        if mcp_statuses.is_empty() {
            s.push_str("- 🔌 **MCP servers** — none configured (add `mcpServers` to `.nexus/settings.json` or `.mcp.json`; `/mcp` shows status)\n");
        } else {
            let summary: Vec<String> = mcp_statuses
                .iter()
                .map(|m| {
                    if m.connected {
                        format!("`{}` ✔ {} tool(s)", m.name, m.tools.len())
                    } else {
                        format!("`{}` ○ disconnected", m.name)
                    }
                })
                .collect();
            s.push_str(&format!(
                "- 🔌 **MCP servers** — {} (`/mcp` for detail)\n",
                summary.join(" · ")
            ));
        }
        let skills: Vec<String> = crate::services::skills::discover_skills(&st.cwd)
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let agents: Vec<String> = crate::services::agents::discover_agents(&st.cwd)
            .iter()
            .map(|a| a.name.clone())
            .collect();
        let commands: Vec<String> = crate::services::custom_commands::discover_custom_commands(&st.cwd)
            .iter()
            .map(|c| c.name.clone())
            .collect();
        s.push_str(&format!(
            "- 🧩 **Skills / subagents / custom commands** — skills [{}] · agents [{}] · commands [{}]\n",
            if skills.is_empty() { "none".into() } else { skills.join(", ") },
            agents.join(", "),
            if commands.is_empty() { "none".into() } else { commands.join(", ") },
        ));
    }

    ready.extend([
        "/new",
        "/clear",
        "/help",
        "/commands",
        "/model",
        "/mode",
        "/compact",
        "/memory",
        "/sessions",
        "/todo",
        "/doctor",
        "/mcp",
    ]);
    s.push_str(&format!(
        "\n**✅ Always ready:** {}\n",
        ready
            .iter()
            .map(|c| format!("`{c}`"))
            .collect::<Vec<_>>()
            .join(" ")
    ));
    if !blocked.is_empty() {
        s.push_str("**⚠️ Limited here:** ");
        s.push_str(&blocked.join(" · "));
        s.push('\n');
    }
    s
}

/// `/redo [focus]` turn.
async fn redo_task(engine: Arc<crate::chat::ChatEngine>, focus: String) {
    if get_api_key().is_none() {
        engine.add_system_message(
            "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to re-solve answers.",
        );
        return;
    }
    let raw = engine.snapshot_history();
    let Some((request, answer)) = last_exchange(&raw) else {
        engine.add_system_message(
            "Nothing to re-solve yet — `/redo` needs at least one answered prompt in this conversation.",
        );
        return;
    };
    let display = if focus.is_empty() {
        "🔁 /redo".to_string()
    } else {
        format!("🔁 /redo · {focus}")
    };
    engine.add_system_message(format!(
        "🔁 **Re-solving**{} — the next answer re-examines the task and produces a corrected, complete solution.",
        if focus.is_empty() { String::new() } else { format!(" · 🎯 {focus}") }
    ));
    let prompt = build_redo_prompt(&request, &answer, &focus);
    engine
        .send_message(
            display,
            SendMessageOptions {
                prompt_for_model: Some(prompt),
                ..Default::default()
            },
        )
        .await;
}

/// `/review <args>` turn.
async fn review_task(engine: Arc<crate::chat::ChatEngine>, cwd: std::path::PathBuf, arg: String) {
    use crate::services::git_review::{
        build_review_prompt_with_focus, gather_git_review_data, split_review_args,
    };
    if get_api_key().is_none() {
        engine.add_system_message(
            "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to run code reviews.",
        );
        return;
    }
    let (target, focus) = split_review_args(&arg);
    let data: GitReviewData = {
        tokio::task::spawn_blocking(move || gather_git_review_data(&target, &cwd))
            .await
            .unwrap_or_else(|e| GitReviewData {
                is_repo: false,
                branch: String::new(),
                target_description: String::new(),
                files_changed: Vec::new(),
                stat_summary: String::new(),
                diff: String::new(),
                commit_message: None,
                commit_author: None,
                commit_date: None,
                has_changes: false,
                error: Some(format!("review task failed: {e}")),
            })
    };
    if !data.is_repo {
        engine.add_system_message(format!(
            "⚠️ **Git Review Error:** {}",
            data.error
                .clone()
                .unwrap_or_else(|| "Not a git repository.".into())
        ));
        return;
    }
    if !data.has_changes {
        engine.add_system_message(format!(
            "ℹ️ **Git Review:** {} — no changes found to review.\n\
             - Run `/review commit HEAD` to review the last commit\n\
             - Run `/review last 3` to review recent commits\n\
             - Run `/review branch main` to review against main",
            data.target_description
        ));
        return;
    }
    let review_prompt = build_review_prompt_with_focus(&data, focus.as_deref());
    let focus_note = focus
        .as_deref()
        .map(|f| format!(" · 🎯 {f}"))
        .unwrap_or_default();
    let user_summary = format!(
        "🔍 /review {} — {}{}",
        if arg.is_empty() {
            "changes".to_string()
        } else {
            arg.clone()
        },
        data.target_description,
        focus_note
    );
    engine
        .send_message(
            user_summary,
            SendMessageOptions {
                prompt_for_model: Some(review_prompt),
                ..Default::default()
            },
        )
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::ChatEngine;
    use crate::types::{GeminiModel, Role, StoredSessionSummary, TaskMode, TodoItem};
    use std::path::PathBuf;
    use tokio::sync::{broadcast, mpsc};

    fn test_state() -> Arc<AppState> {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        let (bus, _) = broadcast::channel(super::super::state::BUS_CAPACITY);
        AppState::new(engine, bus, PathBuf::from("/tmp/opencode"))
    }

    fn system_texts(st: &Arc<AppState>) -> Vec<String> {
        st.engine
            .snapshot_history()
            .into_iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content)
            .collect()
    }

    #[test]
    fn classify_roots_aliases_and_plain_text() {
        assert_eq!(classify("solve this"), None);
        assert_eq!(classify(""), None);
        // A lone slash is too short to be a command word.
        assert_eq!(classify("/"), None);
        assert_eq!(classify("/new"), Some(Action::New));
        assert_eq!(
            classify("/plan build a queue"),
            Some(Action::Plan(Some("build a queue".into())))
        );
        assert_eq!(classify("   /PLAN   "), Some(Action::Plan(None)));
        assert_eq!(
            classify("/go focus on tests"),
            Some(Action::Go(Some("focus on tests".into())))
        );
        assert_eq!(classify("/implement"), Some(Action::Go(None)));
        assert_eq!(
            classify("/retry the auth edge"),
            Some(Action::Redo("the auth edge".into()))
        );
        assert_eq!(classify("/?"), Some(Action::Help(String::new())));
        assert_eq!(classify("/h"), Some(Action::Help(String::new())));
        assert_eq!(classify("/session"), Some(Action::Sessions(String::new())));
        assert_eq!(classify("/diag"), Some(Action::Doctor));
        assert_eq!(classify("/quit"), Some(Action::Exit));
        assert_eq!(
            classify("/frobnicate"),
            Some(Action::Unknown("frobnicate".into()))
        );
        // `/cls` and `/clear` both clear.
        assert_eq!(classify("/cls"), Some(Action::Clear));
        assert_eq!(classify("/commit fix bug"), Some(Action::Commit("fix bug".into())));
        assert_eq!(classify("/diff src/main.rs"), Some(Action::Diff("src/main.rs".into())));
        assert_eq!(classify("/context"), Some(Action::Context));
        assert_eq!(classify("/tokens"), Some(Action::Context));
        assert_eq!(classify("/permissions"), Some(Action::Permissions(String::new())));
        assert_eq!(classify("/yolo"), Some(Action::Permissions("on".into())));
        assert_eq!(classify("/prompt test"), Some(Action::Prompt("test".into())));
    }

    #[tokio::test]
    async fn unknown_command_notice_is_verbatim() {
        let st = test_state();
        let r = handle(&st, classify("/frobnicate").unwrap()).await;
        assert!(r.is_ok());
        let texts = system_texts(&st);
        assert_eq!(
            texts.last().map(String::as_str),
            Some(
                "Unknown command: `frobnicate`. Type `/help` for available commands or `/model` to select a model."
            )
        );
    }

    #[tokio::test]
    async fn plan_bare_reports_usage() {
        let st = test_state();
        handle(&st, Action::Plan(None)).await;
        let texts = system_texts(&st);
        assert_eq!(
            texts.last().map(String::as_str),
            Some(
                "Usage: `/plan <objective>` — research the codebase read-only and propose an implementation plan, then approve it and `/go`."
            )
        );
    }

    #[tokio::test]
    async fn model_arm_switches_and_reports_unknown() {
        let st = test_state();
        handle(&st, Action::Model("bananas".into())).await;
        let last = system_texts(&st).pop().unwrap();
        assert!(
            last.starts_with("Unknown model: `bananas`. Allowed models: "),
            "got: {last}"
        );
        assert!(last.contains("`gemini-flash-lite-latest`"));
        assert!(!last.contains("`gemini-flash-latest`"));

        handle(&st, Action::Model("flash".into())).await;
        let last = system_texts(&st).pop().unwrap();
        assert!(
            last.starts_with("Unknown model: `flash`. Allowed models: "),
            "got: {last}"
        );

        let prev = *st.engine.model.read();
        handle(&st, Action::Model("hydrogen".into())).await;
        let last = system_texts(&st).pop().unwrap();
        assert!(
            last.starts_with("Switched model to **") && last.contains("`gemini-4-hydrogen`"),
            "got: {last}"
        );
        assert_ne!(*st.engine.model.read(), prev);
    }

    #[tokio::test]
    async fn mode_arm_switches_and_reports_unknown() {
        let st = test_state();
        handle(&st, Action::Mode("bananas".into())).await;
        let last = system_texts(&st).pop().unwrap();
        assert!(
            last.starts_with("Unknown mode: `bananas`. Available: "),
            "got: {last}"
        );
        assert!(last.contains("`code` ("));

        let prev = *st.engine.mode.read();
        handle(&st, Action::Mode("debug".into())).await;
        let last = system_texts(&st).pop().unwrap();
        assert!(
            last.starts_with("Switched to **") && last.contains("Debug"),
            "got: {last}"
        );
        assert_ne!(*st.engine.mode.read(), prev);
    }

    #[tokio::test]
    async fn todo_states_render_and_clear() {
        use crate::types::TodoStatus;
        let st = test_state();
        // Empty state
        handle(&st, Action::Todo(None)).await;
        assert_eq!(
            system_texts(&st).last().map(String::as_str),
            Some(
                "📋 No todo list yet — the model maintains one via `todo_write` during multi-step work, or `/plan` + `/go` for planned execution."
            )
        );
        // Populated state
        st.engine.update_todo_state(vec![
            TodoItem {
                content: "port the parser".into(),
                active_form: "porting the parser".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "drop the table".into(),
                active_form: "dropping".into(),
                status: TodoStatus::Completed,
            },
        ]);
        handle(&st, Action::Todo(None)).await;
        let body = system_texts(&st).last().unwrap().clone();
        assert!(
            body.starts_with("### 📋 Todo list — 1/2 done\n"),
            "got: {body}"
        );
        assert!(body.contains("- 🔄 port the parser — _porting the parser_"));
        assert!(body.contains("- ✅ drop the table — _dropping_"));
        assert!(body.ends_with("\n`/todo clear` resets the list."));
        // Clear
        handle(&st, Action::Todo(Some("clear".into()))).await;
        assert_eq!(
            system_texts(&st).last().map(String::as_str),
            Some("🧹 Todo list cleared.")
        );
        assert!(st.engine.todos().is_empty());
    }

    #[tokio::test]
    async fn sessions_list_format_is_locked() {
        let now = chrono::Utc::now();
        let list = vec![StoredSessionSummary {
            id: "deadbeef000000000000000000000000".to_string(),
            title: "Port the ladder".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: now,
            updated_at: now,
            message_count: 7,
            token_count: 4200,
        }];
        let body = format_sessions_list(&list);
        assert!(body.starts_with("### 🗂️ Stored Chat Sessions in MongoDB\n"));
        assert!(body.contains("- **#1** `deadbeef` — **Port the ladder** (7 msgs · "));
        assert!(
            body.ends_with("\nRun `/sessions` to select interactively, or `/sessions load <id>`.")
        );
        // Empty offline fallback
        assert_eq!(
            format_sessions_list(&[]),
            "No previous sessions found in MongoDB."
        );
    }

    #[tokio::test]
    async fn help_text_verbatim_head_and_tools_tail() {
        let st = test_state();
        handle(&st, Action::Help(String::new())).await;
        let body = system_texts(&st).last().unwrap().clone();
        assert!(body.starts_with("### ⚡ Available Slash Commands\n"));
        assert!(body.contains("/chart"));
        assert!(body.contains("/diagram"));
        assert!(body.contains("- `/go [focus]` — Execute the approved plan task-by-task (todo checklist live; `Esc` stops)\n"));
        assert!(body.contains("Harness control tools: `ask_user`"));
        // `/commands` renders the same catalog text on the web.
        handle(&st, Action::Commands).await;
        assert_eq!(
            system_texts(&st).last().unwrap().as_str(),
            help_text().as_str()
        );
    }

    #[tokio::test]
    async fn help_card_for_unknown_name_points_back() {
        let st = test_state();
        handle(&st, Action::Help("frobnicate".into())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(
            last.starts_with("No command named `frobnicate` — `/help` lists all "),
            "got: {last}"
        );
    }

    #[tokio::test]
    async fn new_flow_resets_session_and_notices() {
        let st = test_state();
        st.engine.add_system_message("pre-existing");
        let old = st.engine.session_id_snapshot();
        let r = handle(&st, Action::New).await;
        assert!(r.is_ok());
        assert_ne!(st.engine.session_id_snapshot(), old);
        assert_eq!(
            system_texts(&st).last().map(String::as_str),
            Some("✨ Started a **new chat session**.")
        );
        // Transcript is empty on the engine side; only the fresh notices remain.
        assert!(!system_texts(&st).iter().any(|t| t == "pre-existing"));
    }

    #[tokio::test]
    async fn redo_gives_env_or_progress_notice() {
        let st = test_state();
        let r = handle(&st, Action::Redo(String::new())).await;
        assert!(r.is_ok());
        // The redo task runs in a spawned turn — wait for its notice.
        let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(2000);
        while system_texts(&st).is_empty() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "redo notice never landed"
            );
            tokio::time::sleep(tokio::time::Duration::from_millis(20)).await;
        }
        let texts = system_texts(&st);
        let last = texts.last().unwrap();
        if crate::config::gemini::get_api_key().is_some() {
            assert_eq!(
                last,
                "Nothing to re-solve yet — `/redo` needs at least one answered prompt in this conversation."
            );
        } else {
            assert_eq!(
                last,
                "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to re-solve answers."
            );
        }
    }

    #[tokio::test]
    async fn doctor_reports_catalog_and_env_sections() {
        let st = test_state();
        handle(&st, Action::Doctor).await;
        let body = system_texts(&st).last().unwrap().clone();
        let total = crate::config::commands::SLASH_COMMANDS.len();
        assert!(
            body.starts_with(&format!(
                "### 🩺 Doctor — {total} slash commands registered"
            )),
            "got: {body}"
        );
        assert!(body.contains("**✅ Always ready:**"));
        // Each environment line is present regardless of the machine's env.
        assert!(
            body.contains("- ✅ **GEMINI_API_KEY set** — model turns")
                || body.contains("- ⚠️ **GEMINI_API_KEY missing** — `/plan`")
        );
        assert!(
            body.contains("- ✅ **MONGODB_URI configured** — `/sessions` persists")
                || body.contains("- ⚠️ **MONGODB_URI not set** — `/sessions` falls back")
        );
        assert!(body.contains("Post-Quantum Cryptography (FIPS 203 / 204)"));
        assert!(body.contains("X25519MLKEM768"));
    }

    #[tokio::test]
    async fn busy_latch_blocks_turn_arms_after_a_claim() {
        let st = test_state();
        assert!(st.try_claim_busy());
        for action in [
            Action::Go(None),
            Action::Redo(String::new()),
            Action::Review("staged".into()),
        ] {
            let r = handle(&st, action).await;
            assert!(matches!(
                r,
                ConsoleResult::ErrWithStatus(StatusCode::CONFLICT, _)
            ));
        }
        st.release_busy();
    }

    #[tokio::test]
    async fn domain_commands_report_usage_when_empty() {
        let st = test_state();
        handle(&st, Action::Quiz(String::new())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("`/quiz <topic>`"), "got: {last}");

        handle(&st, Action::Soap(String::new())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("`/soap <case notes>`"), "got: {last}");

        handle(&st, Action::Script(String::new())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("`/script <topic>`"), "got: {last}");
    }

    #[tokio::test]
    async fn context_command_renders_breakdown() {
        let st = test_state();
        let r = handle(&st, Action::Context).await;
        assert!(r.is_ok());
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("Active Context Window Inspector"));
        assert!(last.contains("Capacity & Headroom"));
        assert!(last.contains("System Rules & Tone"));
    }

    #[tokio::test]
    async fn permissions_toggle_and_status() {
        let st = test_state();
        // Check status
        let r = handle(&st, Action::Permissions(String::new())).await;
        assert!(r.is_ok());
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("Tool Permissions & Security Profile"));

        // Toggle on (YOLO)
        handle(&st, Action::Permissions("on".into())).await;
        assert!(st.engine.auto_mode());
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("Auto-Approval Enabled (YOLO Mode)"));

        // Toggle off
        handle(&st, Action::Permissions("off".into())).await;
        assert!(!st.engine.auto_mode());
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("Auto-Approval Disabled"));
    }

    #[tokio::test]
    async fn undo_handles_empty_checkpoints() {
        let st = test_state();
        // Bare undo
        handle(&st, Action::Undo(String::new())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("No file edit checkpoints found"));

        // Undo list
        handle(&st, Action::Undo("list".into())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("No file edit checkpoints saved"));
    }

    #[tokio::test]
    async fn prompt_command_lists_catalog() {
        let st = test_state();
        handle(&st, Action::Prompt(String::new())).await;
        let last = system_texts(&st).last().unwrap().clone();
        assert!(last.contains("Prompt Catalog & Skills"));
        assert!(last.contains("Built-in Domain Templates"));
    }
}
