//! Tool-need classifier — decides, per turn, which tool surface the model sees.
//!
//! The system prompt tells the model when tools are appropriate, but a
//! prompt is only a strong suggestion. This module is the hard guarantee:
//! - [`ToolNeed::Workspace`]: full workspace + control + verification tools.
//! - [`ToolNeed::Compute`]: verification-only tools (`run_code`, `calc_eval`,
//!   `think_again`, `data_visualize`) for mathematical calculations, unit
//!   conversions, quantitative analysis, and logical puzzles without exposing
//!   filesystem or shell mutation tools.
//! - [`ToolNeed::Knowledge`]: zero tool declarations — pure trivia, general
//!   knowledge, and creative prose answer in-band.
//!
//! Design bias: **fail OPEN** toward [`ToolNeed::Workspace`] for any local
//! machine/project/code cue, and route quantitative/logical verification
//! queries to [`ToolNeed::Compute`].
//!
//! The engine additionally forces `Workspace` when:
//! - the turn carries a harness-composed prompt (`prompt_for_model`) —
//!   `/redo`, `/review`, `/plan`, `/go` task rounds are real work, and
//! - the recent conversation shows workspace engagement (workspace tool calls,
//!   code fences, attachments, or an earlier cue match) — follow-ups like
//!   "do it" or "now fix it" must be able to call tools.

use once_cell::sync::Lazy;
use regex::Regex;

/// How much tool surface the model may see this turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolNeed {
    /// Full tool surface (workspace + control + extended tools).
    Workspace,
    /// Verification-only tool surface (`run_code`, `calc_eval`, etc.) for math,
    /// unit conversions, and logical problems without exposing filesystem tools.
    Compute,
    /// No tools at all — the model answers from knowledge / conversation.
    Knowledge,
}

/// Classify a raw user prompt into the tool surface it may see.
///
/// Priority: workspace cues → [`ToolNeed::Workspace`]; math/conversion/logic
/// verification cues → [`ToolNeed::Compute`]; cue-free → [`ToolNeed::Knowledge`].
pub fn classify_tool_need(prompt: &str) -> ToolNeed {
    let trimmed = strip_router_prefix(prompt);
    if trimmed.is_empty() {
        return ToolNeed::Workspace; // fail open
    }
    classify_tool_need_in(trimmed, &trimmed.to_lowercase())
}

/// [`classify_tool_need`] over an already-stripped prompt and its lowercase
/// form — the mode-aware entry point reuses the one lowercase allocation
/// instead of re-lowering (and re-running the cue suites) per helper.
fn classify_tool_need_in(trimmed: &str, lower: &str) -> ToolNeed {
    // Creative-writing openers ("write a poem about …") are answered in
    // band — unless the remainder of the message names workspace context
    // ("write a poem in src/theme.css"), in which case tools stay on.
    // `rest` is a slice of the lowercase form, so it is its own lowercase.
    for &starter in CREATIVE_WRITING_STARTERS {
        if let Some(rest) = lower.strip_prefix(starter) {
            return if has_workspace_cues_in(rest, rest) {
                ToolNeed::Workspace
            } else {
                ToolNeed::Knowledge
            };
        }
    }

    if has_workspace_cues_in(trimmed, lower) {
        ToolNeed::Workspace
    } else if has_compute_cues_in(trimmed, lower) {
        ToolNeed::Compute
    } else {
        ToolNeed::Knowledge
    }
}

/// Mode-aware tool surface decision separating Ask (general knowledge Q&A),
/// Plan (cross-domain & coding planning, read-only), and Build (programming only).
pub fn classify_tool_need_for_mode(mode: crate::types::TaskMode, prompt: &str) -> ToolNeed {
    use crate::types::TaskMode;

    let trimmed = strip_router_prefix(prompt);
    if trimmed.is_empty() {
        return ToolNeed::Workspace;
    }

    // One lowercase allocation serves every cue suite below; the public
    // helpers used to re-derive it (and re-run suites) several times in the
    // Code/Debug branch alone.
    let lower = trimmed.to_lowercase();
    match mode {
        // Ask (General / Creative / Medical / Tutor): general knowledge Q&A first.
        // Only expose workspace filesystem tools when local paths/files/repo are referenced.
        TaskMode::General | TaskMode::Creative | TaskMode::Medical | TaskMode::Tutor => {
            if has_explicit_local_workspace_cues_in(trimmed, &lower) {
                ToolNeed::Workspace
            } else if has_compute_cues_in(trimmed, &lower) {
                ToolNeed::Compute
            } else {
                ToolNeed::Knowledge
            }
        }
        // Plan (Architect): cross-domain planning (tour/house/career/project) stays free of
        // local repo tools; coding/architecture planning gets read-only workspace inspection.
        TaskMode::Architect => {
            if has_explicit_local_workspace_cues_in(trimmed, &lower) {
                ToolNeed::Workspace
            } else if has_compute_cues_in(trimmed, &lower) {
                ToolNeed::Compute
            } else {
                ToolNeed::Knowledge
            }
        }
        // Build (Code / Debug): strictly for programming, debugging & software work.
        // Non-programming topics receive zero workspace tools so Build can redirect cleanly.
        TaskMode::Code | TaskMode::Debug => {
            if !is_programming_or_workspace_prompt_in(trimmed, &lower) {
                if has_compute_cues_in(trimmed, &lower) {
                    ToolNeed::Compute
                } else {
                    ToolNeed::Knowledge
                }
            } else {
                classify_tool_need_in(trimmed, &lower)
            }
        }
    }
}

