//! Nexus shared backend types (port of `src/types/index.ts` + browser wire models).
//!
//! Every module in the crate codes against these definitions. Presentation
//! models (`ContentBlock`, `InlineSegment`, `Token`, …) mirror the TypeScript
//! parser outputs in `utils/markdown.ts` and `utils/syntax-highlight.ts`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

// ─────────────────────────────────────────────
// Models & task modes
// ─────────────────────────────────────────────

/// Supported Gemini models across backend and UI pickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GeminiModel {
    #[default]
    FlashLiteLatest,
    FlashLatest,
    Hydrogen4,
}

impl GeminiModel {
    pub const ALL: [GeminiModel; 3] = [
        GeminiModel::FlashLiteLatest,
        GeminiModel::FlashLatest,
        GeminiModel::Hydrogen4,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            GeminiModel::FlashLiteLatest => "gemini-flash-lite-latest",
            GeminiModel::FlashLatest => "gemini-flash-latest",
            GeminiModel::Hydrogen4 => "gemini-4-hydrogen",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            GeminiModel::FlashLiteLatest => "Gemini Flash Lite Latest",
            GeminiModel::FlashLatest => "Gemini Flash Latest",
            GeminiModel::Hydrogen4 => "Gemini 4 Hydrogen",
        }
    }

    pub fn parse(s: &str) -> Option<GeminiModel> {
        // Accept full ids and shorthands (`lite`, `flash`, `hydrogen`).
        for m in Self::ALL {
            if s.eq_ignore_ascii_case(m.as_str()) {
                return Some(m);
            }
        }
        match s.to_ascii_lowercase().as_str() {
            "lite" | "flash-lite" | "flash-lite-latest" => Some(GeminiModel::FlashLiteLatest),
            "flash" | "flash-latest" => Some(GeminiModel::FlashLatest),
            "hydrogen" | "4-hydrogen" | "hydrogen-4" | "gemini-4" => Some(GeminiModel::Hydrogen4),
            _ => None,
        }
    }
}

/// Adaptive internal reasoning depth for Gemini thinking models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    Low,
    Medium,
    High,
    #[serde(rename = "xhigh")]
    XHigh,
}

/// Wire `thinkingConfig` attached to `generationConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThinkingConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<ThinkingLevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_thoughts: Option<bool>,
}

impl fmt::Display for GeminiModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

impl Serialize for GeminiModel {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for GeminiModel {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(GeminiModel::parse(&s).unwrap_or_default())
    }
}

/// The seven task-harness modes (see `config/system-prompts.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TaskMode {
    #[default]
    Code,
    Architect,
    Debug,
    General,
    Creative,
    Medical,
    Tutor,
}

impl TaskMode {
    pub const ALL: [TaskMode; 7] = [
        TaskMode::Code,
        TaskMode::Architect,
        TaskMode::Debug,
        TaskMode::General,
        TaskMode::Creative,
        TaskMode::Medical,
        TaskMode::Tutor,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            TaskMode::Code => "code",
            TaskMode::Architect => "architect",
            TaskMode::Debug => "debug",
            TaskMode::General => "general",
            TaskMode::Creative => "creative",
            TaskMode::Medical => "medical",
            TaskMode::Tutor => "tutor",
        }
    }

    pub fn parse(s: &str) -> Option<TaskMode> {
        let s = s.to_ascii_lowercase();
        if let Some(m) = Self::ALL.into_iter().find(|m| m.as_str() == s) {
            return Some(m);
        }
        match s.as_str() {
            "coding" => Some(TaskMode::Code),
            "debugger" => Some(TaskMode::Debug),
            "med" | "doctor" | "health" | "clinical" => Some(TaskMode::Medical),
            "learn" | "study" | "teach" | "education" | "academic" => Some(TaskMode::Tutor),
            _ => None,
        }
    }
}

impl fmt::Display for TaskMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for TaskMode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for TaskMode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(TaskMode::parse(&s).unwrap_or_default())
    }
}

// ─────────────────────────────────────────────
// Tool calls
// ─────────────────────────────────────────────

