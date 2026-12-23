//! User-defined slash commands — markdown templates in
//! `.nexus/commands/<name>.md` (workspace) or `~/.nexus/commands/<name>.md`
//! (user), the format Claude Code / OpenCode use for custom commands.
//!
//! Frontmatter: `description`, `argument-hint`, `model`, `mode`.
//! The body is a prompt template; `$ARGUMENTS` expands to everything
//! after the command name, `$1`..`$9` to whitespace-split tokens
//! (missing tokens expand to empty), and `$$` is a literal `$`.
//! Built-in slash commands always win on name collisions — custom
//! commands are consulted only when the static ladder says "unknown".

use std::path::Path;

use crate::services::frontmatter::{fm_get, parse_frontmatter};
use crate::types::{GeminiModel, TaskMode};

/// One discovered custom command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomCommand {
    pub name: String,
    pub description: String,
    pub argument_hint: String,
    pub body: String,
    pub model: Option<GeminiModel>,
    pub mode: Option<TaskMode>,
}

fn command_roots(workspace: &Path) -> Vec<std::path::PathBuf> {
    let mut roots = vec![workspace.join(".nexus").join("commands")];
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".nexus").join("commands"));
    }
    roots
}

fn load_command_file(path: &Path) -> Option<CustomCommand> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let text = std::fs::read_to_string(path).ok()?;
    let (pairs, body) = parse_frontmatter(&text);
    let description = fm_get(&pairs, "description")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| stem.clone());
    Some(CustomCommand {
        name: stem,
        description,
        argument_hint: fm_get(&pairs, "argument-hint")
            .unwrap_or("")
            .trim()
            .to_string(),
        body: body.trim().to_string(),
        model: fm_get(&pairs, "model").and_then(GeminiModel::parse),
        mode: fm_get(&pairs, "mode").and_then(TaskMode::parse),
    })
}

/// Discover custom commands (workspace roots first; deduped by name).
pub fn discover_custom_commands(workspace: &Path) -> Vec<CustomCommand> {
    let mut out: Vec<CustomCommand> = Vec::new();
    for root in command_roots(workspace) {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        files.sort();
        for path in files {
            let Some(cmd) = load_command_file(&path) else { continue };
            if !out.iter().any(|c| c.name.eq_ignore_ascii_case(&cmd.name)) {
                out.push(cmd);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Expand a command template with the invocation arguments.
pub fn expand(template: &str, args: &str) -> String {
    let tokens: Vec<&str> = args.split_whitespace().collect();
    let mut out = String::with_capacity(template.len() + args.len());
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next == '$' {
                out.push('$');
                i += 2;
                continue;
            }
            if next.is_ascii_digit() && next != '0' {
                let idx = (next as usize) - ('1' as usize);
                if let Some(token) = tokens.get(idx) {
                    out.push_str(token);
                }
                i += 2;
                continue;
            }
            const KEY: &[char] = &['$', 'A', 'R', 'G', 'U', 'M', 'E', 'N', 'T', 'S'];
            if i + KEY.len() <= chars.len() && chars[i..i + KEY.len()] == *KEY {
                out.push_str(args);
                i += KEY.len();
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Resolve a submitted `/name args…` against custom commands.
/// Returns `(expanded_prompt, model_override, mode_override)` when a
/// custom command matches `name` (case-insensitive).
pub fn resolve(
    name: &str,
    submitted: &str,
    workspace: &Path,
) -> Option<(String, Option<GeminiModel>, Option<TaskMode>)> {
    let cmd = discover_custom_commands(workspace)
        .into_iter()
        .find(|c| c.name.eq_ignore_ascii_case(name))?;
    let args = submitted
        .trim()
        .strip_prefix('/')
        .and_then(|s| s.split_once(char::is_whitespace))
        .map(|(_, rest)| rest.trim())
        .unwrap_or("");
    Some((expand(&cmd.body, args), cmd.model, cmd.mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_substitutes_arguments_and_positionals() {
        assert_eq!(
            expand("Review $1 for $2: $ARGUMENTS", "src/lib.rs bugs please"),
            "Review src/lib.rs for bugs: src/lib.rs bugs please"
        );
        assert_eq!(expand("cost $$5 for $9", "x"), "cost $5 for ");
        assert_eq!(expand("no placeholders", "ignored"), "no placeholders");
        assert_eq!(expand("$ARGUMENTS!", ""), "!");
    }

    #[test]
    fn discover_and_resolve_with_frontmatter_overrides() {
        let ws = std::env::temp_dir().join(format!("nexus-cmds-{}", uuid::Uuid::new_v4()));
        let dir = ws.join(".nexus").join("commands");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("review-deep.md"),
            "---\ndescription: Deep review\nargument-hint: \"<focus>\"\nmodel: helium\nmode: architect\n---\nReview $ARGUMENTS carefully.\n",
        )
        .unwrap();
        let cmds = discover_custom_commands(&ws);
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].argument_hint, "<focus>");

        let (expanded, model, mode) = resolve("review-deep", "/review-deep auth flow", &ws).unwrap();
        assert_eq!(expanded, "Review auth flow carefully.");
        assert_eq!(model, Some(GeminiModel::Helium));
        assert_eq!(mode, Some(TaskMode::Architect));
        assert!(resolve("missing", "/missing x", &ws).is_none());
        let _ = std::fs::remove_dir_all(&ws);
    }
}
