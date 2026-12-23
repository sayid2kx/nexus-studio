//! Layered studio settings — the configuration backbone shared by the
//! permission profiles, hooks, MCP servers, and formatter behavior.
//!
//! Layers (lowest → highest precedence), mirroring the Claude Code /
//! Codex / OpenCode conventions:
//!
//! 1. user settings: `~/.nexus/settings.json`
//! 2. workspace MCP interop: `<ws>/.mcp.json` (`mcpServers` object, the
//!    Claude Code format — honored so a repo's existing MCP config works)
//! 3. workspace settings: `<ws>/.nexus/settings.json`
//! 4. local settings: `<ws>/.nexus/settings.local.json` (git-ignored by
//!    convention; highest precedence)
//!
//! Merge semantics: scalar fields (`permissionMode`, `formatOnEdit`) are
//! overridden by higher layers; list fields (`toolPermissions`, per-event
//! `hooks`, `mcpServers`) concatenate lowest → highest (MCP servers dedupe
//! by name, later layer wins). A missing or malformed file never fails the
//! studio: that layer simply contributes nothing.
//!
//! ```json
//! {
//!   "permissionMode": "accept-edits",
//!   "formatOnEdit": true,
//!   "toolPermissions": [
//!     { "tool": "run_command", "pattern": "cargo test*", "decision": "allow" },
//!     { "tool": "*", "pattern": "*rm -rf*", "decision": "deny" }
//!   ],
//!   "hooks": {
//!     "preToolUse": [{ "command": ".nexus/hooks/guard.sh", "timeout": 10 }]
//!   },
//!   "mcpServers": [
//!     { "name": "docs", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "."] }
//!   ]
//! }
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::tools::traits::ToolRisk;

// ───────────────────────────── Permission modes ─────────────────────────────

/// Named permission posture, Claude-Code-style. `Default` keeps the
/// interactive Once/Always/No gate; the others short-circuit it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionMode {
    #[default]
    Default,
    /// File writes/edits auto-approve; shell/network still ask.
    AcceptEdits,
    /// Read-only: mutations (writes, shell) are denied outright.
    Plan,
    /// Everything auto-approves (still recorded + hook-checked).
    BypassPermissions,
}

impl PermissionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AcceptEdits => "accept-edits",
            Self::Plan => "plan",
            Self::BypassPermissions => "bypass-permissions",
        }
    }

    /// Tolerant parse: kebab, camelCase, and common aliases.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "default" => Some(Self::Default),
            "accept-edits" | "acceptedits" | "accept-edit" | "auto-edit" => {
                Some(Self::AcceptEdits)
            }
            "plan" | "readonly" | "read-only" => Some(Self::Plan),
            "bypass-permissions" | "bypasspermissions" | "bypass" | "yolo" => {
                Some(Self::BypassPermissions)
            }
            _ => None,
        }
    }
}

// ───────────────────────────── Tool permission rules ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleDecision {
    Allow,
    Ask,
    Deny,
}

impl RuleDecision {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" => Some(Self::Allow),
            "ask" => Some(Self::Ask),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

/// One `toolPermissions` entry. `tool` may be a glob (`*`, `mcp__*`);
/// `pattern` (optional) glob-matches the call's primary target
/// (path / command / url / query).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPermissionRule {
    pub tool: String,
    #[serde(default)]
    pub pattern: Option<String>,
    pub decision: RuleDecision,
}

// ───────────────────────────── Hooks config ─────────────────────────────

/// One shell hook: `command` runs via `sh -c` with a JSON payload on
/// stdin; `timeout` is seconds (default 10, clamped 1..=60).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookDef {
    pub command: String,
    #[serde(default)]
    pub timeout: Option<u64>,
}

impl HookDef {
    pub fn timeout_secs(&self) -> u64 {
        self.timeout.unwrap_or(10).clamp(1, 60)
    }
}

/// Hook lists keyed by lifecycle event (Claude-Code-style names).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HooksConfig {
    pub session_start: Vec<HookDef>,
    pub user_prompt_submit: Vec<HookDef>,
    pub pre_tool_use: Vec<HookDef>,
    pub post_tool_use: Vec<HookDef>,
    pub stop: Vec<HookDef>,
}

// ───────────────────────────── MCP server config ─────────────────────────────

/// One stdio MCP server (Claude's `mcpServers` shape). Remote HTTP/SSE
/// transports are not supported yet — `command` is required.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// `false` keeps the server configured but unconnected.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

// ───────────────────────────── Effective settings ─────────────────────────────

