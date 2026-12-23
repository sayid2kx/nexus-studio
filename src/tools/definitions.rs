//! Gemini function declarations for all 8 tools (port of `tools/definitions.ts`).
//!
//! Description strings and schema property trees are copied verbatim from the
//! TS `TOOL_DEFINITIONS` map. Schema wire types use the Gemini REST API names
//! (`OBJECT`, `STRING`, `BOOLEAN`, `NUMBER`, `ARRAY`) matching `SchemaType`.

use crate::gemini::types::FunctionDeclaration;
use once_cell::sync::Lazy;
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct ToolDefinition {
    pub declaration: FunctionDeclaration,
    pub category: ToolCategory,
    pub icon: &'static str,
    pub danger_level: DangerLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    Filesystem,
    Code,
    System,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DangerLevel {
    Safe,
    Moderate,
    Dangerous,
}

pub const TOOL_NAMES: [&str; 8] = [
    "read_file",
    "write_file",
    "list_directory",
    "run_command",
    "search_files",
    "edit_file",
    "grep",
    "glob",
];

// ─── Schema property builders (wire types like the Gemini REST API) ──

fn string_prop(description: &str) -> Value {
    json!({ "type": "STRING", "description": description })
}
fn string_enum_prop(description: &str, values: &[&str]) -> Value {
    json!({ "type": "STRING", "enum": values, "description": description })
}
fn number_prop(description: &str) -> Value {
    json!({ "type": "NUMBER", "description": description })
}
fn boolean_prop(description: &str) -> Value {
    json!({ "type": "BOOLEAN", "description": description })
}

fn schema_object(properties: &[(&str, Value)], required: &[&str]) -> Value {
    let mut props = serde_json::Map::new();
    for (name, value) in properties {
        props.insert((*name).to_string(), value.clone());
    }
    json!({
        "type": "OBJECT",
        "properties": Value::Object(props),
        "required": required,
    })
}

// ─── Static catalog (TS `TOOL_DEFINITIONS` map, insertion order preserved) ──

static TOOL_DEFINITIONS: Lazy<Vec<ToolDefinition>> = Lazy::new(|| {
    vec![
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "read_file".into(),
                description: "Read a text file with `cat -n` style line numbers so line positions are stable for later edits. Supports reading a targeted range with offset (1-based line) and limit (number of lines). Use ONLY to inspect existing files in the local workspace or project. NEVER call for general knowledge questions, chit-chat, or conceptual queries. Rejects binary/non-UTF-8 files and truncates overly large output.".into(),
                parameters: Some(schema_object(
                    &[
                        ("path", string_prop("Absolute or relative path to the file to read")),
                        ("offset", number_prop("1-based line number to start reading from (for targeted reads in large files). Default: 1.")),
                        ("limit", number_prop("Maximum number of lines to return when reading a range. Default: read to end of file.")),
                    ],
                    &["path"],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "📄",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "write_file".into(),
                description: "Write complete, runnable content to a file. Creates the file if it does not exist, or overwrites it if it does. Parent directories will be created automatically if they do not exist. Automated post-edit verification runs on supported languages (.rs, .ts/.tsx/.js/.jsx, .py, .sh, .json) — inspect any returned diagnostics and fix errors before completing your turn. Use when the user requests creating, writing, or overwriting a file. NEVER call for general knowledge questions or leave TODO/placeholder stubs.".into(),
                parameters: Some(schema_object(
                    &[
                        ("path", string_prop("Path to the file to write")),
                        ("content", string_prop("The full content to write to the file")),
                    ],
                    &["path", "content"],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "✏️",
            danger_level: DangerLevel::Moderate,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "list_directory".into(),
                description: "List files and directories in the specified path. Returns a structured listing showing file names, types (file/directory), and sizes. Use ONLY when exploring or verifying the local workspace directory structure for a coding or file management task. NEVER call for general knowledge questions, chit-chat, or queries unrelated to local files.".into(),
                parameters: Some(schema_object(
                    &[
                        ("path", string_prop("Path to the directory to list. Defaults to current working directory.")),
                        ("recursive", boolean_prop("If true, list recursively into subdirectories (max depth 3). Default: false.")),
                    ],
                    &[],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "📁",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "run_command".into(),
                description: "Execute a shell command and return its output. Use for running builds, tests, linters, git commands, package managers (e.g. npm install, cargo add, pip install), or project CLI tools. Commands run in a bash shell. Prefer read-only git (git log/status/diff) and file tools for exploration; do NOT run builds or test suites (e.g. cargo test, cargo check, npm test) for project overviews or read-only reviews unless explicitly asked. NEVER use to answer general knowledge questions, geography, or conceptual lookups; use `run_code` or `calc_eval` to verify mathematical or logical computations.".into(),
                parameters: Some(schema_object(
                    &[
                        ("command", string_prop("The shell command to execute (e.g., \"npm test\", \"git status\", \"ls -la\")")),
                        ("cwd", string_prop("Working directory for the command. Defaults to the current project directory.")),
                        ("timeout", number_prop("Timeout in milliseconds. Default: 30000 (30 seconds). Max: 120000 (2 minutes).")),
                    ],
                    &["command"],
                )),
            },
            category: ToolCategory::System,
            icon: "⚡",
            danger_level: DangerLevel::Moderate,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "search_files".into(),
                description: "Search for files matching a pattern or containing specific text. Uses glob patterns for file matching and grep-style search for content. Great for finding files by name, extension, or content in the local workspace. NEVER call for general knowledge questions, world trivia, or topics not in local files.".into(),
                parameters: Some(schema_object(
                    &[
                        ("pattern", string_prop("Glob pattern for file names (e.g., \"**/*.ts\", \"src/**/*.tsx\") or text to search for within files")),
                        ("path", string_prop("Directory to search in. Defaults to current working directory.")),
                        ("content_search", boolean_prop("If true, search for the pattern inside file contents (grep-style). If false, match against file names (glob-style). Default: false.")),
                    ],
                    &["pattern"],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "🔍",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "edit_file".into(),
                description: "Surgical text replacement in an existing file. Use when modifying existing code or documents in the project. `old_text` must match EXACTLY once (or set replace_all); when it appears multiple times the edit is refused with a count so you can widen `old_text` with surrounding context. Read the file first — the tool is tolerant of line-ending and trailing-whitespace differences.".into(),
                parameters: Some(schema_object(
                    &[
                        ("path", string_prop("Path to the file to edit")),
                        ("old_text", string_prop("The exact text to find and replace. Must be unambiguous (include surrounding lines when short/repeated).")),
                        ("new_text", string_prop("The replacement text")),
                        ("replace_all", boolean_prop("When true, replaces every occurrence of old_text. Default: false (multiple matches cause a hard error).")),
                    ],
                    &["path", "old_text", "new_text"],
                )),
            },
            category: ToolCategory::Code,
            icon: "🔧",
            danger_level: DangerLevel::Moderate,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "grep".into(),
                description: "Search file contents with a regex/high-power pattern across a tree. Use to locate code or definitions in the local project. NEVER call for general knowledge queries or topics not in the workspace. Choose what you get back with output_mode: matching lines with file:line numbers (\"content\"), the list of matching files (\"files_with_matches\"), or per-file match counts (\"count\"). Supports case-insensitive matching, surrounding context lines, filename glob filtering, and a result cap.".into(),
                parameters: Some(schema_object(
                    &[
                        ("pattern", string_prop("Regular expression to search for (grep-compatible). Example: \"useChat|useTerminal\"")),
                        ("path", string_prop("Directory (or file) to search. Defaults to current working directory.")),
                        ("output_mode", string_enum_prop("\"content\" = matching lines with file:lineNo prefix; \"files_with_matches\" = matching file paths only; \"count\" = match counts per file. Default: files_with_matches.", &["content", "files_with_matches", "count"])),
                        ("ignore_case", boolean_prop("Case-insensitive matching. Default: false.")),
                        ("context", number_prop("Lines of context around each match (content mode only).")),
                        ("before_context", number_prop("Lines of context BEFORE each match (content mode only).")),
                        ("after_context", number_prop("Lines of context AFTER each match (content mode only).")),
                        ("glob", string_prop("Filter searched files by filename glob (e.g. \"*.rs\", or comma-separated \"*.ts,*.tsx\"). Applies to file names, not paths.")),
                        ("head_limit", number_prop("Maximum entries returned (default 200).")),
                    ],
                    &["pattern"],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "🔎",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "glob".into(),
                description: "Find FILES whose paths match a glob pattern (e.g. \"**/*.test.ts\", \"src/components/*.tsx\"). Answers \"which files exist\" quickly and structured in the local workspace; pair with grep to locate content, and read_file to open a hit. NEVER call for general knowledge questions.".into(),
                parameters: Some(schema_object(
                    &[
                        ("pattern", string_prop("Glob pattern with **, *, ? wildcards. Example: \"src/**/*.ts\"")),
                        ("path", string_prop("Directory to scan (pattern is relative to it). Defaults to current working directory.")),
                        ("head_limit", number_prop("Maximum matches returned (default 200).")),
                    ],
                    &["pattern"],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "🧭",
            danger_level: DangerLevel::Safe,
        },
    ]
});

/// All 8 tool function declarations for Gemini (order: TS map key order).
pub fn tool_declarations() -> Vec<FunctionDeclaration> {
    TOOL_DEFINITIONS
        .iter()
        .map(|t| t.declaration.clone())
        .collect()
}

// ─── Control tools (SOTA harness, Rust-only — NOT part of the TS map) ──
//
// `think_again` is a self-review control tool: calling it grants the model
// ONE more agent round to re-examine its previous answer and produce a
// corrected / better solution. The MODEL decides when a problem is hard
// enough to warrant extra thinking — there is no user-facing command or
// depth setting. The chat engine enforces the per-turn budget
// (`chat::RETHINK_MAX_ROUNDS`) and rewrites the ack with the round count.
//
// `ask_user` (AskUserQuestion parity) pauses for the user's structured
// multiple-choice answers when the request lacks key context; `todo_write`
// (TodoWrite parity) maintains the harness task list the UI renders as a
// live checklist and that `/go` executes task-by-task.

pub static CONTROL_TOOLS: Lazy<Vec<ToolDefinition>> = Lazy::new(|| {
    vec![
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "think_again".into(),
                description: "Grant yourself one more self-review round. Call this ONLY when your previous answer is not yet good enough to deliver: complex or multi-part requirements you may have missed, tricky logic that must compile and run correctly, or a suspected bug / better structure in what you just produced. In the granted round: re-verify every requirement, fix all defects, and output the complete corrected solution (full files/commands, never a summary alone). NEVER call it for simple questions, general knowledge, quick lookups, or answers you already verified — finishing your answer without calling it means you consider it correct.".into(),
                parameters: Some(schema_object(
                    &[(
                        "reason",
                        string_prop("One line stating what to focus on in the extra round (e.g. 'verify edge cases in the parser', 're-check that requirement 3 is actually implemented')"),
                    )],
                    &["reason"],
                )),
            },
            category: ToolCategory::System,
            icon: "♻",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "ask_user".into(),
                description: "Ask the user structured multiple-choice questions to resolve missing context BEFORE you build the wrong thing. Use it when the request under-specifies a decision that changes the solution (target language/stack, file locations, framework choice, behavior on ambiguity, scope or priorities) and the answer cannot be inferred from the workspace, the conversation, or reasonable defaults. Do NOT ask what you can resolve yourself, and never re-ask something already answered. NEVER call for general knowledge questions or conversational requests. 1-4 questions per call; each question needs a short `header` (max 12 chars, e.g. \"Stack\"), a focused `question`, and 2-4 concrete mutually-exclusive `options`, each with a one-line trade-off `description`. Set `multiSelect` only when several answers can legitimately combine. The user's selections (or skipped questions) return as the tool result — build on them immediately.".into(),
                parameters: Some(schema_object(
                    &[(
                        "questions",
                        json!({
                            "type": "ARRAY",
                            "description": "1-4 clarifying questions, asked all at once",
                            "items": schema_object(
                                &[
                                    ("header", string_prop("Short label for the question (max 12 chars), shown as a chip, e.g. \"Stack\" or \"DB\"")),
                                    ("question", string_prop("The focused question the user answers, one decision per question")),
                                    ("options", json!({
                                        "type": "ARRAY",
                                        "description": "2-4 concrete answer choices",
                                        "items": schema_object(
                                            &[
                                                ("label", string_prop("The selectable answer, one line, imperative phrasing e.g. \"Use SQLite\"")),
                                                ("description", string_prop("One-line trade-off or consequence of choosing this")),
                                            ],
                                            &["label"],
                                        ),
                                    })),
                                    ("multiSelect", boolean_prop("When true the user may check several options (Space toggles). Default: false.")),
                                ],
                                &["header", "question", "options"],
                            ),
                        }),
                    )],
                    &["questions"],
                )),
            },
            category: ToolCategory::System,
            icon: "❓",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "todo_write".into(),
                description: "Record and maintain the structured todo list for the current task (the user watches this checklist live). Call it BEFORE implementation when the request involves 3+ distinct actions, multiple files, or sequential dependencies; skip it for trivial single-step work. NEVER call for simple questions, explanations, general knowledge, or conversational prompts. Every call REPLACES the whole list, so always send the complete up-to-date set. Keep exactly ONE task `in_progress` while actively working: flip it on when you start, and mark it `completed` immediately after it is done and verified — never batch completions at the end. Tasks are imperative and verifiable (name the files/commands involved); `activeForm` is the present-continuous form shown while it runs (\"Fixing SSE parser null handling\"). Drop tasks that turned out unnecessary by simply omitting them.".into(),
                parameters: Some(schema_object(
                    &[(
                        "todos",
                        json!({
                            "type": "ARRAY",
                            "description": "The complete task list after this update (replaces the previous list)",
                            "items": schema_object(
                                &[
                                    ("content", string_prop("Imperative task statement, e.g. \"Fix SSE parser null handling\"")),
                                    ("status", string_enum_prop("pending | in_progress | completed — exactly one task may be in_progress while working", &["pending", "in_progress", "completed"])),
                                    ("activeForm", string_prop("Present-continuous form shown while the task runs, e.g. \"Fixing SSE parser null handling\". Defaults to content when omitted.")),
                                ],
                                &["content", "status"],
                            ),
                        }),
                    )],
                    &["todos"],
                )),
            },
            category: ToolCategory::System,
            icon: "📋",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "task".into(),
                description: "Delegate a self-contained subtask to an isolated subagent and get back only its final report (the subagent's working context never enters this conversation). Use for parallelizable research/investigation (agent=\"explore\"), multi-step verification, or custom workspace agents from `.nexus/agents/*.md`. Subagents are read-only unless a custom agent with `mutating: true` runs under bypass-permissions; they cannot ask the user questions. Multiple `task` calls in one block run concurrently when independent. The prompt must be self-contained — the subagent sees nothing of this conversation.".into(),
                parameters: Some(schema_object(
                    &[
                        ("description", string_prop("Short label for the delegated work, e.g. \"Trace SSE reconnect path\"")),
                        ("prompt", string_prop("Complete self-contained instructions for the subagent, including what its final report must contain")),
                        ("agent", string_prop("Agent to run: \"explore\" (read-only search), \"general\" (default), or a custom `.nexus/agents/*.md` name")),
                        ("model", string_prop("Optional per-call model override (flash-lite, hydrogen, helium)")),
                    ],
                    &["prompt"],
                )),
            },
            category: ToolCategory::System,
            icon: "🤖",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "skill".into(),
                description: "Load a skill's full instructions by name. Skills are packaged instruction bundles discovered from `.nexus/skills/<name>/SKILL.md` (workspace) or `~/.nexus/skills/<name>/SKILL.md` (user); their names/descriptions are listed in your system prompt under \"Available Skills\". Load a skill BEFORE starting work it clearly matches, and follow its instructions for that work.".into(),
                parameters: Some(schema_object(
                    &[("name", string_prop("Skill name exactly as listed (frontmatter name or directory name)"))],
                    &["name"],
                )),
            },
            category: ToolCategory::System,
            icon: "📚",
            danger_level: DangerLevel::Safe,
        },
    ]
});

/// Extended SOTA tools for web research, code symbol navigation, tree exploration, and calculation.
pub static EXTENDED_TOOLS: Lazy<Vec<ToolDefinition>> = Lazy::new(|| {
    vec![
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "web_fetch".into(),
                description: "Fetch web content or API documentation from a remote URL. Returns cleaned readable text or markdown with HTML scripts/styles removed. Use when documentation, API references, research, or online specifications are needed. Do not use for local files.".into(),
                parameters: Some(schema_object(
                    &[("url", string_prop("The full HTTP or HTTPS URL to fetch"))],
                    &["url"],
                )),
            },
            category: ToolCategory::Web,
            icon: "🌐",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "file_tree".into(),
                description: "Generate a formatted directory hierarchy tree of the workspace or a subdirectory. Useful for understanding project layout, nested modules, and architecture at a glance without reading every file. Automatically ignores build artifacts and dependencies (e.g. node_modules, target, .git).".into(),
                parameters: Some(schema_object(
                    &[
                        ("path", string_prop("Directory path to inspect (defaults to current working directory)")),
                        ("max_depth", number_prop("Maximum directory nesting depth (default 3, max 5)")),
                    ],
                    &[],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "🌳",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "code_symbols".into(),
                description: "Extract high-level code symbols (functions, structs, classes, interfaces, traits, enums, types) from a source file in Rust, TypeScript, JavaScript, Python, Go, or Java. Returns line numbers and signatures for fast architectural scanning without reading thousands of lines.".into(),
                parameters: Some(schema_object(
                    &[("path", string_prop("Path to the source file to inspect"))],
                    &["path"],
                )),
            },
            category: ToolCategory::Code,
            icon: "🔣",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "calc_eval".into(),
                description: "Evaluate precision mathematical calculations, scientific functions (sqrt, ln, log10, trig), unit conversions, or clinical formulas (crcl, bmi, bsa, map, gfr, chads_vasc). Use for exact arithmetic, dosages, algorithm complexities, or statistical verification rather than estimating mentally.".into(),
                parameters: Some(schema_object(
                    &[("expression", string_prop("Arithmetic expression or formula e.g. '(140 - 60) * 70 / (72 * 1.2)', 'crcl(65, 70, 1.1, true)', 'bmi(75, 180)', 'map(120, 80)', or 'c_to_f(37)'"))],
                    &["expression"],
                )),
            },
            category: ToolCategory::System,
            icon: "🔢",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "content_metrics".into(),
                description: "Analyze written content or copy for readability scores (Flesch Reading Ease, Flesch-Kincaid Grade, Gunning Fog Index), word/syllable counts, silent reading time, speaking/voiceover time, tone classification, and social character limits (X/Twitter, LinkedIn, Meta description).".into(),
                parameters: Some(schema_object(
                    &[("text", string_prop("Text content to analyze for metrics, readability, and social fit"))],
                    &["text"],
                )),
            },
            category: ToolCategory::Code,
            icon: "✍️",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "clinical_reference".into(),
                description: "Look up standard clinical laboratory reference ranges (CBC, BMP, CMP, Cardiac biomarkers, Coagulation, ABG), decode medical abbreviations/acronyms, or screen a list of medications for critical drug-drug interactions and black-box contraindications.".into(),
                parameters: Some(schema_object(
                    &[
                        ("lab_query", string_prop("Optional lab test or panel name to search reference ranges (e.g. 'potassium', 'troponin', 'CBC')")),
                        ("abbreviation", string_prop("Optional medical abbreviation to decode (e.g. 'NPO', 'PRN', 'STEMI', 'CHF')")),
                        ("medications", string_prop("Optional comma-separated medication list to check for dangerous drug-drug interactions")),
                    ],
                    &[],
                )),
            },
            category: ToolCategory::System,
            icon: "🩺",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "quiz_generator".into(),
                description: "Generate structured, interactive quizzes and conceptual self-check questions on any topic. Includes question, multiple-choice options, correct answer index, pedagogical explanation, and distractor rationales.".into(),
                parameters: Some(schema_object(
                    &[
                        ("topic", string_prop("The subject or concept to generate quiz questions for")),
                        ("num_questions", number_prop("Number of questions to generate (default 3, max 10)")),
                        ("difficulty", string_enum_prop("Difficulty level: 'Beginner', 'Intermediate', or 'Advanced'", &["Beginner", "Intermediate", "Advanced"])),
                    ],
                    &["topic"],
                )),
            },
            category: ToolCategory::System,
            icon: "🎓",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "flashcard_builder".into(),
                description: "Build a structured flashcard study deck from notes, topics, or concepts using the Leitner spaced repetition system with front prompts, back definitions, and memory hints.".into(),
                parameters: Some(schema_object(
                    &[
                        ("topic", string_prop("The subject or domain of the flashcard deck")),
                        ("content", string_prop("Raw notes or concept list to distill into flashcards")),
                    ],
                    &["topic", "content"],
                )),
            },
            category: ToolCategory::System,
            icon: "🗂️",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "prompt_templates".into(),
                description: "List or search curated domain prompt templates across Software Engineering, Content Creation, Medicine, and Education to scaffold high-quality multi-disciplinary tasks.".into(),
                parameters: Some(schema_object(
                    &[
                        ("category", string_enum_prop("Filter by category: 'coding', 'content', 'medical', 'education', or 'all'", &["coding", "content", "medical", "education", "all"])),
                        ("query", string_prop("Optional search query across titles and descriptions")),
                    ],
                    &[],
                )),
            },
            category: ToolCategory::System,
            icon: "📑",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "data_visualize".into(),
                description: "Validate and format an interactive chart, KPI scorecard, Mermaid diagram, or financial DCF block for the studio UI. Supports: 'bar', 'hbar', 'stacked', 'line', 'area', 'scatter', 'combo', 'pie', 'donut', 'kpi', 'mermaid', 'financial'. Returns a validated fenced block — include that returned block verbatim in your final markdown response so the UI renders it interactively.".into(),
                parameters: Some(schema_object(
                    &[
                        ("chart_type", string_enum_prop("Visualization type", &["bar", "hbar", "stacked", "line", "area", "scatter", "combo", "pie", "donut", "kpi", "mermaid", "financial"])),
                        ("title", string_prop("Display title for the chart or diagram")),
                        ("data", string_prop("JSON data string or Mermaid syntax. For charts: JSON with labels and series/values. For mermaid: valid diagram syntax. For financial: scenario assumptions.")),
                        ("subtitle", string_prop("Optional subtitle, unit, or currency description (e.g. 'In Millions USD', 'Q1-Q4 2025')")),
                    ],
                    &["chart_type", "title", "data"],
                )),
            },
            category: ToolCategory::Code,
            icon: "📊",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "manage_process".into(),
                description: "Manage long-running background processes (dev servers, watchers, preview servers) in the studio backend without blocking turn execution. Use action=\"start\" to spawn a background server, action=\"logs\" to read recent output lines, action=\"list\" to inspect active/exited processes, and action=\"stop\" to terminate a process group.".into(),
                parameters: Some(schema_object(
                    &[
                        ("action", string_enum_prop("Lifecycle operation to perform", &["start", "logs", "stop", "list"])),
                        ("command", string_prop("Shell command to run when action=\"start\" (e.g. \"bun run dev\", \"cargo run --bin nexus-server\")")),
                        ("cwd", string_prop("Working directory when action=\"start\". Defaults to workspace root.")),
                        ("id", string_prop("Process UUID returned by start/list, required for action=\"logs\" or \"stop\".")),
                        ("tail", number_prop("Recent log line count to return for action=\"logs\" (default 100).")),
                    ],
                    &["action"],
                )),
            },
            category: ToolCategory::System,
            icon: "🖥️",
            danger_level: DangerLevel::Moderate,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "complete_goal".into(),
                description: "Signal verified completion of an autonomous goal. Requires concrete evidence of what was achieved and tested. If a verification command (e.g. `cargo test`, `npm test`) is provided, it will be executed as an automated quality gate before completion is accepted.".into(),
                parameters: Some(schema_object(
                    &[
                        ("evidence", string_prop("Detailed evidence and summary of what was accomplished and verified")),
                        ("verification_command", string_prop("Optional automated test or build command to verify completion (e.g. 'cargo test', 'npm test')")),
                    ],
                    &["evidence"],
                )),
            },
            category: ToolCategory::System,
            icon: "🏁",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "run_code".into(),
                description: "Execute a self-contained Python (`python3`) verification script in an isolated temporary sandbox (does not modify workspace files) and return stdout, stderr, and exit code. ALWAYS call this (or `calc_eval`) before answering mathematical calculations, unit conversions, algebra, combinatorics, probability, date/time math, bitwise logic, or logical puzzles. Write complete Python using stdlib (`math`, `fractions.Fraction`, `decimal.Decimal`, `itertools`, `datetime`, `collections`, `statistics`), assert constraints/invariants when helpful, and always `print(...)` clearly labeled results to `stdout`. If execution fails, inspect `stderr` and fix + re-run before answering. Only Python (`python`) is supported.".into(),
                parameters: Some(schema_object(
                    &[
                        ("language", string_enum_prop("Programming language to execute (only 'python' is supported).", &["python"])),
                        ("code", string_prop("Complete self-contained Python source code that checks constraints and prints the verified result(s) to stdout.")),
                        ("stdin", string_prop("Optional standard input text passed to the program.")),
                        ("timeout_ms", number_prop("Execution timeout in milliseconds (default: 10000, max: 30000).")),
                    ],
                    &["language", "code"],
                )),
            },
            category: ToolCategory::Code,
            icon: "🧪",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "pqc_crypto".into(),
                description: "Perform real NIST-standardized Post-Quantum Cryptography operations in the local Studio Rust engine: inspect PQC TLS 1.3 & keystore status ('status'), compute quantum-safe digests ('hash': SHA3-256, SHA3-512, SHA-256), generate FIPS 203 ML-KEM (512/768/1024), FIPS 204 ML-DSA (44/65/87), or Hybrid X25519+ML-KEM-768 keypairs ('keygen'), run Hybrid X25519+ML-KEM-768+AES-256-GCM authenticated encryption/decryption ('encrypt', 'decrypt'), and create or verify FIPS 204 ML-DSA signatures ('sign', 'verify'). Uses the Studio's local PQC keystore by default when recipient/signing keys are omitted.".into(),
                parameters: Some(schema_object(
                    &[
                        ("action", string_enum_prop("Operation to perform", &["status", "hash", "keygen", "encrypt", "decrypt", "sign", "verify"])),
                        ("algorithm", string_prop("Algorithm: 'Hybrid-X25519-ML-KEM-768', 'ML-KEM-512', 'ML-KEM-768', 'ML-KEM-1024', 'ML-DSA-44', 'ML-DSA-65', 'ML-DSA-87', 'SHA3-256', 'SHA3-512', or 'SHA-256'.")),
                        ("input", string_prop("Input text/payload to hash, encrypt, sign, or verify.")),
                        ("envelope", string_prop("JSON envelope string for 'decrypt' (HybridEnvelopeV1) or 'verify' (SignedEnvelopeV1).")),
                        ("public_key", string_prop("Recipient Hybrid public bundle (for 'encrypt') or base64 ML-DSA verifying key (for 'verify').")),
                        ("signature", string_prop("Base64 ML-DSA signature when verifying without a JSON envelope.")),
                        ("context", string_prop("Optional FIPS 204 context string (max 255 bytes) or AES-GCM AAD domain tag.")),
                        ("save_label", string_prop("Optional label on 'keygen' to store the keypair in the Studio PQC keystore (keeps private seed local).")),
                    ],
                    &["action"],
                )),
            },
            category: ToolCategory::System,
            icon: "🔐",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "semantic_search".into(),
                description: "Ranked natural-language workspace search (BM25 over code/text chunks, camelCase/snake_case identifier splitting). Use when you know the concept but not the exact string — e.g. 'where do we handle SSE reconnects?', 'permission grant cache', 'rollback checkpoint pruning' — instead of guessing identifiers for grep. Returns the best-matching file:line chunks with snippets; follow up with read_file/grep for precision. Optional `path` narrows to a subdirectory.".into(),
                parameters: Some(schema_object(
                    &[
                        ("query", string_prop("Natural-language question or concept terms to rank workspace chunks by")),
                        ("path", string_prop("Optional subdirectory to search (defaults to the workspace root)")),
                        ("max_results", number_prop("Maximum hits to return (default 8, max 20)")),
                    ],
                    &["query"],
                )),
            },
            category: ToolCategory::Filesystem,
            icon: "🔎",
            danger_level: DangerLevel::Safe,
        },
        ToolDefinition {
            declaration: FunctionDeclaration {
                name: "web_search".into(),
                description: "Search the web for current information (news, docs, releases, prices) and return ranked result titles, URLs, and snippets. Use when the answer may have changed after training or lives online; follow up with web_fetch on the promising URLs for full text. Provider chain: Brave/Tavily API keys when configured, else DuckDuckGo.".into(),
                parameters: Some(schema_object(
                    &[
                        ("query", string_prop("Search query terms")),
                        ("max_results", number_prop("Maximum results to return (default 8, max 20)")),
                    ],
                    &["query"],
                )),
            },
            category: ToolCategory::Web,
            icon: "🌍",
            danger_level: DangerLevel::Safe,
        },
    ]
});

