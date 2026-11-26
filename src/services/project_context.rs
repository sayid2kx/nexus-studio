//! Project memory — auto-loaded instruction files (SOTA agent-CLI feature).
//!
//! Every serious coding-agent CLI ships project memory: Claude Code loads
//! `CLAUDE.md`, Gemini CLI loads `GEMINI.md`, OpenCode loads `AGENTS.md`.
//! Nexus loads a **`NEXUS.md`** project file (with well-known fallbacks)
//! into every turn's system prompt so project conventions, build commands
//! and architecture survive across sessions without manual re-explaining.
//!
//! Resolution order (first hit wins):
//! 1. `NEXUS.md` in the workspace, then upward through parent directories
//!    (monorepo support — nearest file wins),
//! 2. fallback names `AGENTS.md` / `CLAUDE.md` / `GEMINI.md` (same walk),
//! 3. global user memory `~/.nexus-cli/NEXUS.md`.
//!
//! Loaded content is cached per workspace behind a `RwLock` (TTL
//! [`CACHE_TTL`]) and invalidated explicitly after the model writes
//! `NEXUS.md` (e.g. via `/init`).

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Canonical project memory file name.
pub const CONTEXT_FILE_NAME: &str = "NEXUS.md";
/// Well-known memory files from other agent CLIs (kept as fallbacks so a
/// repo already documenting itself for one assistant works with Nexus too).
pub const FALLBACK_FILES: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "GEMINI.md"];
/// Global memory file (user-level, applies to every workspace).
pub const GLOBAL_MEMORY_PATH: &str = ".nexus-cli/NEXUS.md";
/// Hard cap on injected context chars (protects the prompt budget).
pub const MAX_CONTEXT_CHARS: usize = 16_000;
/// Cache lifetime for a resolved memory file.
pub const CACHE_TTL: Duration = Duration::from_secs(60);
/// How many directory levels upward the discovery walk may go.
const MAX_WALK_UP: u32 = 6;

/// A loaded project-memory file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectContext {
    /// Absolute path of the file that was loaded.
    pub path: PathBuf,
    /// File name (`NEXUS.md`, `AGENTS.md`, …).
    pub file_name: String,
    /// Content capped at [`MAX_CONTEXT_CHARS`].
    pub content: String,
    /// Original byte size on disk.
    pub bytes: u64,
    /// True when the content was cut by [`MAX_CONTEXT_CHARS`].
    pub truncated: bool,
    /// Whether this is the global (`~/.nexus-cli/NEXUS.md`) memory.
    pub is_global: bool,
}

impl ProjectContext {
    /// Human byte size for the `/memory` listing (`2.4 KB`).
    pub fn formatted_size(&self) -> String {
        format_bytes(self.bytes)
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

// ─────────────────────────────────────────────
// Discovery
// ─────────────────────────────────────────────

/// Walk from `start` upward (≤ [`MAX_WALK_UP`] levels) and return the first
/// existing file whose name matches `candidates` (in order).
fn walk_up_find(start: &Path, candidates: &[&str]) -> Option<PathBuf> {
    let mut dir = Some(start.to_path_buf());
    let mut level = 0u32;
    while let Some(d) = dir {
        for name in candidates {
            let p = d.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        level += 1;
        if level >= MAX_WALK_UP {
            break;
        }
        dir = d.parent().map(|p| p.to_path_buf());
    }
    None
}

/// Candidate name list for one directory: the canonical name first, then
/// the well-known fallbacks.
fn candidate_names() -> Vec<&'static str> {
    let mut v = Vec::with_capacity(1 + FALLBACK_FILES.len());
    v.push(CONTEXT_FILE_NAME);
    v.extend(FALLBACK_FILES);
    v
}

/// Resolve the memory file for a workspace without reading it:
/// `NEXUS.md`/fallbacks near the workspace (walk-up), else the global file.
pub fn discover(cwd: &Path) -> Option<PathBuf> {
    if let Some(p) = walk_up_find(cwd, &candidate_names()) {
        return Some(p);
    }
    global_memory_path().filter(|p| p.is_file())
}

/// `~/.nexus-cli/NEXUS.md` — user-level memory shared by every workspace.
pub fn global_memory_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(GLOBAL_MEMORY_PATH))
}

// ─────────────────────────────────────────────
// Cached loader
// ─────────────────────────────────────────────

struct CacheSlot {
    loaded_at: Instant,
    value: Option<Arc<ProjectContext>>,
}

static CACHE: Lazy<RwLock<HashMap<PathBuf, CacheSlot>>> = Lazy::new(|| RwLock::new(HashMap::new()));

