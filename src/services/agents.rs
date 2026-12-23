//! Subagent definitions — built-ins plus user agents from
//! `.nexus/agents/*.md` (and `~/.nexus/agents/*.md`), the format Claude
//! Code / OpenCode use for custom subagents.
//!
//! Frontmatter keys: `description`, `model` (studio model id or
//! shorthand), `mode` (task mode), `tools` (allowlist, comma-separated),
//! `mutating: true` (opt-in: only honored when the studio permission
//! mode is `bypass-permissions`). The markdown body is the agent's
//! system prompt.

use std::path::Path;

use crate::services::frontmatter::{fm_get, fm_list, parse_frontmatter};
use crate::types::{GeminiModel, TaskMode};

/// One subagent definition (built-in or user-supplied).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDef {
    pub name: String,
    pub description: String,
    /// System-prompt body.
    pub prompt: String,
    pub model: Option<GeminiModel>,
    pub mode: Option<TaskMode>,
    /// Tool allowlist; `None` = the subagent's default scoped surface.
    pub tools: Option<Vec<String>>,
    /// Custom agents may request mutation; only honored under
    /// `bypass-permissions`.
    pub mutating: bool,
}

pub const EXPLORE_PROMPT: &str = "You are an exploration subagent. Investigate the workspace read-only and report findings: exact file paths, line numbers, signatures, and evidence. Never speculate about code you did not read. Be concise; your report is consumed by the parent agent, not the user.";

pub const GENERAL_PROMPT: &str = "You are a general-purpose subagent. Complete the delegated task thoroughly using read/search tools and verification runs, then report a concise, evidence-backed summary (what you found or did, key paths/identifiers, and any uncertainties).";

/// Built-in agents available in every workspace.
pub fn builtin_agents() -> Vec<AgentDef> {
    vec![
        AgentDef {
            name: "explore".into(),
            description: "Fast read-only codebase exploration: find files, symbols, and patterns with cited paths/lines.".into(),
            prompt: EXPLORE_PROMPT.into(),
            model: None,
            mode: Some(TaskMode::Architect),
            tools: Some(
                [
                    "read_file", "list_directory", "search_files", "grep", "glob", "file_tree",
                    "code_symbols", "semantic_search", "web_fetch",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            ),
            mutating: false,
        },
        AgentDef {
            name: "general".into(),
            description: "General-purpose subagent for multi-step research and verification tasks in an isolated context.".into(),
            prompt: GENERAL_PROMPT.into(),
            model: None,
            mode: None,
            tools: None,
            mutating: false,
        },
    ]
}

fn agent_roots(workspace: &Path) -> Vec<std::path::PathBuf> {
    let mut roots = vec![workspace.join(".nexus").join("agents")];
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".nexus").join("agents"));
    }
    roots
}

fn load_agent_file(path: &Path) -> Option<AgentDef> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let text = std::fs::read_to_string(path).ok()?;
    let (pairs, body) = parse_frontmatter(&text);
    let name = fm_get(&pairs, "name")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&stem)
        .to_string();
    let description = fm_get(&pairs, "description")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| stem.clone());
    let model = fm_get(&pairs, "model").and_then(GeminiModel::parse);
    let mode = fm_get(&pairs, "mode").and_then(TaskMode::parse);
    let tools_list = fm_list(&pairs, "tools");
    let tools = if tools_list.is_empty() {
        None
    } else {
        Some(tools_list)
    };
    let mutating = fm_get(&pairs, "mutating")
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "yes" | "1"));
    Some(AgentDef {
        name,
        description,
        prompt: body.trim().to_string(),
        model,
        mode,
        tools,
        mutating,
    })
}

/// All agents: built-ins first, then custom files (custom definitions
/// override built-ins on name collision — workspace before user).
pub fn discover_agents(workspace: &Path) -> Vec<AgentDef> {
    let mut out = builtin_agents();
    for root in agent_roots(workspace) {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        files.sort();
        for path in files {
            let Some(agent) = load_agent_file(&path) else { continue };
            if let Some(existing) = out.iter_mut().find(|a| a.name == agent.name) {
                *existing = agent;
            } else {
                out.push(agent);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Resolve one agent by name (case-insensitive).
pub fn resolve_agent(name: &str, workspace: &Path) -> Option<AgentDef> {
    discover_agents(workspace)
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(name))
}

/// Compact system-prompt index (empty when only built-ins exist — the
/// `task` tool description already documents those two).
pub fn agents_index_prompt(agents: &[AgentDef]) -> String {
    let builtins = ["explore", "general"];
    let custom: Vec<&AgentDef> = agents
        .iter()
        .filter(|a| !builtins.contains(&a.name.as_str()))
        .collect();
    if custom.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "## Custom Subagents\n\
         These workspace subagents can be invoked via `task(agent=\"<name>\")`:\n",
    );
    for agent in custom {
        out.push_str(&format!("- `{}` — {}\n", agent.name, agent.description));
    }
    out.trim_end().to_string()
}

/// Runtime index for the current workspace (chat injection point).
pub fn runtime_index(workspace: &Path) -> String {
    agents_index_prompt(&discover_agents(workspace))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_exist_with_safe_defaults() {
        let agents = builtin_agents();
        let explore = agents.iter().find(|a| a.name == "explore").unwrap();
        assert!(!explore.mutating);
        assert!(explore.tools.as_ref().unwrap().contains(&"semantic_search".to_string()));
        assert!(!explore.tools.as_ref().unwrap().contains(&"write_file".to_string()));
        let general = agents.iter().find(|a| a.name == "general").unwrap();
        assert!(general.tools.is_none());
        assert!(!general.mutating);
    }

    #[test]
    fn custom_agent_file_parses_frontmatter() {
        let ws = std::env::temp_dir().join(format!("nexus-agents-{}", uuid::Uuid::new_v4()));
        let dir = ws.join(".nexus").join("agents");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("reviewer.md"),
            "---\ndescription: Finds regressions in diffs\nmodel: helium\nmode: architect\ntools: [read_file, grep]\nmutating: true\n---\nYou are a meticulous reviewer.\n",
        )
        .unwrap();
        let agent = resolve_agent("reviewer", &ws).expect("custom agent resolves");
        assert_eq!(agent.description, "Finds regressions in diffs");
        assert_eq!(agent.model, Some(GeminiModel::Helium));
        assert_eq!(agent.mode, Some(TaskMode::Architect));
        assert_eq!(agent.tools, Some(vec!["read_file".to_string(), "grep".to_string()]));
        assert!(agent.mutating);
        assert!(agent.prompt.contains("meticulous reviewer"));
        assert!(resolve_agent("nope", &ws).is_none());
        let index = runtime_index(&ws);
        assert!(index.contains("`reviewer`"), "{index}");
        let _ = std::fs::remove_dir_all(&ws);
    }
}
