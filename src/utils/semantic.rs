//! BM25-ranked workspace retrieval — the `semantic_search` tool core.
//!
//! `grep` finds exact strings; it cannot answer "where do we handle SSE
//! reconnects?" when the identifiers are `ChatEventQueue`, `Notify` and
//! `pop_batch`. This module indexes the workspace as overlapping line-window
//! chunks, tokenizes identifiers (camelCase / snake_case split, lowercased),
//! and ranks chunks with BM25 so natural-language questions surface the
//! relevant files without the caller guessing exact symbols.
//!
//! The index is built on demand per call (bounded: skipped dirs, file-size
//! and file-count caps below) — no embeddings service, no API key, fully
//! deterministic and offline. Pure index/search functions take plain
//! `(path, content)` documents so they are unit-testable without a
//! filesystem fixture; [`collect_workspace_docs`] is the only IO seam.

use std::collections::HashMap;
use std::path::Path;

/// Lines per chunk window.
pub const CHUNK_LINES: usize = 40;
/// Line step between chunk starts (50% overlap keeps symbols that straddle
/// a window edge retrievable in at least one chunk).
pub const CHUNK_STEP: usize = 20;
/// Max snippet lines returned per hit.
const SNIPPET_LINES: usize = 12;
/// Workspace walk caps (bounded memory for unbounded repos).
const MAX_FILES: usize = 2_000;
const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_DEPTH: usize = 10;
/// Directories never descended (mirrors the `@`-attachment index skips).
const SKIP_DIRS: &[&str] = &[
    "node_modules", ".git", "target", "dist", "venv", ".venv", "__pycache__", ".next", "build",
    ".svelte-kit", ".turbo", "coverage",
];
/// Text-bearing extensions worth indexing; extension-less files (Makefile,
/// Dockerfile, …) are included, everything else is skipped unread.
const TEXT_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "c", "h", "cpp", "hpp",
    "cc", "cs", "rb", "php", "swift", "kt", "scala", "sh", "bash", "zsh", "md", "mdx", "txt",
    "toml", "json", "yaml", "yml", "html", "css", "scss", "sql", "lua", "pl", "r", "vue", "svelte",
];

#[derive(Debug, Clone)]
struct Chunk {
    path: String,
    /// 1-based first line of the chunk in its file.
    start_line: usize,
    text: String,
    term_freq: HashMap<String, u32>,
    len: usize,
}

/// One ranked search result.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub path: String,
    pub start_line: usize,
    pub score: f64,
    pub snippet: String,
}

/// Inverted-frequency index over windowed chunks. Build with
/// [`SemanticIndex::build`], query with [`SemanticIndex::search`].
#[derive(Debug, Default)]
pub struct SemanticIndex {
    chunks: Vec<Chunk>,
    doc_freq: HashMap<String, usize>,
    avg_len: f64,
}

/// Tokenize text/code for indexing: split on non-alphanumerics and on
/// camelCase humps, lowercase, drop tokens shorter than 2 chars.
/// `ChatEventQueue` → `chat`, `event`, `queue`; `parse_user_turn` →
/// `parse`, `user`, `turn`; log levels like `WARN` stay whole.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_class = 0u8; // 0 none, 1 lower/digit, 2 upper
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if cur.len() >= 2 {
            out.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            flush(&mut cur, &mut out);
            prev_class = 0;
            continue;
        }
        let class = if c.is_uppercase() { 2 } else { 1 };
        // camelCase hump: lower/digit → Upper starts a new token. An upper
        // run followed by a lower (`XMLParser` → `XML`, `Parser`) splits
        // before the last upper when the next char lowers.
        let hump = class == 2
            && (prev_class == 1
                || (prev_class == 2
                    && i + 1 < chars.len()
                    && chars[i + 1].is_lowercase()));
        if hump {
            flush(&mut cur, &mut out);
        }
        cur.extend(c.to_lowercase());
        prev_class = class;
    }
    flush(&mut cur, &mut out);
    out
}