/// Control-augmented declaration set used by turn drivers (chat engine, goal
/// engine): the TS 8-tool surface plus `think_again`, `ask_user`, `todo_write`,
/// and the SOTA extended tools (`web_fetch`, `file_tree`, `code_symbols`, `calc_eval`).
pub fn tool_declarations_with_control() -> Vec<FunctionDeclaration> {
    let mut decls = tool_declarations();
    decls.extend(CONTROL_TOOLS.iter().map(|t| t.declaration.clone()));
    decls.extend(EXTENDED_TOOLS.iter().map(|t| t.declaration.clone()));
    decls
}

/// Interactive `ChatEngine` declaration set for `mode`.
///
/// Omits `complete_goal` (an autonomous `goal_engine`-only completion signal
/// whose description instructs running test suites as a quality gate) and
/// keeps domain-only tools scoped to their relevant modes so general/coding
/// turns carry a focused, high-signal tool surface.
pub fn tool_declarations_for_chat(mode: crate::types::TaskMode) -> Vec<FunctionDeclaration> {
    use crate::types::TaskMode;

    let allow_extended = |name: &str| -> bool {
        match name {
            "complete_goal" => false,
            "manage_process" => matches!(
                mode,
                TaskMode::Code | TaskMode::Architect | TaskMode::Debug | TaskMode::General
            ),
            "clinical_reference" => matches!(mode, TaskMode::Medical | TaskMode::General),
            "quiz_generator" | "flashcard_builder" => {
                matches!(mode, TaskMode::Tutor | TaskMode::General)
            }
            "content_metrics" | "prompt_templates" => {
                matches!(mode, TaskMode::Creative | TaskMode::Tutor | TaskMode::General)
            }
            "pqc_crypto" => matches!(
                mode,
                TaskMode::Code | TaskMode::Architect | TaskMode::Debug | TaskMode::General
            ),
            _ => true,
        }
    };

    let mut decls = tool_declarations();
    decls.extend(CONTROL_TOOLS.iter().map(|t| t.declaration.clone()));
    decls.extend(
        EXTENDED_TOOLS
            .iter()
            .filter(|t| allow_extended(&t.declaration.name))
            .map(|t| t.declaration.clone()),
    );
    decls
}

