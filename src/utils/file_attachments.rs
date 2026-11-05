//! `@` file attachment parsing, reading & workspace search
//! (port of `utils/file-attachments.ts`).
//!
//! TS parity notes:
//! - `format_bytes` wording follows the TS source exactly: `B`, `KB`, `MB`
//!   (the TS uses KB/MB, *not* KiB/MiB).
//! - `clean_text` is the raw input verbatim, exactly like the TS returns
//!   `cleanText: input` (asserted by `file-attachments.test.ts`). Ref-stripped
//!   text is available via [`strip_attachment_refs`], which the TS `App.tsx`
//!   applies itself after error handling — the Rust chat engine should do the
//!   same with `ProcessedPrompt::errors`.
//! - `prompt_for_model` is `None` when no attachments resolved (the TS then
//!   returns `promptForModel = input`, and `useChat` falls back to `content`,
//!   which is the same value).
//! - The workspace index lives in a `parking_lot::RwLock` behind
//!   `once_cell::sync::Lazy`, TTL 60s + root-mtime revalidation, invalidated
//!   explicitly via [`invalidate_workspace_index`].
//!
//! Blocking-IO policy: `read_attached_file_ref` /
//! `parse_attachments_from_prompt` run file IO under `tokio::task::spawn_blocking`.
//! `find_matching_files` / `resolve_file_path` are intentionally synchronous —
//! they are the per-keystroke UI functions (same as the TS, which calls
//  `fs.*Sync` from render paths) and must not be called from async contexts.

use crate::types::AttachedFileInfo;
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use regex::Regex;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const MAX_ATTACHMENT_BYTES: u64 = 250_000; // ~250 KB
pub const MAX_ATTACHMENT_LINES: u64 = 3_000;
/// Hard ceiling: nothing bigger is ever opened (refused up front).
const HARD_CAP_BYTES: u64 = 64 * 1024 * 1024; // 64 MB
/// How much of a big file is materialized (the preview only needs this).
const HEAD_CAP_BYTES: u64 = MAX_ATTACHMENT_BYTES + 64 * 1024;

// ─────────────────────────────────────────────
// File Extension Mappings & Language Detection
// ─────────────────────────────────────────────

/// Entry of the TS `EXTENSION_MAP` — `(ext, language, label, icon)`, in the
/// exact TS order and with verbatim wording/emoji.
#[rustfmt::skip]
const EXTENSION_MAP: &[(&str, &str, &str, &str)] = &[
    // Explicitly requested formats
    (".md",          "markdown",   "Markdown",           "📝"),
    (".markdown",    "markdown",   "Markdown",           "📝"),
    (".json",        "json",       "JSON",               "📦"),
    (".json5",       "json5",      "JSON5",              "📦"),
    (".jsonc",       "jsonc",      "JSON with Comments", "📦"),
    (".txt",         "text",       "Plain Text",         "📄"),
    (".text",        "text",       "Plain Text",         "📄"),
    (".log",         "text",       "Log File",           "📋"),
    (".csv",         "csv",        "CSV Data",           "📊"),
    (".tsv",         "tsv",        "TSV Data",           "📊"),
    // Code & configuration formats
    (".ts",          "typescript", "TypeScript",         "📘"),
    (".tsx",         "tsx",        "TypeScript JSX",     "⚛️"),
    (".js",          "javascript", "JavaScript",         "📜"),
    (".jsx",         "jsx",        "JavaScript JSX",     "⚛️"),
    (".mjs",         "javascript", "JavaScript Module",  "📜"),
    (".cjs",         "javascript", "CommonJS",           "📜"),
    (".html",        "html",       "HTML",               "🌐"),
    (".htm",         "html",       "HTML",               "🌐"),
    (".css",         "css",        "CSS",                "🎨"),
    (".scss",        "scss",       "SCSS",               "🎨"),
    (".sass",        "sass",       "Sass",               "🎨"),
    (".less",        "less",       "Less",               "🎨"),
    (".py",          "python",     "Python",             "🐍"),
    (".sh",          "bash",       "Shell Script",       "🐚"),
    (".bash",        "bash",       "Bash Script",        "🐚"),
    (".zsh",         "bash",       "Zsh Script",         "🐚"),
    (".yaml",        "yaml",       "YAML",               "⚙️"),
    (".yml",         "yaml",       "YAML",               "⚙️"),
    (".toml",        "toml",       "TOML",               "⚙️"),
    (".xml",         "xml",        "XML",                "📰"),
    (".sql",         "sql",        "SQL Query",          "🗄️"),
    (".env",         "shell",      "Env Config",         "🔐"),
    (".env.example", "shell",      "Env Template",       "🔐"),
    (".gitignore",   "gitignore",  "Git Ignore",         "🙈"),
    (".dockerfile",  "dockerfile", "Dockerfile",         "🐳"),
];

/// `.lock` (Gemfile.lock, yarn.lock) and `.svg` are text formats — they must
/// remain attachable. Everything else in the list is genuinely binary.
const BINARY_EXTENSIONS: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".bmp", ".pdf", ".zip", ".tar", ".gz",
    ".tgz", ".bz2", ".7z", ".rar", ".exe", ".bin", ".dll", ".so", ".dylib", ".iso", ".woff",
    ".woff2", ".ttf", ".eot", ".otf", ".mp3", ".mp4", ".wav", ".ogg", ".mov", ".avi", ".webm",
];

// NOTE: `target` and `venv` are additions over the TS set, requested by the
// port workbook (Agent D task) — Rust/Python build dirs are never source.
const IGNORED_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".next",
    ".cache",
    "dist",
    "build",
    "coverage",
    ".turbo",
    ".gemini",
    "target",
    "venv",
];

#[derive(Debug, Clone)]
pub struct ExtensionInfo {
    pub extension: String,
    pub language: String,
    pub icon: &'static str,
}

/// Lowercased, dot-prefixed extension (`".md"`, empty when none) — matches
/// Node's `path.extname(...).toLowerCase()`, including the hidden-file
/// behavior (`.env` → `""`).
fn extension_lower(path: &Path) -> String {
    match path.extension() {
        Some(ext) => format!(".{}", ext.to_string_lossy().to_lowercase()),
        None => String::new(),
    }
}

/// Port of `getFileExtensionInfo` (TS). The `extension` field carries the
/// matched `EXTENSION_MAP` key, or fell back to the raw extension (or
/// `"text"` for extensionless files) exactly like the TS fallback branch.
pub fn get_extension_info(file_path: &str) -> ExtensionInfo {
    let path = Path::new(file_path);
    let base_name = path
        .file_name()
        .map(|b| b.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_path.to_string());

    if base_name.starts_with(".env") {
        return ExtensionInfo {
            extension: ".env".to_string(),
            language: "shell".to_string(),
            icon: "🔐",
        };
    }
    if base_name == "Dockerfile" {
        return ExtensionInfo {
            extension: ".dockerfile".to_string(),
            language: "dockerfile".to_string(),
            icon: "🐳",
        };
    }

    let ext = extension_lower(path);
    if let Some((key, language, _label, icon)) =
        EXTENSION_MAP.iter().find(|(key, ..)| *key == ext.as_str())
    {
        return ExtensionInfo {
            extension: (*key).to_string(),
            language: (*language).to_string(),
            icon,
        };
    }

    // TS fallback: language = ext minus dot (or "text"), label = uppercased
    // ext minus dot (or "Plain Text"), icon 📄. (The Rust ExtensionInfo has no
    // label field — `ExtensionInfo::extension` keeps the raw dotted ext.)
    let sans_dot: String = ext.strip_prefix('.').unwrap_or("").to_string();
    ExtensionInfo {
        extension: if ext.is_empty() {
            "text".to_string()
        } else {
            ext
        },
        language: if sans_dot.is_empty() {
            "text".to_string()
        } else {
            sans_dot
        },
        icon: "📄",
    }
}

// ─────────────────────────────────────────────
// Format Helpers
// ─────────────────────────────────────────────

/// Port of `formatBytes` — TS wording is `B` / `KB` / `MB` with one decimal
/// (`(bytes / 1024).toFixed(1)` etc.), *not* KiB.
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024_u64 * 1024_u64 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

// ─────────────────────────────────────────────
// @ref regexes (precompiled once; TS has them as exported globals)
// ─────────────────────────────────────────────