impl SemanticIndex {
    /// Build the index from `(display_path, content)` documents.
    pub fn build(docs: &[(String, String)]) -> Self {
        let mut chunks: Vec<Chunk> = Vec::new();
        let mut doc_freq: HashMap<String, usize> = HashMap::new();
        for (path, content) in docs {
            let lines: Vec<&str> = content.lines().collect();
            if lines.is_empty() {
                continue;
            }
            let mut start = 0usize;
            loop {
                let end = (start + CHUNK_LINES).min(lines.len());
                let text = lines[start..end].join("\n");
                let tokens = tokenize(&text);
                if tokens.len() >= 2 {
                    let mut term_freq: HashMap<String, u32> = HashMap::new();
                    for t in &tokens {
                        *term_freq.entry(t.clone()).or_default() += 1;
                    }
                    for term in term_freq.keys() {
                        *doc_freq.entry(term.clone()).or_default() += 1;
                    }
                    chunks.push(Chunk {
                        path: path.clone(),
                        start_line: start + 1,
                        text,
                        len: tokens.len(),
                        term_freq,
                    });
                }
                if end == lines.len() {
                    break;
                }
                start += CHUNK_STEP;
            }
        }
        let avg_len = if chunks.is_empty() {
            0.0
        } else {
            chunks.iter().map(|c| c.len).sum::<usize>() as f64 / chunks.len() as f64
        };
        Self { chunks, doc_freq, avg_len }
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// BM25-rank chunks for `query` (k1 = 1.5, b = 0.75). Returns at most
    /// `limit` hits with score > 0, best first; ties break on (path, line)
    /// so results are deterministic across runs.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if self.chunks.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut terms = tokenize(query);
        terms.sort();
        terms.dedup();
        if terms.is_empty() {
            return Vec::new();
        }
        const K1: f64 = 1.5;
        const B: f64 = 0.75;
        let n = self.chunks.len() as f64;
        let idf = |term: &str| -> f64 {
            let df = *self.doc_freq.get(term).unwrap_or(&0) as f64;
            if df == 0.0 {
                return 0.0;
            }
            (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
        };
        let mut scored: Vec<(usize, f64)> = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            let mut score = 0.0f64;
            for term in &terms {
                let Some(&tf) = chunk.term_freq.get(term) else { continue };
                let tf = tf as f64;
                let denom = tf + K1 * (1.0 - B + B * chunk.len as f64 / self.avg_len.max(1.0));
                score += idf(term) * (tf * (K1 + 1.0)) / denom;
            }
            if score > 0.0 {
                scored.push((idx, score));
            }
        }
        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| self.chunks[a.0].path.cmp(&self.chunks[b.0].path))
                .then_with(|| self.chunks[a.0].start_line.cmp(&self.chunks[b.0].start_line))
        });
        scored.truncate(limit);
        scored
            .into_iter()
            .map(|(idx, score)| {
                let chunk = &self.chunks[idx];
                SearchHit {
                    path: chunk.path.clone(),
                    start_line: chunk.start_line,
                    score,
                    snippet: snippet_of(&chunk.text),
                }
            })
            .collect()
    }
}

fn snippet_of(text: &str) -> String {
    let mut lines = text.lines();
    let head: Vec<&str> = lines.by_ref().take(SNIPPET_LINES).collect();
    let mut out = head.join("\n");
    if lines.next().is_some() {
        out.push_str("\n…");
    }
    out
}

/// Render hits for the model: one block per hit, ranked, with `path:line`.
pub fn format_hits(query: &str, hits: &[SearchHit], chunk_count: usize) -> String {
    if hits.is_empty() {
        return format!(
            "semantic_search: no chunks matched {query:?} across {chunk_count} indexed chunks. \
             Try different terms (function names, concepts, error strings)."
        );
    }
    let mut out = String::with_capacity(1024);
    out.push_str(&format!(
        "semantic_search: {} hit(s) for {query:?} (BM25 over {chunk_count} chunks, best first)\n",
        hits.len()
    ));
    for hit in hits {
        out.push_str(&format!(
            "\n## {}:{} (score {:.2})\n```\n{}\n```\n",
            hit.path, hit.start_line, hit.score, hit.snippet
        ));
    }
    out
}

/// Collect `(display_path, content)` documents under `root` (bounded walk;
/// display paths are relative to `root`'s parent computation in the caller —
/// here: relative to `root` itself so hits read `src/chat.rs:120`).
pub fn collect_workspace_docs(root: &Path) -> Vec<(String, String)> {
    let mut docs = Vec::new();
    let walker = walkdir::WalkDir::new(root)
        .max_depth(MAX_DEPTH)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_dir() {
                if SKIP_DIRS.contains(&name.as_ref()) {
                    return false;
                }
                // Hidden dirs are skipped (dotfiles at file level still pass
                // the extension check below only when text-shaped).
                if name.starts_with('.') {
                    return false;
                }
            }
            true
        });
    for entry in walker {
        if docs.len() >= MAX_FILES {
            break;
        }
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !is_indexable_path(path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(path) else { continue };
        let display = pathdiff_display(root, path);
        docs.push((display, content));
    }
    docs
}

fn is_indexable_path(path: &Path) -> bool {
    // Dotfiles (`.env`) are never indexed — retrieval must not become a
    // secret-scraping side channel (redaction is the second line).
    if path
        .file_name()
        .map(|n| n.to_string_lossy().starts_with('.'))
        .unwrap_or(false)
    {
        return false;
    }
    match path.extension().and_then(|e| e.to_str()) {
        None => true,
        Some(ext) => TEXT_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)),
    }
}

fn pathdiff_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}