/// True when the prompt explicitly targets local files, paths, repo artifacts, or workspace tools.
pub fn has_explicit_local_workspace_cues(prompt: &str) -> bool {
    let fragment = strip_router_prefix(prompt);
    if fragment.is_empty() {
        return false;
    }
    has_explicit_local_workspace_cues_in(fragment, &fragment.to_lowercase())
}

/// [`has_explicit_local_workspace_cues`] over an already-stripped fragment
/// and its lowercase form.
fn has_explicit_local_workspace_cues_in(fragment: &str, lower: &str) -> bool {
    EXPLICIT_LOCAL_WORD_CUES.is_match(fragment)
        || PATH_WITH_EXT.is_match(fragment)
        || LEADING_PATH.is_match(fragment)
        || WIN_PATH.is_match(fragment)
        || DOTFILE.is_match(fragment)
        || MENTION_PATH.is_match(fragment)
        || MULTI_SEG.find_iter(fragment).any(is_path_candidate)
        || EXPLICIT_LOCAL_PHRASES
            .iter()
            .any(|p| contains_phrase(lower, p))
}

/// True when the prompt is genuinely about programming, coding, software architecture,
/// debugging, or local workspace development rather than trivia or non-coding life planning.
pub fn is_programming_or_workspace_prompt(prompt: &str) -> bool {
    let trimmed = strip_router_prefix(prompt);
    if trimmed.is_empty() {
        return true;
    }
    is_programming_or_workspace_prompt_in(trimmed, &trimmed.to_lowercase())
}

/// [`is_programming_or_workspace_prompt`] over an already-stripped prompt
/// and its lowercase form.
fn is_programming_or_workspace_prompt_in(trimmed: &str, lower: &str) -> bool {
    if has_explicit_local_workspace_cues_in(trimmed, lower) {
        return true;
    }
    for &starter in CREATIVE_WRITING_STARTERS {
        if let Some(rest) = lower.strip_prefix(starter) {
            // The public helper re-stripped (trimmed) `rest` before the
            // explicit-cue scan; `rest` is already lowercase, so the
            // trimmed slice serves as both forms.
            let rest_trimmed = rest.trim();
            return has_explicit_local_workspace_cues_in(rest_trimmed, rest_trimmed)
                || PROGRAMMING_CUES.is_match(rest);
        }
    }
    // Pure non-coding planning topics (tour, house, career, wedding, diet, etc.) without
    // explicit software-building intent must not masquerade as coding tasks in Build mode.
    if NON_CODING_PLAN_CUES.is_match(trimmed) && !DIRECT_SOFTWARE_BUILD_CUES.is_match(trimmed) {
        return false;
    }
    PROGRAMMING_CUES.is_match(trimmed) || has_compute_cues_in(trimmed, lower)
}

/// True for brief conversational follow-ups ("do it", "fix it", "continue") that rely
/// on prior workspace context.
pub fn is_anaphoric_followup(prompt: &str) -> bool {
    let trimmed = strip_router_prefix(prompt);
    if trimmed.is_empty() {
        return true;
    }
    let words = trimmed.split_whitespace().count();
    if words > 7 || trimmed.len() > 48 {
        return false;
    }
    let lower = trimmed.to_lowercase();
    matches!(
        lower.trim_end_matches(['.', '!', '?']),
        "do it"
            | "fix it"
            | "run it"
            | "build it"
            | "make it"
            | "try again"
            | "go ahead"
            | "proceed"
            | "continue"
            | "yes"
            | "ok"
            | "okay"
            | "now fix it"
            | "please proceed"
            | "apply it"
    ) || lower.contains("that file")
        || lower.contains("this file")
        || lower.contains("same file")
}

/// Strip an optional leading `[Router: ...]` directive injected by the web
/// composer so router labels do not skew workspace-cue classification.
fn strip_router_prefix(prompt: &str) -> &str {
    let trimmed = prompt.trim();
    if let Some(rest) = trimmed.strip_prefix("[Router:")
        && let Some(close) = rest.find(']')
        && !rest[..close].contains('\n')
    {
        return rest[close + 1..].trim();
    }
    trimmed
}

/// True when the fragment carries any workspace cue.
fn has_workspace_cues_in(fragment: &str, lower: &str) -> bool {
    WORD_CUES.is_match(fragment)
        || PATH_WITH_EXT.is_match(fragment)
        || LEADING_PATH.is_match(fragment)
        || WIN_PATH.is_match(fragment)
        || DOTFILE.is_match(fragment)
        || MENTION_PATH.is_match(fragment)
        || MULTI_SEG.find_iter(fragment).any(is_path_candidate)
        || PHRASE_CUES.iter().any(|p| contains_phrase(lower, p))
}

/// True when the fragment carries mathematical, unit-conversion, quantitative,
/// or logical-verification cues that benefit from executing Python (`run_code` /
/// `calc_eval`) before answering.
pub fn has_compute_cues(fragment: &str) -> bool {
    has_compute_cues_in(fragment, &fragment.to_lowercase())
}

