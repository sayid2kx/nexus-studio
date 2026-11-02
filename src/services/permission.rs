//! Tool permission service (port of `services/permission-service.ts`).
//!
//! Gates mutating tool calls (write_file, edit_file, destructive run_command)
//! behind three decisions: `once` / `always` / `no`. File targets are keyed by
//! resolved absolute path; command targets by the exact trimmed command.
//! Grants persist in `~/.nexus-cli/permissions.json`.

use crate::types::PermissionRequest;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use regex::Regex;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

// ─── Grant storage ─────────────────────────────

#[derive(serde::Serialize, serde::Deserialize)]
struct GrantFile {
    grants: Vec<String>,
}

/// In-memory session grants (same behavior as persisted ones).
pub struct PermissionService {
    grants: Mutex<BTreeSet<String>>,
    /// Persisted-grant mirror with an mtime guard: the grants JSON is re-read
    /// only when the file's mtime changed (external edit / another instance).
    /// A gated tool call formerly did a `read_to_string` + JSON parse on every
    /// check — now it's one `metadata` stat on the hot path.
    persisted: Mutex<GrantMirror>,
}

#[derive(Default)]
struct GrantMirror {
    seen_mtime: Option<std::time::SystemTime>,
    keys: BTreeSet<String>,
}

impl Default for PermissionService {
    fn default() -> Self {
        Self::new()
    }
}

impl PermissionService {
    pub fn new() -> Self {
        Self {
            grants: Mutex::new(BTreeSet::new()),
            persisted: Mutex::new(GrantMirror::default()),
        }
    }

    pub fn grants_file_path(&self) -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".nexus-cli")
            .join("permissions.json")
    }

    /// Grant key: files collapse write/edit into one path-level grant.
    pub fn key_for(&self, tool: &str, target: &str) -> String {
        if tool == "run_command" {
            format!("cmd::{}", target.trim())
        } else {
            let resolved = resolve_target(target);
            format!("path::{}", resolved)
        }
    }

    fn read_grant_file(&self) -> Vec<String> {
        match std::fs::read_to_string(self.grants_file_path()) {
            Ok(text) => serde_json::from_str::<GrantFile>(&text)
                .map(|g| g.grants)
                .unwrap_or_default(), // corrupt/unreadable → behave as empty
            Err(_) => Vec::new(),
        }
    }

    /// Persisted grants through the mtime-guarded mirror: one `stat` when the
    /// mirror is fresh, full re-read only when the file changed on disk.
    fn cached_persistent_grants(&self) -> BTreeSet<String> {
        let mtime = std::fs::metadata(self.grants_file_path())
            .ok()
            .and_then(|m| m.modified().ok());
        let mut mirror = self.persisted.lock();
        if mirror.seen_mtime != mtime {
            mirror.keys = self.read_grant_file().into_iter().collect();
            mirror.seen_mtime = mtime;
        }
        mirror.keys.clone()
    }

    fn write_grant_file(&self, keys: &[String]) {
        if let Some(parent) = self.grants_file_path().parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = serde_json::to_string_pretty(&GrantFile {
            grants: keys.to_vec(),
        })
        .unwrap_or_default();
        let _ = std::fs::write(self.grants_file_path(), payload); // best-effort
        // Keep the mirror consistent with the bytes we just wrote (the mtime
        // we record must reflect the file, so re-stat is skipped next call).
        let mtime = std::fs::metadata(self.grants_file_path())
            .ok()
            .and_then(|m| m.modified().ok());
        let mut mirror = self.persisted.lock();
        mirror.keys = keys.iter().cloned().collect();
        mirror.seen_mtime = mtime;
    }

    /// True when the target already has an "Always" grant (session or persisted).
    pub fn has_grant(&self, tool: &str, target: &str) -> bool {
        let key = self.key_for(tool, target);
        if self.grants.lock().contains(&key) {
            return true;
        }
        self.cached_persistent_grants().contains(&key)
    }

    /// Record an "Always" grant for the target (session + persisted).
    pub fn grant_always(&self, tool: &str, target: &str) {
        let key = self.key_for(tool, target);
        self.grants.lock().insert(key.clone());
        let mut persisted = self.read_grant_file();
        if !persisted.contains(&key) {
            persisted.push(key);
            self.write_grant_file(&persisted);
        }
    }

    /// Clear only in-memory session grants (never the persisted file).
    pub fn reset_session_grants(&self) {
        self.grants.lock().clear();
    }

    /// List every persisted "Always" grant key.
    pub fn list_persistent_grants(&self) -> Vec<String> {
        self.cached_persistent_grants().into_iter().collect()
    }

    /// Remove a single persisted grant key.
    pub fn revoke_grant(&self, tool: &str, target: &str) -> bool {
        let key = self.key_for(tool, target);
        self.grants.lock().remove(&key);
        let persisted: Vec<String> = self.cached_persistent_grants().into_iter().collect();
        let next: Vec<String> = persisted.iter().filter(|k| **k != key).cloned().collect();
        if next.len() != persisted.len() {
            self.write_grant_file(&next);
            return true;
        }
        false
    }

    /// Build the permission request for a tool call, or None when ungated:
    /// write/edit → always; run_command → only for destructive commands.
    pub fn find_permission_request(
        &self,
        tool: &str,
        args: &serde_json::Value,
    ) -> Option<PermissionRequest> {
        match tool {
            "write_file" => {
                let target = resolve_target(&str_field(args, "path"));
                Some(PermissionRequest {
                    id: uuid::Uuid::new_v4().to_string(),
                    tool: tool.into(),
                    action: "write file".into(),
                    target,
                    preview: make_preview(&str_field(args, "content")),
                })
            }
            "edit_file" => {
                let target = resolve_target(&str_field(args, "path"));
                Some(PermissionRequest {
                    id: uuid::Uuid::new_v4().to_string(),
                    tool: tool.into(),
                    action: "edit file".into(),
                    target,
                    preview: make_preview(&str_field(args, "old_text")),
                })
            }
            "run_command" => {
                let command = str_field(args, "command").trim().to_string();
                if command.is_empty() || !is_destructive_command(&command) {
                    return None;
                }
                Some(PermissionRequest {
                    id: uuid::Uuid::new_v4().to_string(),
                    tool: tool.into(),
                    action: "run command".into(),
                    target: command,
                    preview: None,
                })
            }
            _ => None,
        }
    }
}