/// Matches `@"file with spaces.json"`, `@'file with spaces.csv'`,
/// `@src/components/App.tsx`, `@README.md`, `@~/data.txt`, `@/tmp/test.md`.
/// Does not match emails (`user@example.com` — no boundary char before `@`).
static AT_FILE_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?:^|[\s(\[{<])@(?:"([^"]+)"|'([^']+)'|([^\s,;:?!()\[\]{}<>]+))"#)
        .expect("AT_FILE_REGEX")
});

/// Trailing punctuation glued onto an unquoted `@ref` while typing that is NOT
/// part of the path (e.g. `"@app.tsx."`, `"@README.md,"`).
const ATTACHMENT_REF_STRIP: &[char] = &['.', ',', '\'', '"', '`', '!', '?', ':', ';'];

/// Global regex for stripping @file references OUT of prompt text — the
/// Rust equivalent of `ATTACHMENT_REF_REMOVE_REGEX`, shared with the chat
/// engine so the ref-removal patterns cannot drift apart (as in TS App.tsx).
static ATTACHMENT_REF_REMOVE_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?:^|[\s(\[{<])@(?:"[^"]+"|'[^']+'|[^\s,;:?!()\[\]{}<>]+)"#)
        .expect("ATTACHMENT_REF_REMOVE_REGEX")
});

/// Extracts every `@<path>` raw reference from `input` in order, deduplicating
/// on the raw ref (the TS `parseAttachmentsFromPrompt` match loop). Unquoted
/// refs get trailing sentence punctuation stripped ([`ATTACHMENT_REF_STRIP`]);
/// quoted refs keep their full content.
pub fn extract_attachment_refs(input: &str) -> Vec<String> {
    let mut matches: Vec<String> = Vec::new();
    for capture in AT_FILE_REGEX.captures_iter(input) {
        let (raw, unquoted): (&str, bool) = if let Some(g1) = capture.get(1) {
            (g1.as_str(), false)
        } else if let Some(g2) = capture.get(2) {
            (g2.as_str(), false)
        } else if let Some(g3) = capture.get(3) {
            (g3.as_str(), true)
        } else {
            continue;
        };

        // Unquoted refs pick up trailing sentence punctuation (e.g.
        // "@app.tsx.") which then resolves as a bogus path. Strip it; quoted
        // refs keep their full content.
        let raw = if unquoted {
            raw.trim_end_matches(ATTACHMENT_REF_STRIP)
        } else {
            raw
        };

        if !raw.is_empty() && !matches.iter().any(|m| m == raw) {
            matches.push(raw.to_string());
        }
    }
    matches
}

/// Drops every `@<path>` reference from user-visible text and trims —
/// equivalent of `input.replace(ATTACHMENT_REF_REMOVE_REGEX, '').trim()`.
pub fn strip_attachment_refs(text: &str) -> String {
    ATTACHMENT_REF_REMOVE_REGEX
        .replace_all(text, "")
        .trim()
        .to_string()
}

/// Byte spans `(start, end, display_ref)` of each distinct `@<path>` token in
/// `input` — the UI's single source of truth for attachment chips and
/// `Alt+1..9` detachment (no dual state, no filesystem IO).
///
/// The span covers the full typed token (`@` + path, quotes included, plus
/// the trailing sentence punctuation the matcher allows on unquoted refs) so
/// removal leaves no residue. `display_ref` matches
/// [`extract_attachment_refs`] (punctuation stripped) and is deduplicated on
/// it, mirroring the attach-time resolved-path dedupe: a file referenced
/// twice is ONE chip, and the first occurrence's span is the one detached.
pub fn attachment_ref_spans(input: &str) -> Vec<(usize, usize, String)> {
    if !input.contains('@') {
        return Vec::new();
    }
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    for capture in AT_FILE_REGEX.captures_iter(input) {
        let m = match capture.get(0) {
            Some(m) => m,
            None => continue,
        };
        let (raw, unquoted): (&str, bool) = if let Some(g1) = capture.get(1) {
            (g1.as_str(), false)
        } else if let Some(g2) = capture.get(2) {
            (g2.as_str(), false)
        } else if let Some(g3) = capture.get(3) {
            (g3.as_str(), true)
        } else {
            continue;
        };

        // Same punctuation strip as extract_attachment_refs so the chip
        // label and detach behavior agree on what "one attachment" is.
        let display = if unquoted {
            raw.trim_end_matches(ATTACHMENT_REF_STRIP)
        } else {
            raw
        };
        if display.is_empty() || out.iter().any(|(_, _, r)| *r == display) {
            continue;
        }

        // The regex match starts at the boundary char (`^`, space, `(`…);
        // the `@` sits right after it (the boundary class can never be `@`).
        let start = m.start() + m.as_str().find('@').unwrap_or(0);
        out.push((start, m.end(), display.to_string()));
    }
    out
}

// ─────────────────────────────────────────────
// Workspace Index (one shared walk per cwd)
// ─────────────────────────────────────────────

// `file_name` / `ext` / `size` are TS-parity data kept for integration
// (suggestion size/extension display); the locked `FileSuggestion` stub can't
// carry them yet — allow dead code rather than lose parity.
#[allow(dead_code)]
#[derive(Clone, Debug)]
struct IndexedFile {
    file_name: String,
    file_name_lower: String,
    /// `cwd`-relative display path (TS `relativePath`), precomputed at index
    /// build so per-keystroke filtering never re-derives it.
    rel_path: String,
    /// `rel_path.to_lowercase()` — precomputed for the substring filter.
    rel_lower: String,
    full_path: PathBuf,
    ext: String,
    size: u64,
}

struct WorkspaceIndex {
    built_at: Instant,
    root_mtime: Option<SystemTime>,
    /// Reference-counted so the cached path hands out an `Arc` clone instead
    /// of deep-copying up to `MAX_INDEXED_ENTRIES` × 4-String entries per
    /// keystroke (`@` suggestions re-filter on every input change).
    entries: std::sync::Arc<Vec<IndexedFile>>,
}

const WORKSPACE_INDEX_TTL: Duration = Duration::from_secs(60);
const WORKSPACE_INDEX_MAX_DEPTH: usize = 5;
const MAX_INDEXED_ENTRIES: usize = 20_000;

/// One breadth-first index per cwd, LRU-free (browsers: single entry per cwd),
/// invalidated explicitly or by TTL/root-mtime check — see
/// [`build_workspace_index`].
static WORKSPACE_INDEX_CACHE: Lazy<RwLock<HashMap<PathBuf, WorkspaceIndex>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

fn root_mtime(root: &Path) -> Option<SystemTime> {
    std::fs::metadata(root).ok()?.modified().ok()
}

/// Port of the TS `buildWorkspaceIndex`: BFS walk (max depth 5, max 20_000
/// entries), skipping hidden files and [`IGNORED_DIRS`], binary extensions and
/// symlinks. Unreadable directories are skipped silently. Uses the shared
/// cache when fresh (60s TTL + root mtime equality). Returns the shared
/// `Arc` of entries — callers iterate by reference, never re-indexing per
/// keystroke.
fn build_workspace_index(cwd: &Path) -> std::sync::Arc<Vec<IndexedFile>> {
    let mtime = root_mtime(cwd);
    {
        let cache = WORKSPACE_INDEX_CACHE.read();
        if let Some(cached) = cache.get(cwd)
            && cached.built_at.elapsed() < WORKSPACE_INDEX_TTL
            && cached.root_mtime == mtime
        {
            return std::sync::Arc::clone(&cached.entries);
        }
    }

    let mut entries: Vec<IndexedFile> = Vec::new();
    // BFS queue keeps a single shared walk (no deep recursion)
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((cwd.to_path_buf(), 0usize));

    'outer: while let Some((dir, depth)) = queue.pop_front() {
        if entries.len() >= MAX_INDEXED_ENTRIES {
            break;
        }
        // Unreadable directory — skip silently
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };

        for entry in read_dir.flatten() {
            if entries.len() >= MAX_INDEXED_ENTRIES {
                break 'outer;
            }
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_ref()) {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let full_path = dir.join(&*file_name);

            if file_type.is_dir() {
                if depth < WORKSPACE_INDEX_MAX_DEPTH {
                    queue.push_back((full_path, depth + 1));
                }
                continue;
            }
            // TS keeps `entry.isFile()` only — symlinks skipped
            if !file_type.is_file() {
                continue;
            }

            let ext = extension_lower(&full_path);
            if BINARY_EXTENSIONS.contains(&ext.as_str()) {
                continue;
            }
            // Broken symlink / vanished file: keep entry, size stays 0
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);

            let rel_path = path_relative_string(cwd, &full_path);
            let rel_lower = rel_path.to_lowercase();
            entries.push(IndexedFile {
                file_name_lower: name.to_lowercase(),
                file_name: name.into_owned(),
                rel_path,
                rel_lower,
                full_path,
                ext: if ext.is_empty() {
                    "text".to_string()
                } else {
                    ext
                },
                size,
            });
        }
    }

    let index = WorkspaceIndex {
        built_at: Instant::now(),
        root_mtime: mtime,
        entries: std::sync::Arc::new(entries),
    };
    let mut cache = WORKSPACE_INDEX_CACHE.write();
    // Bound the cache: long sessions that hop across many cwds would
    // otherwise accumulate 20k-entry indexes forever — evict the stalest.
    const WORKSPACE_INDEX_CACHE_MAX: usize = 8;
    if cache.len() >= WORKSPACE_INDEX_CACHE_MAX && !cache.contains_key(cwd)
        && let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, v)| v.built_at)
            .map(|(k, _)| k.clone())
    {
        cache.remove(&oldest);
    }
    cache.insert(cwd.to_path_buf(), index);
    std::sync::Arc::clone(&cache.get(cwd).expect("just inserted").entries)
}