/// [`has_compute_cues`] over a fragment and its lowercase form.
fn has_compute_cues_in(fragment: &str, lower: &str) -> bool {
    COMPUTE_MATH_EXPR.is_match(fragment)
        || COMPUTE_CONVERSION.is_match(lower)
        || COMPUTE_UNIT_QUESTION.is_match(lower)
        || COMPUTE_WORD_CUES.is_match(lower)
        || COMPUTE_LOGIC_CUES.is_match(lower)
        || COMPUTE_PHRASE_CUES
            .iter()
            .any(|p| contains_phrase(lower, p))
}

/// True when `phrase` appears in `lower` delimited by non-alphanumeric
/// boundaries — "my app" must not match "my apple pie".
fn contains_phrase(lower: &str, phrase: &str) -> bool {
    lower.match_indices(phrase).any(|(i, _)| {
        let before_ok = i == 0
            || !lower[..i].chars().next_back().is_some_and(char::is_alphanumeric);
        let end = i + phrase.len();
        let after_ok = end >= lower.len()
            || !lower[end..].chars().next().is_some_and(char::is_alphanumeric);
        before_ok && after_ok
    })
}

// ─── Cue catalogs (compiled once) ───────────────────────────────────

/// In-band creative openers. When one of these prefixes the prompt, the
/// remainder is scanned for workspace cues instead of treating the leading
/// `write …` verb as proof of filesystem intent.
const CREATIVE_WRITING_STARTERS: &[&str] = &[
    "write a poem",
    "write me a poem",
    "write a story",
    "write me a story",
    "write a haiku",
    "write a song",
    "write a joke",
    "write an essay",
    "write a letter",
    "write me a letter",
    "write a speech",
    "write an email",
    "write a ballad",
    "write me a story about",
    "compose a poem",
    "compose a song",
    "tell me a story",
    "tell me a joke",
];

/// Whole-word (stemmed where useful) workspace signals. Word starts at a
/// boundary but tails are free, so `creat\w*` matches create/creating,
/// `install\w*` matches install/installing/installation.
static WORD_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:",
        // workspace nouns (file family, repos, documents)
        r"file\w*|folder\w*|directory|directories|dir\b|path\w*|repo\w*|codebase|code\w*|",
        r"script\w*|package\w*|module\w*|workspace|documents|downloads|src\b|lib\b|bug\w*|",
        r"desktop|disk|query\w*|sql\b|db\b|config\w*|readme|logs?\b|project\b|database\b|",
        r"webui\b|endpoints?\b|milestones?\b|checkpoints?\b|symbols?\b|stacktrace\w*|traceback\w*|",
        // tool names & inspection/debug verbs
        r"debug\w*|inspect\w*|grep\b|glob\b|file_tree\b|read_file\b|list_directory\b|",
        r"code_symbols\b|run_command\b|web_fetch\b|manage_process\b|data_visualize\b|todo_write\b|pqc_crypto\b|semantic_search\b|",
        r"ml[-_]?kem\w*|ml[-_]?dsa\w*|post[- ]quantum|pqc\b|kyber\w*|dilithium\w*|sha3[-_]?(?:256|512)\b|x25519\b|encrypt\w*|decrypt\w*|keypair\w*|",
        // language/ecosystem plumbing (package managers, build tools, VCS)
        r"build\w*|compile\w*|rebuild\w*|lint\w*|test\w*|spec\b|git\b|commit\w*|branch\w*|",
        r"merge\w*|rebase\w*|stash\b|diff\b|push\w*|pull\w*|clone\w*|checkout\w*|",
        r"cargo\b|npm\b|bun\b|yarn\b|pnpm\b|pip\b|rustc\b|pytest\b|jest\b|vitest\b|cmake\b|",
        r"docker\b|nginx\b|apache\b|localhost\b|server\b|port\b|install\w*|uninstall\w*|",
        r"upgrad\w*|downgrad\w*|dependenc\w*|deploy\w*|migrat\w*|",
        // mutation verbs — a request naming one of these almost always
        // refers to the machine, not to theory
        r"creat\w*|edit\w*|modif\w*|delet\w*|renam\w*|rename\w*|move\w*|remove\w*|",
        r"overwrite\w*|refactor\w*|implement\w*|scaffold\w*|fix\w*|patch\w*|updat\w*|",
        r"change\w*|make\w*|write\w*|add\b|generat(?:e|es|ed|ing)\b|",
        // failure signals — a pasted/discussed error wants the tools
        r"err\w*|crash\w*|fail\w*|broken\b|stack\w*",
        r")\b"
    ))
    .expect("TOOL_WORD_CUES regex is valid")
});

