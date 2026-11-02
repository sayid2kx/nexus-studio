//! Language-aware syntax highlighter (port of `utils/syntax-highlight.ts`).
//!
//! Tokenizing is stateful across LINES: block comments (`/* … */`), Python
//! docstrings and unterminated template literals span lines, so the
//! [`Highlighter`] carries that open-state from line to line. Word tokens are
//! re-classified with context (call site? after a dot? Class?) which a single
//! flat regex cannot do — everything is a hand-rolled scanner: no
//! `Regex::new` at call time, no per-char allocations beyond the token text
//! the caller actually receives (performance contract §4).

use crate::types::{LanguageProfile, Token, TokenType};
use once_cell::sync::Lazy;
use std::collections::HashSet;

// ── Profile resolution ─────────────────────────────────────────────────────

static YAML_LANGS: Lazy<HashSet<&'static str>> =
    Lazy::new(|| ["yaml", "yml"].into_iter().collect());
static SHELL_LANGS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "bash",
        "sh",
        "shell",
        "zsh",
        "console",
        "terminal",
        "powershell",
        "fish",
        "shellsession",
    ]
    .into_iter()
    .collect()
});
static JSON_LANGS: Lazy<HashSet<&'static str>> =
    Lazy::new(|| ["json", "jsonc", "json5"].into_iter().collect());
static PYTHON_LANGS: Lazy<HashSet<&'static str>> =
    Lazy::new(|| ["python", "py", "python3"].into_iter().collect());

/// Map a fence language → highlight profile (unknown/absent → Code).
pub fn resolve_profile(language: Option<&str>) -> LanguageProfile {
    let lang = language.unwrap_or("").to_lowercase();
    if YAML_LANGS.contains(lang.as_str()) {
        return LanguageProfile::Yaml;
    }
    if SHELL_LANGS.contains(lang.as_str()) {
        return LanguageProfile::Shell;
    }
    if JSON_LANGS.contains(lang.as_str()) {
        return LanguageProfile::Json;
    }
    if PYTHON_LANGS.contains(lang.as_str()) {
        return LanguageProfile::Python;
    }
    LanguageProfile::Code // ts/js/go/rust/c/sql/unknown share C-family rules
}

// ── Word sets ──────────────────────────────────────────────────────────────

static CODE_KEYWORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        // TS/JS
        "const",
        "let",
        "var",
        "function",
        "return",
        "if",
        "else",
        "for",
        "while",
        "do",
        "switch",
        "case",
        "break",
        "continue",
        "import",
        "export",
        "from",
        "default",
        "class",
        "extends",
        "implements",
        "interface",
        "type",
        "enum",
        "namespace",
        "declare",
        "new",
        "this",
        "super",
        "async",
        "await",
        "yield",
        "try",
        "catch",
        "finally",
        "throw",
        "typeof",
        "instanceof",
        "in",
        "of",
        "as",
        "satisfies",
        "keyof",
        "readonly",
        "public",
        "private",
        "protected",
        "static",
        "abstract",
        "override",
        "get",
        "set",
        "delete",
        "null",
        "undefined",
        "true",
        "false",
        "NaN",
        "Infinity",
        // Go / Rust / JVM-family / Python constants — responses routinely
        // quote these inside one 'code' block.
        "func",
        "package",
        "go",
        "defer",
        "chan",
        "map",
        "struct",
        "impl",
        "fn",
        "mut",
        "match",
        "use",
        "mod",
        "pub",
        "crate",
        "unsafe",
        "where",
        "require",
        "include",
        "elif",
        "nil",
        "None",
        "True",
        "False",
        "end",
        "module",
        "val",
        "var_",
        "when",
        "data",
        "sealed",
        "internal",
    ]
    .into_iter()
    .collect()
});

static CODE_TYPES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "string",
        "number",
        "boolean",
        "bigint",
        "symbol",
        "any",
        "unknown",
        "never",
        "object",
        "Promise",
        "Array",
        "Record",
        "Map",
        "Set",
        "WeakMap",
        "Date",
        "Error",
        "RegExp",
        "int",
        "int8",
        "int32",
        "int64",
        "uint",
        "uint32",
        "uint64",
        "float",
        "float32",
        "float64",
        "bool",
        "byte",
        "rune",
        "usize",
        "isize",
        "str",
        "String",
        "Vec",
        "Option",
        "Result",
        "long",
        "short",
        "char",
        "double",
        "signed",
        "unsigned",
        "Iterable",
        "Partial",
        "Required",
        "ReturnType",
        "Buffer",
    ]
    .into_iter()
    .collect()
});

