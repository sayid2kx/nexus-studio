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
        if tool == "run_command" || tool == "manage_process" {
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
        // Write to a sibling temp file, then atomically rename into place —
        // a crash mid-write never leaves a truncated grants file.
        let path = self.grants_file_path();
        let tmp = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
        if std::fs::write(&tmp, payload).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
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
    /// The read→modify→write cycle runs under one mutex with an atomic
    /// file replace, so two concurrent grants never lose each other.
    pub fn grant_always(&self, tool: &str, target: &str) {
        static GRANT_LOCK: once_cell::sync::Lazy<parking_lot::Mutex<()>> =
            once_cell::sync::Lazy::new(|| parking_lot::Mutex::new(()));
        let _guard = GRANT_LOCK.lock();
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
            "manage_process" => {
                let action = str_field(args, "action").trim().to_ascii_lowercase();
                if action != "start" {
                    return None;
                }
                let command = str_field(args, "command").trim().to_string();
                if command.is_empty() {
                    return None;
                }
                Some(PermissionRequest {
                    id: uuid::Uuid::new_v4().to_string(),
                    tool: tool.into(),
                    action: "start background process".into(),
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
    if target == "~"
        && let Some(home) = dirs::home_dir()
    {
        return home.to_string_lossy().into_owned();
    }
    if let Some(rest) = target.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest).to_string_lossy().into_owned();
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

static REDIRECT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(^|[^&>])>{1,2}[ \t]*[^\s&]"#).unwrap());

static QUOTED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"'[^']*'|"[^"]*""#).unwrap());

const DELETER_WORDS: &[&str] = &[
    "rm", "rmdir", "unlink", "shred", "dd", "truncate", "mv", "tee", "mkfs", "mkswap",
];
/// Shells/interpreters that carry live commands inside a quoted payload.
const EVAL_WORDS: &[&str] = &["bash", "sh", "zsh", "fish", "eval", "xargs"];
/// Words that may precede a command word without changing it.
const PREFIX_WORDS: &[&str] = &["sudo", "exec", "command", "env", "nohup", "nice", "time"];
/// git flags that consume the FOLLOWING word as their argument.
const GIT_ARG_FLAGS: &[&str] = &["-C", "-c", "--git-dir", "--work-tree", "--exec-path"];

/// Minimal shell-ish tokenizer for the gate. Splits on unquoted whitespace
/// and control operators (`; & | ( ) ` and newlines) into pipeline segments,
/// honoring single and double quotes (the payload stays one word, quotes
/// stripped). Not a shell validator — it exists to see *through* quoting,
/// and to know which word is the command.
fn shell_segments(cmd: &str) -> Vec<Vec<String>> {
    let mut segments: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut in_sq = false;
    let mut in_dq = false;
    let flush_word = |current: &mut Vec<String>, cur: &mut String, has: &mut bool| {
        if *has {
            current.push(std::mem::take(cur));
            *has = false;
        }
    };
    let flush_segment = |segments: &mut Vec<Vec<String>>, current: &mut Vec<String>| {
        if !current.is_empty() {
            segments.push(std::mem::take(current));
        }
    };
    for c in cmd.chars() {
        match c {
            '\'' if !in_dq => {
                in_sq = !in_sq;
                has = true;
            }
            '"' if !in_sq => {
                in_dq = !in_dq;
                has = true;
            }
            c if !in_sq && !in_dq && matches!(c, ';' | '&' | '|' | '(' | ')' | '`' | '\n') => {
                flush_word(&mut current, &mut cur, &mut has);
                flush_segment(&mut segments, &mut current);
            }
            c if !in_sq && !in_dq && c.is_whitespace() => {
                flush_word(&mut current, &mut cur, &mut has);
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    flush_word(&mut current, &mut cur, &mut has);
    flush_segment(&mut segments, &mut current);
    segments
}

fn word_base_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn is_env_assignment(word: &str) -> bool {
    let Some(eq) = word.find('=') else {
        return false;
    };
    let (name, _) = word.split_at(eq);
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.chars().next().is_some_and(|c| !c.is_ascii_digit())
}

fn is_recursive_flag(arg: &str) -> bool {
    if !arg.starts_with('-') || arg == "--" {
        return false;
    }
    if arg == "-R" || arg == "--recursive" {
        return true;
    }
    if arg.starts_with("--") {
        return false;
    }
    arg[1..].chars().any(|c| c == 'R')
}

/// The command word in a segment: skips leading prefixes (`sudo`, `env`…),
/// env assignments (`FOO=bar`) and flags, honoring git's arg-taking flags.
/// Returns the index of the command word, or None for an empty/prefix-only
/// segment.
fn command_index(words: &[String], argc_aware: bool) -> Option<usize> {
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        let base = word_base_name(w);
        if PREFIX_WORDS.contains(&base) || is_env_assignment(w) {
            i += 1;
            continue;
        }
        if w.starts_with('-') {
            // git's -C/-c consume the next word; other flags are skipped alone.
            if argc_aware && GIT_ARG_FLAGS.contains(&w.as_str()) {
                i += 1;
            }
            i += 1;
            continue;
        }
        return Some(i);
    }
    None
}

fn scan_segment(words: &[String], depth: u8) -> bool {
    let argc_aware = words.iter().any(|w| word_base_name(w) == "git");
    let Some(cmd_idx) = command_index(words, argc_aware) else {
        return false;
    };
    let base = word_base_name(&words[cmd_idx]);
    if DELETER_WORDS.contains(&base) || base.starts_with("mkfs.") {
        return true;
    }
    match base {
        "git" => {
            // Subcommand = the next non-flag, non-arg word.
            let mut i = cmd_idx + 1;
            while i < words.len() {
                let w = &words[i];
                if w.starts_with('-') {
                    i += if GIT_ARG_FLAGS.contains(&w.as_str()) { 2 } else { 1 };
                    continue;
                }
                match w.as_str() {
                    "clean" => return true,
                    "reset" => {
                        return words[i + 1..].iter().any(|a| a.starts_with("--hard"));
                    }
                    _ => return false,
                }
            }
            false
        }
        "find" => words[cmd_idx + 1..].iter().any(|a| a == "-delete"),
        "chmod" | "chown" | "chgrp" => words[cmd_idx + 1..].iter().any(|a| is_recursive_flag(a)),
        "perl" | "sed" => words[cmd_idx + 1..].iter().any(|a| {
            a.starts_with("-i")
                || (a.len() > 2 && !a.starts_with("--") && a.starts_with('-') && a[1..].contains('i'))
        }),
        _ => {
            // Eval-style shells: re-scan each remaining word as a candidate
            // payload (bounded recursion). `bash -c 'rm -rf /x'` lands here —
            // payload redirects count too, same as at top level.
            if EVAL_WORDS.contains(&base) && depth < 2 {
                for payload in &words[cmd_idx + 1..] {
                    if payload.starts_with('-') {
                        continue;
                    }
                    if scan_words(&shell_segments(payload), depth + 1)
                        || has_output_redirect(payload)
                    {
                        return true;
                    }
                }
            }
            false
        }
    }
}

fn scan_words(segments: &[Vec<String>], depth: u8) -> bool {
    segments.iter().any(|words| scan_segment(words, depth))
}

fn has_output_redirect(cmd: &str) -> bool {
    let stripped = QUOTED_RE.replace_all(cmd, r#""""#).into_owned();
    REDIRECT_RE.is_match(&stripped)
}

/// True for commands that can mutate the filesystem (deleters, movers,
/// raw-writers, in-place editors, file-creating redirects). Quote-aware:
/// `bash -c 'rm -rf /x'` is destructive; `echo "rm"` is not.
pub fn is_destructive_command(command: &str) -> bool {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return false;
    }
    if scan_words(&shell_segments(trimmed), 0) {
        return true;
    }
    // `>` / `>>` writing to a file — checked on the quote-stripped text
    // (the quotes themselves hold no live operators).
    has_output_redirect(trimmed)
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
    fn quoted_payloads_of_eval_shells_are_scanned() {
        // The old quote-stripper ran these with zero prompt — all destructive.
        assert!(is_destructive_command("bash -c 'rm -rf /x'"));
        assert!(is_destructive_command("bash -c \"rm -rf /x\""));
        assert!(is_destructive_command("sh -c 'dd if=/dev/zero of=/x'"));
        assert!(is_destructive_command("eval 'mkfs /dev/sda1'"));
        assert!(is_destructive_command("xargs rm -rf /x"));
        assert!(is_destructive_command("bash -c 'git clean -fdx'"));
        // …and these must not be flagged.
        assert!(!is_destructive_command("bash -c 'ls -la'"));
        assert!(is_destructive_command("bash -c 'echo > out.txt'"));
        assert!(!is_destructive_command("bash -c 'grep \"a > b\" f'"));
        assert!(!is_destructive_command("echo 'not a pipe > really'"));
    }

    #[test]
    fn destructive_git_and_friends() {
        assert!(is_destructive_command("git clean -fdx"));
        assert!(is_destructive_command("git reset --hard"));
        assert!(is_destructive_command("git reset --hard=HEAD~1"));
        assert!(is_destructive_command("git -C some/repo clean -fdx"));
        assert!(is_destructive_command("sudo git clean -fd"));
        assert!(is_destructive_command("find . -delete"));
        assert!(is_destructive_command("chmod -R 777 dir"));
        assert!(is_destructive_command("perl -pi -e 's/a/b/' f"));
        // These look destructive but aren't.
        assert!(!is_destructive_command("git commit -m 'clean'"));
        assert!(!is_destructive_command("git commit -m 'reset --hard'"));
        assert!(!is_destructive_command("git log --grep clean"));
        assert!(!is_destructive_command("chmod 644 file"));
        assert!(!is_destructive_command("find . -name '*.rs'"));
        assert!(!is_destructive_command("grep clean src/"));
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
        assert!(
            svc.find_permission_request("manage_process", &json!({"action":"start","command":"npm run dev"}))
                .is_some()
        );
        assert!(
            svc.find_permission_request("manage_process", &json!({"action":"list"}))
                .is_none()
        );
        assert!(
            svc.find_permission_request("manage_process", &json!({"action":"logs","id":"123"}))
                .is_none()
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