/// Focused verification tool surface for [`crate::tools::need::ToolNeed::Compute`]
/// turns (math, unit conversions, logic puzzles) without exposing workspace
/// filesystem or shell mutation tools.
pub fn tool_declarations_for_compute(mode: crate::types::TaskMode) -> Vec<FunctionDeclaration> {
    use crate::types::TaskMode;

    let mut decls = Vec::with_capacity(5);
    for name in ["run_code", "calc_eval", "think_again", "data_visualize"] {
        if let Some(def) = get_tool_info(name) {
            decls.push(def.declaration);
        }
    }
    if matches!(mode, TaskMode::Medical | TaskMode::General)
        && let Some(def) = get_tool_info("clinical_reference")
    {
        decls.push(def.declaration);
    }
    decls
}

/// Get tool info by name (TS map + control tools + extended tools).
pub fn get_tool_info(name: &str) -> Option<ToolDefinition> {
    TOOL_DEFINITIONS
        .iter()
        .chain(CONTROL_TOOLS.iter())
        .chain(EXTENDED_TOOLS.iter())
        .find(|t| t.declaration.name == name)
        .cloned()
}

/// Display icon from the TS TOOL_DEFINITIONS map (falls back to 🛠️).
pub fn tool_icon(name: &str) -> Option<&'static str> {
    TOOL_DEFINITIONS
        .iter()
        .chain(CONTROL_TOOLS.iter())
        .chain(EXTENDED_TOOLS.iter())
        .find(|t| t.declaration.name == name)
        .map(|t| t.icon)
        .or(Some("🛠️"))
}

