//! Skills discovery — `SKILL.md` bundles (the Claude Code / Codex /
//! OpenCode format) loaded on demand via the `skill` tool.
//!
//! A skill is a directory containing `SKILL.md` with `name` /
//! `description` frontmatter and a markdown body of instructions.
//! Discovery looks in workspace `.nexus/skills/<name>/SKILL.md` first,
//! then user `~/.nexus/skills/<name>/SKILL.md` (workspace wins on name
//! collisions). Only names + one-line descriptions ride the system
//! prompt (progressive disclosure); the body is fetched with the
//! `skill` tool when the model decides it applies.

use std::path::Path;

use crate::services::frontmatter::{fm_get, parse_frontmatter};

/// One discovered skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillDef {
    pub name: String,
    pub description: String,
    pub body: String,
    /// Directory the skill was loaded from (display only).
    pub origin: String,
}

fn skill_roots(workspace: &Path) -> Vec<std::path::PathBuf> {
    let mut roots = vec![workspace.join(".nexus").join("skills")];
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".nexus").join("skills"));
    }
    roots
}

/// Read one `SKILL.md` file into a [`SkillDef`].
fn load_skill_file(dir_name: &str, path: &Path) -> Option<SkillDef> {
    let text = std::fs::read_to_string(path).ok()?;
    let (pairs, body) = parse_frontmatter(&text);
    let name = fm_get(&pairs, "name")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(dir_name)
        .to_string();
    let description = fm_get(&pairs, "description")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| first_body_line(body));
    Some(SkillDef {
        name,
        description,
        body: body.trim().to_string(),
        origin: path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
    })
}

fn first_body_line(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && *l != "---")
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

/// Discover all skills under the workspace and user skill roots.
pub fn discover_skills(workspace: &Path) -> Vec<SkillDef> {
    let mut out: Vec<SkillDef> = Vec::new();
    for root in skill_roots(workspace) {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut dirs: Vec<_> = entries.flatten().collect();
        dirs.sort_by_key(|e| e.file_name());
        for entry in dirs {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let Some(skill) = load_skill_file(&dir_name, &entry.path().join("SKILL.md")) else {
                continue;
            };
            // Workspace roots are visited first, so first-seen wins.
            if !out.iter().any(|s| s.name == skill.name) {
                out.push(skill);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Look up one skill by name (frontmatter name or directory name).
pub fn load_skill(name: &str, workspace: &Path) -> Option<SkillDef> {
    discover_skills(workspace)
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
}

/// Compact system-prompt index (empty string when no skills exist).
pub fn skills_index_prompt(skills: &[SkillDef]) -> String {
    if skills.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "## Available Skills\n\
         Skills are packaged instruction bundles. When a skill clearly matches the task, \
         load its full instructions with the `skill` tool before proceeding.\n",
    );
    for skill in skills {
        out.push_str(&format!("- `{}` — {}\n", skill.name, skill.description));
    }
    out.trim_end().to_string()
}

/// Runtime index for the current workspace (chat injection point).
pub fn runtime_index(workspace: &Path) -> String {
    skills_index_prompt(&discover_skills(workspace))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ws() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-skills-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_skill(ws: &Path, dir: &str, text: &str) {
        let d = ws.join(".nexus").join("skills").join(dir);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("SKILL.md"), text).unwrap();
    }

    #[test]
    fn discovers_frontmatter_and_fallback_names() {
        let ws = temp_ws();
        write_skill(&ws, "reviewer", "---\nname: code-review\ndescription: Review diffs for bugs\n---\n# Review\nDo the thing.\n");
        write_skill(&ws, "plain", "# Plain heading\nBody without frontmatter.\n");
        let skills = discover_skills(&ws);
        assert_eq!(skills.len(), 2, "{skills:?}");
        let review = skills.iter().find(|s| s.name == "code-review").unwrap();
        assert_eq!(review.description, "Review diffs for bugs");
        assert!(review.body.contains("Do the thing."));
        let plain = skills.iter().find(|s| s.name == "plain").unwrap();
        assert!(plain.description.contains("Plain heading"), "{plain:?}");
        assert!(load_skill("CODE-REVIEW", &ws).is_some(), "case-insensitive lookup");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn index_prompt_lists_name_and_description_only() {
        let ws = temp_ws();
        write_skill(&ws, "a", "---\nname: alpha\ndescription: Alpha skill\n---\nSECRET-BODY-MARKER");
        let index = runtime_index(&ws);
        assert!(index.contains("`alpha` — Alpha skill"), "{index}");
        assert!(!index.contains("SECRET-BODY-MARKER"), "body must not ride the prompt: {index}");
        assert_eq!(skills_index_prompt(&[]), "");
        let _ = std::fs::remove_dir_all(&ws);
    }
}