/// `pending | awaiting | running | done | error`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolStatus {
    Pending,
    /// Paused for an interactive permission prompt.
    Awaiting,
    Running,
    Done,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallEntry {
    pub id: String,
    pub name: String,
    pub args: serde_json::Value,
    pub status: ToolStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Epoch ms when execution started — used for the live ticking timer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
}

impl ToolCallEntry {
    pub fn call(name: impl Into<String>, args: serde_json::Value) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            args,
            status: ToolStatus::Pending,
            output: None,
            error: None,
            duration_ms: None,
            started_at: None,
        }
    }

    /// Output to show for inspectable calls: `done` → output, `error` → error.
    pub fn inspectable_output(&self) -> Option<&str> {
        match self.status {
            ToolStatus::Done => self.output.as_deref(),
            ToolStatus::Error => self.error.as_deref(),
            _ => None,
        }
    }
}

// ─────────────────────────────────────────────
// File attachments
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedFileInfo {
    pub file_name: String,
    pub file_path: String,
    pub formatted_size: String,
    pub line_count: u64,
    pub extension: String,
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_truncated: Option<bool>,
}

// ─────────────────────────────────────────────
// Messages & history
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub content: String,
    /// Prompt actually sent to the model when it differs from `content`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_prompt: Option<String>,
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub is_streaming: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCallEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachedFileInfo>,
    /// Epoch ms when this assistant turn began (message send → final response).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_started_at: Option<i64>,
    /// Time model spent thinking before the first response token (ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_ms: Option<i64>,
    /// Model-provided reasoning summary streamed during the turn, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thought: Option<String>,
    /// Total time to finish the full response, incl. tool rounds (ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_ms: Option<i64>,
    /// Gemini model id used for this turn (rendered in the message footer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    /// Task mode id used for this turn (rendered in the message footer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_id: Option<String>,
    /// Whether this turn is pinned as ground truth (exempt from context pruning/compaction).
    #[serde(default)]
    pub is_pinned: bool,
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            role,
            content: content.into(),
            model_prompt: None,
            timestamp: Utc::now(),
            is_streaming: false,
            tool_calls: Vec::new(),
            attachments: Vec::new(),
            turn_started_at: None,
            thinking_ms: None,
            thought: None,
            total_ms: None,
            model_id: None,
            mode_id: None,
            is_pinned: false,
        }
    }
}

/// Welcome banner data rendered once at session start (static transcript).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WelcomeInfo {
    pub model: String,
    pub model_id: String,
    pub has_api_key: bool,
    pub mode: String,
    pub mode_icon: String,
    /// Workspace path (home-abbreviated) shown on the context line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Current git branch when the workspace is a repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_branch: Option<String>,
    /// Auto-loaded project memory file (`NEXUS.md`, `AGENTS.md`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HistoryItem {
    #[serde(rename = "welcome")]
    Welcome(WelcomeInfo),
    #[serde(rename = "message")]
    Message(Message),
}

/// A completed chat session persisted in MongoDB (see `services/session-store.ts`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSession {
    pub id: String,
    pub title: String,
    pub model: GeminiModel,
    pub mode: TaskMode,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub token_count: i64,
    pub message_count: i64,
    pub messages: Vec<Message>,
}

/// Compact summary used by `/sessions` listing & picker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSessionSummary {
    pub id: String,
    pub title: String,
    pub model: GeminiModel,
    pub mode: TaskMode,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub message_count: i64,
    pub token_count: i64,
}

// ─────────────────────────────────────────────
// UI option structures
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PickerOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_current: bool,
}

/// Suggestion item for the inline autocomplete popup (`/` commands & `@` files).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub name: String,
    pub syntax: String,
    pub icon: String,
    pub description: String,
}

// ─────────────────────────────────────────────
// Permissions
// ─────────────────────────────────────────────

/// `once` = allow this call, `always` = remember grant, `no` = deny.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    Once,
    Always,
    No,
}