/// Resolve file `~`, relative and absolute targets (mirrors path.resolve +
/// normcase: expands `~`, absolutizes against cwd, keeps real case).
fn resolve_target(target: &str) -> String {
    let p = Path::new(target);
    if target == "~" {
        if let Some(home) = dirs::home_dir() {
            return home.to_string_lossy().into_owned();
        }
    }
    if let Some(rest) = target.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest).to_string_lossy().into_owned();
        }
    }
    if p.is_absolute() {
        return norm(p);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    norm(&cwd.join(p))
}

fn norm(p: &Path) -> String {
    clean(p).to_string_lossy().into_owned()
}

/// Lexical normalize dropping `.` and resolving `..` without touching symlinks.
fn clean(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let root_abs = p.is_absolute();
    for comp in p.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() && !root_abs {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

fn str_field(args: &serde_json::Value, key: &str) -> String {
    args.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

// ─── Destructive shell command detection ───────

static DELETERS_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(^|[\s;&|(`])(sudo\s+)?(rm|rmdir|unlink|shred|dd|mkfs|truncate|mv|tee)\b"#)
        .unwrap()
});
static SED_INPLACE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"\bsed\b[^;&|]*\s-i(\w+)?\b"#).unwrap());
// `>` or `>>` writing to a file: the following (post-space) char must not be
// `&` — that covers the harmless `2>&1` fd-duplication idiom.
static REDIRECT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(^|[^&>])>{1,2}[ \t]*[^\s&]"#).unwrap());

static QUOTED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"'[^']*'|"[^"]*""#).unwrap());

/// True only for commands that can mutate the filesystem (deleters, movers,
/// raw-writers, in-place editors, file-creating redirects).
pub fn is_destructive_command(command: &str) -> bool {
    let mut cmd = command.trim().to_string();
    if cmd.is_empty() {
        return false;
    }
    // Quoted segments cannot contain live operators — strip them so that
    // `grep "rm" f.txt` / `echo "use > in string"` are not flagged.
    cmd = QUOTED_RE.replace_all(&cmd, r#""""#).into_owned();
    if DELETERS_RE.is_match(&cmd) {
        return true;
    }
    if SED_INPLACE_RE.is_match(&cmd) {
        return true;
    }
    REDIRECT_RE.is_match(&cmd)
}

// ─── Preview builder ───────────────────────────

/// Build a preview string (max 4 lines, each max 80 chars).
fn make_preview(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let clipped: Vec<String> = text
        .split('\n')
        .take(4)
        .map(|l| {
            let chars: Vec<char> = l.chars().collect();
            if chars.len() > 80 {
                format!("{}…", chars[..77].iter().collect::<String>())
            } else {
                l.to_string()
            }
        })
        .collect();
    let joined = clipped.join("\n");
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

// ─────────────────────────────────────────────
// Tests (ported from permission-service.test.ts where pure)
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn undestructive_everyday_reads() {
        assert!(!is_destructive_command("ls -la"));
        assert!(!is_destructive_command("git status"));
        assert!(!is_destructive_command("cargo test"));
        assert!(!is_destructive_command("grep \"rm\" file.txt"));
        assert!(!is_destructive_command("echo \"use > in string\""));
        assert!(!is_destructive_command("npm test 2>&1 | tail -20"));
    }

    #[test]
    fn destructive_mutators() {
        assert!(is_destructive_command("rm file.txt"));
        assert!(is_destructive_command("sudo rm -rf /x"));
        assert!(is_destructive_command("dd if=/dev/zero of=x"));
        assert!(is_destructive_command("sed -i 's/a/b/' f.txt"));
        assert!(is_destructive_command("echo hi > out.txt"));
        assert!(is_destructive_command("echo hi >> out.txt"));
        assert!(is_destructive_command("mv a b"));
    }

    #[test]
    fn find_permission_request_gate_map() {
        let svc = PermissionService::new();
        assert!(
            svc.find_permission_request("read_file", &json!({}))
                .is_none()
        );
        assert!(svc.find_permission_request("grep", &json!({})).is_none());
        assert!(
            svc.find_permission_request("write_file", &json!({"path":"a.txt","content":"hi"}))
                .is_some()
        );
        assert!(
            svc.find_permission_request(
                "edit_file",
                &json!({"path":"a.txt","old_text":"x","new_text":"y"})
            )
            .is_some()
        );
        assert!(
            svc.find_permission_request("run_command", &json!({"command":"ls"}))
                .is_none()
        );
        assert!(
            svc.find_permission_request("run_command", &json!({"command":"rm -rf build"}))
                .is_some()
        );
    }

    #[test]
    fn key_scoping() {
        let svc = PermissionService::new();
        assert!(
            svc.key_for("run_command", " npm test ")
                .starts_with("cmd::npm test")
        );
        assert!(svc.key_for("write_file", "src/a.rs").starts_with("path::"));
    }
}