/// Test/manually-refresh hook: drops the cached workspace index for a cwd.
pub fn invalidate_workspace_index(cwd: &Path) {
    WORKSPACE_INDEX_CACHE.write().remove(cwd);
}

/// Drops every cached workspace index (used between tests; the global cache is
/// process-wide).
pub fn invalidate_all_workspace_indexes() {
    WORKSPACE_INDEX_CACHE.write().clear();
}

/// Searches the current workspace for a file with the given basename, using
/// the shared workspace index, with shallowest-match-first semantics (the
/// index is built breadth-first).
fn search_workspace_by_basename(target_name: &str, base_dir: &Path) -> Option<PathBuf> {
    let target = target_name.to_lowercase();
    build_workspace_index(base_dir)
        .iter()
        .find(|entry| entry.file_name_lower == target)
        .map(|entry| entry.full_path.clone())
}

// ─────────────────────────────────────────────
// File Resolution
// ─────────────────────────────────────────────

/// Result of [`resolve_file_path_ex`] — the TS `{ resolvedPath, exists }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPath {
    pub path: PathBuf,
    pub exists: bool,
}

/// POSIX path normalization mirroring Node's `path.normalize` /
/// `path.resolve(cwd, …)`: collapses `.` segments and resolves `..` without
/// touching the filesystem, so resolution is stable for dedup keys.
fn normalize_path(cleaned: &str, cwd: &Path) -> PathBuf {
    let seed = if cleaned.starts_with('/') {
        cleaned.to_string()
    } else {
        let cwd_str = cwd.to_string_lossy();
        let sep = if cwd_str.ends_with('/') { "" } else { "/" };
        format!("{cwd_str}{sep}{cleaned}")
    };

    let mut segments: Vec<String> = Vec::new();
    for component in seed.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other.to_string()),
        }
    }

    let absolute = seed.starts_with('/');
    let mut out = if absolute {
        PathBuf::from("/")
    } else {
        PathBuf::new()
    };
    for segment in &segments {
        out.push(segment);
    }
    if out.as_os_str().is_empty() {
        out = if absolute {
            PathBuf::from("/")
        } else {
            PathBuf::from(".")
        };
    }
    out
}

/// Strip one matching pair of surrounding quotes (`"…"` / `'…'`), then trim —
/// the TS quote handling in `resolveFilePath`.
fn strip_outer_quotes(cleaned: &str) -> &str {
    let bytes = cleaned.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        cleaned[1..cleaned.len() - 1].trim()
    } else {
        cleaned
    }
}

/// Resolves a raw file path reference from `@<path>`, returning both the
/// normalized path and whether it exists (exact TS `resolveFilePath` shape).
/// Handles `~` / `~/` expansion, absolute paths, relative paths, and the
/// workspace-basename fallback for simple filenames (`@README.md`).
pub fn resolve_file_path_ex(raw_path: &str, cwd: &Path) -> ResolvedPath {
    let mut cleaned = strip_outer_quotes(raw_path.trim()).to_string();

    // Home directory expansion
    if cleaned == "~" {
        cleaned = dirs::home_dir()
            .map(|h| h.to_string_lossy().into_owned())
            .unwrap_or_else(|| "~/".to_string());
    } else if let Some(rest) = cleaned
        .strip_prefix("~/")
        .or_else(|| cleaned.strip_prefix("~\\"))
    {
        cleaned = dirs::home_dir()
            .map(|h| h.join(rest).to_string_lossy().into_owned())
            .unwrap_or(cleaned);
    }

    // Absolute path
    if cleaned.starts_with('/') {
        let normalized = normalize_path(&cleaned, cwd);
        return ResolvedPath {
            exists: normalized.exists(),
            path: normalized,
        };
    }

    // Relative to cwd
    let direct_path = normalize_path(&cleaned, cwd);
    if direct_path.exists() {
        return ResolvedPath {
            exists: true,
            path: direct_path,
        };
    }

    // Fallback: search workspace if simple filename without directory
    // separators (only `/` counts as a separator on POSIX, like TS).
    if (!cleaned.contains('/') && !cleaned.contains('\\'))
        && let Some(workspace_found) = search_workspace_by_basename(&cleaned, cwd)
    {
        return ResolvedPath {
            exists: true,
            path: workspace_found,
        };
    }

    ResolvedPath {
        exists: false,
        path: direct_path,
    }
}

/// Resolve `~/`, relative & absolute attachment refs to real paths.
/// `Ok(path)` when the reference exists; `Err(…)` when nothing exists after
/// the full TS resolution ladder (quote stripping → tilde → absolute/relative
/// → workspace basename search). The error text carries the checked path.
pub fn resolve_file_path(raw: &str, cwd: &Path) -> anyhow::Result<PathBuf> {
    let resolved = resolve_file_path_ex(raw, cwd);
    if resolved.exists {
        Ok(resolved.path)
    } else {
        Err(anyhow::anyhow!(
            "file not found: `{}`",
            resolved.path.display()
        ))
    }
}

// ─────────────────────────────────────────────
// Attached File Data Model
// ─────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct AttachedFile {
    pub info: AttachedFileInfo,
    /// Complete file content for the model (truncated at the caps, with the
    /// exact TS truncation footer appended) — the fenced-block body.
    pub formatted_content: String,
    /// The original `@ref` string, before resolution (TS `originalRef`).
    pub original_ref: String,
    /// Whether content was cut at [`MAX_ATTACHMENT_BYTES`] / [`MAX_ATTACHMENT_LINES`].
    pub is_truncated: bool,
}

/// Failure kinds with the *exact* TS error strings (rendered through
/// [`ReadAttachmentError::message_for`] with the raw `@ref`).
#[derive(Debug, Clone)]
pub enum ReadAttachmentError {
    NotFound { checked: PathBuf },
    IsDirectory,
    BinaryExtension(String),
    BinaryContent,
    Io(String),
    /// File exceeds the hard ceiling — refused without reading anything.
    TooLarge { bytes: u64 },
}

impl ReadAttachmentError {
    /// Message text identical to the TS `readAttachedFile` error strings.
    pub fn message_for(&self, raw_ref: &str) -> String {
        match self {
            ReadAttachmentError::NotFound { checked } => {
                format!(
                    "File not found: \"{}\" (checked path: `{}`)",
                    raw_ref,
                    checked.display()
                )
            }
            ReadAttachmentError::IsDirectory => {
                format!(
                    "Cannot attach \"{}\": It is a directory, not a file.",
                    raw_ref
                )
            }
            ReadAttachmentError::BinaryExtension(ext) => format!(
                "Cannot attach \"{}\": Binary files ({}) are not supported as text attachments.",
                raw_ref, ext
            ),
            ReadAttachmentError::BinaryContent => {
                format!(
                    "Cannot attach \"{}\": File appears to contain binary data.",
                    raw_ref
                )
            }
            ReadAttachmentError::Io(msg) => {
                format!("Failed to read \"{}\": {}", raw_ref, msg)
            }
            ReadAttachmentError::TooLarge { bytes } => {
                format!(
                    "Cannot attach \"{}\": it is {} — too large to read safely (limit {}).",
                    raw_ref,
                    format_bytes(*bytes),
                    format_bytes(HARD_CAP_BYTES)
                )
            }
        }
    }
}

impl std::fmt::Display for ReadAttachmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message_for("?"))
    }
}