#[derive(Debug, Clone)]
pub struct PermissionRequest {
    pub id: String,
    /// Tool asking for permission, e.g. `write_file`.
    pub tool: String,
    /// Human-readable action for the prompt header, e.g. "write file".
    pub action: String,
    /// Exact grant target: absolute file path or trimmed shell command.
    pub target: String,
    /// Optional content preview shown in the prompt (first ~4 lines).
    pub preview: Option<String>,
}

/// Async gate used by mutating tools to pause for a UI decision.
///
/// Implemented by the web adapter; `services::permission` decides *whether* a
/// call needs prompting and records `Always` grants.
#[async_trait::async_trait]
pub trait PermissionGate: Send + Sync {
    async fn request(&self, req: PermissionRequest) -> PermissionDecision;
}

// ─────────────────────────────────────────────
// User questions (AskUserQuestion-style control tool)
// ─────────────────────────────────────────────

/// One selectable answer (Claude `AskUserQuestion` option shape).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A single structured question the model asks the user.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserQuestion {
    /// Short chip-style label (≤ 12 chars), e.g. `Framework`.
    pub header: String,
    /// The focused question text.
    pub question: String,
    /// 2–4 concrete options (the UI appends a free-text "Other" row).
    pub options: Vec<QuestionOption>,
    /// `multiSelect: true` — several options may be checked (Space toggles).
    #[serde(default)]
    pub multi_select: bool,
}

/// A batch of questions in one `ask_user` call (1–4).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QuestionRequest {
    pub id: String,
    pub questions: Vec<UserQuestion>,
}

/// Async gate letting a tool pause for the user's answers to structured
/// questions (AskUserQuestion parity). Resolves `None` when the prompt is
/// cancelled / the user is unavailable; per-question answers are `""` when a
/// question was skipped, option labels (joined for multi-select) otherwise.
#[async_trait::async_trait]
pub trait QuestionGate: Send + Sync {
    async fn ask(&self, req: QuestionRequest) -> Option<Vec<String>>;
}

// ─────────────────────────────────────────────
// Todo list (TodosWrite-style task tracking)
// ─────────────────────────────────────────────

/// `pending | in_progress | completed`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
}

impl TodoStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            TodoStatus::Pending => "pending",
            TodoStatus::InProgress => "in_progress",
            TodoStatus::Completed => "completed",
        }
    }

    pub fn parse(s: &str) -> Option<TodoStatus> {
        match s {
            "pending" => Some(TodoStatus::Pending),
            "in_progress" => Some(TodoStatus::InProgress),
            "completed" => Some(TodoStatus::Completed),
            _ => None,
        }
    }
}

/// One task on the model-maintained todo list (Claude TodoWrite shape).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    /// Imperative task statement, e.g. "Fix SSE parser null handling".
    pub content: String,
    /// Present-continuous form shown while the task runs.
    pub active_form: String,
    pub status: TodoStatus,
}

// ─────────────────────────────────────────────
// Tool execution contract
// ─────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub name: String,
    pub args: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub success: bool,
    pub output: Option<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

impl ToolResult {
    pub fn ok(output: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            success: true,
            output: Some(output.into()),
            error: None,
            duration_ms,
        }
    }
    pub fn err(error: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            success: false,
            output: None,
            error: Some(error.into()),
            duration_ms,
        }
    }

    /// Output fed back to the model: output on success, `Error: …` on failure.
    pub fn model_output(&self) -> String {
        if self.success {
            self.output.clone().unwrap_or_default()
        } else {
            format!("Error: {}", self.error.clone().unwrap_or_default())
        }
    }
}

/// Context handed to tool execution (workspace root + permission gate + Esc cancel).
#[derive(Clone)]
pub struct ToolContext {
    pub cwd: PathBuf,
    pub prompt: std::sync::Arc<dyn PermissionGate>,
    /// Optional interactive question gate (`ask_user` pauses on it). `None`
    /// in headless / goal-engine contexts — the tool degrades gracefully.
    pub questions: Option<std::sync::Arc<dyn QuestionGate>>,
    /// Per-turn Esc-to-stop cancellation token propagated to running tools
    /// (`run_command`, `search_files`, `grep`, `web_fetch`) so Stop interrupts immediately.
    pub cancel: Option<tokio_util::sync::CancellationToken>,
}