/// Convenience used by the executor: collect + build + search in one
/// blocking-friendly call. Hit paths are relative to `root`; callers that
/// searched a subdirectory prefix them for display.
pub fn search_workspace(root: &Path, query: &str, limit: usize) -> (Vec<SearchHit>, usize) {
    let docs = collect_workspace_docs(root);
    let index = SemanticIndex::build(&docs);
    let hits = index.search(query, limit);
    (hits, index.chunk_count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(p, c)| (p.to_string(), c.to_string())).collect()
    }

    #[test]
    fn tokenizes_camel_snake_and_plain_words() {
        assert_eq!(tokenize("ChatEventQueue"), vec!["chat", "event", "queue"]);
        assert_eq!(tokenize("parse_user_turn"), vec!["parse", "user", "turn"]);
        assert_eq!(tokenize("XMLParser2"), vec!["xml", "parser2"]);
        assert_eq!(tokenize("a I x"), Vec::<String>::new());
        assert_eq!(tokenize("SSE reconnect drops"), vec!["sse", "reconnect", "drops"]);
    }

    #[test]
    fn ranks_relevant_chunk_first_for_natural_language_query() {
        let index = SemanticIndex::build(&docs(&[
            (
                "src/web/sse.rs",
                "pub fn pop_batch(queue: &ChatEventQueue) -> Vec<Frame> {\n    queue.drain(..)\n}\n\
                 /// Coalesce a burst of stream deltas before SSE fan-out.\nfn coalesce(frames: Vec<Frame>) {}",
            ),
            (
                "src/utils/text.rs",
                "pub fn trim_tail(s: &str) -> &str { s.trim_end() }\npub fn word_count(s: &str) -> usize { s.split_whitespace().count() }",
            ),
            (
                "src/services/cache.rs",
                "pub struct GrantCache;\nimpl GrantCache { pub fn has_grant(&self, key: &str) -> bool { false } }",
            ),
        ]));
        let hits = index.search("where do we coalesce stream deltas before fan-out", 3);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].path, "src/web/sse.rs");
        assert!(hits[0].score > 0.0);
        assert!(hits[0].snippet.contains("pop_batch") || hits[0].snippet.contains("coalesce"));
    }

    #[test]
    fn exact_identifier_query_still_works_and_no_match_is_empty() {
        let index = SemanticIndex::build(&docs(&[
            ("a.rs", "fn frobnicate_cache() {}\nfn other() {}"),
            ("b.rs", "fn unrelated() {}"),
        ]));
        let hits = index.search("frobnicateCache", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "a.rs");
        assert!(index.search("zzzqqqnomatch", 5).is_empty());
        assert!(index.search("   ", 5).is_empty());
    }

    #[test]
    fn chunks_long_files_with_overlap_and_line_numbers() {
        let mut content = String::new();
        for i in 0..80 {
            content.push_str(&format!("line{i} filler token{i}\n"));
        }
        content.push_str("needle_zebra_term appears here\n");
        let index = SemanticIndex::build(&docs(&[("big.rs", &content)]));
        assert!(index.chunk_count() > 1);
        let hits = index.search("needle zebra term", 5);
        assert!(!hits.is_empty());
        // The hit must point near the end of the file, not at line 1.
        assert!(hits[0].start_line > 40, "start_line={}", hits[0].start_line);
    }

    #[test]
    fn collect_skips_junk_dirs_and_dotfiles() {
        let base = std::env::temp_dir().join(format!("nexus-semantic-test-{}", uuid::Uuid::new_v4()));
        let src = base.join("src");
        let junk = base.join("node_modules");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&junk).unwrap();
        std::fs::create_dir_all(base.join(".git")).unwrap();
        std::fs::write(src.join("main.rs"), "fn main() { println!(\"hi\"); }").unwrap();
        std::fs::write(junk.join("pkg.js"), "module.exports = 1;").unwrap();
        std::fs::write(base.join(".env"), "GEMINI_API_KEY=supersecretvalue").unwrap();
        std::fs::write(base.join("blob.bin"), vec![0u8, 1, 2, 3]).unwrap();

        let docs = collect_workspace_docs(&base);
        let paths: Vec<&str> = docs.iter().map(|(p, _)| p.as_str()).collect();
        assert!(paths.contains(&"src/main.rs"), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("node_modules")), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains(".env")), "{paths:?}");
        assert!(!paths.iter().any(|p| p.ends_with(".bin")), "{paths:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn format_hits_is_deterministic_and_handles_empty() {
        let empty = format_hits("nothing", &[], 12);
        assert!(empty.contains("no chunks matched"), "{empty}");
        let hit = SearchHit {
            path: "src/a.rs".into(),
            start_line: 7,
            score: 2.5,
            snippet: "fn a() {}".into(),
        };
        let rendered = format_hits("a", std::slice::from_ref(&hit), 3);
        assert!(rendered.contains("src/a.rs:7"), "{rendered}");
        assert!(rendered.contains("fn a() {}"), "{rendered}");
    }
}