// ─── Tests (getToolDeclarations / getToolInfo contract) ──

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn declarations_match_map_order_and_size() {
        let decls = tool_declarations();
        assert_eq!(decls.len(), 8);
        let names: Vec<&str> = decls.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, TOOL_NAMES.to_vec());
        // Order: TS map insertion order (declaration call-site contract).
        assert_eq!(names[0], "read_file");
        assert_eq!(names[3], "run_command");
        assert_eq!(names[7], "glob");
    }

    #[test]
    fn descriptions_are_verbatim() {
        let decl = get_tool_info("read_file").unwrap().declaration;
        assert!(
            decl.description
                .starts_with("Read a text file with `cat -n` style line numbers")
        );
        assert!(decl.description.ends_with("truncates overly large output."));

        let edit = get_tool_info("edit_file").unwrap().declaration;
        assert!(
            edit.description
                .starts_with("Surgical text replacement in an existing file.")
        );

        let glob = get_tool_info("glob").unwrap().declaration;
        assert!(
            glob.description
                .starts_with("Find FILES whose paths match a glob pattern")
        );
    }

    #[test]
    fn schema_trees_use_wire_type_names() {
        let decl = get_tool_info("read_file").unwrap().declaration;
        let params = decl.parameters.expect("read_file has parameters");
        assert_eq!(params.get("type").and_then(Value::as_str), Some("OBJECT"));
        let props = params.get("properties").and_then(Value::as_object).unwrap();
        assert_eq!(
            props
                .get("path")
                .unwrap()
                .get("type")
                .and_then(Value::as_str),
            Some("STRING")
        );
        assert_eq!(
            props
                .get("offset")
                .unwrap()
                .get("type")
                .and_then(Value::as_str),
            Some("NUMBER")
        );
        let required = params.get("required").and_then(Value::as_array).unwrap();
        assert_eq!(required.len(), 1);
        assert_eq!(required[0].as_str(), Some("path"));
    }

    #[test]
    fn categories_icons_and_danger_levels() {
        let run = get_tool_info("run_command").unwrap();
        assert!(matches!(run.category, ToolCategory::System));
        assert!(matches!(run.danger_level, DangerLevel::Moderate));
        assert_eq!(run.icon, "⚡");

        let write = get_tool_info("write_file").unwrap();
        assert_eq!(write.icon, "✏️");
        let list = get_tool_info("list_directory").unwrap();
        assert!(matches!(list.danger_level, DangerLevel::Safe));
    }

    #[test]
    fn unknown_tool_has_no_info_and_fallback_icon() {
        assert!(get_tool_info("no_such_tool").is_none());
        assert_eq!(tool_icon("no_such_tool"), Some("🛠️"));
        assert_eq!(tool_icon("read_file"), Some("📄"));
    }

    /// Control tools (Rust-only surface): `think_again` self-review,
    /// `ask_user` clarification prompts and `todo_write` task tracking —
    /// all resolvable for the UI rows, all kept OUT of the TS-parity
    /// `tool_declarations()` surface (stays 8).
    #[test]
    fn control_tool_declared_and_separate_from_ts_parity_surface() {
        // TS-parity surface untouched.
        let decls = tool_declarations();
        assert_eq!(decls.len(), 8);
        assert!(!decls.iter().any(|d| d.name == "think_again"));
        assert!(!decls.iter().any(|d| d.name == "ask_user"));
        assert!(!decls.iter().any(|d| d.name == "todo_write"));

        // Control-and-extension augmented surface: 8 + 5 + 16 = 29, in catalog order.
        let with_control = tool_declarations_with_control();
        assert_eq!(with_control.len(), 29);
        assert_eq!(with_control[8].name, "think_again");
        assert_eq!(with_control[9].name, "ask_user");
        assert_eq!(with_control[10].name, "todo_write");
        assert_eq!(with_control[11].name, "task");
        assert_eq!(with_control[12].name, "skill");
        assert_eq!(with_control[13].name, "web_fetch");
        assert_eq!(with_control[14].name, "file_tree");
        assert_eq!(with_control[15].name, "code_symbols");
        assert_eq!(with_control[16].name, "calc_eval");
        assert_eq!(with_control[17].name, "content_metrics");
        assert_eq!(with_control[18].name, "clinical_reference");
        assert_eq!(with_control[19].name, "quiz_generator");
        assert_eq!(with_control[20].name, "flashcard_builder");
        assert_eq!(with_control[21].name, "prompt_templates");
        assert_eq!(with_control[22].name, "data_visualize");
        assert_eq!(with_control[23].name, "manage_process");
        assert_eq!(with_control[24].name, "complete_goal");
        assert_eq!(with_control[25].name, "run_code");
        assert_eq!(with_control[26].name, "pqc_crypto");
        assert_eq!(with_control[27].name, "semantic_search");
        assert_eq!(with_control[28].name, "web_search");
        let task = get_tool_info("task").expect("task resolvable");
        assert_eq!(task.icon, "🤖");
        assert!(matches!(task.danger_level, DangerLevel::Safe));
        assert!(get_tool_info("skill").is_some());
        let sem = get_tool_info("semantic_search").expect("semantic_search resolvable");
        assert_eq!(sem.icon, "🔎");
        assert!(matches!(sem.danger_level, DangerLevel::Safe));

        let viz = get_tool_info("data_visualize").expect("data_visualize resolvable");
        assert_eq!(viz.icon, "📊");
        assert!(matches!(viz.danger_level, DangerLevel::Safe));

        let rethink = get_tool_info("think_again").expect("think_again resolvable");
        assert_eq!(rethink.icon, "♻");
        assert!(matches!(rethink.danger_level, DangerLevel::Safe));
        let params = rethink
            .declaration
            .parameters
            .expect("think_again has parameters");
        let required = params.get("required").and_then(Value::as_array).unwrap();
        assert_eq!(required.len(), 1);
        assert_eq!(required[0].as_str(), Some("reason"));
        assert!(
            rethink
                .declaration
                .description
                .starts_with("Grant yourself one more self-review round.")
        );

        // `ask_user`: questions array schema with per-question options.
        let ask = get_tool_info("ask_user").expect("ask_user resolvable");
        assert_eq!(ask.icon, "❓");
        let params = ask.declaration.parameters.expect("ask_user has parameters");
        let required = params.get("required").and_then(Value::as_array).unwrap();
        assert_eq!(required.len(), 1);
        assert_eq!(required[0].as_str(), Some("questions"));
        assert!(
            ask.declaration
                .description
                .contains("Ask the user structured multiple-choice questions")
        );

        // `todo_write`: todos array with content/status/activeForm items.
        let todo = get_tool_info("todo_write").expect("todo_write resolvable");
        assert_eq!(todo.icon, "📋");
        let params = todo
            .declaration
            .parameters
            .expect("todo_write has parameters");
        let required = params.get("required").and_then(Value::as_array).unwrap();
        assert_eq!(required.len(), 1);
        assert_eq!(required[0].as_str(), Some("todos"));
        assert!(
            todo.declaration
                .description
                .starts_with("Record and maintain the structured todo list")
        );
    }

    #[test]
    fn chat_declarations_omit_complete_goal_and_scope_domain_tools() {
        use crate::types::TaskMode;

        let code = tool_declarations_for_chat(TaskMode::Code);
        fn names(decls: &[FunctionDeclaration]) -> Vec<&str> {
            decls.iter().map(|d| d.name.as_str()).collect()
        }
        let code_names = names(&code);
        assert!(!code_names.contains(&"complete_goal"));
        assert!(!code_names.contains(&"clinical_reference"));
        assert!(!code_names.contains(&"quiz_generator"));
        assert!(!code_names.contains(&"flashcard_builder"));
        assert!(!code_names.contains(&"content_metrics"));
        assert!(code_names.contains(&"read_file"));
        assert!(code_names.contains(&"file_tree"));
        assert!(code_names.contains(&"code_symbols"));
        assert!(code_names.contains(&"data_visualize"));
        assert!(code_names.contains(&"manage_process"));
        assert!(code_names.contains(&"run_code"));
        assert!(code_names.contains(&"pqc_crypto"));

        let med = tool_declarations_for_chat(TaskMode::Medical);
        let med_names = names(&med);
        assert!(med_names.contains(&"clinical_reference"));
        assert!(med_names.contains(&"run_code"));
        assert!(!med_names.contains(&"manage_process"));
        assert!(!med_names.contains(&"pqc_crypto"));
        assert!(!med_names.contains(&"complete_goal"));

        let tutor = tool_declarations_for_chat(TaskMode::Tutor);
        let tutor_names = names(&tutor);
        assert!(tutor_names.contains(&"quiz_generator"));
        assert!(tutor_names.contains(&"flashcard_builder"));
        assert!(tutor_names.contains(&"run_code"));
        assert!(!tutor_names.contains(&"manage_process"));
        assert!(!tutor_names.contains(&"pqc_crypto"));
        assert!(!tutor_names.contains(&"complete_goal"));

        let general = tool_declarations_for_chat(TaskMode::General);
        let gen_names = names(&general);
        assert!(gen_names.contains(&"clinical_reference"));
        assert!(gen_names.contains(&"quiz_generator"));
        assert!(gen_names.contains(&"content_metrics"));
        assert!(gen_names.contains(&"manage_process"));
        assert!(gen_names.contains(&"run_code"));
        assert!(gen_names.contains(&"pqc_crypto"));
        assert!(!gen_names.contains(&"complete_goal"));

        let compute_code = tool_declarations_for_compute(TaskMode::Code);
        let compute_names = names(&compute_code);
        assert!(compute_names.contains(&"run_code"));
        assert!(compute_names.contains(&"calc_eval"));
        assert!(compute_names.contains(&"think_again"));
        assert!(compute_names.contains(&"data_visualize"));
        assert!(!compute_names.contains(&"write_file"));
        assert!(!compute_names.contains(&"run_command"));
        assert!(!compute_names.contains(&"clinical_reference"));

        let compute_med = tool_declarations_for_compute(TaskMode::Medical);
        assert!(names(&compute_med).contains(&"clinical_reference"));

        let run_code_def = get_tool_info("run_code").expect("run_code resolvable");
        let run_code_params = run_code_def.declaration.parameters.unwrap();
        let lang_enum = run_code_params["properties"]["language"]["enum"]
            .as_array()
            .expect("language enum");
        assert_eq!(lang_enum.as_slice(), &[serde_json::json!("python")]);

        let proc_def = get_tool_info("manage_process").expect("manage_process resolvable");
        let proc_params = proc_def.declaration.parameters.unwrap();
        let action_enum = proc_params["properties"]["action"]["enum"]
            .as_array()
            .expect("action enum");
        assert_eq!(action_enum.len(), 4);
    }
}