/// Fully merged, ready-to-use settings for one workspace.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub permission_mode: PermissionMode,
    pub tool_permissions: Vec<ToolPermissionRule>,
    pub hooks: HooksConfig,
    pub mcp_servers: Vec<McpServerConfig>,
    pub format_on_edit: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            permission_mode: PermissionMode::Default,
            tool_permissions: Vec::new(),
            hooks: HooksConfig::default(),
            mcp_servers: Vec::new(),
            format_on_edit: true,
        }
    }
}

/// One settings file layer before merging (scalars are `Option` so absence
/// is distinguishable from an explicit value).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SettingsLayer {
    permission_mode: Option<PermissionMode>,
    format_on_edit: Option<bool>,
    tool_permissions: Vec<ToolPermissionRule>,
    hooks: HooksConfig,
    mcp_servers: Vec<McpServerConfig>,
}

/// `~/.nexus/settings.json`.
pub fn user_settings_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".nexus").join("settings.json"))
}

/// `<ws>/.nexus/settings.json`.
pub fn workspace_settings_path(workspace: &Path) -> PathBuf {
    workspace.join(".nexus").join("settings.json")
}

/// `<ws>/.nexus/settings.local.json` (highest precedence; writes land here).
pub fn local_settings_path(workspace: &Path) -> PathBuf {
    workspace.join(".nexus").join("settings.local.json")
}

/// `<ws>/.mcp.json` (Claude Code interop file).
pub fn mcp_json_path(workspace: &Path) -> PathBuf {
    workspace.join(".mcp.json")
}

fn read_layer(path: &Path) -> SettingsLayer {
    let Ok(text) = std::fs::read_to_string(path) else {
        return SettingsLayer::default();
    };
    match serde_json::from_str::<SettingsLayer>(&text) {
        Ok(layer) => layer,
        Err(err) => {
            tracing::warn!(target: "nexus_rs::settings", path = %path.display(), error = %err, "ignoring malformed settings file");
            SettingsLayer::default()
        }
    }
}