/// Load (and cache) the project memory for `cwd`. Returns `None` when no
/// memory file exists anywhere in the resolution chain.
pub fn load(cwd: &Path) -> Option<Arc<ProjectContext>> {
    {
        let cache = CACHE.read();
        if let Some(slot) = cache.get(cwd)
            && slot.loaded_at.elapsed() < CACHE_TTL
        {
            return slot.value.clone();
        }
    }

    let value = read_discovered(cwd).map(Arc::new);
    let mut cache = CACHE.write();
    // Bound the cache — evict the oldest entry past the cap.
    const CACHE_MAX: usize = 32;
    if cache.len() >= CACHE_MAX && !cache.contains_key(cwd)
        && let Some(oldest) = cache.iter().min_by_key(|(_, v)| v.loaded_at).map(|(k, _)| k.clone())
    {
        cache.remove(&oldest);
    }
    cache.insert(
        cwd.to_path_buf(),
        CacheSlot {
            loaded_at: Instant::now(),
            value: value.clone(),
        },
    );
    value
}

fn read_discovered(cwd: &Path) -> Option<ProjectContext> {
    let path = discover(cwd)?;
    let meta = std::fs::metadata(&path).ok()?;
    let bytes = meta.len();
    let raw = std::fs::read_to_string(&path).ok()?;
    let (content, truncated) = truncate_chars(&raw, MAX_CONTEXT_CHARS);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let is_global = global_memory_path().is_some_and(|g| g == path);
    Some(ProjectContext {
        path,
        file_name,
        content,
        bytes,
        truncated,
        is_global,
    })
}

/// Char-wise truncation (`chars().take(cap)`) that never splits a codepoint.
fn truncate_chars(s: &str, cap: usize) -> (String, bool) {
    if s.chars().count() <= cap {
        return (s.to_string(), false);
    }
    (s.chars().take(cap).collect(), true)
}

/// Drop the cached memory for one workspace (e.g. after `/init` writes it).
pub fn invalidate(cwd: &Path) {
    CACHE.write().remove(cwd);
}

/// Drop every cached workspace (tests, cwd switches).
pub fn invalidate_all() {
    CACHE.write().clear();
}

// ─────────────────────────────────────────────
// Prompt integration
// ─────────────────────────────────────────────

/// System-prompt section appended after the mode's base prompt when a
/// memory file is loaded. Wrapped in an explicit fenced block so the model
/// treats it as project ground truth, not user chatter.
pub fn system_prompt_section(ctx: &ProjectContext) -> String {
    let mut out = String::with_capacity(ctx.content.len() + 420);
    out.push_str("---\n# Project Memory (auto-loaded from ");
    out.push_str(&ctx.path.display().to_string());
    out.push_str(")\n");
    out.push_str(&ctx.content);
    if ctx.truncated {
        out.push_str("\n... [project memory truncated]");
    }
    out.push_str("\n---\nTreat the project memory above as authoritative context about this repository (conventions, architecture, and build/test commands for verifying code edits or when asked to test). Because it may be truncated or older than recent commits, when asked about the project, its architecture, current state, or recent activity, read key files (`README.md`, `Cargo.toml`/`package.json`), check `file_tree`, and run `git log --oneline -15` first—never run test suites for an overview or read-only review.");
    out
}

/// The `/init` model prompt: analyze the repo and write `NEXUS.md`.
/// The model explores with its existing tools (`list_directory`,
/// `read_file`, `glob`) and creates the file with `write_file`.
pub fn init_prompt(cwd: &Path) -> String {
    let cwd = cwd.display();
    format!(
        "Initialize project memory for this repository ({cwd}).\n\n\
         1. Explore the repository: read the manifest (package.json / Cargo.toml / pyproject.toml / go.mod / etc.), README, config files, and list the source tree to understand structure.\n\
         2. Create `{CONTEXT_FILE_NAME}` in the repository root with EXACTLY these sections:\n\
         - **# Project Overview** — what this project is, 2-3 sentences\n\
         - **## Build & Test Commands** — exact commands to build, test, lint, run (copy them verbatim from manifests/CI config)\n\
         - **## Architecture** — directory map with one line per major module\n\
         - **## Conventions** — style, naming, error-handling rules a contributor must follow\n\
         - **## Gotchas** — non-obvious pitfalls, generated code, things not to touch\n\n\
         Rules: keep it under 80 lines; only include facts you verified from the repo; commands must be copy-pasteable. Create the file with write_file, then reply with a one-paragraph summary of what you wrote."
    )
}