/// Port of the TS `isBinaryContent`: NUL bytes in the first 8 KB *or* bytes
/// that are not valid UTF-8 (strict `TextDecoder`, but tolerating a multi-byte
/// code point split at the probe boundary — an incomplete trailing sequence is
/// accepted, a complete invalid byte anywhere rejects).
fn is_binary_content(buffer: &[u8]) -> bool {
    let check_len = buffer.len().min(8000);
    if buffer[..check_len].contains(&0) {
        return true;
    }
    let probe = &buffer[..buffer.len().min(4096)];
    match std::str::from_utf8(probe) {
        Ok(_) => false,
        // `stream: true` semantics: an incomplete sequence at the end of the
        // probe is tolerated (e.g. CJK text split across the boundary).
        Err(e) if e.error_len().is_none() => false,
        Err(_) => true,
    }
}

/// Sync core of the read/validate/truncate pipeline (runs under
/// `spawn_blocking` in the async wrappers). `raw_ref` is used verbatim in the
/// error strings; `cwd` drives the TS resolution ladder.
fn read_attached_file_sync(raw_ref: &str, cwd: &Path) -> Result<AttachedFile, ReadAttachmentError> {
    use ReadAttachmentError as Err2;

    let resolved = resolve_file_path_ex(raw_ref, cwd);
    if !resolved.exists {
        return Err(Err2::NotFound {
            checked: resolved.path,
        });
    }
    let path = resolved.path;

    let stat = std::fs::metadata(&path).map_err(|e| Err2::Io(e.to_string()))?;
    if stat.is_dir() {
        return Err(Err2::IsDirectory);
    }

    let ext = extension_lower(&path);
    if BINARY_EXTENSIONS.contains(&ext.as_str()) {
        return Err(Err2::BinaryExtension(ext));
    }

    let total_bytes = stat.len();
    if total_bytes > HARD_CAP_BYTES {
        return Err(Err2::TooLarge {
            bytes: total_bytes,
        });
    }
    // Never materialize more than the preview needs: files bigger than the
    // head cap are scanned line-by-line (counted, not kept), so a huge log
    // cannot OOM the server.
    let (buffer, scanned_lines): (Vec<u8>, u64) = if total_bytes > HEAD_CAP_BYTES {
        use std::io::BufRead;

        let file = std::fs::File::open(&path).map_err(|e| Err2::Io(e.to_string()))?;
        let mut reader = std::io::BufReader::with_capacity(64 * 1024, file);
        let mut head: Vec<u8> = Vec::with_capacity(HEAD_CAP_BYTES as usize);
        let mut lines: u64 = 0;
        let mut last_ends_nl = false;
        loop {
            let mut line = Vec::new();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {
                    lines += 1;
                    last_ends_nl = line.ends_with(b"\n");
                    if (head.len() as u64) < HEAD_CAP_BYTES {
                        let remaining = (HEAD_CAP_BYTES as usize) - head.len();
                        head.extend_from_slice(&line[..remaining.min(line.len())]);
                    }
                }
                Err(e) => return Err(Err2::Io(e.to_string())),
            }
        }
        // Match `buffer.split('\n').count()`: a trailing newline means one
        // more (empty) element; an empty file counts as one line.
        let split_equivalent = if lines == 0 {
            1
        } else if last_ends_nl {
            lines + 1
        } else {
            lines
        };
        (head, split_equivalent)
    } else {
        let buffer = std::fs::read(&path).map_err(|e| Err2::Io(e.to_string()))?;
        let lines = buffer.split(|b| *b == b'\n').count() as u64;
        (buffer, lines)
    };
    if is_binary_content(&buffer) {
        return Err(Err2::BinaryContent);
    }

    // TS `buffer.toString('utf-8')`: invalid sequences become U+FFFD.
    let full_text = String::from_utf8_lossy(&buffer).into_owned();
    let total_bytes = stat.len();
    let mut is_truncated = false;

    // TS `fullText.split(/\r?\n/)`: CRLF pairs split; a lone `\r` stays in
    // its line, exactly like the TS regex.
    let source_text: String = if full_text.contains("\r\n") {
        full_text.replace("\r\n", "\n")
    } else {
        full_text
    };
    let all_lines: Vec<&str> = source_text.split('\n').collect();
    // For files past the head cap, `scanned_lines` is the real count (the
    // scan saw the whole file); `all_lines` only holds the head.
    let total_lines = scanned_lines.max(all_lines.len() as u64);

    let content: String = if total_bytes > MAX_ATTACHMENT_BYTES
        || total_lines > MAX_ATTACHMENT_LINES
    {
        is_truncated = true;
        let take = total_lines.min(MAX_ATTACHMENT_LINES) as usize;
        let line_cut_text = all_lines[..take].join("\n");
        let line_cut_bytes = line_cut_text.len() as u64;

        // Byte-truncate with real UTF-8 byte math (the TS Buffer-based fix —
        // do not count code units).
        let (mut content_body, content_bytes): (String, u64) = if line_cut_bytes
            > MAX_ATTACHMENT_BYTES
        {
            (
                String::from_utf8_lossy(&line_cut_text.as_bytes()[..MAX_ATTACHMENT_BYTES as usize])
                    .into_owned(),
                MAX_ATTACHMENT_BYTES,
            )
        } else {
            (line_cut_text, line_cut_bytes)
        };
        content_body.push_str(&format!(
            "\n\n... [Content truncated: showing first {} lines ({}) of {} lines ({})]",
            total_lines.min(MAX_ATTACHMENT_LINES),
            format_bytes(content_bytes),
            total_lines,
            format_bytes(total_bytes),
        ));
        content_body
    } else {
        source_text
    };

    let ext_info = get_extension_info(&path.to_string_lossy());
    let file_name = path
        .file_name()
        .map(|b| b.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());

    Ok(AttachedFile {
        original_ref: raw_ref.to_string(),
        info: AttachedFileInfo {
            file_name,
            file_path: path.to_string_lossy().into_owned(),
            formatted_size: format_bytes(total_bytes),
            line_count: total_lines,
            extension: if ext.is_empty() {
                path.file_name()
                    .map(|b| b.to_string_lossy().into_owned())
                    .unwrap_or_default()
            } else {
                ext
            },
            language: ext_info.language,
            icon: Some(ext_info.icon.to_string()),
            is_truncated: Some(is_truncated),
        },
        formatted_content: content,
        is_truncated,
    })
}

/// Port of `readAttachedFile(rawRef, cwd)` — full TS pipeline with exact
/// error strings. Runs the (potentially heavy) file IO on the blocking pool.
pub async fn read_attached_file_ref(
    raw_ref: &str,
    cwd: &Path,
) -> Result<AttachedFile, ReadAttachmentError> {
    let raw_ref = raw_ref.to_string();
    let cwd = cwd.to_path_buf();
    tokio::task::spawn_blocking(move || read_attached_file_sync(&raw_ref, &cwd))
        .await
        .map_err(|join| ReadAttachmentError::Io(format!("attachment read task failed: {join}")))?
}

/// Read & size-cap a single attachment (250KB / 3k lines caps).
///
/// Locked stub signature. The caller hands an already-known path: it is
/// resolved with the full [`read_attached_file_ref`] pipeline using the
/// path's parent as cwd (so binary/directory/`File not found` semantics and
/// truncation are identical), with the path string as the displayed ref.
pub async fn read_attached_file(path: &Path) -> anyhow::Result<AttachedFile> {
    let raw = path.to_string_lossy().into_owned();
    let cwd = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    read_attached_file_ref(&raw, &cwd)
        .await
        .map_err(|e| anyhow::anyhow!("{}", e.message_for(&raw)))
}

/// Front-of-prompt formatted attachment block used inside `promptForModel` —
/// exact TS header/fence text:
/// `[Attached File: name (size, N lines)]\nPath: path\n```lang\ncontent\n```
pub fn build_attachment_block(att: &AttachedFile) -> String {
    let info = &att.info;
    let mut out = String::with_capacity(att.formatted_content.len() + 128);
    out.push_str("[Attached File: ");
    out.push_str(&info.file_name);
    out.push_str(" (");
    out.push_str(&info.formatted_size);
    out.push_str(", ");
    out.push_str(&info.line_count.to_string());
    out.push_str(" lines)]\nPath: ");
    out.push_str(&info.file_path);
    out.push('\n');
    out.push_str("```");
    out.push_str(&info.language);
    out.push('\n');
    out.push_str(&att.formatted_content);
    out.push_str("\n```");
    out
}

