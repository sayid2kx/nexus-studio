//! Subagent runner — the `task` tool's engine.
//!
//! A subagent runs its own multi-round tool loop in an isolated history
//! (its context never enters the parent turn) and returns only its final
//! text. The loop mirrors the goal engine's discipline (strict turn
//! alternation, `thoughtSignature` echoing, text-only wrap-up at the
//! round cap) but the tool surface is scoped by [`scoped_declarations`]:
//!
//! - explore/general built-ins and custom agents are **read-only** by
//!   default — mutating tools are not even declared, and the permission
//!   gate denies everything (a gated call answers `No`, which the model
//!   reads and adapts to);
//! - a custom agent flagged `mutating: true` only gains write tools
//!   when the studio permission mode is `bypass-permissions`;
//! - `ask_user`, `todo_write`, `complete_goal`, `manage_process`, and
//!   nested `task` are never declared to a subagent.
//!
//! Tool execution goes through the shared registry, so PreToolUse /
//! PostToolUse hooks, permission policy rules, format-on-edit, and
//! secret redaction all apply inside subagents exactly as in main turns.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::config::gemini::{DEFAULT_MAX_OUTPUT_TOKENS, DEFAULT_TOP_P, get_api_key, optimal_temperature, thinking_config_for_turn};
use crate::gemini::client::{GeminiClient, StreamChunk};
use crate::gemini::types::{Content, FunctionDeclaration, GenerateRequest, GenerateRound};
use crate::services::agents::AgentDef;
use crate::services::settings::{PermissionMode, load_effective};
use crate::tools::definitions::tool_declarations_for_chat;
use crate::tools::registry::DEFAULT_REGISTRY;
use crate::types::{
    GeminiModel, PermissionDecision, PermissionGate, PermissionRequest, TaskMode, ToolCall,
    ToolContext,
};

/// Max model/tool rounds per subagent invocation before the text-only
/// wrap-up round forces a final answer.
pub const MAX_SUBAGENT_ROUNDS: usize = 12;
/// Returned-text cap (the parent turn pays for what the subagent says).
const RESULT_CAP_CHARS: usize = 8_000;

/// Tools never declared to a subagent (parent-session concerns or recursion).
const NEVER_IN_SUBAGENT: &[&str] = &[
    "ask_user",
    "complete_goal",
    "manage_process",
    "task",
    "todo_write",
    "think_again",
];

struct DenyGate;
#[async_trait::async_trait]
impl PermissionGate for DenyGate {
    async fn request(&self, _req: PermissionRequest) -> PermissionDecision {
        PermissionDecision::No
    }
}

struct AllowAllGate;
#[async_trait::async_trait]
impl PermissionGate for AllowAllGate {
    async fn request(&self, _req: PermissionRequest) -> PermissionDecision {
        PermissionDecision::Once
    }
}

/// Tool declarations for one agent invocation. Pure and deterministic so
/// scoping rules are unit-testable without a live model.
pub fn scoped_declarations(
    agent: &AgentDef,
    allow_mutating: bool,
    include_mcp: bool,
) -> Vec<FunctionDeclaration> {
    let base_mode = agent.mode.unwrap_or(TaskMode::General);
    let mut decls = tool_declarations_for_chat(base_mode);
    decls.retain(|d| {
        if NEVER_IN_SUBAGENT.contains(&d.name.as_str()) {
            return false;
        }
        if let Some(allowlist) = &agent.tools
            && !allowlist.iter().any(|t| t == &d.name)
        {
            return false;
        }
        if !allow_mutating
            && let Some(tool) = DEFAULT_REGISTRY.get(&d.name)
            && tool.spec().risk.is_mutating()
        {
            return false;
        }
        true
    });
    if include_mcp {
        for decl in crate::services::mcp::cached_declarations() {
            if let Some(allowlist) = &agent.tools
                && !allowlist.iter().any(|t| t == &decl.name)
            {
                continue;
            }
            decls.push(decl);
        }
    }
    decls
}