/// System message body for `/memory` (loaded memory + stats).
pub fn memory_report(ctx: Option<&ProjectContext>) -> String {
    match ctx {
        Some(c) => format!(
            "### 🧠 Project Memory\n\
             - **File:** `{}` ({}{})\n\
             - **Size:** {}{}\n\n\
             Preview:\n```\n{}\n```\n\
             Edit the file directly to update project memory — changes are picked up within {}s. Run `/init` to regenerate it.",
            c.path.display(),
            c.file_name,
            if c.is_global { ", global memory" } else { "" },
            c.formatted_size(),
            if c.truncated {
                " (truncated in prompt)"
            } else {
                ""
            },
            c.content.lines().take(12).collect::<Vec<_>>().join("\n"),
            CACHE_TTL.as_secs(),
        ),
        None => format!(
            "### 🧠 Project Memory\nNo project memory found (looked for `{CONTEXT_FILE_NAME}`, {} in this directory and its parents, plus `{GLOBAL_MEMORY_PATH}`).\n\nRun **`/init`** to analyze this repository and generate `{CONTEXT_FILE_NAME}` automatically.",
            FALLBACK_FILES.join(" / "),
        ),
    }
}

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmpdir(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("nexus-pctx-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn truncate_caps_at_char_boundary() {
        let (out, truncated) = truncate_chars(&"é".repeat(20_000), MAX_CONTEXT_CHARS);
        assert!(truncated);
        assert_eq!(out.chars().count(), MAX_CONTEXT_CHARS);
        let (exact, not_truncated) = truncate_chars("abc", 10);
        assert_eq!(exact, "abc");
        assert!(!not_truncated);
    }

    #[test]
    fn discovery_prefers_nexus_then_fallbacks() {
        let dir = tmpdir("prefer");
        // A fallback file resolves when the canonical name is absent.
        fs::write(dir.join("AGENTS.md"), "agents").unwrap();
        assert_eq!(discover(&dir), Some(dir.join("AGENTS.md")));
        // The canonical file wins once it exists.
        fs::write(dir.join("NEXUS.md"), "nexus").unwrap();
        assert_eq!(discover(&dir), Some(dir.join("NEXUS.md")));
        // Fallback discovered when canonical file absent.
        let dir2 = tmpdir("fallback");
        fs::write(dir2.join("CLAUDE.md"), "claude").unwrap();
        assert_eq!(discover(&dir2), Some(dir2.join("CLAUDE.md")));
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(dir2);
    }

    #[test]
    fn discovery_walks_up_to_nearest_parent() {
        let root = tmpdir("walk");
        let deep = root.join("a/b/c");
        fs::create_dir_all(&deep).unwrap();
        fs::write(root.join("NEXUS.md"), "root memory").unwrap();
        let found = discover(&deep).expect("walk-up finds parent memory");
        assert_eq!(found, root.join("NEXUS.md"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn walk_up_is_bounded() {
        let mut dir = std::env::temp_dir().clone();
        // Deep chain — must stop after MAX_WALK_UP levels without spinning
        // through the whole tree up to `/`.
        for i in 0..(MAX_WALK_UP + 4) {
            dir = dir.join(format!("nexus-walkbound-{i}-{}", std::process::id()));
        }
        assert_eq!(walk_up_find(&dir, &["NEXUS.md"]), None);
    }

    #[test]
    fn load_caches_and_reports_shape() {
        let dir = tmpdir("load");
        fs::write(dir.join("NEXUS.md"), "# Proj\nbuild: cargo test\n").unwrap();
        // Unique per-test dir: no global invalidation (a concurrent test
        // would otherwise race the cache map).
        let ctx = load(&dir).expect("loads memory");
        assert_eq!(ctx.file_name, "NEXUS.md");
        assert!(!ctx.is_global);
        assert!(ctx.content.contains("cargo test"));
        assert_eq!(ctx.formatted_size(), format_bytes(ctx.bytes));
        // Second load hits the cache (same Arc).
        assert!(Arc::ptr_eq(&ctx, &load(&dir).unwrap()));
        // After invalidation a fresh Arc is built.
        invalidate(&dir);
        assert!(!Arc::ptr_eq(&ctx, &load(&dir).unwrap()));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_returns_none_without_memory() {
        // Unique dir with nothing in it (and no parent memory within the
        // walk-up bound) resolves to None without touching the shared cache.
        let dir = tmpdir("empty-unique");
        assert!(load(&dir).is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn system_prompt_section_wraps_content() {
        let ctx = ProjectContext {
            path: PathBuf::from("/repo/NEXUS.md"),
            file_name: "NEXUS.md".into(),
            content: "# Proj\nrun: make".into(),
            bytes: 12,
            truncated: false,
            is_global: false,
        };
        let section = system_prompt_section(&ctx);
        assert!(section.starts_with("---\n# Project Memory (auto-loaded from /repo/NEXUS.md)\n"));
        assert!(section.contains("# Proj\nrun: make"));
        assert!(section.contains("authoritative context about this repository"));
        // Truncated marker appears when the cap clipped the file.
        let mut trunc = ctx.clone();
        trunc.truncated = true;
        assert!(system_prompt_section(&trunc).contains("[project memory truncated]"));
    }

    #[test]
    fn init_prompt_instructs_file_creation() {
        let p = init_prompt(Path::new("/repo"));
        assert!(p.contains("/repo"));
        assert!(p.contains("NEXUS.md"));
        assert!(p.contains("write_file"));
        assert!(p.contains("## Build & Test Commands"));
    }

    #[test]
    fn memory_report_handles_both_states() {
        let none = memory_report(None);
        assert!(none.contains("No project memory found"));
        assert!(none.contains("/init"));
        let ctx = ProjectContext {
            path: PathBuf::from("/repo/NEXUS.md"),
            file_name: "NEXUS.md".into(),
            content: "hello\nworld".into(),
            bytes: 12,
            truncated: false,
            is_global: false,
        };
        let some = memory_report(Some(&ctx));
        assert!(some.contains("/repo/NEXUS.md"));
        assert!(some.contains("hello\nworld"));
    }

    #[test]
    fn format_bytes_units() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MB");
    }
}