/// Phrases lowercased and matched with `str::contains` on the lowercased
/// prompt. Deictic references to this machine/folder/project.
const PHRASE_CUES: &[&str] = &[
    "set up",
    "setup",
    "to disk",
    "this folder",
    "this directory",
    "this dir",
    "this repo",
    "my repo",
    "this repository",
    "this project",
    "my project",
    "this file",
    "my file",
    "my files",
    "this codebase",
    "my codebase",
    "this machine",
    "my machine",
    "working directory",
    "current directory",
    "in here",
    "the workspace",
    "this workspace",
    "my workspace",
    "what's in here",
    "from the documents",
    "from the downloads",
    "environment variable",
    "env var",
    "my app",
    "my code",
    "my website",
    "my program",
    "my server",
    "my database",
    "the app",
    "the codebase",
    "in the project",
    "this app",
    "this system",
    "this tool",
    "this software",
    "this backend",
    "this frontend",
    "this ui",
    "this cli",
    "this architecture",
    "this feature",
    "this implementation",
    "this endpoint",
    "this component",
    "this handler",
    "this route",
    "the repo",
    "the repository",
    "the project",
    "the backend",
    "the frontend",
    "the ui",
    "the cli",
    "the architecture",
    "the docs",
    "git history",
    "commit history",
    "recent changes",
    "recent commits",
    "recent work",
    "recent activity",
    "what changed",
    "last commit",
    "latest commit",
    "review my",
    "review the",
    "review changes",
    "review current",
    "architectural plan",
    "implementation plan",
    "following issue",
    "technical documentation",
    "read-only",
    "read only",
    "goal checklist",
    "project structure",
    "folder structure",
    "directory tree",
    "blast radius",
    "dev server",
    "background process",
    "start the server",
    "stop the server",
    "code symbols",
    "dependency tree",
];

/// `notes.txt`, `src/main.rs`, `package.json` — any dotted filename token.
/// False positives like "etc." or "U.S." cannot match (a letter must follow
/// the dot, and leading/trailing shapes differ), and fail toward Workspace.
static PATH_WITH_EXT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b[\w-][\w.-]*\.[A-Za-z][A-Za-z0-9]{0,9}\b").unwrap());

/// Leading-slash paths: `/Documents`, `./x`, `../x`, `~/x`.
static LEADING_PATH: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?:^|[\s"'(=])(?:\.{1,2}/|~/|/)[^\s/][^\s]*"#).unwrap());

/// Windows drive paths: `C:\…`, `D:/…`.
static WIN_PATH: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b[A-Za-z]:[\\/]").unwrap());

/// Dotfiles the user names inline: `.env`, `.gitignore` (≥2 chars after the
/// dot so "e.g." / "i.e." never match).
static DOTFILE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?:^|[\s"'(=])\.[a-z][a-z0-9_-]{1,15}\b"#).unwrap());

/// `@`-mentions that resolve to files: `@src/main.rs`, `@README.md`.
static MENTION_PATH: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"@[\w./~-]*[./][\w./~-]*").unwrap());

/// Any `a/b` style multi-segment candidate; each candidate is filtered by
/// [`is_path_candidate`] so English pairs (`and/or`, `he/she`, `y/n`, `km/h`)
/// are rejected while `src/main` and `documents/reports` are kept.
static MULTI_SEG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b[\w.-]+(?:/[\w.-]+)+\b").unwrap());

// ─── Compute / math / logic verification cues ────────────────────────

/// Arithmetic operators, factorials, radix literals, and math call syntax.
/// Avoids false positives on plain ISO dates (`2026-12-03`) or English pairs (`km/h`).
static COMPUTE_MATH_EXPR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?:",
        r"\d\s*[+*^%=×÷]\s*[\d(a-zA-Z]|",
        r"\d\s+[-/]\s+\d|",
        r"\d+(?:\.\d+)?[*/^%]\d+|",
        r"\d+(?:\.\d+)?\s*%|",
        r"\b\d+!|",
        r"\b0[xXbBoO][0-9a-fA-F_]+\b|",
        r"(?i)\b(?:sqrt|cbrt|sin|cos|tan|asin|acos|atan|log10|log2|ln|exp|abs|floor|ceil|gcd|lcm|factorial|nCr|nPr)\s*\(",
        r")"
    ))
    .expect("COMPUTE_MATH_EXPR regex is valid")
});

/// Explicit unit/base conversions: "convert 77.4 ft to meter", "77.4 ft in m",
/// "what is convert into 77.4 ft to meter?", or follow-ups like "now in inches".
static COMPUTE_CONVERSION: Lazy<Regex> = Lazy::new(|| {
    let units = r"(?:°\s*[cfk]|ft|feet|foot|meters?|metres?|m|cm|mm|km|inch(?:es)?|in|yd|yards?|mi|miles?|kg|mg|g|lbs?|pounds?|oz|ounces?|liters?|litres?|ml|gal|gallons?|celsius|fahrenheit|kelvin|mph|kph|km/h|m/s|knots?|bar|psi|kpa|atm|kcal|cal|kwh|wh|kw|watts?|hp|khz|mhz|ghz|hz|bytes?|kb|mb|gb|tb|kib|mib|gib|tib|seconds?|secs?|minutes?|mins?|hours?|hrs?|days?|weeks?|months?|years?|degrees?|deg|radians?|rad|acres?|hectares?|sqft|sqm|binary|hex(?:adecimal)?|octal|decimal)";
    let pat = format!(
        r"(?:\bconvert\w*\b.*\b(?:to|into|from)\b|\bconvert\w*\b.*\d|\b\d[\d.,]*\s*{units}\b.*\b(?:to|into|in|equals?|as)\b|\b0[xXbBoO][0-9a-fA-F_]+\s+(?:to|into|in)\s+(?:binary|hex(?:adecimal)?|octal|decimal)\b|\b\d+\s+(?:to|into|in)\s+(?:binary|hex(?:adecimal)?|octal)\b|^\s*(?:and\s+|now\s+)?(?:to|into|in)\s+{units}\s*\??\s*$)"
    );
    Regex::new(&pat).expect("COMPUTE_CONVERSION regex is valid")
});