// ─────────────────────────────────────────────
// Git review (shared struct, service fills it)
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewTargetType {
    #[default]
    WorkingTree,
    Staged,
    Commit,
    LastCommits,
    Branch,
}

#[derive(Debug, Clone, Default)]
pub struct GitReviewTarget {
    pub target_type: ReviewTargetType,
    pub commit_hash: Option<String>,
    pub count: Option<u32>,
    pub branch_name: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct GitReviewData {
    pub is_repo: bool,
    pub branch: String,
    pub target_description: String,
    pub files_changed: Vec<String>,
    pub stat_summary: String,
    pub diff: String,
    pub commit_message: Option<String>,
    pub commit_author: Option<String>,
    pub commit_date: Option<String>,
    pub has_changes: bool,
    pub error: Option<String>,
}

// ─────────────────────────────────────────────
// Goal engine (shared struct, service fills it)
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalStatus {
    Idle,
    Planning,
    Running,
    Verifying,
    Completed,
    Failed,
    Aborted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalStep {
    pub id: String,
    pub title: String,
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GoalState {
    pub goal_id: String,
    pub objective: String,
    pub status: GoalStatus,
    pub iteration: u32,
    pub max_iterations: u32,
    pub current_step_index: usize,
    pub current_action: String,
    pub steps: Vec<GoalStep>,
    pub active_tool_calls: Vec<ToolCallEntry>,
    pub logs: Vec<String>,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub final_summary: Option<String>,
}

// ─────────────────────────────────────────────
// Markdown presentation model (utils/markdown.ts)
// ─────────────────────────────────────────────

pub type BlockquoteAlert = &'static str;
pub const ALERT_NOTE: &str = "NOTE";
pub const ALERT_TIP: &str = "TIP";
pub const ALERT_IMPORTANT: &str = "IMPORTANT";
pub const ALERT_WARNING: &str = "WARNING";
pub const ALERT_CAUTION: &str = "CAUTION";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

/// Structured block from `parseMarkdown` (flat TS object → enum).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Paragraph {
        content: String,
    },
    CodeBlock {
        language: Option<String>,
        content: String,
    },
    Heading {
        level: u8,
        content: String,
    },
    ListItem {
        content: String,
        ordered: bool,
        number: u32,
        checked: Option<bool>,
        indent: u8,
    },
    Table {
        headers: Vec<String>,
        alignments: Vec<TableAlign>,
        rows: Vec<Vec<String>>,
    },
    Blockquote {
        content: String,
        alert_type: Option<String>,
    },
    HorizontalRule,
}

/// Inline markdown token (bold/italic/code/link …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InlineSegment {
    Text {
        content: String,
    },
    Bold {
        content: String,
    },
    Italic {
        content: String,
    },
    BoldItalic {
        content: String,
    },
    Code {
        content: String,
    },
    Strikethrough {
        content: String,
    },
    #[serde(rename_all = "camelCase")]
    Link {
        content: String,
        url: String,
    },
}

impl InlineSegment {
    /// Visible text without any emphasis markup (for width measurement).
    pub fn plain(&self) -> &str {
        match self {
            InlineSegment::Text { content }
            | InlineSegment::Bold { content }
            | InlineSegment::Italic { content }
            | InlineSegment::BoldItalic { content }
            | InlineSegment::Code { content }
            | InlineSegment::Strikethrough { content }
            | InlineSegment::Link { content, .. } => content,
        }
    }
}

// ─────────────────────────────────────────────
// Syntax highlighting model (utils/syntax-highlight.ts)
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenType {
    Comment,
    Keyword,
    Type,
    Builtin,
    String,
    Number,
    Function,
    Property,
    Operator,
    Decorator,
    Flag,
    Variable,
    Command,
    Default,
}

/// Language profile kinds (`code` | python | shell | yaml | json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageProfile {
    Code,
    Python,
    Shell,
    Yaml,
    Json,
}

/// One syntax token with its span state carried through a code block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub token_type: TokenType,
    pub text: String,
}
