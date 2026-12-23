//! Pure TUI state + reducer.
//!
//! [`App`] holds every piece of UI state and mutates it only through
//! [`App::on_key`] (terminal events) and [`App::apply`] (server envelopes).
//! Neither performs I/O: side effects are returned as [`Effect`]s for the
//! event loop in `bin/nexus-tui.rs` to execute against the sidecar. That
//! purity is what makes the whole client unit-testable by replaying
//! recorded SSE frames.
//!
//! Envelope payloads reuse the real serde types from [`crate::types`]
//! (the same crate the server ships) instead of a hand-mirrored wire
//! model, so history/tool shapes cannot drift silently.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use serde_json::{Value, json};

use crate::types::{GeminiModel, HistoryItem, Message, Role, TaskMode, ToolCallEntry, ToolStatus};

use super::theme::{Glyphs, Theme};

/// A permission prompt waiting for the user, in arrival order.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionView {
    pub id: String,
    pub tool: String,
    pub action: String,
    pub target: String,
    pub preview: Option<String>,
}

impl PermissionView {
    /// Short verb shown in the dialog header ("bash wants to run a command").
    pub fn tool_short(&self) -> &'static str {
        match self.tool.as_str() {
            "run_command" => "bash",
            "write_file" => "write",
            "edit_file" => "edit",
            "manage_process" => "proc",
            other => {
                let _ = other;
                "tool"
            }
        }
    }
}

/// One slash command offered by the composer/palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandItem {
    pub id: String,
    pub description: String,
    /// Usage syntax from the server catalog (e.g. `/review [commit|last|…]`),
    /// shown next to the description so argument-taking commands teach
    /// their arguments before the user commits to one.
    pub syntax: String,
}

/// One stored session from the server's state snapshot, offered as a
/// completion value for `/sessions load <id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHint {
    pub id: String,
    pub title: String,
}

/// One row in the composer's suggestion list. Two stages share the list:
/// the command stage (`/model`) and — once the command takes a value —
/// the value stage after the space (`/model ` → the available models,
/// `/mode ` → the available modes), so picking a model/mode never needs
/// guesswork about what values exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionItem {
    /// Row label (`/model`, `gemini-4-hydrogen`, `architect`, …).
    pub label: String,
    /// Full composer text produced by accepting the row.
    pub insert: String,
    pub description: String,
}

/// Side effects the event loop executes on the app's behalf.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    SendMessage {
        content: String,
        model: Option<String>,
        mode: Option<String>,
    },
    Cancel,
    PermissionReply {
        id: String,
        decision: &'static str,
    },
    QuestionSkip {
        id: String,
    },
    /// Fetch a fresh `/api/state` snapshot (SSE lagged, or reconnected).
    Resync,
}

/// One todo row as the sidebar needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct TodoView {
    pub content: String,
    pub status: String,
}

/// Home-screen starter prompts, mirroring the design mockup verbatim.
pub const STARTERS: [(&str, &str, &str); 4] = [
    (
        "Build a feature",
        "Architect it, run the tests, review the diff",
        "Build a feature: ",
    ),
    (
        "Design a system",
        "Weigh trade-offs and draft specs or RFCs",
        "Design a system: ",
    ),
    (
        "Find a root cause",
        "Investigate panics and reproduce race conditions",
        "Find a root cause: ",
    ),
    (
        "Write documentation",
        "Guides, design docs and manuals",
        "Write documentation: ",
    ),
];

/// Decisions in dialog order.
pub const PERMISSION_DECISIONS: [&str; 3] = ["once", "always", "no"];

#[derive(Debug)]
pub struct App {
    pub theme: Theme,
    pub glyphs: Glyphs,
    pub quit: bool,
    pub connected: bool,
    pub busy: bool,
    pub thinking: bool,
    pub history: Vec<HistoryItem>,
    /// Live-turn streamed answer (not yet committed to history).
    pub draft: String,
    /// Live-turn streamed thought text.
    pub thought: String,
    /// Live-turn tool calls (committed messages carry their own).
    pub tools: Vec<ToolCallEntry>,
    pub tokens_used: i64,
    pub context_window: i64,
    pub model_id: String,
    pub server_mode: TaskMode,
    pub mode_override: Option<TaskMode>,
    pub session_id: String,
    pub session_title: String,
    pub cwd: String,
    pub branch: Option<String>,
    pub auto_mode: bool,
    pub todos: Vec<TodoView>,
    /// FIFO queue — concurrent permission requests never overwrite each other.
    pub permissions: VecDeque<PermissionView>,
    pub perm_choice: usize,
    pub composer: String,
    pub cursor: usize,
    pub home_index: usize,
    pub workbench_index: usize,
    pub sidebar_visible: bool,
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_index: usize,
    pub commands: Vec<CommandItem>,
    /// Stored sessions from the latest state snapshot (completion values
    /// for `/sessions load <id>`).
    pub sessions: Vec<SessionHint>,
    pub sugg_index: usize,
    sugg_suppressed: bool,
    /// The user arrowed through the current suggestion list. Enter right
    /// after a trailing space with no navigation/typing submits the bare
    /// command (the primary action for `/todo`, `/undo`, `/export`, …);
    /// once touched, Enter accepts the highlighted value instead.
    sugg_touched: bool,
    /// A `/` submit is in flight. Notice-only slash arms on the server
    /// (model/mode switches, todo, export, help, …) answer with a system
    /// commit and never emit `turnFinished` or a `busy` envelope, so the
    /// optimistic latch from `submit()` is released when that system
    /// commit lands — unless turn activity (`thinking`/`streamDelta`)
    /// shows a real turn took over, which re-latches via those arms.
    slash_pending: bool,
    pub spinner: usize,
    pub turn_started: Option<Instant>,
    /// Transient status line (send failures, skips, auth warnings).
    pub notice: Option<String>,
    last_seq: u64,
    dirty: bool,
}

impl Default for App {
    fn default() -> Self {
        Self::new(super::theme::AURORA, super::theme::GLYPHS_UNICODE)
    }
}

impl App {
    pub fn new(theme: Theme, glyphs: Glyphs) -> Self {
        Self {
            theme,
            glyphs,
            quit: false,
            connected: false,
            busy: false,
            thinking: false,
            history: Vec::new(),
            draft: String::new(),
            thought: String::new(),
            tools: Vec::new(),
            tokens_used: 0,
            context_window: 1_048_576,
            model_id: "gemini-flash-lite-latest".into(),
            server_mode: TaskMode::Code,
            mode_override: None,
            session_id: String::new(),
            session_title: "New Session".into(),
            cwd: String::new(),
            branch: None,
            auto_mode: false,
            todos: Vec::new(),
            permissions: VecDeque::new(),
            perm_choice: 0,
            composer: String::new(),
            cursor: 0,
            home_index: 0,
            workbench_index: 0,
            sidebar_visible: true,
            palette_open: false,
            palette_query: String::new(),
            palette_index: 0,
            commands: Vec::new(),
            sessions: Vec::new(),
            sugg_index: 0,
            sugg_suppressed: false,
            sugg_touched: false,
            slash_pending: false,
            spinner: 0,
            turn_started: None,
            notice: None,
            last_seq: 0,
            dirty: true,
        }
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.dirty, false)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    pub fn set_connected(&mut self, connected: bool) {
        if self.connected != connected {
            self.connected = connected;
            self.touch();
        }
    }