/// Quantitative unit questions: "how many meters is 77.4 feet?",
/// "what is 77.4 ft in meters?".
static COMPUTE_UNIT_QUESTION: Lazy<Regex> = Lazy::new(|| {
    let units = r"(?:ft|feet|foot|meters?|metres?|cm|mm|km|inch(?:es)?|yards?|miles?|kg|lbs?|pounds?|ounces?|gallons?|liters?|litres?|celsius|fahrenheit|kelvin|mph|kph|bytes?|kb|mb|gb|tb|seconds?|minutes?|hours?|days?)";
    let pat = format!(
        r"(?:\bhow\s+(?:many|much)\b.*\b{units}\b.*\d|\b\d[\d.,]*\b.*\bhow\s+(?:many|much)\b.*\b{units}\b)"
    );
    Regex::new(&pat).expect("COMPUTE_UNIT_QUESTION regex is valid")
});

/// Mathematical, statistical, and computational verification keywords.
static COMPUTE_WORD_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"\b(?:",
        r"calculat\w*|comput\w*|evaluat\w*|simplif\w*|solv(?:e|es|ed|ing)\b|factoriz\w*|",
        r"quadratics?|polynomials?|equations?|inequalit(?:y|ies)|integrat\w*|differentiat\w*|derivatives?|",
        r"logarithms?|trigonometr\w*|matri(?:x|ces)|determinants?|eigenvalues?|",
        r"combinator\w*|permutat\w*|combinations?|probabilit(?:y|ies)|binomials?|factorials?|fibonacci|",
        r"divisors?|divisible|congruent|gcd|lcm|modulo|mod\b|remainders?|percent(?:age)?|amortiz\w*|npv|irr|",
        r"variance|quantiles?|percentiles?|regressions?|median|syllogisms?|contradictions?|deduc(?:e|tion)|",
        r"tautolog(?:y|ies)|contrapositive|satisfiable|pigeonhole|knights?|knaves?|",
        r"recalculat\w*|double[- ]check\w*",
        r")\b"
    ))
    .expect("COMPUTE_WORD_CUES regex is valid")
});

/// Logical puzzles, prime/combinatorial questions, date arithmetic, and explicit
/// Python verification requests.
static COMPUTE_LOGIC_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?:",
        r"\bprimes?\s+(?:number|factor|between|below|under|less than|up to)\w*|\bis\s+\d+\s+prime\b|",
        r"\bhow\s+(?:many|much)\b.*\b(?:\d|ways|combinations|permutations|subsets|primes|divisors|remainder|percent|probability|chance|odds)\b|",
        r"\b(?:sum|product|average|mean|median)\s+of\b.*\d|",
        r"\b(?:expected value|odds of|chance (?:of|that))\b|",
        r"\b(?:days|weeks|months|years|hours|minutes|seconds)\s+(?:between|until|since|from)\b|",
        r"\b(?:what\s+day\s+(?:of\s+the\s+week\s+)?(?:is|was|will)|leap\s+year)\b|",
        r"\b(?:verify|check|compute|run|test)\b.*\bpython\b|",
        r"\b(?:with|in|using|via)\s+python\b|",
        r"\b(?:if|given that|suppose|assume)\b.*\b(?:implies|therefore|must be|who is|which statement|which one|can we conclude|always true|necessarily|telling the truth)\b|",
        r"\b(?:truth[- ]?teller|always\s+(?:tells?\s+the\s+truth|lies?))\b|",
        r"\b(?:taller|older|younger|shorter|faster|slower|heavier|lighter|richer|poorer|higher|lower)\s+than\b.*\b(?:taller|older|younger|shorter|faster|slower|heavier|lighter|richer|poorer|higher|lower)\s+than\b|",
        r"\b(?:all|no|some)\s+[a-z]+\s+are\s+[a-z]+\b.*\b(?:therefore|must|conclude|follow)\b",
        r")"
    ))
    .expect("COMPUTE_LOGIC_CUES regex is valid")
});

const COMPUTE_PHRASE_CUES: &[&str] = &[
    "compound interest",
    "standard deviation",
    "truth table",
    "knights and knaves",
    "logic puzzle",
    "arithmetic mean",
    "geometric mean",
    "arithmetic progression",
    "geometric progression",
    "verify that",
    "verify the result",
    "verify the math",
    "verify the logic",
    "verify the calculation",
];

/// Strict local-workspace signals (files, dirs, repo diagnostics, VCS/package tooling)
/// that do not false-positive on everyday conceptual or planning language.
static EXPLICIT_LOCAL_WORD_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:",
        r"files?|folders?|directory|directories|dir\b|repo\w*|codebase|workspace|",
        r"readme|changelog|dockerfile|makefile|stacktrace\w*|traceback\w*|",
        r"grep\b|glob\b|file_tree\b|read_file\b|list_directory\b|code_symbols\b|semantic_search\b|",
        r"run_command\b|manage_process\b|todo_write\b|pqc_crypto\b|",
        r"git\b|commit\w*|diff\b|rebase\b|stash\b|cargo\b|rustc\b|npm\b|bun\b|",
        r"yarn\b|pnpm\b|pytest\b|jest\b|vitest\b|cmake\b|docker\b",
        r")\b"
    ))
    .expect("EXPLICIT_LOCAL_WORD_CUES regex is valid")
});

