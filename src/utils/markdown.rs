//! Markdown parser & sentence normalizer (port of `utils/markdown.ts`).
//!
//! Port 1:1 against the TypeScript source; the `regex` crate has no
//! lookaround, so the two lookbehind rules (CommonMark intraword-underscore
//! emphasis guard, the `TOKEN_REGEX` inline alternation) are implemented as
//! manual scanners with identical leftmost-first semantics.

use crate::types::{
    ALERT_CAUTION, ALERT_IMPORTANT, ALERT_NOTE, ALERT_TIP, ALERT_WARNING, ContentBlock,
    InlineSegment, TableAlign,
};
use once_cell::sync::Lazy;
use regex::Regex;

// ── Precompiled regexes (performance contract §4) ───────────────────────────

static ANSI_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").unwrap());
static MD_TRIPLE_ASTERISK: Lazy<Regex> = Lazy::new(|| Regex::new(r"\*\*\*(.*?)\*\*\*").unwrap());
static MD_BOLD_ASTERISK: Lazy<Regex> = Lazy::new(|| Regex::new(r"\*\*(.*?)\*\*").unwrap());
static MD_ITALIC_ASTERISK: Lazy<Regex> = Lazy::new(|| Regex::new(r"\*(.*?)\*").unwrap());
static MD_TRIPLE_UNDERSCORE: Lazy<Regex> = Lazy::new(|| Regex::new(r"___(.*?)___").unwrap());
static MD_BOLD_UNDERSCORE: Lazy<Regex> = Lazy::new(|| Regex::new(r"__(.*?)__").unwrap());
static MD_STRIKETHROUGH: Lazy<Regex> = Lazy::new(|| Regex::new(r"~~(.*?)~~").unwrap());
static MD_INLINE_CODE: Lazy<Regex> = Lazy::new(|| Regex::new(r"`([^`]+)`").unwrap());
static MD_LINK: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
static HEADING_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(#{1,6})\s+(.+)$").unwrap());
static HEADING_START_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^#{1,6}\s+").unwrap());
static HR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?:---|\*\*\*|___)\s*$").unwrap());
static TASK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(\s*)(?:[-*+]|\d+\.)\s+\[([ xX])\]\s+(.+)$").unwrap());
static TASK_START_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(\s*)(?:[-*+]|\d+\.)\s+\[[ xX]\]\s+").unwrap());
static ORDERED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\s*)(\d+)\.\s+(.+)$").unwrap());
static ORDERED_START_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\s*)(\d+)\.\s+").unwrap());
static BULLET_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\s*)[-*+]\s+(.+)$").unwrap());
static BULLET_START_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\s*)[-*+]\s+").unwrap());
static ALERT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^>\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]").unwrap());
static NEWLINE_RUN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());