    pub fn set_notice(&mut self, msg: impl Into<String>) {
        self.notice = Some(msg.into());
        self.touch();
    }

    /// A failed send must clear the optimistic busy latch.
    pub fn note_send_failed(&mut self, msg: String) {
        self.busy = false;
        self.slash_pending = false;
        self.turn_started = None;
        self.set_notice(msg);
    }

    pub fn effective_mode(&self) -> TaskMode {
        self.mode_override.unwrap_or(self.server_mode)
    }

    pub fn is_build_mode(&self) -> bool {
        matches!(self.effective_mode(), TaskMode::Code | TaskMode::Debug)
    }

    pub fn model_short(&self) -> &'static str {
        model_short_name(&self.model_id)
    }

    pub fn context_pct(&self) -> u32 {
        if self.context_window <= 0 {
            return 0;
        }
        let pct = (self.tokens_used.max(0) as f64 / self.context_window as f64 * 100.0).round();
        pct.clamp(0.0, 100.0) as u32
    }

    pub fn is_home(&self) -> bool {
        self.history.is_empty() && self.draft.is_empty() && !self.busy
    }

    pub fn turn_elapsed(&self) -> Duration {
        self.turn_started.map_or(Duration::ZERO, |t| t.elapsed())
    }

    pub fn set_commands(&mut self, commands: Vec<CommandItem>) {
        self.commands = commands;
        self.touch();
    }

    /// Slash suggestions for the current composer text. Two stages:
    ///
    /// * `/mo` — command names (prefix-filtered).
    /// * `/model `, `/review `, `/sessions load `, … — the *values* that
    ///   command accepts, keyed by the tokens already typed. Completion
    ///   always ends the composer with a space, so the next Enter submits.
    ///
    /// Commands whose argument is free text (objectives, prompts, paths)
    /// offer no values: the typed text submits directly. Empty when
    /// suppressed (Esc dismissed the list).
    pub fn suggestions(&self) -> Vec<SuggestionItem> {
        if self.sugg_suppressed {
            return Vec::new();
        }
        let Some(body) = self.composer.strip_prefix('/') else {
            return Vec::new();
        };
        if body.contains('\n') {
            return Vec::new();
        }
        // Tokens already completed vs. the token being typed ("" right
        // after a space). "/model hy" → head ["model"], typing "hy";
        // "/model" → head [], typing "model" (command stage).
        let mut parts = body.split(' ');
        let typing = parts.next_back().unwrap_or("").to_ascii_lowercase();
        let head: Vec<String> = parts.map(|p| p.to_ascii_lowercase()).collect();
        if head.is_empty() {
            return self
                .commands
                .iter()
                .filter(|c| c.id.to_ascii_lowercase().starts_with(&typing))
                .take(8)
                .map(|c| SuggestionItem {
                    label: format!("/{}", c.id),
                    insert: format!("/{} ", c.id),
                    description: syntax_hint(c),
                })
                .collect();
        }
        self.value_suggestions(&head, &typing)
    }

    /// Value-stage rows for the completed tokens in `head`. Only commands
    /// with an enumerable argument set appear here; each entry mirrors
    /// what the server's slash ladder actually accepts.
    fn value_suggestions(&self, head: &[String], typing: &str) -> Vec<SuggestionItem> {
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let insert_for = |value: &str| format!("/{} {} ", head.join(" "), value);
        let pick = |values: &[(&str, &str)]| -> Vec<SuggestionItem> {
            values
                .iter()
                .filter(|(v, _)| v.to_ascii_lowercase().starts_with(typing))
                .map(|(v, d)| SuggestionItem {
                    label: (*v).to_string(),
                    insert: insert_for(v),
                    description: (*d).to_string(),
                })
                .collect()
        };
        match head.as_slice() {
            ["model"] => GeminiModel::ALL
                .iter()
                .filter(|m| model_value_matches(**m, typing))
                .map(|m| {
                    let current = GeminiModel::parse(&self.model_id) == Some(*m);
                    SuggestionItem {
                        label: m.as_str().to_string(),
                        insert: insert_for(m.as_str()),
                        description: format!(
                            "{}{}",
                            m.display_name(),
                            if current { " · current" } else { "" }
                        ),
                    }
                })
                .collect(),
            ["mode"] => TaskMode::ALL
                .iter()
                .filter(|m| m.as_str().starts_with(typing))
                .map(|m| {
                    let current = self.effective_mode() == *m;
                    SuggestionItem {
                        label: m.as_str().to_string(),
                        insert: insert_for(m.as_str()),
                        description: format!(
                            "{}{}",
                            mode_chip_label(*m),
                            if current { " · current" } else { "" }
                        ),
                    }
                })
                .collect(),
            ["review"] => pick(&[
                ("staged", "Review staged changes"),
                ("commit", "Review a commit — type its ref next"),
                ("last", "Review recent commits — optional count next"),
                ("branch", "Review a branch — type its name next"),
            ]),
            ["sessions"] | ["session"] => pick(&[
                ("new", "Start a new session"),
                ("list", "List stored sessions"),
                ("load", "Resume a stored session — pick one next"),
            ]),
            ["sessions", "load"] | ["session", "load"] => self
                .sessions
                .iter()
                .filter(|s| {
                    typing.is_empty()
                        || s.id.to_ascii_lowercase().starts_with(typing)
                        || s.title.to_ascii_lowercase().contains(typing)
                })
                .take(8)
                .map(|s| SuggestionItem {
                    label: truncate(&s.title, 40),
                    insert: insert_for(&s.id),
                    description: s.id.clone(),
                })
                .collect(),
            ["todo"] => pick(&[("clear", "Reset the checklist")]),
            ["undo"] => pick(&[("list", "List file edit checkpoints")]),
            ["export"] | ["download"] => pick(&[
                ("md", "Markdown transcript"),
                ("html", "Standalone HTML file"),
                ("json", "JSON transcript"),
            ]),
            ["templates"] | ["template"] => pick(&[
                ("coding", "Coding templates"),
                ("content", "Content templates"),
                ("medical", "Medical templates"),
                ("education", "Education templates"),
            ]),
            ["permissions"] | ["permission"] | ["yolo"] | ["auto"] => pick(&[
                ("on", "Auto-approve gated tools (YOLO)"),
                ("off", "Ask before gated tools"),
                ("status", "Show the permission profile"),
                ("clear", "Clear session permission grants"),
            ]),
            ["router"] | ["route"] => pick(&[
                ("auto", "Adaptive routing"),
                ("fast", "Fast, concise route — then your query"),
                ("deep", "Deep reasoning route — then your query"),
                ("codex", "Codex canvas route — then your query"),
                ("chart", "Chart route — then your query"),
            ]),
            ["help"] | ["h"] => self
                .commands
                .iter()
                .filter(|c| c.id.to_ascii_lowercase().starts_with(typing))
                .take(8)
                .map(|c| SuggestionItem {
                    label: format!("/{}", c.id),
                    insert: insert_for(&c.id),
                    description: syntax_hint(c),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Palette rows filtered by the palette query.
    pub fn palette_filtered(&self) -> Vec<CommandItem> {
        let q = self.palette_query.to_ascii_lowercase();
        self.commands
            .iter()
            .filter(|c| {
                q.is_empty()
                    || c.id.to_ascii_lowercase().contains(&q)
                    || c.description.to_ascii_lowercase().contains(&q)
            })
            .take(10)
            .cloned()
            .collect()
    }

    /// Session title for the header: server title, else first user line.
    pub fn display_title(&self) -> String {
        if !self.session_title.trim().is_empty() && self.session_title != "New Session" {
            return self.session_title.clone();
        }
        for item in &self.history {
            if let HistoryItem::Message(m) = item
                && m.role == Role::User
            {
                let first = m.content.lines().next().unwrap_or("").trim();
                if !first.is_empty() {
                    return truncate(first, 44);
                }
            }
        }
        if self.session_title.trim().is_empty() {
            "New Session".into()
        } else {
            self.session_title.clone()
        }
    }

    /// Basenames of files edited/written this session (sidebar MODIFIED).
    pub fn modified_files(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for call in self.all_tool_calls() {
            if matches!(call.name.as_str(), "edit_file" | "write_file")
                && let Some(path) = call.args.get("path").and_then(Value::as_str)
            {
                let base = path.rsplit('/').next().unwrap_or(path).to_string();
                if !out.contains(&base) {
                    out.push(base);
                }
            }
        }
        out
    }

    /// Verification rows for the sidebar CHECKS section, latest status wins.
    pub fn checks(&self) -> Vec<(String, ToolStatus)> {
        let mut out: Vec<(String, ToolStatus)> = Vec::new();
        for call in self.all_tool_calls() {
            if call.name != "run_command" {
                continue;
            }
            let cmd = call.args.get("command").and_then(Value::as_str).unwrap_or("");
            let label = if cmd.contains("clippy") {
                Some("clippy")
            } else if cmd.contains("cargo test") {
                Some("cargo test")
            } else if cmd.contains("bun test") {
                Some("bun test")
            } else {
                None
            };
            if let Some(label) = label {
                match out.iter_mut().find(|(l, _)| l == label) {
                    Some(slot) => slot.1 = call.status,
                    None => out.push((label.to_string(), call.status)),
                }
            }
        }
        out.truncate(3);
        out
    }

    fn all_tool_calls(&self) -> impl Iterator<Item = &ToolCallEntry> {
        let committed = self
            .history
            .iter()
            .filter_map(|i| match i {
                HistoryItem::Message(m) => Some(m.tool_calls.iter()),
                HistoryItem::Welcome(_) => None,
            })
            .flatten();
        committed.chain(self.tools.iter())
    }

    /// Advance the spinner one frame (called on the 33 ms tick).
    pub fn spin(&mut self) {
        if self.busy || self.thinking {
            self.spinner = self.spinner.wrapping_add(1);
            self.touch();
        }
    }

    // ─────────────────────────────────────────────
    // Server envelopes
    // ─────────────────────────────────────────────

    /// Apply one SSE envelope. `seq` is the transport sequence stamped by
    /// the network layer in arrival order.
    pub fn apply(&mut self, env: &Value, seq: u64) -> Vec<Effect> {
        // Sequence guard: a state snapshot captured before envelopes that
        // have already been applied is stale — drop it wholesale.
        if env["type"] == "state" && seq > 0 && seq < self.last_seq {
            return Vec::new();
        }
        if seq > self.last_seq {
            self.last_seq = seq;
        }
        match env["type"].as_str() {
            Some("state") => {
                self.apply_snapshot_fields(env);
                // Busy is now server-authoritative; drop the optimistic flag.
                self.slash_pending = false;
                Vec::new()
            }
            Some("historyCommitted") => {
                if let Ok(item) = serde_json::from_value::<HistoryItem>(env["item"].clone()) {
                    let is_assistant = matches!(&item, HistoryItem::Message(m) if m.role == Role::Assistant);
                    let is_system = matches!(&item, HistoryItem::Message(m) if m.role == Role::System);
                    self.history.push(item);
                    if is_assistant {
                        self.draft.clear();
                        self.thought.clear();
                        self.tools.clear();
                    }
                    // Notice-only slash answer: release the optimistic latch
                    // (the server sends no turnFinished for these). Guarded
                    // on no turn activity so a mid-turn system notice (e.g.
                    // the "/plan" preamble before its turn starts) is
                    // re-latched by the thinking/streamDelta arms instead
                    // of unlocking the composer for the whole turn.
                    if is_system
                        && self.slash_pending
                        && self.draft.is_empty()
                        && self.tools.is_empty()
                        && !self.thinking
                    {
                        self.busy = false;
                        self.slash_pending = false;
                        self.turn_started = None;
                    }
                }
                self.touch();
                Vec::new()
            }
            Some("historyBatch") => {
                if let Ok(items) = serde_json::from_value::<Vec<HistoryItem>>(env["items"].clone()) {
                    self.history = items;
                }
                self.touch();
                Vec::new()
            }
            Some("sessionReset") => {
                self.history.clear();
                self.draft.clear();
                self.thought.clear();
                self.tools.clear();
                self.permissions.clear();
                self.touch();
                Vec::new()
            }
            Some("streamDelta") => {
                // Turn activity: a real turn owns the latch now.
                self.busy = true;
                self.slash_pending = false;
                if let Some(text) = env["text"].as_str() {
                    self.draft.push_str(text);
                }
                self.touch();
                Vec::new()
            }
            Some("thoughtDelta") => {
                if let Some(text) = env["text"].as_str() {
                    self.thought.push_str(text);
                }
                self.touch();
                Vec::new()
            }
            Some("thinking") => {
                self.thinking = env["active"].as_bool().unwrap_or(false);
                if self.thinking {
                    // Turn activity re-latches (e.g. a turn-spawning slash
                    // command whose preamble notice already landed).
                    self.busy = true;
                    self.slash_pending = false;
                    if self.turn_started.is_none() {
                        self.turn_started = Some(Instant::now());
                    }
                }
                self.touch();
                Vec::new()
            }
            Some("toolCalls") => {
                if let Ok(calls) = serde_json::from_value::<Vec<ToolCallEntry>>(env["calls"].clone()) {
                    self.tools = calls;
                }
                self.touch();
                Vec::new()
            }
            Some("tokens") => {
                self.tokens_used = env["used"].as_i64().unwrap_or(self.tokens_used);
                self.touch();
                Vec::new()
            }
            Some("busy") => {
                self.busy = env["busy"].as_bool().unwrap_or(false);
                self.slash_pending = false;
                if !self.busy {
                    self.thinking = false;
                }
                self.touch();
                Vec::new()
            }
            Some("permission") => {
                let view = PermissionView {
                    id: env["id"].as_str().unwrap_or_default().to_string(),
                    tool: env["tool"].as_str().unwrap_or_default().to_string(),
                    action: env["action"].as_str().unwrap_or_default().to_string(),
                    target: env["target"].as_str().unwrap_or_default().to_string(),
                    preview: env["preview"].as_str().map(str::to_string),
                };
                if self.permissions.is_empty() {
                    self.perm_choice = 0;
                }
                self.permissions.push_back(view);
                self.touch();
                Vec::new()
            }
            Some("question") => {
                let id = env["request"]["id"].as_str().unwrap_or_default().to_string();
                self.set_notice("Skipped an interactive question — answer it in the web UI");
                if id.is_empty() {
                    Vec::new()
                } else {
                    vec![Effect::QuestionSkip { id }]
                }
            }
            Some("planReady") => {
                let objective = env["objective"].as_str().unwrap_or("Plan");
                let plan_text = env["planText"].as_str().unwrap_or("");
                self.history.push(HistoryItem::Message(Message::new(
                    Role::System,
                    format!("**Plan: {objective}**\n{plan_text}"),
                )));
                self.touch();
                Vec::new()
            }
            Some("turnFinished") => {
                // Fallback commit: if the engine never sent an assistant
                // historyCommitted (e.g. cancelled mid-stream), keep the
                // streamed text instead of losing it.
                if !self.draft.trim().is_empty() {
                    let mut msg = Message::new(Role::Assistant, std::mem::take(&mut self.draft));
                    msg.tool_calls = std::mem::take(&mut self.tools);
                    self.history.push(HistoryItem::Message(msg));
                } else {
                    self.draft.clear();
                    self.tools.clear();
                }
                self.thought.clear();
                self.thinking = false;
                self.busy = false;
                self.slash_pending = false;
                self.turn_started = None;
                self.touch();
                Vec::new()
            }
            Some("passthroughDone") => {
                self.thinking = false;
                self.touch();
                Vec::new()
            }
            Some("todos") => {
                if let Some(items) = env["todos"].as_array() {
                    self.todos = items
                        .iter()
                        .map(|t| TodoView {
                            content: t["content"].as_str().unwrap_or_default().to_string(),
                            status: t["status"].as_str().unwrap_or_default().to_string(),
                        })
                        .collect();
                }
                self.touch();
                Vec::new()
            }
            Some("lagged") => {
                self.set_notice("Event stream lagged — resyncing…");
                vec![Effect::Resync]
            }
            _ => Vec::new(),
        }
    }

    /// Apply a fetched `/api/state` snapshot (same fields as the SSE
    /// `state` frame). `seq_at_fetch` is the sequence stamped when the
    /// fetch *started*; a snapshot that completes after newer envelopes
    /// were applied is stale and dropped.
    pub fn apply_snapshot(&mut self, snapshot: &Value, seq_at_fetch: u64) -> Vec<Effect> {
        if seq_at_fetch > 0 && seq_at_fetch < self.last_seq {
            return Vec::new();
        }
        self.apply_snapshot_fields(snapshot);
        Vec::new()
    }

    fn apply_snapshot_fields(&mut self, snap: &Value) {
        if let Some(id) = snap["sessionId"].as_str() {
            self.session_id = id.to_string();
        }
        if let Some(title) = snap["sessionTitle"].as_str() {
            self.session_title = title.to_string();
        }
        if let Some(model) = snap["model"].as_str() {
            self.model_id = model.to_string();
        }
        if let Some(mode) = snap["mode"].as_str()
            && let Some(parsed) = TaskMode::parse(mode)
        {
            self.server_mode = parsed;
        }
        self.tokens_used = snap["tokensUsed"].as_i64().unwrap_or(self.tokens_used);
        self.context_window = snap["contextWindow"].as_i64().unwrap_or(self.context_window);
        self.busy = snap["busy"].as_bool().unwrap_or(self.busy);
        self.auto_mode = snap["autoMode"].as_bool().unwrap_or(self.auto_mode);
        if let Some(cwd) = snap["cwd"].as_str() {
            self.cwd = cwd.to_string();
        }
        self.branch = snap["gitBranch"].as_str().map(str::to_string);
        if let Ok(items) = serde_json::from_value::<Vec<HistoryItem>>(snap["history"].clone()) {
            self.history = items;
        }
        self.draft = snap["liveDraft"].as_str().unwrap_or_default().to_string();
        self.thought = snap["liveThought"].as_str().unwrap_or_default().to_string();
        if let Ok(calls) = serde_json::from_value::<Vec<ToolCallEntry>>(snap["liveTools"].clone()) {
            self.tools = calls;
        }
        if snap["pendingPermission"].is_object() {
            let p = &snap["pendingPermission"];
            self.permissions = VecDeque::from([PermissionView {
                id: p["id"].as_str().unwrap_or_default().to_string(),
                tool: p["tool"].as_str().unwrap_or_default().to_string(),
                action: p["action"].as_str().unwrap_or_default().to_string(),
                target: p["target"].as_str().unwrap_or_default().to_string(),
                preview: p["preview"].as_str().map(str::to_string),
            }]);
            self.perm_choice = 0;
        } else if snap["pendingPermission"].is_null() {
            self.permissions.clear();
        }
        if let Some(items) = snap["todos"].as_array() {
            self.todos = items
                .iter()
                .map(|t| TodoView {
                    content: t["content"].as_str().unwrap_or_default().to_string(),
                    status: t["status"].as_str().unwrap_or_default().to_string(),
                })
                .collect();
        }
        if let Some(items) = snap["sessions"].as_array() {
            self.sessions = items
                .iter()
                .filter_map(|s| {
                    Some(SessionHint {
                        id: s["id"].as_str()?.to_string(),
                        title: s["title"].as_str().unwrap_or_default().to_string(),
                    })
                })
                .collect();
        }
        if self.busy && self.turn_started.is_none() {
            self.turn_started = Some(Instant::now());
        }
        self.touch();
    }

    // ─────────────────────────────────────────────
    // Keyboard
    // ─────────────────────────────────────────────

    pub fn on_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if key.kind == KeyEventKind::Release {
            return Vec::new();
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // Ctrl+C quits from anywhere (including an open dialog).
        if ctrl && key.code == KeyCode::Char('c') {
            self.quit = true;
            return Vec::new();
        }

        // Permission dialog owns the keyboard while open.
        if self.permissions.front().is_some() {
            return self.on_permission_key(key.code);
        }
        // Palette owns the keyboard while open.
        if self.palette_open {
            return self.on_palette_key(key.code);
        }

        if ctrl && key.code == KeyCode::Char('k') {
            self.palette_open = true;
            self.palette_query.clear();
            self.palette_index = 0;
            self.touch();
            return Vec::new();
        }
        if ctrl && key.code == KeyCode::Char('b') {
            self.sidebar_visible = !self.sidebar_visible;
            self.touch();
            return Vec::new();
        }

        if key.modifiers.contains(KeyModifiers::ALT) && !ctrl {
            match key.code {
                KeyCode::Char('a' | 'A') => self.mode_override = Some(TaskMode::General),
                KeyCode::Char('p' | 'P') => self.mode_override = Some(TaskMode::Architect),
                KeyCode::Char('b' | 'B') => self.mode_override = Some(TaskMode::Code),
                KeyCode::Char('1') => self.workbench_index = 0,
                KeyCode::Char('2') => self.workbench_index = 1,
                KeyCode::Char('3') => self.workbench_index = 2,
                KeyCode::Char('4') => self.workbench_index = 3,
                KeyCode::Left => self.workbench_index = self.workbench_index.saturating_sub(1),
                KeyCode::Right => self.workbench_index = (self.workbench_index + 1).min(3),
                _ => return Vec::new(),
            }
            self.touch();
            return Vec::new();
        }

        // Home starters — only while the composer is empty. With text in
        // it (e.g. a `/model` query), the arrows/digits belong to the
        // suggestion list and normal editing below; letting the home
        // shortcuts win made suggestion selection impossible on a fresh
        // (still-home) screen.
        if self.is_home() && self.composer.is_empty() {
            match key.code {
                KeyCode::Char(d @ '1'..='4') if !ctrl => {
                    self.home_index = (d as usize) - ('1' as usize);
                    self.fill_starter(self.home_index);
                    return Vec::new();
                }
                KeyCode::Up => {
                    self.home_index = self.home_index.saturating_sub(1);
                    self.touch();
                    return Vec::new();
                }
                KeyCode::Down => {
                    self.home_index = (self.home_index + 1).min(STARTERS.len() - 1);
                    self.touch();
                    return Vec::new();
                }
                KeyCode::Enter if self.composer.is_empty() => {
                    self.fill_starter(self.home_index);
                    return Vec::new();
                }
                _ => {}
            }
        }

        // Slash suggestions own Up/Down/Enter/Esc while visible.
        let sugg = self.suggestions();
        if !sugg.is_empty() {
            match key.code {
                KeyCode::Up => {
                    self.sugg_index = self.sugg_index.saturating_sub(1);
                    self.sugg_touched = true;
                    self.touch();
                    return Vec::new();
                }
                KeyCode::Down => {
                    self.sugg_index = (self.sugg_index + 1).min(sugg.len() - 1);
                    self.sugg_touched = true;
                    self.touch();
                    return Vec::new();
                }
                KeyCode::Enter if !ctrl => {
                    let item = &sugg[self.sugg_index.min(sugg.len() - 1)];
                    // Value stage with the value already typed out in full
                    // ("/model gemini-4-hydrogen"): Enter submits instead of
                    // pointlessly "completing" it to itself. The command
                    // stage (no space yet) still completes to "/model " so
                    // the value list opens.
                    let already_complete = self.composer.contains(' ')
                        && item
                            .insert
                            .trim()
                            .eq_ignore_ascii_case(self.composer.trim());
                    // Untouched value stage ("/todo " + Enter, no arrows,
                    // no typed prefix): submit the *bare* command — its
                    // primary action (list/restore/default-export/…) —
                    // instead of silently completing the first value
                    // (`clear`!). Commands whose bare form is useless
                    // (`/model`, `/mode`, `/review` only post guidance)
                    // complete first so their value list is the fast path.
                    let head_cmd = self
                        .composer
                        .trim_start_matches('/')
                        .split(' ')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let complete_first = matches!(head_cmd.as_str(), "model" | "mode" | "review");
                    let untouched_bare = self.composer.ends_with(' ')
                        && !self.sugg_touched
                        && self.sugg_index == 0
                        && !complete_first;
                    if !already_complete && !untouched_bare {
                        let insert = item.insert.clone();
                        self.set_composer(insert);
                        return Vec::new();
                    }
                }
                KeyCode::Esc => {
                    self.sugg_suppressed = true;
                    self.touch();
                    return Vec::new();
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Tab => {
                self.cycle_mode(true);
                Vec::new()
            }
            KeyCode::BackTab => {
                self.cycle_mode(false);
                Vec::new()
            }
            KeyCode::Enter => {
                if key.modifiers.contains(KeyModifiers::SHIFT)
                    || key.modifiers.contains(KeyModifiers::ALT)
                {
                    self.insert_str("\n");
                    Vec::new()
                } else {
                    self.submit()
                }
            }
            KeyCode::Esc => {
                if self.busy {
                    vec![Effect::Cancel]
                } else if !self.composer.is_empty() {
                    self.set_composer(String::new());
                    Vec::new()
                } else {
                    Vec::new()
                }
            }
            KeyCode::Backspace => {
                self.backspace();
                Vec::new()
            }
            KeyCode::Delete => {
                self.delete();
                Vec::new()
            }
            KeyCode::Left => {
                self.cursor = prev_char(&self.composer, self.cursor);
                self.touch();
                Vec::new()
            }
            KeyCode::Right => {
                self.cursor = next_char(&self.composer, self.cursor);
                self.touch();
                Vec::new()
            }
            KeyCode::Home => {
                self.cursor = 0;
                self.touch();
                Vec::new()
            }
            KeyCode::End => {
                self.cursor = self.composer.len();
                self.touch();
                Vec::new()
            }
            KeyCode::Char(c) => {
                if ctrl {
                    match c {
                        'u' => self.set_composer(String::new()),
                        'a' => {
                            self.cursor = 0;
                            self.touch();
                        }
                        'e' => {
                            self.cursor = self.composer.len();
                            self.touch();
                        }
                        'w' => self.delete_word_back(),
                        _ => {}
                    }
                } else if key.modifiers.contains(KeyModifiers::ALT) {
                    // Alt+char is a chord, not text.
                } else {
                    self.insert_char(c);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn on_permission_key(&mut self, code: KeyCode) -> Vec<Effect> {
        match code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.perm_choice = (self.perm_choice + 2) % 3;
                self.touch();
                Vec::new()
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.perm_choice = (self.perm_choice + 1) % 3;
                self.touch();
                Vec::new()
            }
            KeyCode::Enter => {
                let decision = PERMISSION_DECISIONS[self.perm_choice];
                self.pop_permission_reply(decision)
            }
            KeyCode::Esc => self.pop_permission_reply("no"),
            _ => Vec::new(),
        }
    }

    fn pop_permission_reply(&mut self, decision: &'static str) -> Vec<Effect> {
        match self.permissions.pop_front() {
            Some(front) => {
                self.perm_choice = 0;
                self.touch();
                vec![Effect::PermissionReply {
                    id: front.id,
                    decision,
                }]
            }
            None => Vec::new(),
        }
    }

    fn on_palette_key(&mut self, code: KeyCode) -> Vec<Effect> {
        match code {
            KeyCode::Esc => {
                self.palette_open = false;
                self.touch();
                Vec::new()
            }
            KeyCode::Up => {
                self.palette_index = self.palette_index.saturating_sub(1);
                self.touch();
                Vec::new()
            }
            KeyCode::Down => {
                let len = self.palette_filtered().len();
                if len > 0 {
                    self.palette_index = (self.palette_index + 1).min(len - 1);
                }
                self.touch();
                Vec::new()
            }
            KeyCode::Enter => {
                let items = self.palette_filtered();
                if let Some(item) = items.get(self.palette_index) {
                    let text = format!("/{id} ", id = item.id);
                    self.palette_open = false;
                    self.set_composer(text);
                }
                Vec::new()
            }
            KeyCode::Backspace => {
                self.palette_query.pop();
                self.palette_index = 0;
                self.touch();
                Vec::new()
            }
            KeyCode::Char(c) => {
                self.palette_query.push(c);
                self.palette_index = 0;
                self.touch();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn fill_starter(&mut self, index: usize) {
        let (_, _, template) = STARTERS[index.min(STARTERS.len() - 1)];
        self.set_composer(template.to_string());
    }

    fn cycle_mode(&mut self, forward: bool) {
        let all = TaskMode::ALL;
        let current = self.effective_mode();
        let pos = all.iter().position(|m| *m == current).unwrap_or(0);
        let next = if forward {
            all[(pos + 1) % all.len()]
        } else {
            all[(pos + all.len() - 1) % all.len()]
        };
        self.mode_override = Some(next);
        self.touch();
    }

    fn submit(&mut self) -> Vec<Effect> {
        let content = self.composer.trim().to_string();
        if content.is_empty() {
            return Vec::new();
        }
        // `/exit` is a TUI-local command: the server's arm tells *browser*
        // users to close their tab, which is meaningless here. Quit the
        // client (the shared backend keeps running for other surfaces).
        let head = content.split_whitespace().next().unwrap_or("");
        if head.eq_ignore_ascii_case("/exit")
            || head.eq_ignore_ascii_case("/quit")
            || head.eq_ignore_ascii_case("/q")
        {
            self.set_composer(String::new());
            self.quit = true;
            self.touch();
            return Vec::new();
        }
        // Single-turn latch (client side): the engine does not enforce
        // exclusivity itself, so Enter is ignored while busy. Esc is the
        // interrupt path.
        if self.busy {
            self.set_notice("A turn is already running — esc interrupts it");
            return Vec::new();
        }
        self.set_composer(String::new());
        self.busy = true;
        self.slash_pending = content.starts_with('/');
        self.turn_started = Some(Instant::now());
        self.touch();
        vec![Effect::SendMessage {
            content,
            model: None,
            mode: self.mode_override.map(|m| m.as_str().to_string()),
        }]
    }

    // ─────────────────────────────────────────────
    // Composer editing (byte cursor, char-boundary safe)
    // ─────────────────────────────────────────────

    pub fn set_composer(&mut self, text: String) {
        self.composer = text;
        self.cursor = self.composer.len();
        self.sugg_suppressed = false;
        self.sugg_index = 0;
        self.sugg_touched = false;
        self.touch();
    }

    fn insert_char(&mut self, c: char) {
        self.sugg_suppressed = false;
        self.composer.insert(self.cursor, c);
        self.cursor += c.len_utf8();
        self.touch();
    }

    fn insert_str(&mut self, s: &str) {
        self.sugg_suppressed = false;
        self.composer.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.touch();
    }

    fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = prev_char(&self.composer, self.cursor);
        self.composer.replace_range(prev..self.cursor, "");
        self.cursor = prev;
        self.sugg_suppressed = false;
        self.touch();
    }

    fn delete(&mut self) {
        if self.cursor >= self.composer.len() {
            return;
        }
        let next = next_char(&self.composer, self.cursor);
        self.composer.replace_range(self.cursor..next, "");
        self.touch();
    }

    fn delete_word_back(&mut self) {
        let mut end = self.cursor;
        while end > 0 && self.composer[..end].ends_with(' ') {
            end -= 1;
        }
        while end > 0 && !self.composer[..end].ends_with(' ') {
            end = prev_char(&self.composer, end);
        }
        self.composer.replace_range(end..self.cursor, "");
        self.cursor = end;
        self.touch();
    }
}

fn prev_char(s: &str, mut idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    idx -= 1;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn next_char(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    idx += 1;
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx.min(s.len())
}

/// Truncate by chars with an ellipsis tail.
pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    let head: String = s.chars().take(max_chars - 1).collect();
    format!("{head}…")
}

/// Compact token counts: 41234 → "41.2k", 1048576 → "1.05M".
pub fn fmt_tokens(n: i64) -> String {
    let n = n.max(0);
    if n < 1_000 {
        return n.to_string();
    }
    if n < 1_000_000 {
        return trim_decimal(n as f64 / 1_000.0, 1, "k");
    }
    trim_decimal(n as f64 / 1_000_000.0, 2, "M")
}

fn trim_decimal(v: f64, places: usize, suffix: &str) -> String {
    let mut s = format!("{v:.places$}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    format!("{s}{suffix}")
}

/// Row description for a command: its description, plus the usage syntax
/// when the syntax says more than the bare command name does.
pub fn syntax_hint(cmd: &CommandItem) -> String {
    let bare = format!("/{}", cmd.id);
    if cmd.syntax.is_empty() || cmd.syntax.eq_ignore_ascii_case(&bare) {
        cmd.description.clone()
    } else {
        format!("{} · {}", cmd.description, cmd.syntax)
    }
}

/// Does a typed value prefix match this model — by full id, display name,
/// or the shorthands the server accepts (`lite`, `hydrogen`, …)?
fn model_value_matches(model: GeminiModel, prefix: &str) -> bool {
    if prefix.is_empty()
        || model.as_str().starts_with(prefix)
        || model
            .display_name()
            .to_ascii_lowercase()
            .starts_with(prefix)
    {
        return true;
    }
    let aliases: &[&str] = match model {
        GeminiModel::FlashLiteLatest => &["lite", "flash-lite", "flash"],
        GeminiModel::Hydrogen4 => &["hydrogen", "gemini-4"],
        GeminiModel::Helium => &["helium", "gemini-helium"],
    };
    aliases.iter().any(|a| a.starts_with(prefix))
}

/// Short display name for a model id (composer meta row).
pub fn model_short_name(model_id: &str) -> &'static str {
    match GeminiModel::parse(model_id) {
        Some(GeminiModel::Hydrogen4) => "Hydrogen 4",
        Some(GeminiModel::Helium) => "Helium",
        _ => "Flash Lite",
    }
}

/// Chip label for the composer mode chip.
pub fn mode_chip_label(mode: TaskMode) -> &'static str {
    match mode {
        TaskMode::Code => "BUILD",
        TaskMode::Architect => "PLAN",
        TaskMode::Debug => "DEBUG",
        other => match other {
            TaskMode::General => "GENERAL",
            TaskMode::Creative => "CREATIVE",
            TaskMode::Medical => "MEDICAL",
            TaskMode::Tutor => "TUTOR",
            TaskMode::Code | TaskMode::Architect | TaskMode::Debug => unreachable!(),
        },
    }
}

/// Build a `/api/message` body (shared by the event loop).
pub fn message_body(content: &str, model: Option<&str>, mode: Option<&str>) -> Value {
    let mut body = json!({ "content": content });
    if let Some(m) = model {
        body["model"] = json!(m);
    }
    if let Some(m) = mode {
        body["mode"] = json!(m);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers as Km;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, Km::NONE)
    }

    fn app() -> App {
        App::default()
    }

    fn cmd(id: &str, description: &str, syntax: &str) -> CommandItem {
        CommandItem {
            id: id.into(),
            description: description.into(),
            syntax: syntax.into(),
        }
    }

    fn labels(a: &App) -> Vec<String> {
        a.suggestions().iter().map(|s| s.label.clone()).collect()
    }

    #[test]
    fn stream_deltas_accumulate_into_the_draft() {
        let mut a = app();
        a.apply(&json!({"type":"streamDelta","text":"Hel"}), 1);
        a.apply(&json!({"type":"streamDelta","text":"lo"}), 2);
        assert_eq!(a.draft, "Hello");
    }

    #[test]
    fn turn_finished_commits_the_draft_when_no_history_arrived() {
        let mut a = app();
        a.apply(&json!({"type":"streamDelta","text":"answer"}), 1);
        a.apply(&json!({"type":"turnFinished"}), 2);
        assert!(a.draft.is_empty());
        assert!(matches!(&a.history[0], HistoryItem::Message(m) if m.content == "answer"));
    }

    #[test]
    fn stale_snapshot_is_dropped_by_the_sequence_guard() {
        let mut a = app();
        a.apply(&json!({"type":"streamDelta","text":"new"}), 10);
        a.apply_snapshot(&json!({"history":[],"liveDraft":"old"}), 5);
        assert_eq!(a.draft, "new", "older snapshot must not rewind state");
        a.apply_snapshot(&json!({"history":[],"liveDraft":"fresh"}), 20);
        assert_eq!(a.draft, "fresh");
    }

    #[test]
    fn enter_while_busy_is_ignored_and_esc_cancels() {
        let mut a = app();
        a.busy = true;
        a.set_composer("queued".into());
        assert!(a.on_key(key(KeyCode::Enter)).is_empty(), "single-turn latch");
        assert_eq!(
            a.on_key(key(KeyCode::Esc)),
            vec![Effect::Cancel],
            "esc interrupts the run"
        );
    }

    #[test]
    fn submit_sends_and_clears_the_composer() {
        let mut a = app();
        a.set_composer("hello".into());
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "hello".into(),
                model: None,
                mode: None,
            }]
        );
        assert!(a.composer.is_empty());
        assert!(a.busy, "optimistic latch until the server confirms");
    }

    #[test]
    fn permission_queue_is_fifo_and_choice_cycles() {
        let mut a = app();
        for id in ["p1", "p2"] {
            a.apply(
                &json!({"type":"permission","id":id,"tool":"run_command","action":"run command","target":"rm x","preview":null}),
                1,
            );
        }
        assert_eq!(a.permissions.len(), 2);
        a.on_key(key(KeyCode::Right));
        assert_eq!(a.perm_choice, 1);
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::PermissionReply {
                id: "p1".into(),
                decision: "always",
            }]
        );
        assert_eq!(a.permissions.front().unwrap().id, "p2");
        let effects = a.on_key(key(KeyCode::Esc));
        assert_eq!(
            effects,
            vec![Effect::PermissionReply {
                id: "p2".into(),
                decision: "no",
            }],
            "esc denies the queued request"
        );
    }

    #[test]
    fn tab_cycles_modes_and_models_use_short_names() {
        let mut a = app();
        a.on_key(key(KeyCode::Tab));
        assert_eq!(a.effective_mode(), TaskMode::Architect);
        a.on_key(key(KeyCode::BackTab));
        assert_eq!(a.effective_mode(), TaskMode::Code);
        assert_eq!(model_short_name("gemini-4-hydrogen"), "Hydrogen 4");
        assert_eq!(model_short_name("gemini-flash-lite-latest"), "Flash Lite");
        assert_eq!(mode_chip_label(TaskMode::Code), "BUILD");
    }

    #[test]
    fn composer_editing_is_char_boundary_safe() {
        let mut a = app();
        a.set_composer("a☃b".into());
        a.cursor = 1 + "☃".len(); // after the snowman (3 bytes)
        a.backspace();
        assert_eq!(a.composer, "ab");
        a.set_composer("hello world".into());
        a.delete_word_back();
        assert_eq!(a.composer, "hello ");
    }

    #[test]
    fn home_number_keys_fill_the_starter() {
        let mut a = app();
        assert!(a.is_home());
        a.on_key(key(KeyCode::Char('2')));
        assert_eq!(a.composer, "Design a system: ");
        assert_eq!(a.home_index, 1);
    }

    #[test]
    fn slash_suggestions_filter_and_insert() {
        let mut a = app();
        a.set_commands(vec![
            CommandItem {
                id: "plan".into(),
                description: "Plan".into(),
                syntax: "/plan <objective>".into(),
            },
            CommandItem {
                id: "go".into(),
                description: "Go".into(),
                syntax: "/go".into(),
            },
        ]);
        a.set_composer("/p".into());
        assert_eq!(a.suggestions().len(), 1);
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/plan ");
    }

    #[test]
    fn model_values_are_suggested_selected_and_submitted() {
        let mut a = app();
        a.set_commands(vec![cmd(
            "model",
            "Switch model",
            "/model [lite|hydrogen] [prompt]",
        )]);
        a.set_composer("/model".into());
        assert_eq!(a.suggestions()[0].label, "/model");
        assert!(
            a.suggestions()[0].description.contains("[lite|hydrogen]"),
            "syntax hint teaches the arguments: {}",
            a.suggestions()[0].description
        );
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/model ");
        let sugg = a.suggestions();
        assert_eq!(sugg.len(), 3, "all available models are offered");
        assert_eq!(sugg[0].label, "gemini-flash-lite-latest");
        assert!(sugg[0].description.contains("current"));
        assert_eq!(sugg[1].label, "gemini-4-hydrogen");
        a.on_key(key(KeyCode::Down));
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/model gemini-4-hydrogen ");
        assert!(a.suggestions().is_empty(), "completed value submits next");
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "/model gemini-4-hydrogen".into(),
                model: None,
                mode: None,
            }]
        );
    }

    #[test]
    fn model_value_prefix_matches_ids_and_aliases() {
        let mut a = app();
        a.set_composer("/model hy".into());
        let sugg = a.suggestions();
        assert_eq!(sugg.len(), 1);
        assert_eq!(sugg[0].label, "gemini-4-hydrogen");
        a.set_composer("/model li".into());
        let sugg = a.suggestions();
        assert_eq!(sugg.len(), 1);
        assert_eq!(sugg[0].label, "gemini-flash-lite-latest");
    }

    #[test]
    fn mode_values_are_suggested_selected_and_submitted() {
        let mut a = app();
        a.set_composer("/mode ".into());
        let sugg = a.suggestions();
        assert_eq!(sugg.len(), TaskMode::ALL.len());
        assert_eq!(sugg[0].label, "code");
        assert!(sugg[0].description.contains("current"));
        assert!(sugg.iter().any(|s| s.label == "architect"));
        a.set_composer("/mode ar".into());
        assert_eq!(labels(&a), ["architect"]);
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/mode architect ");
        assert!(a.suggestions().is_empty());
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "/mode architect".into(),
                model: None,
                mode: None,
            }]
        );
    }

    #[test]
    fn other_commands_offer_their_accepted_values() {
        let mut a = app();
        a.set_commands(vec![
            cmd("review", "Review git changes", "/review [commit|last|branch|staged]"),
            cmd("sessions", "Session vault", "/sessions [new|list|load]"),
            cmd("model", "Switch model", "/model [lite|hydrogen]"),
            cmd("help", "Command help", "/help"),
        ]);
        a.set_composer("/review ".into());
        assert_eq!(labels(&a), ["staged", "commit", "last", "branch"]);

        a.sessions = vec![
            SessionHint {
                id: "sess-1".into(),
                title: "Fix bug".into(),
            },
            SessionHint {
                id: "sess-2".into(),
                title: "Refactor".into(),
            },
        ];
        a.set_composer("/sessions ".into());
        assert_eq!(labels(&a), ["new", "list", "load"]);
        a.set_composer("/sessions load ".into());
        let sugg = a.suggestions();
        assert_eq!(sugg.len(), 2);
        assert_eq!(sugg[0].label, "Fix bug");
        assert_eq!(sugg[0].description, "sess-1");
        // Arrow first (bare "/sessions load" would just list sessions);
        // Enter then accepts the highlighted session.
        a.on_key(key(KeyCode::Down));
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/sessions load sess-2 ");
        assert!(a.suggestions().is_empty());
        a.set_composer("/sessions load sess-2".into());
        assert_eq!(a.suggestions().len(), 1);
        // Fully typed id: Enter submits directly (no completion round-trip).
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "/sessions load sess-2".into(),
                model: None,
                mode: None,
            }]
        );

        a.set_composer("/help mo".into());
        let sugg = a.suggestions();
        assert_eq!(sugg.len(), 1);
        assert_eq!(sugg[0].label, "/model");
        assert_eq!(sugg[0].insert, "/help model ");

        for (typed, want) in [
            ("/todo ", "clear"),
            ("/undo ", "list"),
            ("/export ", "md"),
            ("/export h", "html"),
            ("/templates ", "coding"),
            ("/permissions ", "on"),
            ("/router ", "fast"),
        ] {
            a.set_composer(typed.into());
            assert!(
                a.suggestions().iter().any(|s| s.label == want),
                "{typed} should offer {want}, got {:?}",
                labels(&a)
            );
        }

        // Free-text arguments offer nothing — the typed text submits as-is.
        a.set_composer("/goal build a thing".into());
        assert!(a.suggestions().is_empty());
        a.set_composer("/plan investigate the parser".into());
        assert!(a.suggestions().is_empty());
    }

    #[test]
    fn bare_command_submits_before_value_completion_when_untouched() {
        // "/todo " + Enter runs the bare command (show the list) — it must
        // NOT silently complete to "/todo clear". Arrow-then-Enter accepts
        // the value; "/model " is the exception (bare form only posts
        // browser-chip guidance, so completion stays the fast path).
        let mut a = app();
        a.set_composer("/todo ".into());
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "/todo".into(),
                model: None,
                mode: None,
            }]
        );

        let mut a = app();
        a.set_composer("/todo ".into());
        a.on_key(key(KeyCode::Down));
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/todo clear ");
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "/todo clear".into(),
                model: None,
                mode: None,
            }]
        );

        let mut a = app();
        a.set_composer("/model ".into());
        a.on_key(key(KeyCode::Enter));
        assert_eq!(a.composer, "/model gemini-flash-lite-latest ");
    }

    #[test]
    fn exit_quits_the_tui_locally() {
        let mut a = app();
        a.set_composer("/exit ".into());
        let effects = a.on_key(key(KeyCode::Enter));
        assert!(effects.is_empty(), "no server round-trip for /exit");
        assert!(a.quit);
    }

    #[test]
    fn fully_typed_value_submits_on_enter() {
        let mut a = app();
        a.set_composer("/model gemini-4-hydrogen".into());
        assert_eq!(a.suggestions().len(), 1, "exact value still listed");
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(
            effects,
            vec![Effect::SendMessage {
                content: "/model gemini-4-hydrogen".into(),
                model: None,
                mode: None,
            }],
            "fully typed value submits on the first Enter"
        );
    }

    #[test]
    fn slash_notice_releases_the_optimistic_busy_latch() {
        // Notice-only slash arms (`/model <id>` with no prompt, `/todo`, …)
        // answer with a system commit and never emit turnFinished — the
        // optimistic latch must not stick (it hid suggestions and blocked
        // every later submit).
        let mut a = app();
        a.set_composer("/model gemini-4-hydrogen".into());
        a.on_key(key(KeyCode::Enter));
        assert!(a.busy, "optimistic latch on submit");
        let item = serde_json::to_value(HistoryItem::Message(Message::new(
            Role::System,
            "Switched model",
        )))
        .unwrap();
        a.apply(&json!({"type":"historyCommitted","item":item}), 1);
        assert!(!a.busy, "system notice releases the latch");
        // …and the composer accepts the next command right away.
        a.set_composer("/todo clear".into());
        let effects = a.on_key(key(KeyCode::Enter));
        assert_eq!(effects.len(), 1, "next submit is not blocked: {effects:?}");
    }

    #[test]
    fn turn_activity_relatches_after_a_slash_preamble_notice() {
        // Turn-spawning slash commands (`/plan <objective>`, …) post a
        // system preamble first; the thinking that follows must restore
        // the latch until turnFinished.
        let mut a = app();
        a.set_composer("/plan do the thing".into());
        a.on_key(key(KeyCode::Enter));
        assert!(a.busy);
        let item = serde_json::to_value(HistoryItem::Message(Message::new(
            Role::System,
            "Planning mode",
        )))
        .unwrap();
        a.apply(&json!({"type":"historyCommitted","item":item}), 1);
        a.apply(&json!({"type":"thinking","active":true}), 2);
        assert!(a.busy, "thinking re-latches for the running turn");
        a.apply(&json!({"type":"turnFinished"}), 3);
        assert!(!a.busy);
    }

    #[test]
    fn token_formatting_matches_the_sidebar_style() {
        assert_eq!(fmt_tokens(999), "999");
        assert_eq!(fmt_tokens(41_234), "41.2k");
        assert_eq!(fmt_tokens(1_048_576), "1.05M");
    }

    #[test]
    fn lagged_envelope_requests_a_resync() {
        let mut a = app();
        let effects = a.apply(&json!({"type":"lagged","missed":3}), 1);
        assert_eq!(effects, vec![Effect::Resync]);
    }
}