const EXPLICIT_LOCAL_PHRASES: &[&str] = &[
    "set up a new project",
    "to disk",
    "this folder",
    "this directory",
    "this dir",
    "this repo",
    "my repo",
    "this repository",
    "this project",
    "my project",
    "in the project",
    "this file",
    "my file",
    "my files",
    "this codebase",
    "my codebase",
    "the codebase",
    "this machine",
    "my machine",
    "working directory",
    "current directory",
    "in here",
    "the workspace",
    "this workspace",
    "my workspace",
    "what's in here",
    "from the documents",
    "from the downloads",
    "environment variable",
    "env var",
    "my app",
    "my code",
    "this app",
    "this system",
    "this software",
    "this backend",
    "this frontend",
    "this ui",
    "this cli",
    "this architecture",
    "this feature",
    "this implementation",
    "this endpoint",
    "this component",
    "this handler",
    "this route",
    "the repo",
    "the repository",
    "the backend",
    "the frontend",
    "the ui",
    "the cli",
    "the docs",
    "git history",
    "commit history",
    "recent changes",
    "recent commits",
    "recent work",
    "recent activity",
    "what changed",
    "last commit",
    "latest commit",
    "review my",
    "review the",
    "review changes",
    "review current",
    "architectural plan",
    "implementation plan",
    "following issue",
    "technical documentation",
    "read-only",
    "read only",
    "goal checklist",
    "project structure",
    "folder structure",
    "directory tree",
    "blast radius",
    "dev server",
    "background process",
    "start the server",
    "stop the server",
    "code symbols",
    "dependency tree",
    "run the tests",
];

static PROGRAMMING_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:",
        r"code|coding|coder|program|programmer|programming|script\w*|algorithm\w*|data\s+structure\w*|",
        r"functions?|methods?|classes|structs?|enums?|traits?|interfaces?|modules?|packages?|sdk|apis?|endpoints?|",
        r"middleware|handlers?|controllers?|schemas?|migrations?|queries|sql|nosql|orm|regex|compil\w*|lint\w*|",
        r"refactor\w*|debug\w*|bugs?|stacktrace\w*|traceback\w*|exceptions?|panics?|segfaults?|unit\s+tests?|integration\s+tests?|",
        r"async|await|mutex\w*|concurren\w*|websockets?|sse|http|https|graphql|grpc|jwt|oauth|",
        r"rust|cargo|python|pip|pytest|typescript|javascript|nodejs|node\.js|bun|deno|npm|yarn|pnpm|",
        r"react|nextjs|next\.js|vue|svelte|astro|tailwind\w*|html|css|scss|tsx|jsx|json|yaml|toml|",
        r"golang|java|spring\s+boot|kotlin|swift|flutter|dart|c\+\+|cpp|csharp|ruby|rails|php|laravel|",
        r"bash|shell|powershell|docker|kubernetes|k8s|terraform|github\s+actions|ci/cd|cli|tui|webapp|web\s+app|",
        r"web\s+page|html\s+page|website|codex|canvas|software|backend|frontend|fullstack|full[- ]stack|",
        r"implement\w*|scaffold\w*|deploy\w*|build\s+(?:an?\s+|the\s+)?(?:app|api|cli|tool|site|website|service|server|bot|script|game|widget|dashboard|component|module|library|extension|plugin)",
        r")\b"
    ))
    .expect("PROGRAMMING_CUES regex is valid")
});

static NON_CODING_PLAN_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:",
        r"tours?|trips?|travel\w*|itinerar\w*|vacations?|holidays?|flights?|hotels?|sightseeing|",
        r"houses?|homes?|apartments?|villas?|floor\s*plans?|kitchens?|bedrooms?|bathrooms?|renovat\w*|remodel\w*|interior\s+design|",
        r"careers?|job\s+search|job\s+hunt|resumes?|cv|promotions?|interview\s+prep|",
        r"weddings?|birthdays?|diets?|meal\s+plans?|workouts?|fitness|study\s+plans?|study\s+schedules?",
        r")\b"
    ))
    .expect("NON_CODING_PLAN_CUES regex is valid")
});

static DIRECT_SOFTWARE_BUILD_CUES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)(?:\b(?:",
        r"write|create|build|make|implement|code|develop|generate|fix|debug|refactor",
        r")\s+(?:an?\s+|the\s+)?(?:\S+\s+){0,4}",
        r"(?:app|webapp|website|web\s*page|html|script|program|code|api|service|server|bot|tool|calculator|tracker|dashboard|game|component|extension|plugin)\b|",
        r"\b(?:in|using|with)\s+(?:html|rust|python|typescript|javascript|react|nextjs|next\.js|go|java|sql)\b)"
    ))
    .expect("DIRECT_SOFTWARE_BUILD_CUES regex is valid")
});

/// Segments that are pure English glue — if EVERY segment of a candidate is
/// in this set, the candidate is not a path (`and/or` → rejected). An
/// unlisted all-lowercase pair simply fails toward Workspace (fail-open).
const PATH_STOPWORDS: &[&str] = &[
    "a", "b", "i", "o", "w", "y", "n", "s", "it", "km", "h", "vs", "and", "or", "he", "she",
    "him", "her", "his", "its", "yes", "no", "true", "false", "on", "off", "in", "out",
    "up", "down", "pros", "cons", "either", "neither", "pass", "fail", "good", "evil",
    "right", "wrong",
];