pub struct ProcessedPrompt {
    /// The raw input, verbatim — TS parity (`cleanText: input`, asserted by
    /// the ported test). Use [`strip_attachment_refs`] where the UI needs the
    /// ref-free text (as TS `App.tsx` does after error reporting).
    pub clean_text: String,
    /// Full prompt for Gemini: attachment blocks + remaining user text.
    /// `None` when no attachments resolved (caller then sends `clean_text`).
    pub prompt_for_model: Option<String>,
    pub attachments: Vec<AttachedFileInfo>,
    pub errors: Vec<String>,
    /// Estimated token size of each *attached* file (same order as
    /// [`Self::attachments`]). The caller validates the COMBINED bundle
    /// against the context-window budget — see [`estimate_tokens`].
    pub attachment_tokens: Vec<AttachmentTokens>,
}

/// Estimated token size of one attached file (chars / 4 heuristic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentTokens {
    pub file_name: String,
    pub tokens: usize,
}

// ── Token budgeting ────────────────────────────────────────────────────────

/// ~4 characters per token — the standard estimate for code/English content
/// (we precheck client-side, the API is the final arbiter).
pub const CHARS_PER_TOKEN_ESTIMATE: usize = 4;

/// Hard ceiling for the COMBINED attachments of one submit, in tokens
/// (~200k tokens ≈ 800 KB of text), taken from the context budget when the
/// window's remaining room is smaller: `allowed = min(cap, remaining)` —
/// enforced by the send paths (they know the live token count), not here.
pub const ATTACHMENT_BUNDLE_TOKEN_MAX: usize = 200_000;

/// `ceil(chars / CHARS_PER_TOKEN_ESTIMATE)`.
pub const fn estimate_tokens(chars: usize) -> usize {
    chars.div_ceil(CHARS_PER_TOKEN_ESTIMATE)
}

/// Parse & inline all `@path` (quote-aware) references in a prompt.
///
/// TS behaviors preserved: raw-ref dedupe, resolved-path dedupe
/// (`@README.md` + `@./README.md` attach once), per-failure error strings,
/// attachment blocks joined with `\n\n`, user text appended as
/// `input.trim()` when anything besides refs remains, or the exact default
/// instruction when the input was solely refs.
pub async fn parse_attachments_from_prompt(prompt: &str, cwd: &Path) -> ProcessedPrompt {
    let matches = extract_attachment_refs(prompt);
    if matches.is_empty() {
        return ProcessedPrompt {
            clean_text: prompt.to_string(),
            prompt_for_model: None,
            attachments: Vec::new(),
            errors: Vec::new(),
            attachment_tokens: Vec::new(),
        };
    }

    let mut attachments: Vec<AttachedFile> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut token_sizes: Vec<AttachmentTokens> = Vec::new();
    let mut seen_resolved: HashSet<String> = HashSet::new();

    for raw_ref in matches {
        match read_attached_file_ref(&raw_ref, cwd).await {
            Ok(file) => {
                // Dedupe on the RESOLVED path so `@README.md` + `@./README.md`
                // do not attach the same file twice.
                let resolved_path = file.info.file_path.clone();
                if seen_resolved.insert(resolved_path) {
                    token_sizes.push(AttachmentTokens {
                        file_name: file.info.file_name.clone(),
                        tokens: estimate_tokens(att_content_chars(&file)),
                    });
                    attachments.push(file);
                }
            }
            Err(e) => errors.push(e.message_for(&raw_ref)),
        }
    }

    let prompt_for_model = if attachments.is_empty() {
        None
    } else {
        let mut sections: Vec<String> = Vec::with_capacity(attachments.len());
        for att in &attachments {
            sections.push(build_attachment_block(att));
        }

        // TS uses `input.replace(ATTACHMENT_REF_REMOVE_REGEX, '').trim()`: if
        // the input was solely @file references, add a helpful instruction;
        // otherwise append the FULL trimmed input (refs included).
        let text_without_refs = strip_attachment_refs(prompt);
        let user_instruction: String = if !text_without_refs.is_empty() {
            prompt.trim().to_string()
        } else {
            format!(
                "Please examine and summarize the attached {}.",
                if attachments.len() > 1 {
                    "files"
                } else {
                    "file"
                }
            )
        };

        Some(format!("{}\n\n{}", sections.join("\n\n"), user_instruction))
    };

    ProcessedPrompt {
        clean_text: prompt.to_string(),
        prompt_for_model,
        attachments: attachments.into_iter().map(|a| a.info).collect(),
        errors,
        attachment_tokens: token_sizes,
    }
}

/// Character count of the model-facing content of one attached file.
fn att_content_chars(att: &AttachedFile) -> usize {
    att.formatted_content.chars().count()
}

// ─────────────────────────────────────────────
// Workspace Search for Autocomplete Suggestions
// ─────────────────────────────────────────────

/// Workspace candidates for `@…` Tab autocomplete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSuggestion {
    /// Display/insertion reference: workspace-relative path when inside
    /// the cwd (exactly the TS `relativePath`, which the TS popup renders as
    /// `@{relPath}` and inserts), absolute path otherwise.
    pub name: String,
    /// Full absolute file path (TS `path`).
    pub path: String,
}

// ── Suggestion cache: bounded, TTL'd, LRU by lastUse ──
struct SuggestionCacheEntry {
    timestamp: Instant,
    last_use: Instant,
    results: Vec<FileSuggestion>,
}
static FILE_SEARCH_CACHE: Lazy<RwLock<HashMap<String, SuggestionCacheEntry>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));
const CACHE_TTL: Duration = Duration::from_millis(2500);
const CACHE_MAX_ENTRIES: usize = 64;

fn cache_get(key: &str) -> Option<SuggestionCacheEntry> {
    let mut map = FILE_SEARCH_CACHE.write();
    let cached = map.get_mut(key)?;
    cached.last_use = Instant::now();
    Some(SuggestionCacheEntry {
        timestamp: cached.timestamp,
        last_use: cached.last_use,
        results: cached.results.clone(),
    })
}

fn cache_set(key: String, results: Vec<FileSuggestion>) {
    let now = Instant::now();
    let mut map = FILE_SEARCH_CACHE.write();
    map.insert(
        key,
        SuggestionCacheEntry {
            timestamp: now,
            last_use: now,
            results,
        },
    );

    // Sweep expired entries …
    map.retain(|_, entry| entry.timestamp.elapsed() < CACHE_TTL);
    // … then cap size evicting least-recently-used.
    if map.len() <= CACHE_MAX_ENTRIES {
        return;
    }
    let mut sorted: Vec<(String, Instant)> =
        map.iter().map(|(k, e)| (k.clone(), e.last_use)).collect();
    sorted.sort_by_key(|(_, last_use)| *last_use);
    let excess = sorted.len() - CACHE_MAX_ENTRIES;
    for (key, _) in sorted.into_iter().take(excess) {
        map.remove(&key);
    }
}

/// Workspace candidates for `@…` Tab autocomplete (default 7 results, the TS
/// `findMatchingFiles` default; the UI calls [`find_matching_files_max`] with
/// 5 per keystroke).
pub fn find_matching_files(query: &str, cwd: &Path) -> Vec<FileSuggestion> {
    find_matching_files_max(query, cwd, 7)
}