/// Parse a Claude-style `.mcp.json` (`{ "mcpServers": { name: {...} } }`)
/// into server configs.
pub fn parse_mcp_json(text: &str) -> Vec<McpServerConfig> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(servers) = value.get("mcpServers").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, cfg) in servers {
        let Some(command) = cfg.get("command").and_then(|v| v.as_str()) else {
            continue;
        };
        let args = cfg
            .get("args")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let env = cfg
            .get("env")
            .and_then(|v| v.as_object())
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let enabled = cfg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        out.push(McpServerConfig {
            name: name.clone(),
            command: command.to_string(),
            args,
            env,
            enabled,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Load the merged effective settings for `workspace`. Reads three small
/// JSON files; intended to be called per tool execution / request build,
/// never on a per-token path.
pub fn load_effective(workspace: &Path) -> Settings {
    let mut layers: Vec<SettingsLayer> = Vec::new();
    if let Some(user) = user_settings_path() {
        layers.push(read_layer(&user));
    }
    // Workspace `.mcp.json` interop sits below workspace settings.
    let mcp_layer = std::fs::read_to_string(mcp_json_path(workspace))
        .map(|t| SettingsLayer {
            mcp_servers: parse_mcp_json(&t),
            ..Default::default()
        })
        .unwrap_or_default();
    layers.push(mcp_layer);
    layers.push(read_layer(&workspace_settings_path(workspace)));
    layers.push(read_layer(&local_settings_path(workspace)));

    let mut out = Settings::default();
    for layer in layers {
        if let Some(mode) = layer.permission_mode {
            out.permission_mode = mode;
        }
        if let Some(fmt) = layer.format_on_edit {
            out.format_on_edit = fmt;
        }
        out.tool_permissions.extend(layer.tool_permissions);
        out.hooks.session_start.extend(layer.hooks.session_start);
        out.hooks.user_prompt_submit.extend(layer.hooks.user_prompt_submit);
        out.hooks.pre_tool_use.extend(layer.hooks.pre_tool_use);
        out.hooks.post_tool_use.extend(layer.hooks.post_tool_use);
        out.hooks.stop.extend(layer.hooks.stop);
        for server in layer.mcp_servers {
            out.mcp_servers.retain(|s| s.name != server.name);
            out.mcp_servers.push(server);
        }
    }
    out
}

/// Persist scalar overrides (`permissionMode`, `formatOnEdit`) into the
/// local (highest-precedence) layer, preserving other keys already there.
pub fn write_local_overrides(workspace: &Path, permission_mode: Option<PermissionMode>, format_on_edit: Option<bool>) -> std::io::Result<()> {
    let path = local_settings_path(workspace);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut value: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(mode) = permission_mode {
        value["permissionMode"] = serde_json::json!(mode.as_str());
    }
    if let Some(fmt) = format_on_edit {
        value["formatOnEdit"] = serde_json::json!(fmt);
    }
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into());
    std::fs::write(&path, text)
}

// ───────────────────────────── Policy evaluation ─────────────────────────────

/// Outcome of permission-policy evaluation for one tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    /// Proceed without prompting.
    Allow,
    /// Fall through to the interactive gate (existing behavior).
    Ask,
    /// Block with this reason fed back to the model.
    Deny(String),
}

/// Primary target string of a tool call, for `pattern` matching:
/// path-ish args first, then command/url/query.
/// `pattern` args (edit_file), `old_text`, etc. are intentionally not used.
pub fn target_for(tool: &str, args: &serde_json::Value) -> String {
    let _ = tool;
    for key in ["command", "path", "url", "query", "pattern", "file", "target"] {
        if let Some(s) = args.get(key).and_then(|v| v.as_str())
            && !s.is_empty()
        {
            return s.to_string();
        }
    }
    String::new()
}

/// Glob match supporting `*` (any run) and `?` (single char).
/// Case-sensitive; linear two-pointer with backtracking.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = pi;
            mark = ti;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Evaluate rules then mode for one call. First matching rule wins;
/// rules are expected deny-first by convention (documented in FEATURES).
pub fn evaluate(
    settings: &Settings,
    tool: &str,
    args: &serde_json::Value,
    risk: ToolRisk,
) -> PolicyDecision {
    let target = target_for(tool, args);
    for rule in &settings.tool_permissions {
        if !glob_match(&rule.tool, tool) {
            continue;
        }
        if let Some(pattern) = &rule.pattern
            && !glob_match(pattern, &target)
        {
            continue;
        }
        return match rule.decision {
            RuleDecision::Allow => PolicyDecision::Allow,
            RuleDecision::Ask => PolicyDecision::Ask,
            RuleDecision::Deny => PolicyDecision::Deny(format!(
                "Blocked by studio permission policy: rule denies `{tool}`{} (settings toolPermissions).",
                if target.is_empty() {
                    String::new()
                } else {
                    format!(" matching {target:?}")
                }
            )),
        };
    }
    match settings.permission_mode {
        PermissionMode::Default => PolicyDecision::Ask,
        PermissionMode::BypassPermissions => PolicyDecision::Allow,
        PermissionMode::AcceptEdits => {
            if risk == ToolRisk::Write {
                PolicyDecision::Allow
            } else {
                PolicyDecision::Ask
            }
        }
        PermissionMode::Plan => {
            if risk.is_mutating() {
                PolicyDecision::Deny(format!(
                    "Blocked in plan permission mode: `{tool}` mutates state. \
                     Plan mode is read-only — switch permission mode to make changes."
                ))
            } else {
                PolicyDecision::Ask
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn permission_mode_parses_aliases() {
        assert_eq!(PermissionMode::parse("accept-edits"), Some(PermissionMode::AcceptEdits));
        assert_eq!(PermissionMode::parse("acceptEdits"), Some(PermissionMode::AcceptEdits));
        assert_eq!(PermissionMode::parse("plan"), Some(PermissionMode::Plan));
        assert_eq!(PermissionMode::parse("bypass-permissions"), Some(PermissionMode::BypassPermissions));
        assert_eq!(PermissionMode::parse("yolo"), Some(PermissionMode::BypassPermissions));
        assert_eq!(PermissionMode::parse("nonsense"), None);
        assert_eq!(PermissionMode::BypassPermissions.as_str(), "bypass-permissions");
    }

    #[test]
    fn glob_match_handles_star_and_question() {
        assert!(glob_match("cargo test*", "cargo test --lib"));
        assert!(glob_match("*rm -rf*", "sudo rm -rf /tmp/x"));
        assert!(glob_match("mcp__*", "mcp__docs__search"));
        assert!(glob_match("src/*.rs", "src/main.rs"));
        assert!(glob_match("?", "a"));
        assert!(!glob_match("cargo test*", "cargo build"));
        assert!(!glob_match("src/*.rs", "src/main.rs.bak"));
        assert!(glob_match("*", "") || glob_match("*", "anything"));
        assert!(glob_match("exact", "exact"));
        assert!(!glob_match("exact", "exactly"));
    }

    #[test]
    fn target_picks_command_then_path() {
        assert_eq!(
            target_for("run_command", &json!({"command": "cargo test"})),
            "cargo test"
        );
        assert_eq!(
            target_for("read_file", &json!({"path": "src/lib.rs"})),
            "src/lib.rs"
        );
        assert_eq!(target_for("todo_write", &json!({})), "");
    }

    #[test]
    fn evaluate_rules_first_match_then_mode() {
        let mut settings = Settings::default();
        settings.tool_permissions = vec![
            ToolPermissionRule {
                tool: "run_command".into(),
                pattern: Some("cargo test*".into()),
                decision: RuleDecision::Allow,
            },
            ToolPermissionRule {
                tool: "*".into(),
                pattern: Some("*rm -rf*".into()),
                decision: RuleDecision::Deny,
            },
        ];
        assert_eq!(
            evaluate(&settings, "run_command", &json!({"command": "cargo test --lib"}), ToolRisk::Exec),
            PolicyDecision::Allow
        );
        match evaluate(&settings, "run_command", &json!({"command": "rm -rf /tmp/x"}), ToolRisk::Exec) {
            PolicyDecision::Deny(reason) => assert!(reason.contains("permission policy"), "{reason}"),
            other => panic!("expected deny, got {other:?}"),
        }
        // No rule matches → mode decides.
        settings.permission_mode = PermissionMode::AcceptEdits;
        assert_eq!(
            evaluate(&settings, "write_file", &json!({"path": "a.txt"}), ToolRisk::Write),
            PolicyDecision::Allow
        );
        assert_eq!(
            evaluate(&settings, "run_command", &json!({"command": "ls"}), ToolRisk::Exec),
            PolicyDecision::Ask
        );
        settings.permission_mode = PermissionMode::Plan;
        match evaluate(&settings, "edit_file", &json!({"path": "a.txt"}), ToolRisk::Write) {
            PolicyDecision::Deny(reason) => assert!(reason.contains("plan permission mode"), "{reason}"),
            other => panic!("expected plan deny, got {other:?}"),
        }
        assert_eq!(
            evaluate(&settings, "read_file", &json!({"path": "a.txt"}), ToolRisk::Read),
            PolicyDecision::Ask
        );
    }

    #[test]
    fn layered_loading_merges_and_local_wins() {
        let home = std::env::temp_dir().join(format!("nexus-settings-home-{}", uuid::Uuid::new_v4()));
        let ws = std::env::temp_dir().join(format!("nexus-settings-ws-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(home.join(".nexus")).unwrap();
        std::fs::create_dir_all(ws.join(".nexus")).unwrap();
        std::fs::write(
            home.join(".nexus/settings.json"),
            r#"{ "permissionMode": "plan", "formatOnEdit": false,
                 "mcpServers": [{ "name": "docs", "command": "old" }] }"#,
        )
        .unwrap();
        std::fs::write(
            ws.join(".mcp.json"),
            r#"{ "mcpServers": { "fs": { "command": "npx", "args": ["-y", "srv"], "env": { "ROOT": "." } } } }"#,
        )
        .unwrap();
        std::fs::write(
            ws.join(".nexus/settings.json"),
            r#"{ "toolPermissions": [{ "tool": "read_file", "decision": "allow" }] }"#,
        )
        .unwrap();
        std::fs::write(
            ws.join(".nexus/settings.local.json"),
            r#"{ "permissionMode": "bypass-permissions",
                 "mcpServers": [{ "name": "docs", "command": "new" }] }"#,
        )
        .unwrap();

        crate::services::test_support::with_home(&home, || {
            let eff = load_effective(&ws);
            assert_eq!(eff.permission_mode, PermissionMode::BypassPermissions);
            assert!(!eff.format_on_edit, "user layer scalar survives");
            assert_eq!(eff.tool_permissions.len(), 1);
            // docs deduped to the local-layer definition; fs from .mcp.json.
            assert_eq!(eff.mcp_servers.len(), 2, "{:?}", eff.mcp_servers);
            let docs = eff.mcp_servers.iter().find(|s| s.name == "docs").unwrap();
            assert_eq!(docs.command, "new");
            let fs = eff.mcp_servers.iter().find(|s| s.name == "fs").unwrap();
            assert_eq!(fs.args, ["-y", "srv"]);
            assert_eq!(fs.env.get("ROOT").map(String::as_str), Some("."));
        });
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn malformed_layer_is_ignored_not_fatal() {
        let ws = std::env::temp_dir().join(format!("nexus-settings-bad-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(ws.join(".nexus")).unwrap();
        std::fs::write(ws.join(".nexus/settings.json"), "{not json").unwrap();
        let eff = load_effective(&ws);
        assert_eq!(eff.permission_mode, PermissionMode::Default);
        assert!(eff.format_on_edit);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn local_overrides_round_trip() {
        let ws = std::env::temp_dir().join(format!("nexus-settings-write-{}", uuid::Uuid::new_v4()));
        write_local_overrides(&ws, Some(PermissionMode::AcceptEdits), Some(false)).unwrap();
        let eff = load_effective(&ws);
        assert_eq!(eff.permission_mode, PermissionMode::AcceptEdits);
        assert!(!eff.format_on_edit);
        let _ = std::fs::remove_dir_all(&ws);
    }
}