static CODE_BUILTINS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "console",
        "process",
        "globalThis",
        "require",
        "module",
        "exports",
        "Math",
        "JSON",
        "Object",
        "Array",
        "Promise",
        "Reflect",
        "crypto",
        "Bun",
        "Deno",
        "fetch",
        "setTimeout",
        "clearTimeout",
        "setInterval",
    ]
    .into_iter()
    .collect()
});

static PYTHON_KEYWORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "def", "return", "if", "elif", "else", "for", "while", "in", "is", "not", "and", "or",
        "import", "from", "as", "class", "pass", "break", "continue", "try", "except", "finally",
        "raise", "with", "yield", "lambda", "global", "nonlocal", "del", "assert", "async",
        "await", "self", "None", "True", "False",
    ]
    .into_iter()
    .collect()
});

static PYTHON_BUILTINS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "print",
        "len",
        "range",
        "str",
        "int",
        "float",
        "bool",
        "list",
        "dict",
        "set",
        "tuple",
        "open",
        "type",
        "isinstance",
        "super",
        "enumerate",
        "zip",
        "sum",
        "min",
        "max",
        "sorted",
        "map",
        "filter",
        "any",
        "all",
        "input",
        "format",
    ]
    .into_iter()
    .collect()
});

static SHELL_COMMANDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "bun", "bunx", "npm", "npx", "pnpm", "yarn", "node", "deno", "git", "cd", "ls", "pwd",
        "cat", "rm", "cp", "mv", "mkdir", "rmdir", "touch", "echo", "printf", "export", "unset",
        "source", "alias", "sudo", "grep", "sed", "awk", "cut", "sort", "uniq", "wc", "head",
        "tail", "find", "xargs", "chmod", "chown", "curl", "wget", "ssh", "scp", "tar", "zip",
        "gunzip", "docker", "kubectl", "make", "cargo", "python", "python3", "pip", "pip3", "bash",
        "sh", "zsh", "sleep", "kill", "ps", "env", "which", "jq", "date", "diff", "tee", "ln",
        "type", "set", "bunx", "npx", "test",
    ]
    .into_iter()
    .collect()
});

static YAML_CONSTANTS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    ["true", "false", "null", "yes", "no", "on", "off"]
        .into_iter()
        .collect()
});
static JSON_CONSTANTS: Lazy<HashSet<&'static str>> =
    Lazy::new(|| ["true", "false", "null"].into_iter().collect());

// ── Token engine ───────────────────────────────────────────────────────────

/// Internal raw match kind produced by the flat scanner (pre-classification).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawKind {
    Comment,
    String,
    Number,
    Decorator,
    Variable,
    Flag,
    Word,
    Operator,
    Default,
}