/// Registered matching rules (exactly as TS): empty filter matches all,
/// otherwise case-insensitive substring match on basename OR relative path.
/// Results come in workspace-index (breadth-first, shallowest-first) order.
pub fn find_matching_files_max(query: &str, cwd: &Path, max_results: usize) -> Vec<FileSuggestion> {
    let cache_key = format!("{}:{}:{}", cwd.to_string_lossy(), max_results, query);
    if let Some(cached) = cache_get(&cache_key)
        && cached.timestamp.elapsed() < CACHE_TTL
    {
        return cached.results;
    }

    let mut query = query.trim().to_string();
    if let Some(stripped) = query.strip_prefix('@') {
        query = stripped.to_string();
    }
    // Strip quotes (both sides, matching pair)
    let first = query.chars().next();
    if first == Some('"') || first == Some('\'') {
        let lead = first.unwrap();
        query = query[1..].to_string();
        if query.ends_with(lead) {
            query = query[..query.len() - 1].to_string();
        }
    }

    let mut search_base = cwd.to_path_buf();
    let mut filter_prefix = query.clone();

    // Handle home directory search
    if query == "~" || query.starts_with("~/") {
        search_base = dirs::home_dir().unwrap_or_else(|| search_base.clone());
        filter_prefix = query.strip_prefix("~/").unwrap_or("").to_string();
    } else if query.starts_with('/') {
        let (dir, base) = split_last_posix_component(&query);
        search_base = if dir.is_empty() {
            PathBuf::from("/")
        } else {
            PathBuf::from(dir)
        };
        filter_prefix = base.to_string();
    } else if query.contains('/') || query.contains('\\') {
        let (dir, base) = split_last_posix_component(&query);
        let dir = if dir.is_empty() { "." } else { dir };
        search_base = normalize_path(dir, cwd);
        filter_prefix = base.to_string();
    }

    let results: Vec<FileSuggestion> = if search_base == cwd {
        // Common case: pure in-memory filter over the shared workspace index.
        // No directory walking per keystroke, no per-entry re-derivation of
        // relative paths or lowercased copies — all precomputed at index build.
        let index = build_workspace_index(cwd);
        let lower_filter = filter_prefix.to_lowercase();
        let empty_filter = filter_prefix.is_empty();
        let mut out: Vec<FileSuggestion> = Vec::new();
        for entry in index.iter() {
            if out.len() >= max_results {
                break;
            }
            let is_match = empty_filter
                || entry.file_name_lower.contains(&lower_filter)
                || entry.rel_lower.contains(&lower_filter);
            if is_match {
                out.push(FileSuggestion {
                    name: entry.rel_path.clone(),
                    path: entry.full_path.to_string_lossy().into_owned(),
                });
            }
        }
        out
    } else {
        // Query inside home dir / absolute locations outside the workspace —
        // fall back to an on-demand directory walk.
        walk_directory_for_suggestions(&search_base, cwd, &filter_prefix, max_results)
    };

    cache_set(cache_key, results.clone());
    results
}

/// TS uses POSIX `path.dirname` semantics even for queries containing `\\`
/// (only `/` splits on POSIX), so split on `/` only.
fn split_last_posix_component(query: &str) -> (&str, &str) {
    match query.rfind('/') {
        Some(index) => (&query[..index], &query[index + 1..]),
        None => ("", query),
    }
}

/// `path.relative(cwd, full)` for display: when `full` sits under `cwd`,
/// return the suffix (no `..` cases reach the TS `startsWith('..')` branch in
/// workspace/rooted walks); otherwise return the absolute path.
fn path_relative_string(cwd: &Path, full: &Path) -> String {
    if let Ok(rest) = full.strip_prefix(cwd) {
        let s = rest.to_string_lossy();
        if !s.is_empty() {
            return s.into_owned();
        }
    }
    full.to_string_lossy().into_owned()
}

fn walk_directory_for_suggestions(
    search_base: &Path,
    cwd: &Path,
    filter_prefix: &str,
    max_results: usize,
) -> Vec<FileSuggestion> {
    let mut results: Vec<FileSuggestion> = Vec::new();
    let lower_filter = filter_prefix.to_lowercase();

    fn scan(
        dir: &Path,
        depth: usize,
        cwd: &Path,
        lower_filter: &str,
        empty_matches_all: bool,
        max_results: usize,
        results: &mut Vec<FileSuggestion>,
    ) {
        if results.len() >= max_results || depth > 3 {
            return;
        }
        // TS checks existsSync first; read_dir covers it.
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };

        for entry in read_dir.flatten() {
            if results.len() >= max_results {
                break;
            }
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_ref()) {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let full_path = dir.join(&*file_name);
            let rel_path = path_relative_string(cwd, &full_path);

            if file_type.is_file() {
                let ext = extension_lower(&full_path);
                if BINARY_EXTENSIONS.contains(&ext.as_str()) {
                    continue;
                }
                let entry_lower = name.to_lowercase();
                let is_match = empty_matches_all
                    || entry_lower.contains(lower_filter)
                    || rel_path.to_lowercase().contains(lower_filter);
                if !is_match {
                    continue;
                }
                results.push(FileSuggestion {
                    name: rel_path,
                    path: full_path.to_string_lossy().into_owned(),
                });
            } else if file_type.is_dir() {
                // If query has path separator or we're at top level, recurse
                scan(
                    &full_path,
                    depth + 1,
                    cwd,
                    lower_filter,
                    empty_matches_all,
                    max_results,
                    results,
                );
            }
        }
    }

    let empty_matches_all = filter_prefix.is_empty();
    scan(
        search_base,
        0,
        cwd,
        &lower_filter,
        empty_matches_all,
        max_results,
        &mut results,
    );
    results
}