/// Whether `agent` may mutate: only when it opted in (`mutating: true`)
/// AND the studio permission mode is `bypass-permissions`.
pub fn mutating_allowed(agent: &AgentDef, mode: PermissionMode) -> bool {
    agent.mutating && mode == PermissionMode::BypassPermissions
}

/// Options for one subagent invocation.
pub struct SubagentOptions {
    pub description: String,
    pub prompt: String,
    pub agent: AgentDef,
    pub cwd: PathBuf,
    pub cancel: CancellationToken,
}

fn build_request(
    agent: &AgentDef,
    model: GeminiModel,
    tools: Vec<FunctionDeclaration>,
) -> GenerateRequest {
    let mode = agent.mode.unwrap_or(TaskMode::General);
    let mut system = if agent.prompt.trim().is_empty() {
        crate::services::agents::GENERAL_PROMPT.to_string()
    } else {
        agent.prompt.clone()
    };
    system.push_str(
        "\n\nYou are running as an isolated subagent. The parent agent delegated exactly the task in the user message. \
         Work autonomously with your tools, then return ONE concise final report: what you found or did, the key evidence \
         (file paths, line numbers, identifiers, command output), and any uncertainties. Do not address the end user directly.",
    );
    GenerateRequest {
        model,
        system_instruction: system,
        tools,
        temperature: Some(optimal_temperature(model, mode, None)),
        top_p: Some(DEFAULT_TOP_P),
        max_output_tokens: Some(DEFAULT_MAX_OUTPUT_TOKENS),
        thinking: Some(thinking_config_for_turn(
            model,
            mode,
            "[Router: Deep Reasoning]",
            true,
            false,
        )),
    }
}