fn is_path_candidate(m: regex::Match<'_>) -> bool {
    let mut saw_real_segment = false;
    for seg in m.as_str().split('/') {
        if seg.is_empty() {
            return false;
        }
        if !PATH_STOPWORDS.contains(&seg.to_ascii_lowercase().as_str()) {
            saw_real_segment = true;
        }
    }
    saw_real_segment
}

/// Tools that run isolated verification/visualization only — calling them in
/// an earlier turn must NOT escalate subsequent pure-knowledge turns into full
/// filesystem/shell workspace mode.
fn is_compute_only_tool(name: &str) -> bool {
    matches!(name, "run_code" | "calc_eval" | "think_again" | "data_visualize")
}

/// True when the recent conversation shows workspace engagement — workspace
/// tool calls, attachments, code fences, or an earlier cue match. Used to keep
/// follow-ups like "do it" on the tool-enabled path inside coding sessions.
pub fn workspace_context_in(messages: &[crate::types::Message]) -> bool {
    /// How many recent messages the stickiness scan considers.
    const SCAN: usize = 40;
    messages.iter().rev().take(SCAN).any(|m| {
        m.tool_calls.iter().any(|tc| !is_compute_only_tool(&tc.name))
            || !m.attachments.is_empty()
            || m.content.contains("```")
            || classify_tool_need(&m.content) == ToolNeed::Workspace
    })
}