// ─────────────────────────────────────────────
// Tests (ports of file-attachments.test.ts and file-attachments.fixes.test.ts)
// ─────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Unique temp workspace under `std::env::temp_dir` — never the real home.
    struct TempWorkspace(PathBuf);
    impl TempWorkspace {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let dir =
                std::env::temp_dir().join(format!("nexus-rs-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("create temp workspace");
            TempWorkspace(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
        fn write(&self, name: &str, contents: &str) -> PathBuf {
            let file = self.0.join(name);
            let mut f = std::fs::File::create(&file).expect("create file");
            f.write_all(contents.as_bytes()).expect("write file");
            file
        }
    }
    impl Drop for TempWorkspace {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // ── AT_FILE_REGEX ──
    #[test]
    fn regex_matches_single_file_at_start() {
        let refs = extract_attachment_refs("@README.md");
        assert_eq!(refs, vec!["README.md"]);
    }

    #[test]
    fn regex_matches_multiple_files_with_different_formats() {
        let refs = extract_attachment_refs("Check @data.csv, @notes.txt and (@summary.md)");
        assert_eq!(refs, vec!["data.csv", "notes.txt", "summary.md"]);
    }

    #[test]
    fn regex_matches_quoted_paths_with_spaces() {
        let refs =
            extract_attachment_refs("Inspect @\"my report.csv\" and @'nested folder/data.json'");
        assert_eq!(refs, vec!["my report.csv", "nested folder/data.json"]);
    }

    #[test]
    fn regex_does_not_match_email_addresses() {
        let refs = extract_attachment_refs("Contact support@example.com for help with @README.md");
        assert_eq!(refs, vec!["README.md"]);
    }

    // ── resolveFilePath ──
    #[test]
    fn resolve_resolves_relative_path_to_existing_file() {
        let tmp = TempWorkspace::new("resolve-relative");
        let file = tmp.write("test.txt", "hello");
        let resolved = resolve_file_path_ex("test.txt", tmp.path());
        assert!(resolved.exists);
        assert_eq!(resolved.path, file);
        assert_eq!(resolve_file_path("test.txt", tmp.path()).unwrap(), file);
    }

    #[test]
    fn resolve_resolves_absolute_path_anywhere() {
        let tmp = TempWorkspace::new("resolve-absolute");
        let file = tmp.write("abs.json", "{\"a\": 1}");
        let resolved = resolve_file_path_ex(&file.to_string_lossy(), Path::new("/"));
        assert!(resolved.exists);
        assert_eq!(resolved.path, file);
    }

    #[test]
    fn resolve_expands_tilde_to_homedir() {
        let resolved = resolve_file_path_ex("~/test.csv", Path::new("/"));
        let home = dirs::home_dir().expect("homedir available");
        assert_eq!(resolved.path, home.join("test.csv"));
    }

    #[test]
    fn resolve_missing_file_is_err() {
        let tmp = TempWorkspace::new("resolve-missing");
        assert!(resolve_file_path("nonexistent_file_123.csv", tmp.path()).is_err());
    }

    // ── readAttachedFile ──
    #[tokio::test]
    async fn read_md_file_correctly() {
        let tmp = TempWorkspace::new("read-md");
        tmp.write("doc.md", "# Title\n\nSome documentation text.");
        let file = read_attached_file_ref("doc.md", tmp.path())
            .await
            .expect("reads md");
        assert_eq!(file.info.file_name, "doc.md");
        assert_eq!(file.info.extension, ".md");
        assert_eq!(file.info.language, "markdown");
        assert!(file.formatted_content.contains("# Title"));
        assert_eq!(file.info.line_count, 3);
        assert_eq!(file.info.is_truncated, Some(false));
    }

    #[tokio::test]
    async fn read_json_file_correctly() {
        let tmp = TempWorkspace::new("read-json");
        tmp.write(
            "data.json",
            "{\n  \"key\": \"value\",\n  \"number\": 123\n}",
        );
        let file = read_attached_file_ref("data.json", tmp.path())
            .await
            .expect("reads json");
        assert_eq!(file.info.language, "json");
        assert!(file.formatted_content.contains("\"key\": \"value\""));
    }

    #[tokio::test]
    async fn read_csv_file_correctly() {
        let tmp = TempWorkspace::new("read-csv");
        tmp.write(
            "users.csv",
            "name,email,role\nAlice,alice@example.com,admin\nBob,bob@example.com,user\n",
        );
        let file = read_attached_file_ref("users.csv", tmp.path())
            .await
            .expect("reads csv");
        assert_eq!(file.info.language, "csv");
        assert_eq!(file.info.line_count, 4);
    }

    #[tokio::test]
    async fn read_txt_file_correctly() {
        let tmp = TempWorkspace::new("read-txt");
        tmp.write("notes.txt", "Line 1\nLine 2\nLine 3");
        let file = read_attached_file_ref("notes.txt", tmp.path())
            .await
            .expect("reads txt");
        assert_eq!(file.info.language, "text");
        assert!(file.formatted_content.starts_with("Line 1\nLine 2\nLine 3"));
    }

    #[tokio::test]
    async fn read_returns_not_found_error() {
        let tmp = TempWorkspace::new("read-notfound");
        let err = read_attached_file_ref("nonexistent_file_123.csv", tmp.path())
            .await
            .expect_err("missing file errors");
        assert!(
            err.message_for("nonexistent_file_123.csv")
                .contains("File not found")
        );
    }

    #[tokio::test]
    async fn read_returns_error_when_attaching_directory() {
        let tmp = TempWorkspace::new("read-dir");
        std::fs::create_dir_all(tmp.path().join("subfolder")).expect("mkdir");
        let err = read_attached_file_ref("subfolder", tmp.path())
            .await
            .expect_err("dir errors");
        assert!(err.message_for("subfolder").contains("It is a directory"));
    }

    #[tokio::test]
    async fn read_rejects_binary_files() {
        let tmp = TempWorkspace::new("read-png");
        let png = tmp.path().join("image.png");
        std::fs::write(&png, [0x89u8, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
            .expect("write png");
        let err = read_attached_file_ref(&png.to_string_lossy(), tmp.path())
            .await
            .expect_err("binary errors");
        assert!(err.message_for("image.png").contains("Binary files"));
    }

    #[tokio::test]
    async fn read_rejects_invalid_utf8_content() {
        let tmp = TempWorkspace::new("read-utf16");
        // UTF-16-ish bytes: NUL-free header but invalid UTF-8 sequence
        let tmp2 = tmp.path().join("mojibake.txt");
        std::fs::write(&tmp2, b"\xff\xfevalid?no").expect("write");
        let err = read_attached_file_ref(&tmp2.to_string_lossy(), tmp.path())
            .await
            .expect_err("binary data errors");
        assert!(err.message_for("?").contains("binary data"));
    }

    // ── parseAttachmentsFromPrompt ──
    #[tokio::test]
    async fn parse_constructs_formatted_prompt_with_multiple_files() {
        let tmp = TempWorkspace::new("parse-multi");
        let md = tmp.write("spec.md", "# Specification\nRules here");
        let csv = tmp.write("metrics.csv", "metric,val\nlatency,12ms\n");

        let input = format!(
            "Please compare @{md} with @{csv}",
            md = md.to_string_lossy(),
            csv = csv.to_string_lossy()
        );
        let result = parse_attachments_from_prompt(&input, tmp.path()).await;

        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        assert_eq!(result.attachments.len(), 2);
        // TS parity: cleanText is the raw input
        assert_eq!(result.clean_text, input);
        let prompt = result.prompt_for_model.expect("prompt built");
        assert!(prompt.contains("[Attached File: spec.md"));
        assert!(prompt.contains("```markdown\n# Specification"));
        assert!(prompt.contains("[Attached File: metrics.csv"));
        assert!(prompt.contains("```csv\nmetric,val"));
        assert!(prompt.contains(&input));
    }

    #[tokio::test]
    async fn parse_provides_default_instructions_when_prompt_is_only_file() {
        let tmp = TempWorkspace::new("parse-default");
        tmp.write("info.txt", "Important details");
        let result = parse_attachments_from_prompt(
            &format!("@{}", tmp.path().join("info.txt").to_string_lossy()),
            tmp.path(),
        )
        .await;
        assert_eq!(result.attachments.len(), 1);
        let prompt = result.prompt_for_model.expect("prompt built");
        assert!(prompt.contains("Please examine and summarize the attached file"));
        assert!(prompt.contains("```text\nImportant details"));
    }

    #[tokio::test]
    async fn parse_no_refs_returns_raw_input() {
        let result = parse_attachments_from_prompt("Hello world", Path::new("/")).await;
        assert_eq!(result.clean_text, "Hello world");
        assert!(result.attachments.is_empty());
        assert!(result.errors.is_empty());
        assert!(result.prompt_for_model.is_none());
    }

    #[tokio::test]
    async fn parse_collects_errors_per_failed_file() {
        let tmp = TempWorkspace::new("parse-errors");
        tmp.write("good.txt", "fine");
        let result =
            parse_attachments_from_prompt("Look at @good.txt and @missing_abc.csv", tmp.path())
                .await;
        assert_eq!(result.attachments.len(), 1);
        assert_eq!(result.errors.len(), 1);
        assert!(
            result.errors[0].starts_with("File not found: \"missing_abc.csv\" (checked path: `"),
            "exact TS error expected: {:?}",
            result.errors[0]
        );
    }

    #[tokio::test]
    async fn parse_truncates_oversized_content() {
        let tmp = TempWorkspace::new("parse-truncate");
        let total_lines: u64 = 3_100;
        let mut big = String::with_capacity((3100 * 80) as usize);
        for i in 0..total_lines {
            big.push_str(&format!("line {i}\n"));
        }
        let big_path = tmp.write("big.txt", &big);
        let total_bytes = std::fs::metadata(&big_path).unwrap().len();

        let result =
            parse_attachments_from_prompt(&format!("@{}", big_path.to_string_lossy()), tmp.path())
                .await;
        assert!(result.errors.is_empty());
        let att = &result.attachments[0];
        assert_eq!(att.line_count, 3_101); // split keeps the trailing empty line
        assert_eq!(att.is_truncated, Some(true));
        // Exact TS truncation footer: content_bytes = the first 3000 joined lines
        let first_3000: String = (0..3000)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let expected_footer = format!(
            "\n\n... [Content truncated: showing first 3000 lines ({}) of {} lines ({})]",
            format_bytes(first_3000.len() as u64),
            total_lines + 1,
            format_bytes(total_bytes),
        );
        let prompt = result.prompt_for_model.expect("prompt built");
        assert!(
            prompt.contains(&expected_footer),
            "footer missing:\n{}",
            prompt
        );
    }

    // ── findMatchingFiles ──
    #[test]
    fn find_matches_files_by_prefix() {
        let tmp = TempWorkspace::new("find-prefix");
        tmp.write("report-2024.csv", "a,b,c");
        tmp.write("report-2025.csv", "a,b,c");
        tmp.write("other.txt", "hello");

        let matches = find_matching_files("@report", tmp.path());
        assert!(matches.len() >= 2);
        assert!(matches.iter().any(|m| m.name == "report-2024.csv"));
        assert!(matches.iter().any(|m| m.name == "report-2025.csv"));
        assert!(!matches.iter().any(|m| m.name.contains("other")));
    }

    #[test]
    fn find_strips_quotes_from_query() {
        let tmp = TempWorkspace::new("find-quotes");
        tmp.write("report.csv", "a,b");
        let matches = find_matching_files("@\"report", tmp.path());
        assert!(matches.iter().any(|m| m.name == "report.csv"));
    }

    #[test]
    fn find_respects_max_results() {
        let tmp = TempWorkspace::new("find-max");
        for i in 0..12 {
            tmp.write(&format!("note-{i}.txt"), "x");
        }
        let matches = find_matching_files_max("@note", tmp.path(), 5);
        assert_eq!(matches.len(), 5);
    }

    #[test]
    fn find_skips_hidden_and_ignored_dirs() {
        let tmp = TempWorkspace::new("find-ignored");
        std::fs::create_dir_all(tmp.path().join("node_modules")).expect("mkdir");
        std::fs::write(tmp.path().join("node_modules/pkg.js"), "junk").expect("write");
        std::fs::create_dir_all(tmp.path().join(".hidden")).expect("mkdir");
        std::fs::write(tmp.path().join(".hidden/secret.txt"), "x").expect("write");
        tmp.write("real.txt", "x");

        let matches = find_matching_files("@", tmp.path());
        assert!(matches.iter().any(|m| m.name == "real.txt"));
        assert!(!matches.iter().any(|m| m.name.contains("node_modules")));
        assert!(!matches.iter().any(|m| m.name.contains("secret")));
    }

    // ── format helpers ──
    #[test]
    fn format_bytes_matches_ts_wording() {
        assert_eq!(format_bytes(500), "500 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(2_621_440), "2.5 MB"); // 1048576 * 2.5
    }

    #[test]
    fn extension_info_languages() {
        assert_eq!(get_extension_info("test.md").language, "markdown");
        assert_eq!(get_extension_info("test.json").language, "json");
        assert_eq!(get_extension_info("test.csv").language, "csv");
        assert_eq!(get_extension_info("test.txt").language, "text");
        assert_eq!(get_extension_info("test.ts").language, "typescript");
        assert_eq!(get_extension_info(".env.local").language, "shell");
        assert_eq!(get_extension_info("Dockerfile").language, "dockerfile");
        // Fallback: ext minus dots, uppercased label, 📄 icon
        let fallback = get_extension_info("archive.xyz");
        assert_eq!(fallback.language, "xyz");
        assert_eq!(fallback.icon, "📄");
        assert_eq!(fallback.extension, ".xyz");
        // Extensionless → `text`
        let no_ext = get_extension_info("LICENSE");
        assert_eq!(no_ext.language, "text");
        assert_eq!(no_ext.extension, "text");
    }

    // ── strip_attachment_refs (ATTACHMENT_REF_REMOVE_REGEX parity) ──
    #[test]
    fn strip_removes_quoted_and_plain_refs_and_trims() {
        assert_eq!(
            strip_attachment_refs("Check @a.md and @\"b c.txt\" please"),
            "Check and please"
        );
        assert_eq!(strip_attachment_refs("@a.md"), "");
        assert_eq!(strip_attachment_refs("(@summary.md) extra"), ") extra");
        assert_eq!(
            strip_attachment_refs("email user@example.com stays"),
            "email user@example.com stays"
        );
        // TS parity: `,` is NOT part of the @ref path class, so it survives
        // the removal and only whitespace gets trimmed.
        assert_eq!(strip_attachment_refs("before @a.md,"), "before,");
    }

    // ── attachment_ref_spans (UI chips + Alt+N detach source of truth) ──
    #[test]
    fn ref_spans_cover_the_at_token_byte_range() {
        let input_text = "@README.md and text";
        // "@README.md" at the start: span [0, 10), display without `@`.
        let spans = attachment_ref_spans(input_text);
        assert_eq!(spans.len(), 1);
        let (start, end, display) = &spans[0];
        assert_eq!((0, 10), (*start, *end));
        assert_eq!("README.md", display);
        assert_eq!(&input_text[*start..*end], "@README.md");
    }

    #[test]
    fn ref_spans_exclude_boundary_but_include_glued_punctuation() {
        let input_text = "(@summary.md) and @app.tsx. done";
        let spans = attachment_ref_spans(input_text);
        let (s1, e1, d1) = (spans[0].0, spans[0].1, spans[0].2.as_str());
        assert_eq!(&input_text[s1..e1], "@summary.md"); // `(` boundary excluded
        assert_eq!(d1, "summary.md");
        let (s2, e2, d2) = (spans[1].0, spans[1].1, spans[1].2.as_str());
        // Trailing `.` is glued to the token — removal takes it along.
        assert_eq!(&input_text[s2..e2], "@app.tsx.");
        assert_eq!(d2, "app.tsx");
    }

    #[test]
    fn ref_spans_dedupe_and_keep_quoted_refs_whole() {
        let input_text = "@a.md then @a.md again and @\"b c.txt\" end";
        let spans = attachment_ref_spans(input_text);
        // Same ref twice → ONE chip (first occurrence's span).
        assert_eq!(spans.len(), 2);
        assert_eq!(&input_text[spans[0].0..spans[0].1], "@a.md");
        assert_eq!(spans[0].2, "a.md");
        assert_eq!(&input_text[spans[1].0..spans[1].1], "@\"b c.txt\"");
        assert_eq!(spans[1].2, "b c.txt");
        // No @refs → no chips.
        assert!(attachment_ref_spans("email user@example.com stays").is_empty());
        assert!(attachment_ref_spans("").is_empty());
    }

    // ── file-attachments.fixes.test.ts ports ──

    #[tokio::test]
    async fn fixes_trailing_punctuation_is_stripped_from_unquoted_refs() {
        let tmp = TempWorkspace::new("fixes-punct");
        for suffix in [".", ",", "!", "?", ":", ";", "...", "\""] {
            invalidate_workspace_index(tmp.path());
            let target = tmp.write("review.md", "# Review");
            let result =
                parse_attachments_from_prompt(&format!("Check @review.md{suffix}"), tmp.path())
                    .await;
            assert!(
                result.errors.is_empty(),
                "suffix {suffix:?}: {:?}",
                result.errors
            );
            assert_eq!(result.attachments.len(), 1, "suffix {suffix:?}");
            assert_eq!(result.attachments[0].file_name, "review.md");
            assert_eq!(result.attachments[0].file_path, target.to_string_lossy());
            // second iteration rewrites mtime; remove to keep loop deterministic
            std::fs::remove_file(&target).ok();
        }
    }

    #[tokio::test]
    async fn fixes_does_not_corrupt_quoted_refs_with_punctuation() {
        let tmp = TempWorkspace::new("fixes-quoted-punct");
        tmp.write("my,note.md", "notes");
        let result = parse_attachments_from_prompt("Read @\"my,note.md\"", tmp.path()).await;
        assert!(result.errors.is_empty());
        assert_eq!(result.attachments[0].file_name, "my,note.md");
    }

    #[tokio::test]
    async fn fixes_dedupes_duplicate_refs_on_resolved_path() {
        let tmp = TempWorkspace::new("fixes-dedupe");
        tmp.write("README.md", "# Readme");
        let result = parse_attachments_from_prompt("@README.md and @./README.md", tmp.path()).await;
        assert!(result.errors.is_empty());
        assert_eq!(result.attachments.len(), 1);
        assert_eq!(result.attachments[0].file_name, "README.md");
    }

    #[tokio::test]
    async fn fixes_quoted_paths_with_spaces() {
        let tmp = TempWorkspace::new("fixes-spaces");
        tmp.write("my report.csv", "a,b\n1,2");
        let result = parse_attachments_from_prompt("@\"my report.csv\"", tmp.path()).await;
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.attachments.len(), 1);
        assert_eq!(result.attachments[0].file_name, "my report.csv");
    }

    #[tokio::test]
    async fn fixes_utf8_byte_truncation_caps_cjk() {
        let tmp = TempWorkspace::new("fixes-cjk");
        // 200,000 CJK chars = 600,000 UTF-8 bytes > 250,000 byte budget
        tmp.write("cjk.txt", &"\u{597D}".repeat(200_000));

        let file =
            read_attached_file_ref(&tmp.path().join("cjk.txt").to_string_lossy(), tmp.path())
                .await
                .expect("reads cjk");
        assert!(file.is_truncated);
        // Lossy byte truncation must stay under budget (small footer slack).
        let byte_len = file.formatted_content.len();
        assert!(
            byte_len <= (MAX_ATTACHMENT_BYTES + 200) as usize,
            "content too large: {byte_len}"
        );
        assert!(file.formatted_content.contains("[Content truncated"));
    }

    #[tokio::test]
    async fn fixes_allows_svg_attachments() {
        let tmp = TempWorkspace::new("fixes-svg");
        tmp.write(
            "icon.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        );
        let file = read_attached_file_ref("icon.svg", tmp.path())
            .await
            .expect("svg attaches");
        assert_eq!(file.info.file_name, "icon.svg");
    }

    #[tokio::test]
    async fn fixes_allows_lock_attachments() {
        let tmp = TempWorkspace::new("fixes-lock");
        tmp.write("Gemfile.lock", "GEM\n  remote: https://rubygems.org/\n");
        let file = read_attached_file_ref("Gemfile.lock", tmp.path())
            .await
            .expect("lock attaches");
        assert_eq!(file.info.file_name, "Gemfile.lock");
        assert_eq!(file.info.extension, ".lock");
    }

    #[tokio::test]
    async fn fixes_locked_read_attached_file_signature_still_works() {
        let tmp = TempWorkspace::new("locked-read");
        let file_path = tmp.write("doc.md", "# Locked");
        let att = read_attached_file(&file_path)
            .await
            .expect("reads via locked sig");
        assert_eq!(att.info.file_name, "doc.md");
        assert_eq!(att.info.language, "markdown");
        assert!(att.formatted_content.contains("# Locked"));
        assert_eq!(att.info.file_path, file_path.to_string_lossy());
    }
}