/// Strip ANSI escape sequences so length math stays correct.
/// Port of `/\u001B\[[0-9;]*[A-Za-z]/g`.
pub fn strip_ansi_escapes(text: &str) -> String {
    ANSI_RE.replace_all(text, "").into_owned()
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Port of the lookbehind rule `(?<!\w)_(\S[^_]*?)_(?!\w)` → `$1`.
/// Manual scanner: opening `_` is guarded by a non-word char before it,
/// the content starts with a non-space char, cannot contain `_` (after the
/// optional `\S == '_'` first byte), and closes before a word char.
fn strip_intraword_underscores(text: &str) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0usize; // byte offset of the not-yet-copied prefix
    let mut i = 0usize;
    while i < n {
        if chars[i].1 == '_' {
            let guarded = i == 0 || !is_word_char(chars[i - 1].1);
            if guarded && i + 1 < n && !chars[i + 1].1.is_whitespace() {
                let mut j = i + 2;
                while j < n && chars[j].1 != '_' {
                    j += 1;
                }
                if j < n && (j + 1 >= n || !is_word_char(chars[j + 1].1)) {
                    out.push_str(&text[copied..chars[i].0]);
                    out.push_str(&text[chars[i + 1].0..chars[j].0]);
                    copied = chars[j].0 + 1;
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out.push_str(&text[copied..]);
    out
}

/// Remove markdown syntax characters to calculate visible length for layout.
/// Emphasis guards mirror CommonMark: intraword underscores (`my_var_name`)
/// are NOT emphasis markers, so they must survive stripping.
pub fn strip_markdown(text: &str) -> String {
    let s = strip_ansi_escapes(text);
    let s = MD_TRIPLE_ASTERISK.replace_all(&s, "$1");
    let s = MD_BOLD_ASTERISK.replace_all(&s, "$1");
    let s = MD_ITALIC_ASTERISK.replace_all(&s, "$1");
    let s = MD_TRIPLE_UNDERSCORE.replace_all(&s, "$1");
    let s = MD_BOLD_UNDERSCORE.replace_all(&s, "$1");
    let s = strip_intraword_underscores(&s);
    let s = MD_STRIKETHROUGH.replace_all(&s, "$1");
    let s = MD_INLINE_CODE.replace_all(&s, "$1");
    MD_LINK.replace_all(&s, "$1").into_owned()
}

/// Normalizes paragraph/list text for terminal wrapping: soft single
/// newlines → spaces, hard breaks (`  \n`) preserved, `>2` newlines → `\n\n`.
pub fn normalize_paragraph_text(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut result = String::with_capacity(normalized.len() + 16);

    for i in 0..lines.len() {
        let cur = lines[i];
        if cur.ends_with("  ") {
            // `cur.replace(/ {2,}$/, '')` — drop the trailing space run.
            result.push_str(cur.trim_end_matches(' '));
            result.push('\n');
        } else {
            result.push_str(cur);
            if i + 1 < lines.len() && !lines[i + 1].trim().is_empty() {
                result.push(' ');
            } else if i + 1 < lines.len() {
                result.push('\n');
            }
        }
    }

    NEWLINE_RUN_RE
        .replace_all(&result, "\n\n")
        .trim()
        .to_string()
}

// ── Inline tokenizer ────────────────────────────────────────────────────────
//
// Port of TOKEN_REGEX with the SAME alternation order & capture semantics:
//   1. `code`            2. ***bold_italic***   3. ___bold_italic___
//   4. **bold**          5. __bold__            6. *italic*   (no flank *)
//   7. _italic_          (no [\w_] flanks)      8. ~~strike~~
//   9. [text](url)                              10. <https://url>

fn first_eq(chars: &[(usize, char)], from: usize, target: char) -> Option<usize> {
    (from..chars.len()).find(|&k| chars[k].1 == target)
}

/// Single greedy-terminated-content matcher used by branches 1–8:
/// the content class excludes the terminator, so the closer is always the
/// first occurrence after the opener; only flank/closer conditions vary.
#[allow(clippy::too_many_arguments)]
fn terminated(
    chars: &[(usize, char)],
    text: &str,
    i: usize,
    n: usize,
    open_len: usize,
    term: char,
    close_len: usize,
    flanked: bool,
) -> Option<(usize, String)> {
    // `open_len` opening chars already verified by the caller.
    let content_start = i + open_len;
    let j = first_eq(chars, content_start, term)?;
    if j == content_start {
        return None; // content class needs at least one char
    }
    if close_len == 2 {
        if j + 1 >= n || chars[j + 1].1 != term {
            return None;
        }
    }
    if flanked {
        // `(?!\term)` style lookahead — passes at end-of-text.
        if j + 1 < n && (chars[j + 1].1 == term || (term == '_' && is_word_char(chars[j + 1].1))) {
            return None;
        }
    }
    Some((
        j + close_len,
        text[chars[content_start].0..chars[j].0].to_string(),
    ))
}

fn try_inline_match(
    chars: &[(usize, char)],
    i: usize,
    text: &str,
) -> Option<(usize, InlineSegment)> {
    let n = chars.len();
    if i >= n {
        return None;
    }
    let c0 = chars[i].1;

    // 1. `` `([^`]+)` ``
    if c0 == '`' {
        if let Some((end, content)) = terminated(chars, text, i, n, 1, '`', 1, false) {
            return Some((end, InlineSegment::Code { content }));
        }
        return None;
    }

    // 2. `\*\*\*([^*]+)\*\*\*`
    if c0 == '*'
        && chars.get(i + 1).map(|&(_, ch)| ch) == Some('*')
        && chars.get(i + 2).map(|&(_, ch)| ch) == Some('*')
    {
        if let Some((end, content)) = terminated(chars, text, i, n, 3, '*', 3, false) {
            return Some((end, InlineSegment::BoldItalic { content }));
        }
        // fall through: `**` / `*` alternatives may still match
        if let Some((end, content)) = terminated(chars, text, i, n, 2, '*', 2, false) {
            return Some((end, InlineSegment::Bold { content }));
        }
        if let Some((end, content)) = terminated_italic_asterisk(chars, text, i, n) {
            return Some((end, InlineSegment::Italic { content }));
        }
        return None;
    }
    // Closing `***` runs that skipped alternatives 2 must not restart here.

    // 3. `___([^_]+)___`
    if c0 == '_'
        && chars.get(i + 1).map(|&(_, ch)| ch) == Some('_')
        && chars.get(i + 2).map(|&(_, ch)| ch) == Some('_')
    {
        if let Some((end, content)) = terminated(chars, text, i, n, 3, '_', 3, false) {
            return Some((end, InlineSegment::BoldItalic { content }));
        }
        if let Some((end, content)) = terminated(chars, text, i, n, 2, '_', 2, false) {
            return Some((end, InlineSegment::Bold { content }));
        }
        if let Some((end, content)) = terminated_italic_underscore(chars, text, i, n) {
            return Some((end, InlineSegment::Italic { content }));
        }
        return None;
    }

    // 4. `\*\*([^*]+)\*\*`
    if c0 == '*' && chars.get(i + 1).map(|&(_, ch)| ch) == Some('*') {
        if let Some((end, content)) = terminated(chars, text, i, n, 2, '*', 2, false) {
            return Some((end, InlineSegment::Bold { content }));
        }
        if let Some((end, content)) = terminated_italic_asterisk(chars, text, i, n) {
            return Some((end, InlineSegment::Italic { content }));
        }
        return None;
    }

    // 5. `__([^_]+)__`
    if c0 == '_' && chars.get(i + 1).map(|&(_, ch)| ch) == Some('_') {
        if let Some((end, content)) = terminated(chars, text, i, n, 2, '_', 2, false) {
            return Some((end, InlineSegment::Bold { content }));
        }
        if let Some((end, content)) = terminated_italic_underscore(chars, text, i, n) {
            return Some((end, InlineSegment::Italic { content }));
        }
        return None;
    }

    // 6. `(?<!\*)\*([^*]+)\*(?!\*)`
    if c0 == '*' {
        if let Some((end, content)) = terminated_italic_asterisk(chars, text, i, n) {
            return Some((end, InlineSegment::Italic { content }));
        }
        return None;
    }

    // 7. `(?<![\w_])_([^_]+)_(?![\w_])`
    if c0 == '_' {
        if let Some((end, content)) = terminated_italic_underscore(chars, text, i, n) {
            return Some((end, InlineSegment::Italic { content }));
        }
        return None;
    }

    // 8. `~~([^~]+)~~`
    if c0 == '~' && chars.get(i + 1).map(|&(_, ch)| ch) == Some('~') {
        if let Some((end, content)) = terminated(chars, text, i, n, 2, '~', 2, false) {
            return Some((end, InlineSegment::Strikethrough { content }));
        }
        return None;
    }

    // 9. `\[([^\]]+)\]\(([^)]+)\)`
    if c0 == '[' {
        if let Some(k) = first_eq(chars, i + 1, ']') {
            if k > i + 1 && chars.get(k + 1).map(|&(_, ch)| ch) == Some('(') {
                if let Some(end) = first_eq(chars, k + 2, ')') {
                    if end > k + 2 {
                        let content = text[chars[i + 1].0..chars[k].0].to_string();
                        let url = text[chars[k + 2].0..chars[end].0].to_string();
                        return Some((end + 1, InlineSegment::Link { content, url }));
                    }
                }
            }
        }
        return None;
    }

    // 10. `<(https?:\/\/[^>]+)>`
    if c0 == '<' {
        let rest = &chars[i..];
        let is_https = rest.len() >= 9
            && chars[i + 1].1 == 'h'
            && chars[i + 2].1 == 't'
            && chars[i + 3].1 == 't'
            && chars[i + 4].1 == 'p'
            && chars[i + 5].1 == 's'
            && chars[i + 6].1 == ':'
            && chars[i + 7].1 == '/'
            && chars[i + 8].1 == '/';
        let has_http = rest.len() >= 8
            && chars[i + 1].1 == 'h'
            && chars[i + 2].1 == 't'
            && chars[i + 3].1 == 't'
            && chars[i + 4].1 == 'p'
            && chars[i + 5].1 == ':'
            && chars[i + 6].1 == '/'
            && chars[i + 7].1 == '/';
        if !is_https && !has_http {
            return None;
        }
        let url_start = if is_https {
            i + 9
        } else if has_http {
            i + 8
        } else {
            0
        };
        if let Some(end) = first_eq(chars, url_start, '>') {
            if end > url_start {
                // Group 12 spans the whole `<https?://…>` interior.
                let url = text[chars[i + 1].0..chars[end].0].to_string();
                return Some((
                    end + 1,
                    InlineSegment::Link {
                        content: url.clone(),
                        url,
                    },
                ));
            }
        }
        return None;
    }

    None
}

/// `(?<!\*)\*([^*]+)\*(?!\*)` — flanked-run matcher for the asterisk form.
fn terminated_italic_asterisk(
    chars: &[(usize, char)],
    text: &str,
    i: usize,
    n: usize,
) -> Option<(usize, String)> {
    // Lookbehind: the char before must not be `*`.
    if i > 0 && chars[i - 1].1 == '*' {
        return None;
    }
    let content_start = i + 1;
    let j = first_eq(chars, content_start, '*')?;
    if j == content_start {
        return None;
    }
    // Lookahead: next char must not be `*` (end-of-text passes).
    if j + 1 < n && chars[j + 1].1 == '*' {
        return None;
    }
    Some((j + 1, text[chars[content_start].0..chars[j].0].to_string()))
}

/// `(?<![\w_])_([^_]+)_(?![\w_])` — flanked-run matcher for underscore form.
fn terminated_italic_underscore(
    chars: &[(usize, char)],
    text: &str,
    i: usize,
    n: usize,
) -> Option<(usize, String)> {
    if i > 0 && is_word_char(chars[i - 1].1) {
        return None;
    }
    let content_start = i + 1;
    let j = first_eq(chars, content_start, '_')?;
    if j == content_start {
        return None;
    }
    if j + 1 < n && is_word_char(chars[j + 1].1) {
        return None;
    }
    Some((j + 1, text[chars[content_start].0..chars[j].0].to_string()))
}

/// Tokenize inline markdown (bold, italic, bold+italic, code, strikethrough, links).
pub fn parse_inline(text: &str) -> Vec<InlineSegment> {
    let mut segments: Vec<InlineSegment> = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();

    let mut last = 0usize; // byte offset
    let mut i = 0usize;
    while i < n {
        if let Some((end_idx, seg)) = try_inline_match(&chars, i, text) {
            let start_byte = chars[i].0;
            if start_byte > last {
                segments.push(InlineSegment::Text {
                    content: text[last..start_byte].to_string(),
                });
            }
            segments.push(seg);
            let (end_byte, _) = chars[end_idx - 1];
            last = end_byte + chars[end_idx - 1].1.len_utf8();
            i = end_idx;
        } else {
            i += 1;
        }
    }

    if last < text.len() {
        segments.push(InlineSegment::Text {
            content: text[last..].to_string(),
        });
    }

    if segments.is_empty() {
        segments.push(InlineSegment::Text {
            content: text.to_string(),
        });
    }

    segments
}

// ── Block parser ───────────────────────────────────────────────────────────

/// The one normalization both the parser and incremental consumers agree
/// on: CRLF/CR folded to LF before any line splitting.
pub(crate) fn normalize_markdown(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn is_table_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.chars().count() > 2
}

/// Drop the first and the last char of `s` (JS `slice(1, -1)`).
fn inner_slice(s: &str) -> &str {
    let mut indices = s.char_indices();
    match indices.next() {
        Some((start, _)) => {
            let last_offset = s[start + 1..]
                .char_indices()
                .last()
                .map(|(rel, _)| start + 1 + rel);
            match last_offset {
                Some(end) => &s[start + 1..end],
                None => "",
            }
        }
        None => "",
    }
}

/// GFM allows literal pipes inside cells as `` — split on unescaped pipes.
fn split_unescaped_row(line: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::with_capacity(line.len());
    let mut prev_backslash = false;
    for c in line.chars() {
        if c == '|' && !prev_backslash {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        prev_backslash = c == '\\';
    }
    parts.push(cur);
    parts.into_iter().map(|cell| unescape_pipe(&cell)).collect()
}

/// `replace(/\\\|/g, '|')` on one split cell.
fn unescape_pipe(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let mut it = cell.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' && it.peek() == Some(&'|') {
            it.next();
            out.push('|');
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_row_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    split_unescaped_row(inner_slice(trimmed))
        .into_iter()
        .map(|c| c.trim().to_string())
        .collect()
}

pub(crate) fn is_table_delimiter(line: &str) -> bool {
    let trimmed = line.trim();
    if !is_table_row(trimmed) {
        return false;
    }
    let cells = split_unescaped_row(inner_slice(trimmed));
    !cells.is_empty()
        && cells.iter().all(|c| {
            c.chars()
                .all(|ch| ch.is_whitespace() || ch == ':' || ch == '-')
                && c.contains('-')
        })
}

fn parse_alignment(cell: &str) -> TableAlign {
    let trimmed = cell.trim();
    if trimmed.starts_with(':') && trimmed.ends_with(':') {
        return TableAlign::Center;
    }
    if trimmed.ends_with(':') {
        return TableAlign::Right;
    }
    TableAlign::Left
}

/// Port of `FENCE_RE = /^(`{3,})(.*)$/` on an already-trimmed line.
pub(crate) fn fence_match(trimmed: &str) -> Option<(usize, &str)> {
    let run = trimmed.chars().take_while(|&c| c == '`').count();
    if run < 3 {
        return None;
    }
    Some((run, trimmed[run..].trim()))
}

pub(crate) fn is_block_start(line: &str, next_line: Option<&str>) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with("```") {
        return true;
    }
    if HEADING_START_RE.is_match(trimmed) {
        return true;
    }
    if HR_RE.is_match(trimmed) {
        return true;
    }
    if trimmed.starts_with('>') {
        return true;
    }
    if TASK_START_RE.is_match(line) {
        return true;
    }
    if ORDERED_START_RE.is_match(line) {
        return true;
    }
    if BULLET_START_RE.is_match(line) {
        return true;
    }
    if is_table_row(trimmed) && next_line.is_some_and(is_table_delimiter) {
        return true;
    }
    false
}

fn alert_const(name: &str) -> &'static str {
    match name {
        "NOTE" => ALERT_NOTE,
        "TIP" => ALERT_TIP,
        "IMPORTANT" => ALERT_IMPORTANT,
        "WARNING" => ALERT_WARNING,
        _ => ALERT_CAUTION,
    }
}

/// Full-line markdown parser → ContentBlock stream (heads, lists, code
/// fences, tables with alignment rows, blockquote alerts incl. GitHub
/// alerts NOTE/TIP/IMPORTANT/WARNING/CAUTION, rules).
pub fn parse_markdown(text: &str) -> Vec<ContentBlock> {
    let mut blocks: Vec<ContentBlock> = Vec::new();
    // CRLF must be normalized before splitting: stray \r characters otherwise
    // leak into block content and corrupt terminal rendering.
    let normalized = normalize_markdown(text);
    let lines: Vec<&str> = normalized.split('\n').collect();
    let len = lines.len();
    let mut i = 0usize;

    while i < len {
        let line = lines[i];
        let trimmed = line.trim();

        // ── 1. Empty lines ─────────────────────
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // ── 2. Fenced Code Block ───────────────
        // The closing fence must be a backtick run at least as long as the
        // opener's (CommonMark). Inner fences inside a longer opener stay
        // content instead of terminating the block early.
        if let Some((fence_len, info)) = fence_match(trimmed) {
            let language = if info.is_empty() {
                None
            } else {
                match info.trim_matches('`') {
                    "" => None,
                    stripped => Some(stripped.to_string()),
                }
            };
            let mut code_lines: Vec<&str> = Vec::new();
            i += 1;
            while i < len {
                let candidate = lines[i].trim();
                if let Some((close_len, close_info)) = fence_match(candidate) {
                    if close_len >= fence_len && close_info.is_empty() {
                        i += 1; // consume the closing fence
                        break;
                    }
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(ContentBlock::CodeBlock {
                language,
                content: code_lines.join("\n"),
            });
            continue;
        }

        // ── 3. Horizontal Rule ─────────────────
        if HR_RE.is_match(trimmed) {
            blocks.push(ContentBlock::HorizontalRule);
            i += 1;
            continue;
        }

        // ── 4. Tables ──────────────────────────
        if is_table_row(trimmed) && i + 1 < len && is_table_delimiter(lines[i + 1]) {
            let headers = parse_row_cells(trimmed);
            let alignments = parse_row_cells(lines[i + 1])
                .iter()
                .map(|c| parse_alignment(c))
                .collect();
            i += 2;

            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < len && is_table_row(lines[i]) {
                rows.push(parse_row_cells(lines[i]));
                i += 1;
            }

            blocks.push(ContentBlock::Table {
                headers,
                alignments,
                rows,
            });
            continue;
        }

        // ── 5. Blockquotes & GitHub Alerts ─────
        if trimmed.starts_with('>') {
            let mut quote_lines: Vec<String> = Vec::new();
            let mut alert_type: Option<&'static str> = None;

            if let Some(caps) = ALERT_RE.captures(trimmed) {
                alert_type = Some(alert_const(&caps[1].to_ascii_uppercase()));
                i += 1;
            }

            while i < len && lines[i].trim().starts_with('>') {
                let t = lines[i].trim();
                // `replace(/^>\s?/, '')` — drop '>' plus one optional space.
                let rest = &t[1..];
                let cleaned = match rest.chars().next() {
                    Some(c) if c.is_whitespace() => &rest[c.len_utf8()..],
                    _ => rest,
                };
                quote_lines.push(cleaned.to_string());
                i += 1;
            }

            blocks.push(ContentBlock::Blockquote {
                content: quote_lines.join("\n"),
                alert_type: alert_type.map(str::to_string),
            });
            continue;
        }

        // ── 6. Headings (Levels 1–6) ───────────
        if let Some(caps) = HEADING_RE.captures(line) {
            blocks.push(ContentBlock::Heading {
                content: caps[2].trim().to_string(),
                level: caps[1].chars().count() as u8,
            });
            i += 1;
            continue;
        }

        // ── 7. Task Lists ──────────────────────
        if let Some(caps) = TASK_RE.captures(line) {
            let indent_ws = caps[1].chars().count();
            blocks.push(ContentBlock::ListItem {
                content: normalize_paragraph_text(caps[3].trim()),
                ordered: false,
                number: 0,
                checked: Some(caps[2].eq_ignore_ascii_case("x")),
                indent: (indent_ws / 2) as u8,
            });
            i += 1;
            continue;
        }

        // ── 8. Numbered Lists ──────────────────
        if let Some(caps) = ORDERED_RE.captures(line) {
            let indent_ws = caps[1].chars().count();
            blocks.push(ContentBlock::ListItem {
                content: normalize_paragraph_text(caps[3].trim()),
                ordered: true,
                number: caps[2].parse::<u32>().unwrap_or(0),
                checked: None,
                indent: (indent_ws / 2) as u8,
            });
            i += 1;
            continue;
        }

        // ── 9. Bulleted Lists ──────────────────
        if let Some(caps) = BULLET_RE.captures(line) {
            let indent_ws = caps[1].chars().count();
            blocks.push(ContentBlock::ListItem {
                content: normalize_paragraph_text(caps[2].trim()),
                ordered: false,
                number: 0,
                checked: None,
                indent: (indent_ws / 2) as u8,
            });
            i += 1;
            continue;
        }

        // ── 10. Paragraphs ─────────────────────
        let mut para_lines: Vec<&str> = vec![line];
        i += 1;
        while i < len
            && !lines[i].trim().is_empty()
            && !is_block_start(lines[i], lines.get(i + 1).copied())
        {
            para_lines.push(lines[i]);
            i += 1;
        }

        blocks.push(ContentBlock::Paragraph {
            content: normalize_paragraph_text(&para_lines.join("\n")),
        });
    }

    blocks
}

// ── Tests (ports of markdown.test.ts + markdown-fixes.test.ts) ─────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markdown_formatting_correctly() {
        assert_eq!(
            strip_markdown("**bold** and *italic* and `code`"),
            "bold and italic and code"
        );
        assert_eq!(strip_markdown("[link](https://example.com)"), "link");
        assert_eq!(strip_markdown("~~strike~~"), "strike");
    }

    #[test]
    fn normalizes_soft_line_breaks_into_continuous_sentences() {
        let raw = "This is a long sentence\nthat the model broke across lines\nfor formatting.";
        assert_eq!(
            normalize_paragraph_text(raw),
            "This is a long sentence that the model broke across lines for formatting."
        );
    }

    #[test]
    fn preserves_intentional_hard_line_breaks() {
        let raw = "First line with hard break  \nSecond line.";
        assert_eq!(
            normalize_paragraph_text(raw),
            "First line with hard break\nSecond line."
        );
    }

    #[test]
    fn parses_blockquotes_and_alerts() {
        let md = "> [!NOTE]\n> This is a note alert";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 1);
        assert!(
            matches!(&blocks[0], ContentBlock::Blockquote { alert_type: Some(alert), .. } if alert == "NOTE")
        );
    }

    #[test]
    fn parses_code_blocks() {
        let md = "```typescript\nconst x: number = 42;\n```";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            ContentBlock::CodeBlock { language, content } => {
                assert_eq!(language.as_deref(), Some("typescript"));
                assert_eq!(content, "const x: number = 42;");
            }
            other => panic!("expected code_block, got {other:?}"),
        }
    }

    #[test]
    fn parses_tables() {
        let md = "| Header 1 | Header 2 |\n| :--- | ---: |\n| Cell 1 | Cell 2 |";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            ContentBlock::Table { headers, rows, .. } => {
                assert_eq!(headers, &["Header 1", "Header 2"]);
                assert_eq!(rows[0], &["Cell 1".to_string(), "Cell 2".to_string()]);
            }
            other => panic!("expected table, got {other:?}"),
        }
    }

    // ── markdown-fixes.test.ts ──

    #[test]
    fn normalizes_crlf_so_stray_cr_never_leaks() {
        let result = normalize_paragraph_text("first\r\nsecond");
        assert!(!result.contains('\r'));
        assert_eq!(result, "first second");
    }

    #[test]
    fn does_not_terminate_longer_fence_on_inner_shorter_fence() {
        let md = "````markdown\n# Inner\n```\nstill inside\n````\nafter";
        let blocks = parse_markdown(md);
        match &blocks[0] {
            ContentBlock::CodeBlock { language, content } => {
                assert_eq!(language.as_deref(), Some("markdown"));
                assert!(content.contains("# Inner"));
                assert!(content.contains("still inside"));
            }
            other => panic!("expected code_block, got {other:?}"),
        }
        assert_eq!(
            blocks[1],
            ContentBlock::Paragraph {
                content: "after".to_string()
            }
        );
    }

    #[test]
    fn extracts_language_from_plain_fence() {
        let blocks = parse_markdown("```ts\nconst x = 1;\n```");
        match &blocks[0] {
            ContentBlock::CodeBlock { language, .. } => {
                assert_eq!(language.as_deref(), Some("ts"));
            }
            other => panic!("expected code_block, got {other:?}"),
        }
    }

    #[test]
    fn strip_markdown_keeps_intraword_underscores() {
        assert_eq!(
            strip_markdown("the my_var_name is used"),
            "the my_var_name is used"
        );
        assert_eq!(strip_markdown("a _em_ b"), "a em b");
    }

    #[test]
    fn strip_markdown_keeps_underscores_inside_urls() {
        assert_eq!(strip_markdown("https://x.com/a_b_c"), "https://x.com/a_b_c");
    }

    #[test]
    fn tables_split_only_on_unescaped_pipes() {
        let blocks = parse_markdown("| a | b\\| c |\n| - | - |\n| x\\| y | 2 |");
        match &blocks[0] {
            ContentBlock::Table { headers, rows, .. } => {
                assert_eq!(headers, &["a", "b| c"]);
                assert_eq!(rows[0], &["x| y".to_string(), "2".to_string()]);
            }
            other => panic!("expected table, got {other:?}"),
        }
    }

    #[test]
    fn parse_inline_does_not_italicize_inside_snake_case_words() {
        let segs = parse_inline("snake_case_word and _em_");
        match &segs[0] {
            InlineSegment::Text { content } => assert!(content.contains("snake_case_word")),
            other => panic!("expected text, got {other:?}"),
        }
        assert!(
            segs.iter()
                .any(|s| matches!(s, InlineSegment::Italic { content } if content == "em"))
        );
    }

    #[test]
    fn parse_inline_token_order_matches_regex_alternation() {
        // bold_italic beats bold beats italic; links & autolinks.
        let segs = parse_inline("pre ***bi*** mid **b** and *i* and ~~s~~");
        assert!(matches!(&segs[0], InlineSegment::Text { .. }));
        assert!(matches!(&segs[1], InlineSegment::BoldItalic { content } if content == "bi"));
        assert!(matches!(&segs[3], InlineSegment::Bold { content } if content == "b"));
        assert!(
            segs.iter()
                .any(|s| matches!(s, InlineSegment::Italic { content } if content == "i"))
        );
        assert!(
            segs.iter()
                .any(|s| matches!(s, InlineSegment::Strikethrough { content } if content == "s"))
        );

        let segs = parse_inline("see [docs](https://x.dev) and <https://auto.link>");
        assert!(
            matches!(&segs[1], InlineSegment::Link { content, url } if content == "docs" && url == "https://x.dev")
        );
        assert!(
            matches!(&segs[3], InlineSegment::Link { content, url } if content == "https://auto.link" && url == "https://auto.link")
        );

        // Unterminated emphasis stays plain text; inline code wins first.
        let segs = parse_inline("a `code` b **open");
        assert!(matches!(&segs[1], InlineSegment::Code { content } if content == "code"));
        assert!(matches!(segs.last(), Some(InlineSegment::Text { .. })));
    }

    #[test]
    fn parses_lists_with_indent_and_numbering() {
        let md = "- plain\n  - nested\n1. first\n  2. second\n- [ ] todo\n- [x] done";
        let blocks = parse_markdown(md);
        let items: Vec<&ContentBlock> = blocks
            .iter()
            .filter(|b| matches!(b, ContentBlock::ListItem { .. }))
            .collect();
        assert_eq!(items.len(), 6);
        assert!(matches!(
            items[0],
            ContentBlock::ListItem {
                indent: 0,
                ordered: false,
                checked: None,
                ..
            }
        ));
        assert!(matches!(items[1], ContentBlock::ListItem { indent: 1, .. }));
        assert!(matches!(
            items[2],
            ContentBlock::ListItem {
                ordered: true,
                number: 1,
                ..
            }
        ));
        assert!(matches!(
            items[3],
            ContentBlock::ListItem {
                ordered: true,
                number: 2,
                indent: 1,
                ..
            }
        ));
        assert!(matches!(
            items[4],
            ContentBlock::ListItem {
                checked: Some(false),
                ..
            }
        ));
        assert!(matches!(
            items[5],
            ContentBlock::ListItem {
                checked: Some(true),
                ..
            }
        ));
    }

    #[test]
    fn parses_horizontal_rules_and_headings() {
        let blocks = parse_markdown("# Top\n\n---\n\n###### deep\n\n***");
        assert!(
            matches!(&blocks[0], ContentBlock::Heading { level: 1, content } if content == "Top")
        );
        assert!(matches!(&blocks[1], ContentBlock::HorizontalRule));
        assert!(
            matches!(&blocks[2], ContentBlock::Heading { level: 6, content } if content == "deep")
        );
        assert!(matches!(&blocks[3], ContentBlock::HorizontalRule));
    }
}