/// Run the subagent loop; resolves to its final report text.
pub async fn run_subagent(opts: SubagentOptions) -> Result<String> {
    let SubagentOptions { description: _, prompt, agent, cwd, cancel } = opts;
    let api_key = get_api_key()
        .ok_or_else(|| anyhow::anyhow!("GEMINI_API_KEY not set — subagents need an API key"))?;
    let client = GeminiClient::new(api_key);
    let model = agent.model.unwrap_or_default();
    let settings = load_effective(&cwd);
    let allow_mutating = mutating_allowed(&agent, settings.permission_mode);
    let tools = scoped_declarations(&agent, allow_mutating, true);
    let req = build_request(&agent, model, tools);

    let gate: Arc<dyn PermissionGate> = if allow_mutating {
        Arc::new(AllowAllGate)
    } else {
        Arc::new(DenyGate)
    };
    let tool_ctx = ToolContext {
        cwd: cwd.clone(),
        prompt: gate,
        questions: None,
        cancel: Some(cancel.clone()),
    };

    let mut history: Vec<Content> = vec![Content::user_text(prompt.clone())];
    let mut final_text = String::new();

    for round_idx in 0..MAX_SUBAGENT_ROUNDS {
        if cancel.is_cancelled() {
            anyhow::bail!("subagent cancelled by user");
        }
        let last_round = round_idx + 1 >= MAX_SUBAGENT_ROUNDS;
        let mut streamed = String::new();
        let mut on_chunk = |chunk: StreamChunk| {
            if let StreamChunk::Text(text) = chunk {
                streamed.push_str(text);
            }
        };
        let round: GenerateRound = if last_round {
            client
                .stream_generate_text_only(&req, &history, &cancel, &mut on_chunk)
                .await
                .context("subagent wrap-up round failed")?
        } else {
            client
                .stream_generate(&req, &history, &cancel, &mut on_chunk)
                .await
                .context("subagent round failed")?
        };
        if round.function_calls.is_empty() {
            final_text = if round.text.is_empty() {
                streamed
            } else {
                round.text.clone()
            };
            break;
        }
        // Record the model turn (echoing thoughtSignatures), execute the
        // calls through the registry, and feed responses back.
        let model_content = round.to_model_content();
        if !model_content.parts.is_empty() {
            history.push(model_content);
        }
        let mut responses = Vec::with_capacity(round.function_calls.len());
        for fc in &round.function_calls {
            let call = ToolCall {
                name: fc.name.clone(),
                args: fc.args.clone(),
            };
            let result = crate::tools::executor::execute_tool(&call, &tool_ctx).await;
            responses.push((fc.name.clone(), json!({ "output": result.model_output() })));
        }
        history.push(Content::function_responses(responses));
        if last_round {
            final_text = streamed;
        }
    }

    let text = final_text.trim().to_string();
    let text = if text.is_empty() {
        "(subagent completed without a textual report)".to_string()
    } else {
        text
    };
    Ok(truncate_chars(&text, RESULT_CAP_CHARS))
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let kept: String = text.chars().take(max).collect();
        format!("{kept}\n… [subagent report truncated at {max} chars]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::agents::builtin_agents;
    use crate::tools::traits::ToolRisk as Risk;

    fn names(decls: &[FunctionDeclaration]) -> Vec<&str> {
        decls.iter().map(|d| d.name.as_str()).collect()
    }

    #[test]
    fn explore_is_strictly_read_only() {
        let explore = builtin_agents().into_iter().find(|a| a.name == "explore").unwrap();
        let decls = scoped_declarations(&explore, false, false);
        let got = names(&decls);
        // Every declared tool resolves to a non-mutating registry risk.
        for decl in &decls {
            let tool = DEFAULT_REGISTRY.get(&decl.name).expect("declared tool registered");
            assert!(!tool.spec().risk.is_mutating(), "{} must be read-only", decl.name);
            assert_ne!(tool.spec().risk, Risk::Exec);
        }
        assert!(got.contains(&"semantic_search"));
        assert!(!got.contains(&"write_file"));
        assert!(!got.contains(&"run_command"));
        assert!(!got.contains(&"task"), "no recursive subagents");
    }

    #[test]
    fn general_excludes_mutating_and_parent_tools_but_keeps_research() {
        let general = builtin_agents().into_iter().find(|a| a.name == "general").unwrap();
        let decls = scoped_declarations(&general, false, false);
        let got = names(&decls);
        assert!(!got.contains(&"write_file") && !got.contains(&"edit_file"));
        assert!(!got.contains(&"run_command") && !got.contains(&"manage_process"));
        assert!(!got.contains(&"ask_user") && !got.contains(&"complete_goal"));
        assert!(!got.contains(&"todo_write") && !got.contains(&"think_again"));
        assert!(got.contains(&"read_file") && got.contains(&"grep") && got.contains(&"web_fetch"));
        assert!(got.contains(&"skill"), "skill loading allowed in subagents");
    }

    #[test]
    fn custom_allowlist_intersects_and_mutating_needs_bypass() {
        let mut agent = crate::services::agents::builtin_agents()
            .into_iter()
            .find(|a| a.name == "general")
            .unwrap();
        agent.name = "writer".into();
        agent.tools = Some(vec!["read_file".into(), "write_file".into()]);
        agent.mutating = true;

        let ro = scoped_declarations(&agent, false, false);
        assert_eq!(names(&ro), ["read_file"], "allowlist + read-only intersect");

        let rw = scoped_declarations(&agent, true, false);
        assert!(names(&rw).contains(&"write_file"));

        assert!(!mutating_allowed(&agent, PermissionMode::Default));
        assert!(!mutating_allowed(&agent, PermissionMode::AcceptEdits));
        assert!(mutating_allowed(&agent, PermissionMode::BypassPermissions));
        let mut plain = agent.clone();
        plain.mutating = false;
        assert!(!mutating_allowed(&plain, PermissionMode::BypassPermissions));
    }
}