// ─── Tests ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn knowledge(prompt: &str) {
        assert_eq!(
            classify_tool_need(prompt),
            ToolNeed::Knowledge,
            "expected Knowledge for: {prompt:?}"
        );
    }

    fn workspace(prompt: &str) {
        assert_eq!(
            classify_tool_need(prompt),
            ToolNeed::Workspace,
            "expected Workspace for: {prompt:?}"
        );
    }

    fn compute(prompt: &str) {
        assert_eq!(
            classify_tool_need(prompt),
            ToolNeed::Compute,
            "expected Compute for: {prompt:?}"
        );
    }

    #[test]
    fn trivia_and_knowledge_questions_get_no_tools() {
        knowledge("what is the capital of bangladesh");
        knowledge("What is the capital of Bangladesh?");
        knowledge("who wrote hamlet");
        knowledge("why is the sky blue");
        knowledge("how do i bake sourdough bread");
        knowledge("translate goedemorgen to english");
        knowledge("explain recursion to a beginner");
        knowledge("is pluto a planet");
        knowledge("meaning of the word ephemeral");
        knowledge("tell me a joke about programmers");
        knowledge("what time zone is tokyo in");
        knowledge("brainstorm names for my podcast");
        knowledge("what's a good book about history");
    }

    #[test]
    fn math_unit_conversions_and_logic_get_compute_tools() {
        compute("what is convert into 77.4 ft to meter?");
        compute("convert 10 km to miles");
        compute("77.4 ft in m");
        compute("how many meters is 77.4 feet?");
        compute("convert 98.6 F to Celsius");
        compute("now in inches");
        compute("what is 347 * 892?");
        compute("2+2");
        compute("solve 3x^2 - 7x + 2 = 0");
        compute("17! mod 10007");
        compute("15% of 2480");
        compute("is 999983 a prime number?");
        compute("how many days between 2024-03-15 and 2026-12-03?");
        compute("truth table for (P and Q) -> R");
        compute("Alice is taller than Bob, and Bob is taller than Charlie. Who is shortest?");
        compute("If A implies B and not B, what must be true about A?");
        compute("check 77.4 * 0.3048 using python");
        compute("0xff + 0b1010");
        compute("what is 17 mod 5?");
        compute("convert 255 to binary");
        compute("what day of the week was 2000-01-01?");
        compute("what is the expected value of rolling two dice?");
        compute("knights and knaves: A says B is a knave");
    }

    #[test]
    fn conversational_and_creative_requests_get_no_tools() {
        knowledge("write a poem about the sea");
        knowledge("tell me a story about a lighthouse keeper");
        knowledge("give me a tagline for a coffee shop");
        knowledge("how do i cook rice properly");
        knowledge("summarize the plot of hamlet in two sentences");
        knowledge("what are some tips for better sleep");
    }

    #[test]
    fn file_and_directory_requests_need_tools() {
        workspace("create a HTML file from the data in /Documents dir");
        workspace("edit package.json");
        workspace("delete the file notes.txt");
        workspace("create a report in /tmp/output.html");
        workspace("read the readme");
        workspace("list the files in this folder");
        workspace("make a new directory for the assets");
        workspace("update the docs folder");
    }

    #[test]
    fn package_and_build_requests_need_tools() {
        workspace("install a package");
        workspace("install the new dependency");
        workspace("run the tests");
        workspace("the build is broken");
        workspace("npm run build");
        workspace("set up a new project with cargo");
        workspace("upgrade react to the latest version");
        workspace("deploy the service");
    }

    #[test]
    fn code_change_requests_need_tools() {
        workspace("fix the bug");
        workspace("refactor the parser");
        workspace("implement the upload endpoint");
        workspace("make a snake game in python");
        workspace("write a function that reverses a string");
        workspace("change the header color in style.css");
    }

    #[test]
    fn deictic_references_need_tools() {
        workspace("what's in here");
        workspace("look at this folder");
        workspace("check my project");
        workspace("what does this code do");
    }

    #[test]
    fn path_and_dotted_tokens_need_tools() {
        workspace("open /etc/hosts");
        workspace("summarize Documents/meeting-notes.md");
        workspace("fix bug in parser.rs");
        workspace("check src/utils/text.rs");
        workspace("what's in .gitignore");
        workspace("diff HEAD~1..HEAD"); // "diff" cue
    }

    #[test]
    fn english_slash_pairs_are_not_paths() {
        knowledge("and/or is a conjunction pair");
        knowledge("explain he/she and him/her pronouns");
        knowledge("yes/no questions are the hardest");
        knowledge("what does y/n mean in a terminal");
        knowledge("the speed of km/h explained");
    }

    #[test]
    fn bare_slash_pairs_that_look_pathlike_need_tools() {
        workspace("src/main");
        workspace("show me documents/reports");
        workspace("read src/lib");
    }

    #[test]
    fn empty_prompt_fails_open() {
        assert_eq!(classify_tool_need("   "), ToolNeed::Workspace);
    }

    #[test]
    fn workspace_context_sticks_on_code_fences_and_tool_calls() {
        // No history → plain classification.
        assert_eq!(classify_tool_need("do it"), ToolNeed::Knowledge);

        // A code-fence exchange makes the session workspace-engaged.
        let msg = crate::types::Message::new(
            crate::types::Role::Assistant,
            "here:\n```rust\nfn x() {}\n```",
        );
        assert!(workspace_context_in(&[msg]));

        // Plain small-talk history does NOT engage the workspace.
        let chat = crate::types::Message::new(
            crate::types::Role::User,
            "what is the capital of bangladesh",
        );
        assert!(!workspace_context_in(std::slice::from_ref(&chat)));

        // An earlier workspace-cue message engages the workspace.
        let task = crate::types::Message::new(crate::types::Role::User, "create a html file");
        assert!(workspace_context_in(&[chat, task]));

        // Verification-only tool calls (run_code / calc_eval) do NOT escalate
        // pure-knowledge sessions into full workspace mode.
        let mut compute_msg = crate::types::Message::new(
            crate::types::Role::Assistant,
            "77.4 ft is 23.59152 meters.",
        );
        compute_msg.tool_calls.push(crate::types::ToolCallEntry::call(
            "run_code",
            serde_json::json!({ "language": "python", "code": "print(77.4 * 0.3048)" }),
        ));
        assert!(!workspace_context_in(&[compute_msg]));
    }

    #[test]
    fn natural_language_workflows_and_project_queries_need_tools() {
        workspace("what you know about this project");
        workspace("what does this app do?");
        workspace("tell me about this system");
        workspace("Analyze read-only and design a scalable architectural plan for adding Redis caching");
        workspace("Debug the following issue: SSE reconnect drops messages");
        workspace("Draft comprehensive technical documentation for the REST API");
        workspace("Review my current git changes for bugs, security risks, and regressions.");
        workspace("what changed in the recent commits");
        workspace("show me the project structure");
        workspace("inspect how the frontend handles streaming");
        workspace("start the dev server and check the logs");
        workspace("check the blast radius before editing");
    }

    #[test]
    fn router_tag_does_not_skew_classification() {
        knowledge("[Router: Fast Response]\nwhat is the capital of bangladesh");
        knowledge("[Router: Codex Canvas]\nwrite a poem about the sea");
        workspace("[Router: Deep Analysis]\nwhat you know about this project");
        workspace("[Router: Auto]");
    }

    #[test]
    fn mode_aware_classification_separates_ask_plan_and_build() {
        use crate::types::TaskMode;

        // Ask (General): pure conceptual / general questions mentioning words like
        // "database", "server", "build", "career" get zero workspace tools unless local files are named.
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::General,
                "How do relational database indexes make queries faster?"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::General,
                "Compare Rust and Go for building a web server"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::General,
                "inspect src/main.rs in this repository"
            ),
            ToolNeed::Workspace
        );

        // Plan (Architect): tour, house, career, project planning keep workspace repo tools off;
        // repo architecture planning gets Workspace (read-only gated in chat.rs).
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Architect,
                "Plan how to build a 2-story house with a 3-bedroom layout"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Architect,
                "Plan a 5-day family tour to Cox's Bazar"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Architect,
                "Design a 6-month career transition plan"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Architect,
                "Analyze this codebase read-only and plan Redis caching for src/web/state.rs"
            ),
            ToolNeed::Workspace
        );

        // Build (Code / Debug): non-programming / tour / house / career asks get NO workspace tools.
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Code,
                "Plan a 5-day tour of Tokyo with hotel ideas"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Code,
                "How do I plan a 2-bedroom house renovation?"
            ),
            ToolNeed::Knowledge
        );
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Code,
                "Career advice for switching to a software engineering role"
            ),
            ToolNeed::Knowledge
        );
        assert!(!is_programming_or_workspace_prompt(
            "Plan a 6-month career roadmap to become a software engineer"
        ));
        assert!(is_programming_or_workspace_prompt(
            "Build a travel itinerary web app in HTML"
        ));
        assert_eq!(
            classify_tool_need_for_mode(
                TaskMode::Code,
                "Build a React component for task filtering"
            ),
            ToolNeed::Workspace
        );
    }
}