#[derive(Debug)]
struct RawMatch {
    kind: RawKind,
    text: String,
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Next significant (non-space) char at/after `at` (skips `' '` only, 1:1).
fn char_ahead(chars: &[(usize, char)], at: usize) -> Option<char> {
    let mut i = at;
    while i < chars.len() && chars[i].1 == ' ' {
        i += 1;
    }
    chars.get(i).map(|&(_, c)| c)
}

/// Nearest non-space char before `at` (skips `' '` and `'\t'`).
fn previous_significant(chars: &[(usize, char)], at: usize) -> Option<char> {
    (0..at).rev().find_map(|k| {
        let c = chars[k].1;
        (c != ' ' && c != '\t').then_some(c)
    })
}

/// Escape-separated end quote: walks the string so `\"` does not end it.
fn find_end_of_quoted(chars: &[(usize, char)], at: usize, quote: char) -> Option<usize> {
    let mut i = at + 1;
    while i < chars.len() {
        let c = chars[i].1;
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == quote {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn slice_text(s: &str, chars: &[(usize, char)], from: usize, end: usize) -> String {
    // `end` is exclusive char index ≥ from+1.
    let byte_start = chars[from].0;
    let byte_end = chars[end - 1].0 + chars[end - 1].1.len_utf8();
    s[byte_start..byte_end].to_string()
}

/// Number literal scanner. Reproduces the TS alternation
/// `^0[xX][0-9a-fA-F]+n?|^\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?[fnLmu]*`
/// (code) / `^\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?` (other profiles),
/// including its greedy-backtrack semantics.
fn scan_number(
    chars: &[(usize, char)],
    s: &str,
    i: usize,
    profile: LanguageProfile,
) -> Option<(usize, String)> {
    let n = chars.len();
    let at = |k: usize| chars.get(k).map(|&(_, c)| c);

    // Hex literal (code profile only).
    if profile == LanguageProfile::Code
        && chars[i].1 == '0'
        && matches!(at(i + 1), Some('x') | Some('X'))
        && at(i + 2).is_some_and(|c| c.is_ascii_hexdigit())
    {
        let mut end = i + 2;
        while end < n && chars[end].1.is_ascii_hexdigit() {
            end += 1;
        }
        if at(end) == Some('n') {
            end += 1;
        }
        return Some((end, slice_text(s, chars, i, end)));
    }

    // `\d[\d_]*`
    let mut end = i + 1;
    while end < n && (chars[end].1.is_ascii_digit() || chars[end].1 == '_') {
        end += 1;
    }
    // `(?:\.\d[\d_]*)?`
    if at(end) == Some('.') && at(end + 1).is_some_and(|c| c.is_ascii_digit()) {
        end += 2;
        while end < n && (chars[end].1.is_ascii_digit() || chars[end].1 == '_') {
            end += 1;
        }
    }
    // `(?:[eE][+-]?\d+)?` — only consumed when digits actually follow.
    if matches!(at(end), Some('e') | Some('E')) {
        let mut k = end + 1;
        if matches!(at(k), Some('+') | Some('-')) {
            k += 1;
        }
        let digits_start = k;
        while k < n && chars[k].1.is_ascii_digit() {
            k += 1;
        }
        if k > digits_start {
            end = k;
        }
    }
    // `[fnLmu]*` — code profile only.
    if profile == LanguageProfile::Code {
        while end < n && matches!(chars[end].1, 'f' | 'n' | 'L' | 'm' | 'u') {
            end += 1;
        }
    }
    Some((end, slice_text(s, chars, i, end)))
}

/// `^(=+|=>|[-+*/%<>!&|^~?]+)$` full-match classification of an operator run.
fn is_operator_text(run: &[char]) -> bool {
    if run.is_empty() {
        return false;
    }
    let all_eq = run.iter().all(|&c| c == '=');
    if all_eq || (run.len() == 2 && run[0] == '=' && run[1] == '>') {
        return true;
    }
    run.iter().all(|&c| {
        matches!(
            c,
            '-' | '+' | '*' | '/' | '%' | '<' | '>' | '!' | '&' | '|' | '^' | '~' | '?'
        )
    })
}

const OP_CHAR: fn(char) -> bool = |c| {
    matches!(
        c,
        '=' | '+'
            | '-'
            | '*'
            | '/'
            | '%'
            | '<'
            | '>'
            | '!'
            | '&'
            | '|'
            | '^'
            | '~'
            | '?'
            | ':'
            | ';'
            | ','
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
    )
};

/// Scan one line with no open span. Produces raw matches; words carry their
/// context classification, everything else gets a definite token type.
fn scan_line(s: &str, profile: LanguageProfile) -> Vec<RawMatch> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let n = chars.len();
    let mut matches: Vec<RawMatch> = Vec::new();
    let mut i = 0usize;

    while i < n {
        let (bi, c) = chars[i];
        let at = |k: usize| chars.get(k).map(|&(_, ch)| ch);

        // 1. Line comments — `#` only for python/shell/yaml.
        let line_comment_start = match profile {
            LanguageProfile::Code => c == '/' && at(i + 1) == Some('/'),
            LanguageProfile::Python | LanguageProfile::Shell | LanguageProfile::Yaml => c == '#',
            LanguageProfile::Json => false,
        };
        if line_comment_start {
            matches.push(RawMatch {
                kind: RawKind::Comment,
                text: s[bi..].to_string(),
            });
            i = n;
            continue;
        }

        // 2. Block-comment opener (code profile) — may close on this line.
        if profile == LanguageProfile::Code && c == '/' && at(i + 1) == Some('*') {
            let mut close = None;
            let mut k = i + 2;
            while k < n {
                if chars[k].1 == '*' && at(k + 1) == Some('/') {
                    close = Some(k);
                    break;
                }
                k += 1;
            }
            let end = close.map_or(n, |k| k + 2);
            matches.push(RawMatch {
                kind: RawKind::Comment,
                text: slice_text(s, &chars, i, end),
            });
            i = end;
            continue;
        }

        // 3. Strings, with escape-aware closer.
        if c == '"' || c == '\'' || (profile == LanguageProfile::Code && c == '`') {
            let end = find_end_of_quoted(&chars, i, c).map_or(n, |k| k + 1);
            matches.push(RawMatch {
                kind: RawKind::String,
                text: slice_text(s, &chars, i, end),
            });
            i = end;
            continue;
        }

        // 4. Numbers — hex for the code profile, plus decimals & exponents.
        if c.is_ascii_digit() {
            if let Some((end, text)) = scan_number(&chars, s, i, profile) {
                matches.push(RawMatch {
                    kind: RawKind::Number,
                    text,
                });
                i = end;
                continue;
            }
        }

        // 5. Decorators (code/python) and shell variables & flags.
        if matches!(profile, LanguageProfile::Code | LanguageProfile::Python)
            && c == '@'
            && at(i + 1).is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        {
            let mut end = i + 2;
            while end < n && (is_word_char(chars[end].1) || chars[end].1 == '.') {
                end += 1;
            }
            matches.push(RawMatch {
                kind: RawKind::Decorator,
                text: slice_text(s, &chars, i, end),
            });
            i = end;
            continue;
        }
        if profile == LanguageProfile::Shell && c == '$' {
            // `\$\{[^}]*\}|\$\w+|\$[@#?*!-]`
            if at(i + 1) == Some('{') {
                if let Some(close) = (i + 2..n).find(|&k| chars[k].1 == '}') {
                    matches.push(RawMatch {
                        kind: RawKind::Variable,
                        text: s[bi..chars[close].0 + 1].to_string(),
                    });
                    i = close + 1;
                    continue;
                }
            } else if at(i + 1).is_some_and(is_word_char) {
                let mut end = i + 1;
                while end < n && is_word_char(chars[end].1) {
                    end += 1;
                }
                matches.push(RawMatch {
                    kind: RawKind::Variable,
                    text: slice_text(s, &chars, i, end),
                });
                i = end;
                continue;
            } else if matches!(
                at(i + 1),
                Some('@') | Some('#') | Some('?') | Some('*') | Some('!') | Some('-')
            ) {
                matches.push(RawMatch {
                    kind: RawKind::Variable,
                    text: s[bi..bi + 2].to_string(),
                });
                i += 2;
                continue;
            }
        }
        if profile == LanguageProfile::Shell
            && c == '-'
            && at(i + 1).is_some_and(|ch| ch == '-' || ch.is_ascii_alphabetic())
        {
            // `^--?[A-Za-z][\w-]*`
            let word_start = if chars[i + 1].1 == '-' { i + 2 } else { i + 1 };
            if at(word_start).is_some_and(|ch| ch.is_ascii_alphabetic()) {
                let mut end = word_start + 1;
                while end < n && (is_word_char(chars[end].1) || chars[end].1 == '-') {
                    end += 1;
                }
                matches.push(RawMatch {
                    kind: RawKind::Flag,
                    text: slice_text(s, &chars, i, end),
                });
                i = end;
                continue;
            }
        }

        // 6. Words — classified with context after the scan.
        if c.is_ascii_alphabetic() || c == '_' || c == '$' {
            let mut end = i + 1;
            while end < n && (is_word_char(chars[end].1) || chars[end].1 == '$') {
                end += 1;
            }
            matches.push(RawMatch {
                kind: RawKind::Word,
                text: slice_text(s, &chars, i, end),
            });
            i = end;
            continue;
        }

        // 7. Operators / punctuation.
        if OP_CHAR(c) {
            let mut end = i;
            while end < n && OP_CHAR(chars[end].1) {
                end += 1;
            }
            let kind = if is_operator_text(
                &chars[i..end]
                    .iter()
                    .map(|&(_, ch)| ch)
                    .collect::<Vec<char>>(),
            ) {
                RawKind::Operator
            } else {
                RawKind::Default
            };
            matches.push(RawMatch {
                kind,
                text: slice_text(s, &chars, i, end),
            });
            i = end;
            continue;
        }

        // 8. Whitespace and anything unclaimed — `\s+` run or single char.
        if c.is_whitespace() {
            let mut end = i;
            while end < n && chars[end].1.is_whitespace() {
                end += 1;
            }
            matches.push(RawMatch {
                kind: RawKind::Default,
                text: slice_text(s, &chars, i, end),
            });
            i = end;
            continue;
        }
        matches.push(RawMatch {
            kind: RawKind::Default,
            text: c.to_string(),
        });
        i += 1;
    }

    matches
}

/// Contextual classification of a word token, per profile.
fn classify_word(
    chars: &[(usize, char)],
    profile: LanguageProfile,
    word: &str,
    start: usize,
) -> TokenType {
    let after = start + word.chars().count();
    let next = char_ahead(chars, after);
    let prev_sig = previous_significant(chars, start);

    if profile == LanguageProfile::Json {
        return if JSON_CONSTANTS.contains(word) {
            TokenType::Keyword
        } else {
            TokenType::Default
        };
    }

    if profile == LanguageProfile::Shell {
        if SHELL_COMMANDS.contains(word) {
            return TokenType::Command;
        }
        return TokenType::Default;
    }

    if profile == LanguageProfile::Yaml {
        return if YAML_CONSTANTS.contains(word) {
            TokenType::Keyword
        } else {
            TokenType::Default
        };
    }

    if profile == LanguageProfile::Python {
        if PYTHON_KEYWORDS.contains(word) {
            return TokenType::Keyword;
        }
        if prev_sig == Some('.') {
            return if next == Some('(') {
                TokenType::Function
            } else {
                TokenType::Property
            };
        }
        if next == Some('(') {
            return TokenType::Function;
        }
        if PYTHON_BUILTINS.contains(word) {
            return TokenType::Builtin;
        }
        if word.starts_with(|c: char| c.is_ascii_uppercase()) {
            return TokenType::Type;
        }
        return TokenType::Default;
    }

    // code (C-family)
    // After a dot, the word is a member access, not a keyword: `obj.map(`
    // is a call, `x.length` a property — regardless of word sets.
    if prev_sig == Some('.') {
        return if next == Some('(') {
            TokenType::Function
        } else {
            TokenType::Property
        };
    }
    if CODE_KEYWORDS.contains(word) {
        return TokenType::Keyword;
    }
    if CODE_TYPES.contains(word) {
        return TokenType::Type;
    }
    if CODE_BUILTINS.contains(word) {
        return TokenType::Builtin;
    }
    // Capitalized identifiers follow the class convention: `new Thing()`
    // reads as a type even at a call site; lowercase calls stay functions.
    if word.starts_with(|c: char| c.is_ascii_uppercase()) {
        return TokenType::Type;
    }
    if next == Some('(') {
        return TokenType::Function;
    }
    TokenType::Default
}

/// Absorb consecutive same-type tokens (fewer rendered UI nodes).
fn merge_tokens(tokens: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    for tok in tokens {
        if let Some(last) = out.last_mut() {
            if last.token_type == tok.token_type {
                last.text.push_str(&tok.text);
                continue;
            }
        }
        out.push(tok);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpanState {
    None,
    /// Unterminated `/* … */` in a code profile.
    CodeComment,
    /// Unterminated template literal in a code profile (backtick).
    CodeString,
    /// Python docstring `"""` / `'''` open across lines.
    PythonString,
}

fn raw_to_token_type(kind: RawKind) -> TokenType {
    match kind {
        RawKind::Comment => TokenType::Comment,
        RawKind::String => TokenType::String,
        RawKind::Number => TokenType::Number,
        RawKind::Decorator => TokenType::Decorator,
        RawKind::Variable => TokenType::Variable,
        RawKind::Flag => TokenType::Flag,
        RawKind::Operator => TokenType::Operator,
        RawKind::Default | RawKind::Word => TokenType::Default,
    }
}

/// After scan_line, decide whether the line LEFT a span open for the next
/// line: a trailing unterminated block comment or backtick literal.
fn detect_span_open(raw: &[RawMatch], profile: LanguageProfile) -> SpanState {
    if profile != LanguageProfile::Code {
        return SpanState::None;
    }
    let last = match raw.last() {
        Some(l) => l,
        None => return SpanState::None,
    };
    if last.kind == RawKind::Comment && last.text.starts_with("/*") && !last.text.contains("*/") {
        return SpanState::CodeComment;
    }
    if last.kind == RawKind::String && last.text.starts_with('`') {
        // Escape-aware search for the closing backtick within the token.
        let text_chars: Vec<char> = last.text.chars().collect();
        let mut j = 1usize;
        while j < text_chars.len() {
            if text_chars[j] == '\\' {
                j += 2;
                continue;
            }
            if text_chars[j] == '`' {
                return SpanState::None; // closed fine
            }
            j += 1;
        }
        return SpanState::CodeString;
    }
    SpanState::None
}

/// scan_line wrapper: typed matches (words classified) + span result.
/// Matches tile the segment exactly, so the word's char index is the running
/// sum of preceding match lengths.
fn rescan(s: &str, profile: LanguageProfile) -> (Vec<Token>, SpanState) {
    let raw = scan_line(s, profile);
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut cursor = 0usize;
    let mut matches = Vec::with_capacity(raw.len());
    for m in &raw {
        let token_type = if m.kind == RawKind::Word {
            classify_word(&chars, profile, &m.text, cursor)
        } else {
            raw_to_token_type(m.kind)
        };
        matches.push(Token {
            token_type,
            text: m.text.clone(),
        });
        cursor += m.text.chars().count();
    }
    let span = detect_span_open(&raw, profile);
    (matches, span)
}

/// Highlight a line while a span is open; consumes and closes it.
fn consume_span_line(
    line: &str,
    state: SpanState,
    quote_opt: Option<&'static str>,
    profile: LanguageProfile,
) -> (Vec<Token>, SpanState, Option<&'static str>) {
    let mut tokens: Vec<Token> = Vec::new();

    if state == SpanState::CodeComment {
        match line.find("*/") {
            None => {
                tokens.push(Token {
                    token_type: TokenType::Comment,
                    text: line.to_string(),
                });
                (tokens, state, quote_opt) // still open
            }
            Some(close_idx) => {
                tokens.push(Token {
                    token_type: TokenType::Comment,
                    text: line[..close_idx + 2].to_string(),
                });
                let remainder = &line[close_idx + 2..];
                if !remainder.trim().is_empty() {
                    let (matches, new_span) = rescan(remainder, profile);
                    tokens.extend(matches);
                    (tokens, new_span, None)
                } else {
                    (tokens, SpanState::None, None)
                }
            }
        }
    } else {
        // python-string (""" / ''') or code-string (unterminated `).
        let quote = quote_opt.unwrap_or("`");
        match line.find(quote) {
            None => {
                tokens.push(Token {
                    token_type: TokenType::String,
                    text: line.to_string(),
                });
                (tokens, state, quote_opt) // still open
            }
            Some(close_idx) => {
                tokens.push(Token {
                    token_type: TokenType::String,
                    text: line[..close_idx + quote.len()].to_string(),
                });
                let remainder = &line[close_idx + quote.len()..];
                if !remainder.trim().is_empty() {
                    let (matches, new_span) = rescan(remainder, profile);
                    tokens.extend(matches);
                    (tokens, new_span, None)
                } else {
                    (tokens, SpanState::None, None)
                }
            }
        }
    }
}

/// Stateful line-by-line highlighter (block comments/docstrings span lines).
pub struct Highlighter {
    pub profile: LanguageProfile,
    span: SpanState,
    /// Python docstring terminator or open template quote (`"""`/`'''`/`` ` ``).
    span_quote: Option<&'static str>,
}

impl Highlighter {
    pub fn new(language: Option<&str>) -> Self {
        Self {
            profile: resolve_profile(language),
            span: SpanState::None,
            span_quote: None,
        }
    }

    /// Consume one line; carries span-state through the whole block.
    pub fn highlight_line(&mut self, line: &str) -> Vec<Token> {
        // Open span → consume as comment/string before anything else.
        if self.span != SpanState::None {
            let (tokens, state, quote) =
                consume_span_line(line, self.span, self.span_quote, self.profile);
            self.span = state;
            self.span_quote = quote;
            return merge_tokens(tokens);
        }

        // Python docstring opener spanning multiple lines (""" or ''').
        if self.profile == LanguageProfile::Python {
            let ddq = line.find("\"\"\"");
            let sq = line.find("'''");
            let open = match (ddq, sq) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                _ => None,
            };
            if let Some(open) = open {
                let quote: &'static str = if line[open..].starts_with("\"\"\"") {
                    "\"\"\""
                } else {
                    "'''"
                };
                let close_here = line[open + 3..].find(quote).map(|rel| open + 3 + rel);
                let before = &line[..open];
                let mut tokens: Vec<Token> = Vec::new();

                if !before.trim().is_empty() {
                    let (matches, _) = rescan(before, self.profile);
                    tokens.extend(matches);
                }
                match close_here {
                    Some(close) => {
                        tokens.push(Token {
                            token_type: TokenType::String,
                            text: line[open..close + 3].to_string(),
                        });
                        let after = &line[close + 3..];
                        if !after.trim().is_empty() {
                            let (post, post_span) = rescan(after, self.profile);
                            tokens.extend(post);
                            self.span = post_span;
                        }
                    }
                    None => {
                        self.span = SpanState::PythonString;
                        self.span_quote = Some(quote);
                        tokens.push(Token {
                            token_type: TokenType::String,
                            text: line[open..].to_string(),
                        });
                    }
                }
                return merge_tokens(tokens);
            }
        }

        let (matches, open_span) = rescan(line, self.profile);
        self.span = open_span;
        let mut tokens = matches;

        // JSON keys: a string whose next significant token starts with `:`.
        if self.profile == LanguageProfile::Json {
            for j in 0..tokens.len() {
                if tokens[j].token_type != TokenType::String {
                    continue;
                }
                let after = tokens[j + 1..]
                    .iter()
                    .find(|t| !t.text.trim().is_empty())
                    .cloned();
                if let Some(after) = after {
                    if after.text.trim_start().starts_with(':') {
                        tokens[j].token_type = TokenType::Property;
                    }
                }
            }
        }

        merge_tokens(tokens)
    }
}

/// Stateless convenience wrapper: `highlight_all` ported 1:1.
pub fn highlight_all(code: &str, language: Option<&str>) -> Vec<Vec<Token>> {
    let mut highlighter = Highlighter::new(language);
    code.split('\n')
        .map(|line| highlighter.highlight_line(line))
        .collect()
}

// ── Tests (port of syntax-highlight.test.ts) ───────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{LanguageProfile as LP, TokenType as TT};

    /// TS `types(line)` helper: drop whitespace-only tokens, keep kinds.
    fn types(line: &[Token]) -> Vec<TT> {
        line.iter()
            .filter(|t| !t.text.trim().is_empty())
            .map(|t| t.token_type)
            .collect()
    }

    #[test]
    fn resolves_profile_sets() {
        assert_eq!(resolve_profile(Some("yaml")), LP::Yaml);
        assert_eq!(resolve_profile(Some("yml")), LP::Yaml);
        for lang in [
            "bash",
            "sh",
            "shell",
            "zsh",
            "console",
            "terminal",
            "powershell",
            "fish",
            "shellsession",
        ] {
            assert_eq!(resolve_profile(Some(lang)), LP::Shell, "{lang}");
        }
        for lang in ["json", "jsonc", "json5"] {
            assert_eq!(resolve_profile(Some(lang)), LP::Json, "{lang}");
        }
        for lang in ["python", "py", "python3"] {
            assert_eq!(resolve_profile(Some(lang)), LP::Python, "{lang}");
        }
        assert_eq!(resolve_profile(Some("ts")), LP::Code);
        assert_eq!(resolve_profile(None), LP::Code);
        assert_eq!(resolve_profile(Some("UNKNOWN")), LP::Code);
    }

    // ── code profile ──

    #[test]
    fn classifies_keywords_numbers_strings_comments() {
        let lines = highlight_all("const x = 0x2A; // note", Some("ts"));
        let t = types(&lines[0]);
        assert!(t.contains(&TT::Keyword));
        assert!(t.contains(&TT::Number)); // hex stays one token
        assert!(t.contains(&TT::Comment));
    }

    #[test]
    fn keeps_decimals_together_as_one_number_token() {
        let lines = highlight_all("let y = 1.5e-3;", Some("ts"));
        let nums: Vec<&str> = lines[0]
            .iter()
            .filter(|t| t.token_type == TT::Number)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(nums, ["1.5e-3"]);
    }

    #[test]
    fn block_comments_span_lines() {
        let mut hl = Highlighter::new(Some("ts"));
        assert!(
            hl.highlight_line("/* start")
                .iter()
                .all(|t| t.token_type == TT::Comment)
        );
        assert!(
            hl.highlight_line("still inside")
                .iter()
                .all(|t| t.token_type == TT::Comment)
        );
        let last = hl.highlight_line("end */ const ok = true;");
        assert!(last.iter().any(|t| t.token_type == TT::Comment));
        assert!(last.iter().any(|t| t.token_type == TT::Keyword));
    }

    #[test]
    fn call_sites_and_dot_members() {
        let lines = highlight_all("getFoo(1)\nobj.map(1)", Some("ts"));
        assert!(types(&lines[0]).contains(&TT::Function));
        // `map` after a dot is a member call, not the Go 'map' keyword.
        assert!(!types(&lines[1]).contains(&TT::Keyword));
        assert!(types(&lines[1]).contains(&TT::Function));
    }

    #[test]
    fn typed_annotations_and_properties() {
        let lines = highlight_all("const s: string = \"v\";\nconst n = s.length;", Some("ts"));
        assert!(types(&lines[0]).contains(&TT::Type));
        assert!(types(&lines[1]).contains(&TT::Property));
    }

    #[test]
    fn capitalized_identifiers_read_as_classes() {
        let lines = highlight_all("const g = new Thing();", Some("ts"));
        let t = types(&lines[0]);
        assert!(t.contains(&TT::Type)); // Thing — class convention
        assert!(!t.contains(&TT::Function));
    }

    #[test]
    fn unterminated_template_literal_spans_into_next_line() {
        let mut hl = Highlighter::new(Some("ts"));
        hl.highlight_line("const q = `open");
        assert_eq!(
            hl.highlight_line("tail`; const done = 1;"),
            vec![
                Token {
                    token_type: TT::String,
                    text: "tail`".into()
                },
                Token {
                    token_type: TT::Default,
                    text: "; ".into()
                },
                Token {
                    token_type: TT::Keyword,
                    text: "const".into()
                },
                Token {
                    token_type: TT::Default,
                    text: " done ".into()
                },
                Token {
                    token_type: TT::Operator,
                    text: "=".into()
                },
                Token {
                    token_type: TT::Default,
                    text: " ".into()
                },
                Token {
                    token_type: TT::Number,
                    text: "1".into()
                },
                Token {
                    token_type: TT::Default,
                    text: ";".into()
                },
            ]
        );
    }

    #[test]
    fn decorators_get_their_own_token_type() {
        let lines = highlight_all("@Component({})", Some("ts"));
        assert!(types(&lines[0]).contains(&TT::Decorator));
    }

    // ── python profile ──

    #[test]
    fn docstrings_span_lines() {
        let mut hl = Highlighter::new(Some("python"));
        hl.highlight_line("x = \"\"\"start");
        let mid = hl.highlight_line("middle line");
        assert_eq!(
            mid,
            vec![Token {
                token_type: TT::String,
                text: "middle line".into()
            }]
        );
        let end = hl.highlight_line("end\"\"\""); // closes; no content follows
        assert_eq!(end[0].token_type, TT::String);
    }

    #[test]
    fn def_main_keyword_and_function() {
        let lines = highlight_all("def main():", Some("python"));
        let t = types(&lines[0]);
        assert!(t.contains(&TT::Keyword));
        assert!(t.contains(&TT::Function));
    }

    // ── shell profile ──

    #[test]
    fn commands_flags_strings_comments() {
        let lines = highlight_all("git commit --amend -m \"msg\" # note", Some("sh"));
        let t = types(&lines[0]);
        assert_eq!(t[0], TT::Command);
        assert!(t.contains(&TT::Flag));
        assert!(t.contains(&TT::String));
        assert!(t.contains(&TT::Comment));
    }

    #[test]
    fn variables_match_the_full_name() {
        let lines = highlight_all("cd $HOME/bin", Some("bash"));
        let vars: Vec<&str> = lines[0]
            .iter()
            .filter(|t| t.token_type == TT::Variable)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(vars, ["$HOME"]);
    }

    // ── json profile ──

    #[test]
    fn keys_become_properties_constants_keywords_floats_one_token() {
        let lines = highlight_all("{ \"name\": 1.5, \"on\": null }", Some("json"));
        let t = types(&lines[0]);
        assert!(t.contains(&TT::Property));
        assert!(t.contains(&TT::Keyword));
        let nums: Vec<&str> = lines[0]
            .iter()
            .filter(|t| t.token_type == TT::Number)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(nums, ["1.5"]);
    }
}
