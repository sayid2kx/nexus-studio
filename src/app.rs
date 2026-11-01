//! Top-level TUI application (port of `App.tsx` + Ink's inline runtime).
//!
//! Scrollback model (closest to Ink `<Static>`): completed transcript items
//! are printed **once, permanently** into terminal scrollback, while a
//! dynamic zone re-renders in place at the bottom of the screen (thinking
//! spinner, live tool calls, streaming body, goal banner, permission prompt,
//! input) plus the status bar. Rendering goes through crossterm ANSI built
//! from the `ui` modules' ratatui `Line`/`Span` output — no alt-screen.
//!
//! Per-frame paint (one relative chain from the previous zone's top anchor):
//!   1. erase the previous zone downward (`Clear(FromCursorDown)`)
//!   2. print pending transcript items — each line ends with `"\r\n"`, and
//!      overflow at the bottom row scrolls line-by-line into scrollback
//!   3. print the dynamic zone directly below
//!   4. re-derive the next frame's anchor from scroll accounting.
//!
//! Frames are emitted ATOMICALLY: all writes land in one `BufWriter`
//! (Rust's `Stdout` is line-buffered and would otherwise flush per `"\r\n"`,
//! showing the mid-paint blanks as flicker) and the frame is bracketed with
//! DECSET 2026 "Synchronized Output" so supporting terminals never display
//! a partially erased frame.

use crate::chat::{ChatEngine, ChatEvent, ShellRunReport, SendMessageOptions};
use crate::config::commands::{
    command_requirement, find_command, get_picker_commands_detailed,
};
use crate::config::gemini::{get_api_key, get_model_detail, MODEL_DETAILS};
use crate::config::modes::get_mode_config;
use crate::gemini::client::GeminiClient;
use crate::services::checkpoints;
use crate::services::git_review::{
    build_review_prompt_with_focus, gather_git_review_data, list_branches, recent_commits,
    split_review_args, CommitSummary,
};
use crate::services::goal_engine::{run_goal_engine, GoalRunnerCallbacks, RunGoalOptions};
use crate::services::project_context;
use crate::types::{
    GeminiModel, GoalState, GoalStatus, HistoryItem, PickerOption, Role, TaskMode, TodoItem,
};
use crate::ui::input::{InputAction, InputState};
use crate::ui::inspector::OutputInspector;
use crate::ui::messages::{render_assistant_message, render_system_message, render_user_message};
use crate::ui::picker::OptionPicker;
use crate::ui::permission_prompt::{PermissionPrompt};
use crate::ui::question_prompt::QuestionUi;
use crate::ui::status_bar::render_status_bar;
use crate::ui::tool_group::render_tool_calls;
use crate::ui::welcome::render_welcome_ctx;

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::disable_raw_mode;
use futures_util::StreamExt;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::fmt::Write as _;
use std::io::{BufWriter, IsTerminal, Stdout, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

// ─────────────────────────────────────────────
// Style helpers (theme shorthand)
// ─────────────────────────────────────────────

fn fg(color: Color) -> Style {
    Style::default().fg(color)
}
fn fg_bold(color: Color) -> Style {
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

// ─────────────────────────────────────────────
// LoadingSpinner (port of components/LoadingSpinner.tsx)
// ─────────────────────────────────────────────

const SPINNER_TICK_MS: u64 = 100;
/// ink-spinner type="dots" frames.
const DOTS_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// `◆ ⠋ Thinking… (1.4s)` — paddingLeft 2, bold secondary diamond, secondary
/// frames, dim label, muted elapsed (100 ms ticks from `Instant`).
pub fn spinner_line(elapsed_ms: u64, label: &str) -> Line<'static> {
    use crate::ui::theme::{colors, symbols};
    let frame =
        DOTS_FRAMES[((elapsed_ms / SPINNER_TICK_MS) as usize) % DOTS_FRAMES.len()];
    Line::from(vec![
        Span::raw("  "),
        Span::styled(format!("{} ", symbols::DIAMOND), fg_bold(colors::SECONDARY)),
        Span::styled(frame.to_string(), fg(colors::SECONDARY)),
        Span::styled(format!(" {label}{}", symbols::ELLIPSIS), fg(colors::TEXT_DIM)),
        Span::styled(
            format!(" ({})", crate::ui::theme::format_duration(elapsed_ms)),
            fg(colors::TEXT_MUTED),
        ),
    ])
}

/// Live thinking preview under the spinner: the model's streamed reasoning
/// summaries, dim, tail-capped to [`THINKING_PREVIEW_LINES`] wrapped rows so
/// long thoughts scroll instead of pushing the transcript off-screen.
const THINKING_PREVIEW_LINES: usize = 5;

fn thinking_preview_lines(text: &str, width: usize) -> Vec<Line<'static>> {
    use crate::ui::theme::{colors, symbols};
    use unicode_segmentation::UnicodeSegmentation;

    let budget = width.saturating_sub(4).max(12);
    // The preview only displays five wrapped rows. Bound the work to a small
    // suffix so an unusually long reasoning stream cannot make every spinner
    // repaint re-wrap the entire accumulated thought.
    let source_limit = budget
        .saturating_mul(THINKING_PREVIEW_LINES)
        .saturating_mul(2)
        .clamp(64, 4096);
    let mut tail_start = 0;
    for (byte, _) in text.grapheme_indices(true).rev().take(source_limit) {
        tail_start = byte;
    }

    let mut wrapped: Vec<String> = Vec::with_capacity(THINKING_PREVIEW_LINES * 2);
    for raw in text[tail_start..].split('\n') {
        for piece in crate::ui::markdown_view::wrap_text(raw, budget) {
            wrapped.push(piece);
        }
    }
    let start = wrapped.len().saturating_sub(THINKING_PREVIEW_LINES);
    wrapped[start..]
        .iter()
        .map(|l| {
            Line::from(vec![
                Span::raw("  "),
                Span::styled(symbols::RAIL.to_string(), Style::new().fg(colors::BORDER)),
                Span::styled(
                    format!(" {l}"),
                    fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM),
                ),
            ])
        })
        .collect()
}

// ─────────────────────────────────────────────
// ANSI painter over ratatui Lines (no ratatui backend — direct codes)
// ─────────────────────────────────────────────

fn push_color(
    buf: &mut String,
    color: Option<Color>,
    bg: bool,
    previous: &mut Option<Color>,
) {
    // This painter's palette uses RGB and indexed colors. Other ratatui
    // palette variants retain the terminal default, matching the old painter.
    let next = match color {
        Some(Color::Rgb(..) | Color::Indexed(..)) => color,
        _ => None,
    };
    if *previous == next {
        return;
    }

    let base = if bg { 48 } else { 38 };
    match next {
        Some(Color::Rgb(r, g, b)) => {
            let _ = write!(buf, "\x1b[{base};2;{r};{g};{b}m");
        }
        Some(Color::Indexed(i)) => {
            let _ = write!(buf, "\x1b[{base};5;{i}m");
        }
        _ if previous.is_some() => buf.push_str(if bg { "\x1b[49m" } else { "\x1b[39m" }),
        _ => {}
    }
    *previous = next;
}

/// Apply only the SGR changes needed from the preceding span. Each line is
/// reset once at its end, so adjacent syntax/markdown spans avoid rebuilding
/// identical ANSI color strings and modifier resets.
fn push_style(
    buf: &mut String,
    style: &Style,
    previous_fg: &mut Option<Color>,
    previous_bg: &mut Option<Color>,
    previous_modifiers: &mut Modifier,
) {
    push_color(buf, style.fg, false, previous_fg);
    push_color(buf, style.bg, true, previous_bg);

    let current = style.add_modifier.bits();
    let previous = previous_modifiers.bits();
    let removed = previous & !current;
    let added = current & !previous;
    let bold = Modifier::BOLD.bits();
    let dim = Modifier::DIM.bits();
    let reset_emphasis = removed & (bold | dim) != 0;

    if reset_emphasis {
        buf.push_str("\x1b[22m");
    }
    for (bit, off) in [
        (Modifier::ITALIC.bits(), "\x1b[23m"),
        (Modifier::UNDERLINED.bits(), "\x1b[24m"),
        (Modifier::REVERSED.bits(), "\x1b[27m"),
        (Modifier::CROSSED_OUT.bits(), "\x1b[29m"),
    ] {
        if removed & bit != 0 {
            buf.push_str(off);
        }
    }
    for (bit, on) in [
        (bold, "\x1b[1m"),
        (dim, "\x1b[2m"),
        (Modifier::ITALIC.bits(), "\x1b[3m"),
        (Modifier::UNDERLINED.bits(), "\x1b[4m"),
        (Modifier::REVERSED.bits(), "\x1b[7m"),
        (Modifier::CROSSED_OUT.bits(), "\x1b[9m"),
    ] {
        let was_reset = reset_emphasis && (bit == bold || bit == dim);
        if (added & bit != 0 || was_reset) && current & bit != 0 {
            buf.push_str(on);
        }
    }
    *previous_modifiers = style.add_modifier;
}

/// Serialize one styled line to `out`, hard-clipped to `width` display
/// columns (grapheme-wise). Callers add the newline. Clipping is what keeps
/// the repaint geometry exact: a visual row wider than the terminal would
/// wrap onto a second row the scroll accounting doesn't know about, and every
/// frame would then paint one row lower — the stacked-spinner bug.
fn push_line(width: usize, out: &mut dyn Write, buf: &mut String, line: &Line<'_>) {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthStr;
    buf.clear();
    let mut used = 0usize;
    let mut previous_fg = None;
    let mut previous_bg = None;
    let mut previous_modifiers = Modifier::empty();
    for span in &line.spans {
        if used >= width {
            break;
        }
        push_style(
            buf,
            &span.style,
            &mut previous_fg,
            &mut previous_bg,
            &mut previous_modifiers,
        );
        for g in span.content.graphemes(true) {
            let gw = g.width();
            if used + gw > width {
                break;
            }
            buf.push_str(g);
            used += gw;
        }
    }
    buf.push_str("\x1b[m");
    let _ = out.write_all(buf.as_bytes());
}

fn move_to(out: &mut dyn Write, row0: u16) {
    // ANSI rows are 1-based.
    let _ = write!(out, "\x1b[{};1H", row0 + 1);
}

/// `~/Documents/x` — home-abbreviated path for the welcome context line.
pub fn abbreviate_home(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    match dirs::home_dir() {
        Some(home) if path.starts_with(&home) => {
            let rel = path.strip_prefix(&home).unwrap_or(path);
            let rel_text = rel.to_string_lossy();
            if rel_text.is_empty() {
                "~".into()
            } else {
                format!("~/{rel_text}")
            }
        }
        _ => text.into(),
    }
}

/// Git branch when `cwd` is inside a repository (best-effort). ONE child
/// spawn total (`rev-parse --abbrev-ref HEAD`) instead of the earlier
/// `is_git_repository` + branch double-spawn, and memoized on the App so
/// every welcome re-push (startup, /new, /clear, load) pays spawn only
/// once per process. Not-a-repo (and unborn HEAD, indistinguishable by
/// exit code) → `None` — the welcome line simply omits the branch.
fn git_branch_hint(cwd: &std::path::Path) -> Option<String> {
    let branch =
        crate::services::git_review::get_current_branch_raw(cwd);
    match branch {
        Some(b) if !b.is_empty() && b != "unknown" => Some(b),
        _ => None,
    }
}

// ─────────────────────────────────────────────
// App
// ─────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerKind {
    Model,
    Mode,
    Command,
    Sessions,
    /// `/review` with no argument — choose the review scope interactively.
    Review,
    /// Second-stage picker listing recent commits (Review → "Pick a commit…").
    ReviewCommit,
    /// Second-stage picker listing local branches (Review → "Pick a branch…").
    ReviewBranch,
    /// `/plan` finished — approve the pending plan (execute / refine / discard).
    PlanApprove,
    /// Second-stage picker: load / rename / delete one stored session.
    SessionsManage,
    /// Confirm step of the manage flow (delete is destructive).
    SessionsDelete,
}

/// Idle tick; powers the spinner animation refreshes.
const RENDER_TICK_MS: u64 = 50;

/// Cap the dynamic zone to `h-1` rows so one row stays free.
fn zone_cap(h: usize) -> usize {
    h.saturating_sub(1)
}

pub struct App {
    engine: Arc<ChatEngine>,
    cwd: PathBuf,
    events: mpsc::UnboundedReceiver<ChatEvent>,
    /// Whole-frame stdout buffer: Rust's `Stdout` is line-buffered, so a bare
    /// `Stdout` flushes on EVERY `\r\n` during a paint — the erase lands on
    /// screen frame-by-frame and the zone flickers. `BufWriter` keeps each
    /// frame in memory until the single explicit flush at the end of `draw`.
    out: BufWriter<Stdout>,
    width: u16,
    height: u16,
    painted_h: usize,
    zone_top: u16,
    transcript: Vec<HistoryItem>,
    printed: usize,
    thinking: bool,
    thinking_started: Instant,
    stream: Option<crate::types::Message>,
    /// Live reasoning-summary preview (`ThoughtDelta` accumulation) shown
    /// under the thinking spinner until the first answer token arrives.
    thought: Option<String>,
    tool_calls: Arc<Vec<crate::types::ToolCallEntry>>,
    goal: Option<GoalState>,
    goal_cancel: Option<CancellationToken>,
    permission: Option<(PermissionPrompt, usize)>,
    picker: Option<(PickerKind, OptionPicker)>,
    inspector: Option<OutputInspector>,
    /// Model-maintained todo checklist (`todo_write`) — mirrors the engine.
    todos: Vec<TodoItem>,
    /// Open `ask_user` prompt (modal keys owner) while questions are pending.
    questions: Option<QuestionUi>,
    input: InputState,
    tokens: i64,
    /// Live `!` shell passthrough run (`command`, started tick) — renders a
    /// spinner in the zone until the process exits.
    passthrough: Option<(String, Instant)>,
    /// Prefetched for the `/review` sub-pickers (opened instantly on select).
    review_commits: Vec<CommitSummary>,
    review_branches: Vec<String>,
    quit: bool,
    dirty: bool,
    pending_submit: Option<String>,
    /// Manage-flow target: (Mongo id, display title) while the session
    /// manage/delete picker stack is open.
    sessions_manage_target: Option<(String, String)>,
    /// Active rename flow — the next submitted input value becomes the new
    /// title of this session (set from the manage picker; cleared on
    /// submit, Esc, new-session and load flows).
    rename_pending: Option<String>,
    /// Cache of the last interactive `/sessions` list so the manage
    /// picker resolves ids → titles without another Mongo round-trip.
    sessions_cache: Vec<crate::types::StoredSessionSummary>,
    /// Memoized `git_branch_hint(&cwd)` (never changes mid-process;
    /// `None`-outer = not evaluated yet, inner `None` = no branch).
    branch_hint: Option<Option<String>>,
}

impl App {
    pub fn new(
        engine: Arc<ChatEngine>,
        events: mpsc::UnboundedReceiver<ChatEvent>,
        cwd: PathBuf,
    ) -> Self {
        Self {
            engine,
            cwd,
            events,
            out: BufWriter::with_capacity(32 * 1024, std::io::stdout()),
            width: 80,
            height: 24,
            painted_h: 0,
            zone_top: 0,
            transcript: Vec::new(),
            printed: 0,
            thinking: false,
            thinking_started: Instant::now(),
            stream: None,
            thought: None,
            tool_calls: Arc::new(Vec::new()),
            goal: None,
            goal_cancel: None,
            permission: None,
            picker: None,
            inspector: None,
            todos: Vec::new(),
            questions: None,
            input: InputState::new(),
            tokens: 0,
            passthrough: None,
            review_commits: Vec::new(),
            review_branches: Vec::new(),
            quit: false,
            dirty: true,
            pending_submit: None,
            sessions_manage_target: None,
            rename_pending: None,
            sessions_cache: Vec::new(),
            branch_hint: None,
        }
    }

    // ── transcript helpers (Ink <Static>-once semantics) ──

    fn push_welcome(&mut self) {
        let model = *self.engine.model.read();
        let mode = *self.engine.mode.read();
        let cfg = get_mode_config(mode);
        // The branch is a process property (cwd never changes mid-session)
        // — memoized so re-pushes (new session, /clear, load) don't spawn.
        if self.branch_hint.is_none() {
            let hint = git_branch_hint(&self.cwd);
            self.branch_hint = Some(hint);
        }
        let branch = self.branch_hint.clone().flatten();
        self.transcript
            .push(HistoryItem::Welcome(crate::types::WelcomeInfo {
                model: get_model_detail(model).name.to_string(),
                model_id: model.as_str().to_string(),
                has_api_key: get_api_key().is_some(),
                mode: cfg.name.to_string(),
                mode_icon: cfg.icon.to_string(),
                cwd: Some(abbreviate_home(&self.cwd)),
                git_branch: branch,
                context_file: project_context::load(&self.cwd)
                    .map(|c| c.file_name.clone()),
            }));
    }

    fn static_lines_for(&self, item: &HistoryItem) -> Vec<Line<'static>> {
        let w = self.width as usize;
        match item {
            HistoryItem::Welcome(info) => render_welcome_ctx(info, w),
            HistoryItem::Message(m) => match m.role {
                Role::User => render_user_message(m, w),
                Role::System => render_system_message(m, w),
                Role::Assistant => render_assistant_message(m, w),
            },
        }
    }

    // ── help text (showHelp, verbatim) ──

    fn show_help(&mut self) {
        let mut help = String::from(
            "### ⚡ Available Slash Commands\n\
             - `/new` — Start a fresh chat conversation and reset screen\n\
             - `/review` — Interactive review picker: uncommitted / staged / a commit / recent commits / a base branch\n\
             - `/review [commit|last|branch|staged] [focus text]` — Review a specific scope, with optional focus:\n\
               e.g. `/review last 3 keep tests in mind` or `/review focus on the auth module`\n\
             - `/goal <objective>` — Run autonomous multi-step goal engine to achieve complex tasks\n\
             - `/plan <objective>` — Plan mode: read-only codebase research → implementation plan → approve\n\
             - `/go [focus]` — Execute the approved plan task-by-task (todo checklist live; `Esc` stops)\n\
             - `/todo [clear]` — Show the current todo checklist (`clear` resets it)\n\
             - `/doctor` — Command readiness check: full catalog + environment diagnostics (API key, MongoDB, git, checkpoints, project memory)\n\
             - `/redo [what was wrong]` — Re-solve the last prompt from scratch with a corrected approach (spot a bug → re-solve)\n\
             - `/compact` — Summarize the conversation to free context-window space (auto-runs at 85%)\n\
             - `/init` — Analyze the repository and generate `NEXUS.md` project memory\n\
             - `/memory` — Show the auto-loaded project memory file\n\
             - `/undo [list]` — Restore the last agent-modified file from its checkpoint\n\
             - `/sessions` — Interactive session browser (stored in MongoDB)\n\
             - `/sessions [new|list|load|delete|clear]` — Manage persistent chat sessions\n\
             - `/commands` or `/` — Interactive slash command picker popup\n\
             - `/model` — Interactive model selector (choose **gemini-flash-lite-latest** or **gemini-flash-latest**)\n\
             - `/model [lite|flash] [prompt]` — Switch model directly and optionally run prompt with session context preserved\n\
             - `/mode` — Interactive task harness selector\n\
             - `/mode [code|debug|creative|architect|general]` — Switch mode directly and optionally run prompt with session context preserved\n\
             - `/clear` or `Ctrl+L` — Clear conversation transcript & reset terminal screen\n\
             - `/help` — Show this help message · `/help <command>` — focused card for one command (syntax, aliases, readiness)\n\
             - `/exit` or `Ctrl+C` — Exit Nexus CLI\n\n\
             ### ⌨️ Keyboard\n\
             - `!` + command — Run a shell command directly (`!cargo test`); results enter the model context\n\
             - `Esc` — Stop the current turn / abort a goal / stop plan execution / dismiss suggestions\n\
             - `Esc` in a question prompt — skip remaining questions (answered ones stay)\n\
             - `Ctrl+O` — Inspect recent tool output · `Ctrl+L` — clear screen\n\
             - `↑/↓` — history & suggestion navigation · `Tab` — autocomplete\n\
             - `Ctrl+A/E` — line start/end · `Ctrl+U/K` — clear before/after caret · `Ctrl+W` — delete word\n\
              - `Alt+1..9` — detach the nth `@`-attachment from the draft\n\n\
             ### 📎 File Attachments (@ operator)\n\
             Attach any file on this device by prefixing its path with `@`:\n\
             - **Supported formats**: `.md`, `.json`, `.txt`, `.csv`, code files (`.ts`, `.py`, `.js`, etc.), and any text file\n\
             - **Relative paths**: `@README.md`, `@src/App.tsx`, `@./data.json`\n\
             - **Absolute paths**: `@/home/sayid2kx/data.csv`, `@/tmp/output.txt`\n\
             - **Home directory**: `@~/Documents/notes.md`\n\
             - **Paths with spaces**: `@\"data/my report.csv\"`\n\
             - **Tab Autocomplete**: Type `@` or `/` in input and press `Tab` to autocomplete!\n\
              - **Remove**: `Alt+1..9` deletes the nth attachment token from your draft before sending\n\n\
             ### 🧠 Project Memory\n\
             - Nexus auto-loads `NEXUS.md` (fallbacks: `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`) from this directory or its parents into every turn\n\
             - Run `/init` to generate one, `/memory` to inspect the loaded file\n\n\
             ### ♊ Gemini Models\n\
             - **gemini-flash-lite-latest** — Ultra-lightweight, lowest latency & maximum throughput (Default)\n\
             - **gemini-flash-latest** — High-speed, multimodal, intelligent model for coding & complex tasks\n\n",
        );
        for mode in TaskMode::ALL {
            let cfg = get_mode_config(mode);
            use std::fmt::Write as _;
            let _ = write!(
                help,
                "- **{} {}** (`{}`) — {}\n",
                cfg.icon, cfg.name, mode.as_str(), cfg.description
            );
        }
        help.push_str(
            "\n### 🛠️ Built-in Tools\n\
             Nexus can autonomously call tools: `read_file`, `write_file`, `edit_file`, `list_directory`, `search_files`, `run_command`, `grep`, `glob`.\n\
             Harness control tools: `ask_user` (structured clarification prompts), `todo_write` (live task checklist), `think_again` (model self-review).",
        );
        self.engine.add_system_message(help);
    }

    /// `/doctor` — command readiness diagnostics (SOTA addition): the full
    /// catalog is wired (compile-time-tested) — this reports what each
    /// command needs from the ENVIRONMENT right now (API key, MongoDB, git,
    /// checkpoints, project memory) with ✅/⚠️ per finding, so "does this
    /// command work here?" is answerable in one line each.
    fn command_doctor(&self) {
        use crate::services::git_review::is_git_repository;
        let total = crate::config::commands::SLASH_COMMANDS.len();
        let mut s = format!(
            "### 🩺 Doctor — {total} slash commands registered, all wired to the ladder\n\n\
             Browse them: type `/` for live suggestions · `/commands` for the picker with descriptions · \
             `/help <command>` for one command's card · `/doctor` re-runs this check.\n"
        );
        let mut ready: Vec<&'static str> = Vec::new();
        let mut blocked: Vec<String> = Vec::new();

        // Model turns (the engine's own key check mirrors send_message).
        match get_api_key() {
            Some(_) => {
                ready.push("/plan");
                ready.push("/go");
                ready.push("/goal");
                ready.push("/init");
                ready.push("/redo");
                s.push_str("- ✅ **GEMINI_API_KEY set** — model turns, `/plan`, `/go`, `/goal`, `/init`, `/redo` ready\n");
            }
            None => {
                blocked.push("`/plan` `/go` `/goal` `/init` `/redo` — blocked (GEMINI_API_KEY missing; set it in `.env`)".into());
                s.push_str("- ⚠️ **GEMINI_API_KEY missing** — `/plan`, `/go`, `/goal`, `/init`, `/redo` blocked; plain prompts show the setup hint\n");
            }
        }

        // Sessions persistence.
        match std::env::var("MONGODB_URI") {
            Ok(uri) => s.push_str(&format!("- ✅ **MONGODB_URI configured** — `/sessions` persists to {uri}\n")),
            Err(_) => s.push_str(
                "- ⚠️ **MONGODB_URI not set** — `/sessions` falls back to `mongodb://localhost:27017` (needs a local mongod; offline runs degrade gracefully instead of crashing)\n",
            ),
        }

        // Git-dependent commands + checkpoints.
        if is_git_repository(&self.cwd) {
            ready.push("/review");
            ready.push("/undo");
            let checkpoints = crate::services::checkpoints::list(&self.engine.session_id_snapshot());
            if checkpoints.is_empty() {
                s.push_str(
                    "- ✅ **Git repository detected** — `/review` ready; `/undo` activates after the first gated file write/edit (no checkpoints yet)\n",
                );
            } else {
                s.push_str(&format!(
                    "- ✅ **Git repository detected** — `/review` ready; `{n}` checkpoint snapshot(s) stored → `/undo [list]` restores\n",
                    n = checkpoints.len()
                ));
            }
        } else {
            blocked.push("`/review` `/undo` — unavailable (not a git repository)".into());
            s.push_str("- ⚠️ **Not a git repository** — `/review` and `/undo` unavailable in this directory\n");
        }

        // Project memory.
        match project_context::load(&self.cwd) {
            Some(ctx) => s.push_str(&format!(
                "- ✅ **Project memory** — `{}` auto-loads every turn → `/memory` inspects it, `/init` regenerates\n",
                ctx.file_name
            )),
            None => s.push_str(
                "- ⚠️ **Project memory missing** — runs without it; `/init` generates `NEXUS.md`\n",
            ),
        }

        // Always-available surface, stated compactly.
        ready.extend([
            "/new", "/clear", "/help", "/commands", "/model", "/mode", "/compact", "/memory",
            "/sessions", "/todo", "/doctor",
        ]);
        s.push_str(&format!(
            "\n**✅ Always ready:** {}\n",
            ready.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(" ")
        ));
        if !blocked.is_empty() {
            s.push_str("**⚠️ Limited here:** ");
            s.push_str(&blocked.join(" · "));
            s.push('\n');
        }
        self.engine.add_system_message(s);
    }

    /// `/help <command>` — focused card for a single command: icon+name,
    /// syntax, aliases, description, and a live readiness line (what the
    /// command needs from the environment, checked right now). Unknown
    /// names point back to the catalog instead of erroring.
    fn command_help_card(&self, query: &str) {
        let Some(cmd) = find_command(query) else {
            self.engine.add_system_message(format!(
                "No command named `{query}` — `/help` lists all {} commands, \
                 `/commands` opens the picker with descriptions.",
                crate::config::commands::SLASH_COMMANDS.len()
            ));
            return;
        };
        let usage = cmd.detailed_help.unwrap_or(cmd.syntax);
        let mut s = format!(
            "### {icon} `{id}`\n**Syntax:** `{usage}`",
            icon = cmd.icon,
            id = cmd.id,
            usage = usage
        );
        if !cmd.aliases.is_empty() {
            s.push_str(&format!(
                " · **Aliases:** {}",
                cmd.aliases.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(" ")
            ));
        }
        s.push_str(&format!("\n{desc}\n", desc = cmd.description));
        // Live readiness: check the command's requirement against the env.
        match command_requirement(cmd.id) {
            "GEMINI_API_KEY" => {
                if get_api_key().is_some() {
                    s.push_str("**Ready:** ✅ (GEMINI_API_KEY set)\n");
                } else {
                    s.push_str("**Ready:** ⚠️ blocked — GEMINI_API_KEY missing (set it in `.env`)\n");
                }
            }
            "MONGODB_URI" => {
                if std::env::var("MONGODB_URI").is_ok() {
                    s.push_str("**Ready:** ✅ (MONGODB_URI configured)\n");
                } else {
                    s.push_str("**Ready:** ⚠️ MONGODB_URI unset — falls back to `mongodb://localhost:27017` (needs a local mongod)\n");
                }
            }
            "git repository" => {
                if crate::services::git_review::is_git_repository(&self.cwd) {
                    s.push_str("**Ready:** ✅ (git repository detected)\n");
                } else {
                    s.push_str("**Ready:** ⚠️ not a git repository\n");
                }
            }
            _ => s.push_str("**Ready:** ✅ (no environment requirements)\n"),
        }
        self.engine.add_system_message(s);
    }

    // ── inspector dependency (App useMemo recentToolCalls) ──

    fn recent_tool_calls(&self) -> Vec<crate::types::ToolCallEntry> {
        let mut out: Vec<crate::types::ToolCallEntry> = Vec::new();
        'outer: for item in self.transcript.iter().rev() {
            let HistoryItem::Message(m) = item else { continue };
            for call in m.tool_calls.iter().rev() {
                let inspectable =
                    matches!(call.status, crate::types::ToolStatus::Done | crate::types::ToolStatus::Error)
                        && call.inspectable_output().is_some();
                if inspectable {
                    out.push(call.clone());
                    if out.len() >= 20 {
                        break 'outer; // MAX_RECENT_CALLS
                    }
                }
            }
        }
        out
    }

    fn is_working(&self) -> bool {
        self.thinking
            || self.stream.is_some()
            || !self.tool_calls.is_empty()
            || self.permission.is_some()
            || self.passthrough.is_some()
            || self.engine.plan_running()
    }

    fn anim_active(&self) -> bool {
        self.thinking
            || self.passthrough.is_some()
            || self
                .tool_calls
                .iter()
                .any(|c| {
                    matches!(
                        c.status,
                        crate::types::ToolStatus::Running | crate::types::ToolStatus::Awaiting
                    )
                })
            || self.goal.is_some()
    }

    // ── main entry ──

    pub async fn run(mut self) -> anyhow::Result<()> {
        // Global-input parity with TS (`useInput(..., { isActive: … && Boolean(process.stdin.isTTY) })`):
        // keys/terminal-raw handling exist only when stdin is a real TTY; a
        // piped/redirected process stays alive on engine events (rendering,
        // slash-free) and exits cleanly when the engine channel closes.
        let interactive = std::io::stdin().is_terminal();
        if interactive {
            crossterm::terminal::enable_raw_mode().ok();
            // Hide the caret (inline input) and enable bracketed paste so
            // multi-line pastes arrive as one `Event::Paste` instead of a
            // storm of key events (a pasted newline would submit otherwise).
            self.out.write_all(b"\x1b[?25l\x1b[?2004h").ok();
            self.out.flush().ok();
        }

        self.push_welcome();
        self.input = InputState::new();
        self.input.refresh_suggestions(&self.cwd);
        self.dirty = true;

        let mut keys = interactive.then(EventStream::new);
        let mut ticker = tokio::time::interval(Duration::from_millis(RENDER_TICK_MS));

        while !self.quit {
            tokio::select! {
                maybe_key = async {
                    // Only polled when `interactive` is true — then `keys`
                    // is always Some; otherwise this future pends forever.
                    match keys.as_mut() {
                        Some(k) => k.next().await,
                        None => std::future::pending().await,
                    }
                }, if interactive => {
                    match maybe_key {
                        Some(Ok(ev)) => self.handle_event(ev),
                        Some(Err(_)) | None => break,
                    }
                }
                maybe_event = self.events.recv() => {
                    match maybe_event {
                        Some(ev) => {
                            self.on_chat_event(ev);
                            // Coalesce everything already queued (stream
                            // deltas arrive in bursts — one frame per burst
                            // instead of one frame per token keeps the
                            // painter calm and the flicker away; the ticker
                            // refreshes animation without deltas anyway).
                            while let Ok(more) = self.events.try_recv() {
                                self.on_chat_event(more);
                            }
                        }
                        None => break,
                    }
                }
                _ = ticker.tick() => {
                    // Spinner timers need repaints even without deltas.
                    if self.anim_active() {
                        self.dirty = true;
                    }
                }
            }
            // Inline async submission dispatch (slash ladder may await).
            if let Some(value) = self.pending_submit.take() {
                self.handle_submit(value).await;
            }
            if self.dirty {
                self.draw();
            }
        }

        if interactive {
            disable_raw_mode().ok();
            self.out.write_all(b"\x1b[?2004l\x1b[?25h\r\n").ok();
            self.out.flush().ok();
        }
        Ok(())
    }

    // ── frame painting ──

    fn draw(&mut self) {
        crossterm::terminal::size()
            .map(|(w, h)| {
                self.width = w;
                self.height = h;
            })
            .ok();
        let h = self.height as usize;
        let w = self.width as usize;

        // Pending transcript items not yet printed.
        let mut statics: Vec<Line<'static>> = Vec::new();
        while self.printed < self.transcript.len() {
            let item = &self.transcript[self.printed];
            statics.extend(self.static_lines_for(item));
            self.printed += 1;
        }

        let mut zone = self.zone_lines(w);
        let cap = zone_cap(h);
        if zone.len() > cap {
            zone.drain(..zone.len() - cap);
        }

        let mut cur = if self.painted_h > 0 {
            self.zone_top as usize
        } else {
            h.saturating_sub(1)
        };
        // Clamp: a valid frame must start within the viewport. A stale or
        // impossible anchor (e.g. after a terminal shrink) must never escape
        // the screen — the redraw would then land below the erase window and
        // stack frame after frame.
        if self.height > 0 {
            cur = cur.min(h.saturating_sub(1));
        }
        let start_row = cur;

        // Atomic frame: DECSET 2026 (Synchronized Output) makes supporting
        // terminals apply erase + repaint as one update — no blank flash
        // between the erase and the rewritten zone. Unsupported terminals
        // ignore the delimiters, and the BufWriter still emits the whole
        // frame in a single flush.
        self.out.write_all(b"\x1b[?2026h").ok();
        self.out.write_all(b"\x1b[m").ok(); // reset SGR before the anchor row

        // 1) erase the previous zone downward
        if self.painted_h > 0 {
            move_to(&mut self.out, start_row as u16);
            self.out.write_all(b"\x1b[0J").ok();
        } else {
            move_to(&mut self.out, start_row as u16);
        }

        // 2) print pending statics (overflow scrolls into scrollback)
        let mut scrolled = false;
        let mut bufstr = String::with_capacity(256);
        for line in &statics {
            push_line(w, &mut self.out, &mut bufstr, line);
            self.newline(&mut cur, &mut scrolled, h);
        }
        // 3) dynamic zone directly below
        for (i, line) in zone.iter().enumerate() {
            if i > 0 {
                self.newline(&mut cur, &mut scrolled, h);
            }
            push_line(w, &mut self.out, &mut bufstr, line);
        }
        self.out.write_all(b"\x1b[?2026l").ok();
        self.out.flush().ok();

        // 4) bookkeeping for next frame's anchor
        let zone_len = zone.len();
        self.painted_h = zone_len;
        let next_top = if scrolled {
            h.saturating_sub(zone_len)
        } else {
            start_row + statics.len()
        };
        self.zone_top = next_top.min(h.saturating_sub(1)) as u16;
        self.dirty = false;
    }

    /// Relative newline with scroll accounting (bottom row scrolls).
    fn newline(&mut self, cur: &mut usize, scrolled: &mut bool, h: usize) {
        if *cur + 1 >= h {
            *scrolled = true;
        } else {
            *cur += 1;
        }
        self.out.write_all(b"\r\n").ok();
    }

    // ── dynamic zone composition (App.tsx render order) ──

    fn zone_lines(&mut self, w: usize) -> Vec<Line<'static>> {
        let mut zone: Vec<Line<'static>> = Vec::with_capacity(32);
        let now_ms = chrono::Utc::now().timestamp_millis() as u64;
        let h = self.height as usize;

        // Thinking spinner
        if self.thinking {
            let elapsed = self.thinking_started.elapsed().as_millis() as u64;
            zone.push(spinner_line(elapsed, "Thinking"));
            zone.push(Line::default()); // marginBottom = 1
        }

        // Live thinking preview: reasoning summaries streamed by the model
        // while it thinks (dim, tail-capped). Hidden the moment answer text
        // starts streaming — the answer replaces it.
        let stream_empty = self.stream.as_ref().map(|m| m.content.is_empty()).unwrap_or(true);
        if stream_empty {
            if let Some(text) = &self.thought {
                zone.extend(thinking_preview_lines(text, w));
                zone.push(Line::default());
            }
        }

        // `!` shell passthrough run
        if let Some((cmd, started)) = &self.passthrough {
            let elapsed = started.elapsed().as_millis() as u64;
            zone.push(spinner_line(elapsed, &format!("Running !{cmd}")));
            zone.push(Line::default());
        }

        // Live tool calls
        if !self.tool_calls.is_empty() {
            zone.extend(render_tool_calls(&self.tool_calls, w, now_ms));
        }

        // Streaming assistant body (throttle handled by draw interval)
        if let Some(msg) = &self.stream {
            zone.extend(render_assistant_message(msg, w));
        }

        // Active autonomous goal
        if let Some(goal) = &self.goal {
            zone.extend(crate::ui::goal_display::render_goal_display_with_tick(
                goal, w, now_ms,
            ));
        }

        // Todo checklist (`todo_write`) — hidden when empty or all done.
        if !self.todos.is_empty() && !crate::services::todo::all_done(&self.todos) {
            zone.extend(crate::ui::todo_display::render_todo_panel(&self.todos, w));
            zone.push(Line::default());
        }

        // Permission prompt
        if let Some((prompt, selection)) = &self.permission {
            zone.extend(prompt.render_lines_with(w, *selection));
            zone.push(Line::default());
        }

        // Structured question prompt (`ask_user`) — modal like permission.
        if let Some(q) = &self.questions {
            zone.extend(q.render_lines(w));
            zone.push(Line::default());
        }

        // Bottom section swap: picker / inspector / input
        if let Some((_, picker)) = &self.picker {
            zone.push(Line::default());
            zone.extend(picker.render_lines(w, h.saturating_sub(4)));
        }
        if let Some(inspector) = &self.inspector {
            zone.push(Line::default());
            let rows = (h.saturating_sub(12)).max(6).min(16);
            zone.extend(inspector.render_lines(w, rows));
        }
        if self.picker.is_none()
            && self.inspector.is_none()
            && self.questions.is_none()
        {
            zone.push(Line::default()); // marginTop 1 before the input area
            self.input.is_disabled = self.is_working() || self.goal.is_some();
            // Draft attachment chips (📎n ref · Alt+n detach) above the input.
            if !self.input.is_disabled {
                zone.extend(self.input.attachment_chip_lines(w));
            }
            zone.extend(self.input.render_lines(w));
            if self.input.has_suggestions() && self.permission.is_none() {
                zone.extend(self.input.render_suggestions(w));
            }
        }

        // Status bar — always the last row.
        let model = *self.engine.model.read();
        let mode = *self.engine.mode.read();
        let cfg = get_mode_config(mode);
        zone.push(render_status_bar(model, self.tokens, mode, cfg.icon, w));
        zone
    }
}

// ─────────────────────────────────────────────
// Events & keys
// ─────────────────────────────────────────────

fn ctrl(key: &KeyEvent, c: char) -> bool {
    key.code == KeyCode::Char(c) && key.modifiers.contains(KeyModifiers::CONTROL)
}

impl App {
    fn is_quit_key(&self, key: &KeyEvent) -> bool {
        ctrl(key, 'c')
    }

    // `Ctrl+L` / `/clear` (AppState.clearMessages port).
    fn clear_screen(&mut self) {
        self.out.write_all(b"\x1b[2J\x1b[3J\x1b[H").ok();
        self.transcript.clear();
        self.printed = 0;
        self.painted_h = 0;
        self.zone_top = 0;
        self.todos.clear();
        self.questions = None;
        self.cancel_rename_flow();
        self.engine.start_new_session();
        self.push_welcome();
        self.dirty = true;
    }

    /// Fresh `<Static>` mount for session resets (`sessionKey ++`).
    fn reset_transcript(&mut self) {
        self.cancel_rename_flow();
        self.transcript.clear();
        self.printed = 0;
        self.todos.clear();
        self.questions = None;
        self.push_welcome();
        self.dirty = true;
    }

    /// Tear down any in-flight session-rename flow (new/load/reset cleared
    /// the session it targeted). The draft input text is the user's.
    fn cancel_rename_flow(&mut self) {
        if self.rename_pending.take().is_some() {
            self.sessions_manage_target = None;
        }
    }

    fn handle_event(&mut self, ev: Event) {
        // Bracketed paste: one event per paste (newline-safe — the input
        // flattens `\r?\n` to spaces exactly like the TS `usePaste` handler).
        if let Event::Paste(text) = ev {
            // An open question prompt owns pasted text: it lands in the
            // free-text "Other" buffer only.
            if let Some(q) = &mut self.questions {
                q.push_text(&text);
                self.dirty = true;
                return;
            }
            let before = self.input.value.clone();
            self.input.paste(&text);
            if self.input.value != before {
                self.input.refresh_suggestions(&self.cwd);
            }
            self.dirty = true;
            return;
        }
        let Event::Key(key) = ev else {
            // Terminal resize: repaint immediately so the erased-viewport
            // geometry (anchors, area widths) is recomputed on the new size.
            if matches!(ev, Event::Resize(_, _)) {
                self.dirty = true;
            }
            return;
        };
        if key.kind != KeyEventKind::Press {
            return;
        }
        if self.is_quit_key(&key) {
            self.quit = true;
            return;
        }

        // Structured question prompt (`ask_user`) owns every key while open —
        // modal like the permission prompt above the picker.
        if let Some(q) = &mut self.questions {
            if let Some(answers) = q.handle_key(key) {
                self.engine.resolve_question(answers);
                self.questions = None;
            }
            self.dirty = true;
            return;
        }

        // Permission prompt owns every key while open.
        if let Some((prompt, selection)) = &mut self.permission {
            if let Some(decision) = prompt.handle_key_with(key, selection) {
                let req = prompt.request.clone();
                if matches!(decision, crate::ui::permission_prompt::Decision::Always) {
                    self.engine.grant_always(&req);
                }
                self.engine
                    .resolve_permission(crate::types::PermissionDecision::from(decision));
                self.permission = None;
            }
            self.dirty = true;
            return;
        }

        // (Re-arming the shortcut-tips toast was removed with the toast.)

        // Open picker captures the keys.
        if let Some((kind, picker)) = &mut self.picker {
            match picker.handle_key(key) {
                Some(Some(option)) => {
                    let kind = *kind;
                    self.picker = None;
                    let id = option.id.clone();
                    self.on_picker_select(&key, kind, id);
                }
                Some(None) => self.picker = None,
                None => {}
            }
            self.dirty = true;
            return;
        }

        // Inspector swaps with the input (Activity-hidden input).
        if let Some(inspector) = &mut self.inspector {
            if matches!(inspector.handle_key(key), Some(None)) {
                self.inspector = None;
            }
            self.dirty = true;
            return;
        }

        // Global shortcuts.
        if ctrl(&key, 'l') {
            self.clear_screen();
            return;
        }
        if ctrl(&key, 'o') {
            if self.inspector.is_none() {
                let recent = self.recent_tool_calls();
                if !recent.is_empty() {
                    self.inspector = Some(OutputInspector::new(recent));
                }
            }
            self.dirty = true;
            return;
        }
        if key.code == KeyCode::Esc {
            // Priority A: abort a running goal (existing Esc semantics).
            if self.goal.is_some() {
                if let Some(cancel) = &self.goal_cancel {
                    cancel.cancel();
                }
                return;
            }
            // Priority B: stop a running plan execution (`/go` task loop).
            // Cancels the plan token (stops the remaining task rounds) and
            // the in-flight model turn; completed tasks stay marked.
            if self.engine.plan_running() {
                self.engine.cancel_plan();
                self.dirty = true;
                return;
            }
            // Priority C: interrupt the in-flight model turn (Esc-to-stop).
            // The engine cancels its stream token at the next chunk boundary
            // and resolves a pending permission prompt as `No`; the turn then
            // finalizes gracefully with whatever streamed so far. Note the
            // permission prompt consumes keys above this branch, so Esc only
            // reaches here when no prompt is open.
            if self.is_working() {
                self.engine.cancel_turn();
                self.permission = None; // prompt UI unblocks with the turn
                self.dirty = true;
                return;
            }
            // Priority D: cancel an active rename flow (set from the session
            // manage picker). Idle-only by construction — the input is
            // disabled while a turn is working, so it never races one.
            if self.rename_pending.take().is_some() {
                self.sessions_manage_target = None;
                self.engine
                    .add_system_message("✏️ Rename cancelled — the title is unchanged.");
                self.dirty = true;
                return;
            }
            // Idle: fall through — Esc still dismisses the suggestion popup.
        }

        // Input editing (disabled while working/goal per TS isDisabled).
        self.input.is_disabled = self.is_working() || self.goal.is_some();
        let value_before = self.input.value.clone();
        match self.input.handle_key(key) {
            InputAction::Submit(value) => {
                // Active session-rename flow: this submission IS the new
                // title — never a prompt, a slash command or history entry.
                if let Some(id) = self.rename_pending.take() {
                    self.sessions_manage_target = None;
                    let title = value.trim().to_string();
                    self.input.value.clear();
                    self.input.cursor = 0;
                    self.finish_rename(id, title);
                    return;
                }
                self.input.push_history_entry(value.clone());
                self.input.value.clear();
                self.input.cursor = 0;
                self.pending_submit = Some(value);
            }
            InputAction::AcceptSuggestion => {
                self.input.accept_suggestion();
            }
            InputAction::Navigate | InputAction::None => {}
        }
        // Recompute the suggestion state ONLY when the value changed (the TS
        // memoization point runs whenever `currentValue` changes). Plain
        // typing — and backspace — report `InputAction::None` and used to
        // skip this entirely, so the `/` command popup never appeared; an
        // unconditional refresh would instead reset the arrow-key highlight
        // on every Up/Down press.
        if self.input.value != value_before {
            self.input.refresh_suggestions(&self.cwd);
        }
        self.dirty = true;
    }

    fn on_picker_select(&mut self, _key: &KeyEvent, kind: PickerKind, id: String) {
        match kind {
            PickerKind::Model => {
                let chosen = GeminiModel::parse(&id)
                    .unwrap_or_default();
                let name = get_model_detail(chosen).name.to_string();
                self.engine.switch_model(chosen);
                self.engine.add_system_message(format!(
                    "Switched model to **{}** (`{}`) — session context preserved",
                    name,
                    chosen.as_str()
                ));
                self.dirty = true;
            }
            PickerKind::Mode => {
                let Some(mode) = TaskMode::parse(&id) else {
                    return;
                };
                let cfg = get_mode_config(mode);
                self.engine.switch_mode(mode);
                self.engine.add_system_message(format!(
                    "Switched to **{} {}** mode — {} (session context preserved)",
                    cfg.icon, cfg.name, cfg.description
                ));
                self.dirty = true;
            }
            PickerKind::Command => {
                // The command picker is a pure launcher: every cataloged
                // command re-enters through the SAME slash ladder as typed
                // input (bare, no args — `/model` / `/mode` / `/review` then
                // open their sub-pickers; `/compact` / `/init` / `/memory` /
                // `/undo` / `/redo` run directly). No per-command arms →
                // nothing to forget to wire when the catalog grows, and what
                // you pick is exactly what you would have typed.
                self.pending_submit = Some(id.clone());
            }
            PickerKind::Sessions => {
                if id == "__new__" {
                    self.engine.start_new_session();
                    self.reset_transcript();
                    self.engine
                        .add_system_message("✨ Started a **new chat session**.");
                    self.dirty = true;
                } else {
                    let title = self
                        .sessions_cache
                        .iter()
                        .find(|s| s.id == id)
                        .map(|s| {
                            if s.title.is_empty() {
                                "Untitled Session".to_string()
                            } else {
                                s.title.clone()
                            }
                        })
                        .unwrap_or_else(|| id.clone());
                    self.sessions_manage_target = Some((id, title.clone()));
                    self.open_picker(
                        PickerKind::SessionsManage,
                        self.sessions_manage_options(&title),
                        0,
                    );
                }
            }
            PickerKind::SessionsManage => {
                let Some((sid, title)) = self.sessions_manage_target.clone() else {
                    return;
                };
                match id.as_str() {
                    "__load__" => self.pending_submit = Some(format!("/sessions load {sid}")),
                    "__rename__" => {
                        self.rename_pending = Some(sid);
                        // Prefill the input with the current title for
                        // in-place editing; the next submit is the title.
                        self.input.value.clear();
                        self.input.value.push_str(&title);
                        self.input.cursor = self.input.value.chars().count();
                        self.engine.add_system_message(format!(
                            "✏️ **Renaming “{title}”** — edit the title below and press `Enter` (⚠️ `Esc` cancels)."
                        ));
                    }
                    "__delete__" => {
                        self.open_picker(
                            PickerKind::SessionsDelete,
                            self.sessions_delete_options(&title),
                            0,
                        );
                    }
                    "__back__" => self.pending_submit = Some("/sessions".to_string()),
                    _ => {}
                }
            }
            PickerKind::SessionsDelete => {
                if id == "__confirm__" {
                    let Some((sid, _)) = self.sessions_manage_target.take() else {
                        return;
                    };
                    self.sessions_cache.retain(|s| s.id != sid);
                    self.pending_submit = Some(format!("/sessions delete {sid}"));
                } else {
                    // Any other choice backs out — keep the session.
                    self.sessions_manage_target = None;
                }
                self.dirty = true;
            }
            PickerKind::Review => match id.as_str() {
                "__changes__" => self.start_review(String::new()),
                "__staged__" => self.start_review("staged".into()),
                "__head__" => self.start_review("commit HEAD".into()),
                "__last3__" => self.start_review("last 3".into()),
                "__pickcommit__" => {
                    if self.review_commit_options().is_empty() {
                        self.engine
                            .add_system_message("⚠️ No commits found to review.");
                    } else {
                        self.open_picker(PickerKind::ReviewCommit, self.review_commit_options(), 0);
                    }
                }
                "__pickbranch__" => {
                    if self.review_branch_options().is_empty() {
                        self.engine.add_system_message("⚠️ No branches found.");
                    } else {
                        self.open_picker(PickerKind::ReviewBranch, self.review_branch_options(), 0);
                    }
                }
                _ => {}
            },
            PickerKind::ReviewCommit => {
                // The id is the verified 40-hex SHA from `git log`.
                self.start_review(format!("commit {id}"));
            }
            PickerKind::ReviewBranch => {
                self.start_review(format!("branch {id}"));
            }
            PickerKind::PlanApprove => match id.as_str() {
                "__execute__" => {
                    let engine = self.engine.clone();
                    tokio::spawn(async move { engine.execute_plan(None).await });
                }
                "__refine__" => {
                    // The plan stays pending — the user keeps chatting and
                    // can `/plan` a refined objective or `/go` later.
                    self.engine.add_system_message(
                        "✍️ Plan kept for refinement — continue the discussion (or run `/plan` again), then `/go` when ready.",
                    );
                }
                "__discard__" => {
                    self.engine.clear_pending_plan();
                    self.engine.add_system_message("🗑️ Plan discarded — nothing was executed.");
                }
                _ => {}
            },
        }
    }

    fn open_picker(&mut self, kind: PickerKind, options: Vec<PickerOption>, index: usize) {
        self.picker = Some((kind, OptionPicker::new(kind_title(kind), kind_icon(kind), options, index)));
    }

    fn model_options(&self) -> Vec<PickerOption> {
        MODEL_DETAILS
            .iter()
            .map(|d| PickerOption {
                id: d.id.as_str().to_string(),
                label: d.id.as_str().to_string(),
                description: Some(format!("{} — {}", d.name, d.description)),
                badge: d.badge.map(|b| b.to_string()),
                icon: None,
                is_current: d.id == *self.engine.model.read(),
            })
            .collect()
    }

    fn model_index(&self) -> usize {
        MODEL_DETAILS
            .iter()
            .position(|d| d.id == *self.engine.model.read())
            .unwrap_or(0)
    }

    fn mode_options(&self) -> Vec<PickerOption> {
        TaskMode::ALL
            .iter()
            .map(|m| {
                let cfg = get_mode_config(*m);
                PickerOption {
                    id: m.as_str().to_string(),
                    label: format!("{} ({})", cfg.name, m.as_str()),
                    icon: Some(cfg.icon.to_string()),
                    description: Some(cfg.description.to_string()),
                    badge: None,
                    is_current: *m == *self.engine.mode.read(),
                }
            })
            .collect()
    }

    fn mode_index(&self) -> usize {
        TaskMode::ALL
            .iter()
            .position(|m| *m == *self.engine.mode.read())
            .unwrap_or(0)
    }

    /// `/review` scope options (bare `/review`). Focus text belongs to the
    /// typed form (`/review <focus>`), the picker just picks the target.
    fn review_options(&self) -> Vec<PickerOption> {
        let mut options = vec![
            PickerOption {
                id: "__changes__".to_string(),
                label: "Uncommitted changes".to_string(),
                icon: Some("📝".to_string()),
                description: Some("Working tree: staged + unstaged + untracked".to_string()),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__staged__".to_string(),
                label: "Staged changes".to_string(),
                icon: Some("📦".to_string()),
                description: Some("Only what `git add` staged".to_string()),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__head__".to_string(),
                label: "Latest commit (HEAD)".to_string(),
                icon: Some("🔖".to_string()),
                description: Some("The most recent commit's diff".to_string()),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__last3__".to_string(),
                label: "Recent commits (last 3)".to_string(),
                icon: Some("🧵".to_string()),
                description: Some("Combined diff of HEAD~2..HEAD".to_string()),
                badge: None,
                is_current: false,
            },
        ];
        if !self.review_commits.is_empty() {
            options.push(PickerOption {
                id: "__pickcommit__".to_string(),
                label: format!("Pick a commit… ({} recent)", self.review_commits.len()),
                icon: Some("⏎".to_string()),
                description: Some("Choose any of the last 30 commits".to_string()),
                badge: None,
                is_current: false,
            });
        }
        if !self.review_branches.is_empty() {
            options.push(PickerOption {
                id: "__pickbranch__".to_string(),
                label: "Pick a base branch…".to_string(),
                icon: Some("⎇".to_string()),
                description: Some("Review HEAD against a branch diff".to_string()),
                badge: None,
                is_current: false,
            });
        }
        options
    }

    fn review_commit_options(&self) -> Vec<PickerOption> {
        self.review_commits
            .iter()
            .map(|c| PickerOption {
                id: c.hash.clone(),
                label: format!("{} {}", c.short, c.subject),
                icon: Some("🔖".to_string()),
                description: Some(format!("{} · {}", c.author, c.date)),
                badge: None,
                is_current: false,
            })
            .collect()
    }

    fn review_branch_options(&self) -> Vec<PickerOption> {
        let current = crate::services::git_review::get_current_branch(&self.cwd);
        self.review_branches
            .iter()
            .map(|b| PickerOption {
                id: b.clone(),
                label: b.clone(),
                icon: Some("⎇".to_string()),
                description: Some(format!("Diff HEAD against `{b}`")),
                badge: None,
                is_current: *b == current,
            })
            .collect()
    }

    /// Fire a review turn for an explicit target spec (`commit <hash>`,
    /// `branch <name>`, …) chosen through the pickers.
    fn start_review(&self, spec: String) {
        tokio::spawn(review_task(self.engine.clone(), self.cwd.clone(), spec));
    }
}

fn kind_title(kind: PickerKind) -> &'static str {
    match kind {
        PickerKind::Model => "Select Gemini Model",
        PickerKind::Mode => "Select Task Harness Mode",
        PickerKind::Command => "Select Slash Command",
        PickerKind::Sessions => "Select Stored Chat Session",
        PickerKind::SessionsManage => "Manage Stored Session",
        PickerKind::SessionsDelete => "Delete This Session Permanently?",
        PickerKind::Review => "Review What?",
        PickerKind::ReviewCommit => "Pick a Commit to Review",
        PickerKind::ReviewBranch => "Pick a Base Branch (review HEAD vs it)",
        PickerKind::PlanApprove => "Execute this plan?",
    }
}
fn kind_icon(kind: PickerKind) -> &'static str {
    match kind {
        PickerKind::Model => "⚙️",
        PickerKind::Mode => "⚡",
        PickerKind::Command => "⚡",
        PickerKind::Sessions => "💬",
        PickerKind::SessionsManage => "🔧",
        PickerKind::SessionsDelete => "🗑️",
        PickerKind::Review => "🔍",
        PickerKind::ReviewCommit => "🔖",
        PickerKind::ReviewBranch => "⎇",
        PickerKind::PlanApprove => "🧭",
    }
}

// ─────────────────────────────────────────────
// Submission routing (handleSubmit ladder)
// ─────────────────────────────────────────────

impl App {
    async fn handle_submit(&mut self, value: String) {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        // `!` shell passthrough: run the command directly (no model turn);
        // the result is committed to history so the model sees it next turn.
        if let Some(rest) = trimmed.strip_prefix('!') {
            let command = rest.trim().to_string();
            if command.is_empty() {
                self.engine
                    .add_system_message("Usage: `!<command>` — run a shell command directly (e.g. `!cargo test`).");
                self.dirty = true;
                return;
            }
            self.passthrough = Some((command.clone(), Instant::now()));
            tokio::spawn(shell_passthrough(self.engine.clone(), self.cwd.clone(), command));
            self.dirty = true;
            return;
        }
        if trimmed.starts_with('/') {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            let cmd = parts.first().copied().unwrap_or("").to_lowercase();
            let arg = parts[1..].join(" ").trim().to_string();
            self.slash(&cmd, arg).await;
            return;
        }
        // Run the model turn on its own task: awaiting it here would block
        // the event loop, so StreamDelta / Thinking(false) events (fired on
        // the FIRST streamed chunk) would only be processed after the whole
        // answer finished — freezing the thinking timer and deferring the
        // render until the full reply was ready.
        let engine = self.engine.clone();
        let cwd = self.cwd.clone();
        tokio::spawn(process_and_send_prompt(engine, cwd, trimmed));
        self.dirty = true;
    }

    async fn slash(&mut self, cmd: &str, arg: String) {
        match cmd {
            "/new" => {
                self.engine.start_new_session();
                self.reset_transcript();
                self.engine.add_system_message("✨ Started a **new chat session**.");
            }
            "/exit" | "/quit" | "/q" => self.quit = true,
            "/clear" | "/cls" => self.clear_screen(),

            "/model" => {
                if arg.is_empty() {
                    self.open_picker(PickerKind::Model, self.model_options(), self.model_index());
                } else {
                    match crate::utils::context_bridge::resolve_model_and_prompt(&arg) {
                        None => self.engine.add_system_message(format!(
                            "Unknown model: `{arg}`. Allowed models: {}. Run `/model` to choose interactively.",
                            MODEL_DETAILS
                                .iter()
                                .map(|d| format!("`{}`", d.id.as_str()))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                        Some((id, prompt)) => {
                            let prev = *self.engine.model.read();
                            let name = get_model_detail(id).name.to_string();
                            self.engine.switch_model(id);
                            self.engine.add_system_message(format!(
                                "Switched model to **{name}** (`{}`)",
                                id.as_str()
                            ));
                            if let Some(p) = prompt {
                                tokio::spawn(with_prompt_bridge(
                                    self.engine.clone(),
                                    self.cwd.clone(),
                                    p,
                                    SendMessageOptions {
                                        model_id: Some(id),
                                        from_model: Some(prev),
                                        to_model: Some(id),
                                        force_context_bridge: true,
                                        ..Default::default()
                                    },
                                ));
                            }
                        }
                    }
                }
            }

            "/mode" => {
                if arg.is_empty() {
                    self.open_picker(PickerKind::Mode, self.mode_options(), self.mode_index());
                } else {
                    match crate::utils::context_bridge::resolve_mode_and_prompt(&arg) {
                        None => {
                            let names = TaskMode::ALL
                                .iter()
                                .map(|m| {
                                    format!("`{}` ({})", m.as_str(), get_mode_config(*m).name)
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            self.engine.add_system_message(format!(
                                "Unknown mode: `{arg}`. Available: {names}. Run `/mode` to choose interactively."
                            ));
                        }
                        Some((mode, prompt)) => {
                            let prev = *self.engine.mode.read();
                            let cfg = get_mode_config(mode);
                            self.engine.switch_mode(mode);
                            self.engine.add_system_message(format!(
                                "Switched to **{} {}** mode — {}",
                                cfg.icon, cfg.name, cfg.description
                            ));
                            if let Some(p) = prompt {
                                tokio::spawn(with_prompt_bridge(
                                    self.engine.clone(),
                                    self.cwd.clone(),
                                    p,
                                    SendMessageOptions {
                                        mode: Some(mode),
                                        from_mode: Some(prev),
                                        to_mode: Some(mode),
                                        force_context_bridge: true,
                                        ..Default::default()
                                    },
                                ));
                            }
                        }
                    }
                }
            }

            "/help" | "/h" | "/?" => {
                // `/help <command>` → focused card for one command
                // (syntax, aliases, description, live readiness).
                if arg.is_empty() {
                    self.show_help();
                } else {
                    self.command_help_card(&arg);
                }
            }

            "/" | "/commands" => {
                self.open_picker(PickerKind::Command, get_picker_commands_detailed(), 0);
            }

            "/review" => {
                if arg.is_empty() {
                    // Interactive scope picker; the commit/branch sub-lists
                    // are prefetched now so choosing "Pick a commit…"
                    // opens instantly (two fast git calls, blocking pool).
                    let cwd = self.cwd.clone();
                    let (commits, branches) =
                        tokio::task::spawn_blocking(move || {
                            (
                                recent_commits(&cwd, 30).unwrap_or_default(),
                                list_branches(&cwd),
                            )
                        })
                        .await
                        .unwrap_or_default();
                    self.review_commits = commits;
                    self.review_branches = branches;
                    self.open_picker(PickerKind::Review, self.review_options(), 0);
                } else {
                    tokio::spawn(review_task(self.engine.clone(), self.cwd.clone(), arg));
                }
            }

            "/compact" => {
                let engine = self.engine.clone();
                tokio::spawn(async move {
                    // compact_history commits its own user-facing notices
                    // (nothing to compact / failure reasons included).
                    if let Err(e) = engine.compact_history().await {
                        engine.add_system_message(format!("⚠️ **Compaction failed:** {e:#}"));
                    }
                });
            }

            "/init" => {
                let Some(_api_key) = get_api_key() else {
                    self.engine.add_system_message(
                        "⚠️ **GEMINI_API_KEY not set.** Configure it in your `.env` to run `/init`.",
                    );
                    self.dirty = true;
                    return;
                };
                let prompt = project_context::init_prompt(&self.cwd);
                self.engine.add_system_message(format!(
                    "🌱 **Initializing project memory** — analyzing the repository and writing `{}`…",
                    project_context::CONTEXT_FILE_NAME
                ));
                // Display content stays short (`/init`); the analysis
                // instructions ride on `prompt_for_model`.
                let engine = self.engine.clone();
                tokio::spawn(async move {
                    engine
                        .send_message(
                            "/init".to_string(),
                            SendMessageOptions {
                                prompt_for_model: Some(prompt),
                                ..Default::default()
                            },
                        )
                        .await;
                });
            }

            "/memory" => {
                let ctx = project_context::load(&self.cwd);
                self.engine
                    .add_system_message(project_context::memory_report(ctx.as_deref()));
            }

            "/undo" => {
                self.undo_command(arg);
            }

            "/goal" => {
                self.start_goal(arg);
            }

            "/redo" => {
                let engine = self.engine.clone();
                tokio::spawn(redo_task(engine, arg));
            }

            "/plan" => {
                if arg.is_empty() {
                    // Status report: current pending plan or usage hint.
                    match self.engine.pending_plan() {
                        Some(plan) => self.engine.add_system_message(format!(
                            "🧭 **Pending plan** for “{}” — run `/go` to execute it task-by-task, or `/plan <objective>` to research a new one.",
                            plan.objective
                        )),
                        None => self.engine.add_system_message(
                            "Usage: `/plan <objective>` — research the codebase read-only and propose an implementation plan, then approve it and `/go`.",
                        ),
                    }
                } else if self.engine.plan_running() {
                    self.engine.add_system_message(
                        "⚠️ A plan is currently executing — press `Esc` to stop it before planning another.",
                    );
                } else {
                    let objective = arg.clone();
                    let prompt = crate::chat::build_plan_prompt(&arg);
                    self.engine.add_system_message(format!(
                        "🧭 **Planning mode** — researching the codebase for “{objective}” (read-only; nothing changes)."
                    ));
                    let engine = self.engine.clone();
                    tokio::spawn(async move {
                        engine
                            .send_message(
                                format!("🧭 /plan: {objective}"),
                                SendMessageOptions {
                                    prompt_for_model: Some(prompt),
                                    plan_objective: Some(objective),
                                    ..Default::default()
                                },
                            )
                            .await;
                    });
                }
            }

            "/go" | "/implement" => {
                let engine = self.engine.clone();
                let focus = if arg.is_empty() { None } else { Some(arg) };
                tokio::spawn(async move { engine.execute_plan(focus).await });
            }

            "/todo" => {
                if arg.trim().eq_ignore_ascii_case("clear") {
                    self.engine.clear_todo_state();
                    self.todos.clear();
                    self.engine
                        .add_system_message("🧹 Todo list cleared.");
                } else {
                    let todos = self.engine.todos();
                    if todos.is_empty() {
                        self.engine.add_system_message(
                            "📋 No todo list yet — the model maintains one via `todo_write` during multi-step work, or `/plan` + `/go` for planned execution.",
                        );
                    } else {
                        let (done, total) = crate::services::todo::done_ratio(&todos);
                        let mut body = format!("### 📋 Todo list — {done}/{total} done\n");
                        for t in &todos {
                            use std::fmt::Write as _;
                            let _ = writeln!(
                                body,
                                "- {} {} — _{}_",
                                match t.status {
                                    crate::types::TodoStatus::Completed => "✅",
                                    crate::types::TodoStatus::InProgress => "🔄",
                                    crate::types::TodoStatus::Pending => "⬜",
                                },
                                t.content,
                                t.active_form
                            );
                        }
                        body.push_str("\n`/todo clear` resets the list.");
                        self.engine.add_system_message(body);
                    }
                }
            }

            "/doctor" | "/diag" => self.command_doctor(),

            "/sessions" | "/session" => {
                self.sessions_subcommand(arg).await;
            }

            _ => {
                self.engine.add_system_message(format!(
                    "Unknown command: `{cmd}`. Type `/help` for available commands or `/model` to select a model."
                ));
            }
        }
        self.dirty = true;
    }

    /// Options for the second-stage `/sessions` manage picker.
    fn sessions_manage_options(&self, title: &str) -> Vec<PickerOption> {
        vec![
            PickerOption {
                id: "__load__".to_string(),
                label: "📥 Load This Session".to_string(),
                icon: Some("📂".to_string()),
                description: Some("Restore its transcript as the active chat".to_string()),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__rename__".to_string(),
                label: "✏️ Rename This Session".to_string(),
                icon: Some("✏️".to_string()),
                description: Some(format!("Currently titled “{title}” — then type a new one")),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__delete__".to_string(),
                label: "🗑️ Delete This Session".to_string(),
                icon: Some("🗑️".to_string()),
                description: Some("Permanently removes it from MongoDB (asks to confirm)".to_string()),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__back__".to_string(),
                label: "↩ Back to the Session List".to_string(),
                icon: Some("↩".to_string()),
                description: Some("Return to the `/sessions` picker".to_string()),
                badge: None,
                is_current: false,
            },
        ]
    }

    /// Confirmation rows for the destructive delete step.
    fn sessions_delete_options(&self, title: &str) -> Vec<PickerOption> {
        vec![
            PickerOption {
                id: "__confirm__".to_string(),
                label: "🗑️ Delete Permanently".to_string(),
                icon: Some("🗑️".to_string()),
                description: Some(format!(
                    "Removes “{title}” from MongoDB — cannot be undone"
                )),
                badge: None,
                is_current: false,
            },
            PickerOption {
                id: "__cancel__".to_string(),
                label: "↩ Keep This Session".to_string(),
                icon: Some("↩".to_string()),
                description: Some("Back out — the session is untouched".to_string()),
                badge: None,
                is_current: false,
            },
        ]
    }

    /// Complete the rename flow: the current session's title is adopted
    /// synchronously (the next turn's save persists it); Mongo receives the
    /// rename on the background task chain.
    fn finish_rename(&mut self, id: String, title: String) {
        self.dirty = true;
        if title.is_empty() {
            self.engine.add_system_message("✏️ Rename cancelled — empty title.");
            return;
        }
        let is_current = id == self.engine.session_id.read().clone();
        if is_current {
            self.engine.set_session_title(title.clone());
            self.sessions_cache.retain(|s| s.id != id);
        }
        let engine = self.engine.clone();
        let store = self.engine.store.clone();
        let notice_title = title.clone();
        tokio::spawn(async move {
            let ok = store.rename_session(&id, &notice_title).await.unwrap_or(false);
            match (ok, is_current) {
                (true, _) => engine
                    .add_system_message(format!("✏️ Session renamed to **{notice_title}**.")),
                (false, true) => engine.add_system_message(format!(
                    "✅ Title set to **{notice_title}** locally — MongoDB is offline; it persists with the next turn."
                )),
                (false, false) => engine.add_system_message(format!(
                    "⚠️ Renaming failed — no session `{id}` in MongoDB."
                )),
            }
        });
    }

    // `/sessions` subcommand ladder (verbatim TS texts).
    async fn sessions_subcommand(&mut self, arg: String) {
        let sub = arg
            .to_lowercase()
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string();
        let sub_arg = arg[sub.len().min(arg.len())..].trim().to_string();
        match sub.as_str() {
            "new" => {
                self.cancel_rename_flow();
                self.engine.start_new_session();
                self.engine.add_system_message("✨ Started a **new session**.");
            }
            "clear" | "clean" => {
                self.cancel_rename_flow();
                let cleared = self.engine.store.clear_all_sessions().await.unwrap_or(0);
                self.engine.start_new_session();
                self.engine
                    .add_system_message(format!("🧹 Cleared **{cleared}** session(s) from MongoDB."));
            }
            "delete" | "rm" => {
                if sub_arg.is_empty() {
                    self.engine.add_system_message("Usage: `/sessions delete <session-id>`");
                    return;
                }
                let is_current = sub_arg == self.engine.session_id.read().clone();
                let deleted = self.engine.store.delete_session(&sub_arg).await.unwrap_or(false);
                if deleted {
                    self.sessions_cache.retain(|s| s.id != sub_arg);
                    if is_current {
                        // The engine would re-upsert the deleted document on
                        // the next save — start a truly fresh session.
                        self.engine.start_new_session();
                        self.reset_transcript();
                        self.engine
                            .add_system_message(format!("🗑️ Deleted session `{sub_arg}` — started a fresh session."));
                    } else {
                        self.engine
                            .add_system_message(format!("🗑️ Deleted session `{sub_arg}`."));
                    }
                } else {
                    self.engine
                        .add_system_message(format!("Session `{sub_arg}` not found in MongoDB."));
                }
            }
            "rename" => {
                if sub_arg.is_empty() {
                    self.engine
                        .add_system_message("Usage: `/sessions rename <new title>` — renames the current session.");
                    return;
                }
                let id = self.engine.session_id.read().clone();
                self.finish_rename(id, sub_arg);
            }
            "load" => {
                if sub_arg.is_empty() {
                    self.engine.add_system_message("Usage: `/sessions load <session-id>`");
                    return;
                }
                match self.engine.store.load_session(&sub_arg).await {
                    Ok(Some(stored)) => {
                        let title = stored.title.clone();
                        let count = stored.messages.len();
                        let items = self.engine.load_stored_session(&stored);
                        // Static remount replaces the printed block.
                        self.cancel_rename_flow();
                        self.transcript.clear();
                        self.printed = 0;
                        self.transcript.extend(items);
                        self.engine.add_system_message(format!(
                            "Resumed session: **{title}** ({count} messages loaded)"
                        ));
                    }
                    Ok(None) => self.engine.add_system_message(format!(
                        "Could not find session `{sub_arg}` in MongoDB."
                    )),
                    Err(err) => self.engine
                        .add_system_message(format!("⚠️ Failed to load session: {err}")),
                }
            }
            "list" => {
                let list = self.engine.store.list_sessions(15).await.unwrap_or_default();
                if list.is_empty() {
                    self.engine
                        .add_system_message("No previous sessions found in MongoDB.");
                    return;
                }
                let mut body = String::from("### 🗂️ Stored Chat Sessions in MongoDB\n");
                for (i, s) in list.iter().enumerate() {
                    use std::fmt::Write as _;
                    let date = s
                        .updated_at
                        .with_timezone(&chrono::Local)
                        .format("%b %e, %l:%M %p");
                    let _ = write!(
                        body,
                        "- **#{}** `{}` — **{}** ({} msgs · {})\n",
                        i + 1,
                        &s.id[..s.id.len().min(8)],
                        s.title,
                        s.message_count,
                        date
                    );
                }
                body.push_str(
                    "\nRun `/sessions` to select interactively, or `/sessions load <id>`.",
                );
                self.engine.add_system_message(body);
            }
            _ => {
                // Interactive picker: fetch a deep list (picker pages it at
                // 10 entries per page with Previous/Next rows).
                match self.engine.store.list_sessions(100).await {
                    Ok(list) => {
                        // Cache for the manage flow (ids → titles).
                        self.sessions_cache = list.clone();
                        let mut options = vec![PickerOption {
                            id: "__new__".to_string(),
                            label: "+ Start New Chat Session".to_string(),
                            icon: Some("✨".to_string()),
                            description: Some("Start a fresh conversation and reset screen".to_string()),
                            badge: None,
                            is_current: false,
                        }];
                        let current = self.engine.session_id.read().clone();
                        for s in list {
                            let date = s
                                .updated_at
                                .with_timezone(&chrono::Local)
                                .format("%b %e, %l:%M %p");
                            let icon = if s.id == current { "🟢" } else { "💬" };
                            options.push(PickerOption {
                                id: s.id.clone(),
                                label: if s.title.is_empty() {
                                    "Untitled Session".to_string()
                                } else {
                                    s.title.clone()
                                },
                                icon: Some(icon.to_string()),
                                badge: Some(format!("{} · {}", s.model.as_str(), s.mode.as_str())),
                                description: Some(format!("{} messages · {}", s.message_count, date)),
                                is_current: s.id == current,
                            });
                        }
                        self.open_picker(PickerKind::Sessions, options, 0);
                    }
                    Err(err) => {
                        self.engine
                            .add_system_message(format!("⚠️ Could not connect to MongoDB: {err}"));
                    }
                }
            }
        }
        self.dirty = true;
    }

    /// `/undo [list]` — restore the most recent checkpointed file (or list
    /// the session's checkpoint stack).
    fn undo_command(&mut self, arg: String) {
        let session = self.engine.session_id.read().clone();
        if arg == "list" || arg == "-l" {
            let list = checkpoints::list(&session);
            if list.is_empty() {
                self.engine.add_system_message(
                    "No checkpoints yet. Nexus snapshots every file before `write_file` / `edit_file` touches it — run `/undo` to restore the latest.",
                );
                self.dirty = true;
                return;
            }
            let mut body = String::from("### ↩️ Checkpoints (newest first)\n");
            for cp in list.iter().take(15) {
                use std::fmt::Write as _;
                let time = cp.at.with_timezone(&chrono::Local).format("%b %e %l:%M:%S");
                let _ = writeln!(
                    body,
                    "- `{}` — by **{}** at {} ({} B)",
                    cp.original, cp.tool, time, cp.bytes
                );
            }
            body.push_str("\nRun `/undo` to restore the most recent entry.");
            self.engine.add_system_message(body);
            self.dirty = true;
            return;
        }
        let engine = self.engine.clone();
        let cwd = self.cwd.clone();
        tokio::spawn(async move {
            let sess = session.clone();
            let popped = tokio::task::spawn_blocking(move || checkpoints::pop_latest(&sess))
                .await
                .unwrap_or(None);
            match popped {
                None => engine.add_system_message(
                    "Nothing to undo — no checkpoints in this session yet. Checkpoints are captured before every `write_file` / `edit_file` call.",
                ),
                Some(cp) => {
                    let result =
                        tokio::task::spawn_blocking(move || checkpoints::restore(&cp, &session))
                            .await
                            .unwrap_or_else(|e| Err(format!("undo task failed: {e}")));
                    match result {
                        Ok(msg) => {
                            engine.add_system_message(msg);
                            // Restored content may add/remove files — the
                            // @-autocomplete index must not serve stale paths.
                            crate::utils::file_attachments::invalidate_workspace_index(&cwd);
                        }
                        Err(e) => {
                            engine.add_system_message(format!("⚠️ **Undo failed:** {e}"))
                        }
                    }
                }
            }
        });
        self.dirty = true;
    }

    fn start_goal(&mut self, arg: String) {
        let Some(api_key) = get_api_key() else {
            self.engine.add_system_message(
                "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to run autonomous goals.",
            );
            return;
        };
        if arg.is_empty() {
            self.engine.add_system_message(
                "### 🎯 Autonomous Goal Engine\n\
                 Runs a long-running, multi-step autonomous task to achieve what you specify.\n\n\
                 **Usage:**\n\
                 - `/goal <objective>` — Start executing an autonomous goal\n\n\
                 **Examples:**\n\
                 - `/goal Add unit tests for git-review and session-store`\n\
                 - `/goal Fix all typescript errors across the project`\n\
                 - `/goal Refactor database queries to add retry handling`\n\n\
                 Nexus will plan milestones, make file modifications, execute commands, run tests, and verify results automatically!",
            );
            return;
        }
        if let Some(old) = &self.goal_cancel {
            old.cancel();
        }
        let cancel = CancellationToken::new();
        self.goal_cancel = Some(cancel.clone());

        self.engine.add_system_message(format!(
            "🎯 **Starting Autonomous Goal:** \"{arg}\"\n_Press `Esc` at any time to cancel._"
        ));

        let engine = self.engine.clone();
        let events_for_cb = engine.events.clone();
        let model = *engine.model.read();
        let mode = *engine.mode.read();
        tokio::spawn(async move {
            let client = GeminiClient::new(api_key);
            let callbacks = GoalRunnerCallbacks {
                on_state_change: Some(Box::new(move |state: GoalState| {
                    let _ = events_for_cb.send(ChatEvent::GoalUpdated(Box::new(state)));
                })),
                on_tool_call_start: None,
                on_tool_call_done: None,
                on_log: None,
                on_chunk: None,
            };
            let final_state = run_goal_engine(RunGoalOptions {
                objective: arg.clone(),
                client,
                model_id: model,
                mode,
                max_iterations: 15,
                cancel: cancel.clone(),
                callbacks,
            })
            .await;
            match final_state.status {
                GoalStatus::Completed => engine.add_system_message(format!(
                    "### 🎉 Goal Completed!\n**Objective:** {}\n**Iterations:** {}/{}\n\n#### Summary of Accomplishments:\n{}",
                    final_state.objective,
                    final_state.iteration,
                    final_state.max_iterations,
                    final_state
                        .final_summary
                        .unwrap_or_else(|| "Goal tasks were executed and verified successfully.".into())
                )),
                GoalStatus::Aborted => engine
                    .add_system_message("🛑 **Goal Cancelled:** Goal execution was aborted by user."),
                _ => engine.add_system_message(format!(
                    "⚠️ **Goal Finished with Status:** {:?}\n{}",
                    final_state.status,
                    final_state
                        .final_summary
                        .unwrap_or_else(|| "Some steps may require manual review.".into())
                )),
            }
        });
    }
}

// ─────────────────────────────────────────────
// Long-running spawns (engine-only side effects)
// ─────────────────────────────────────────────

/// `!` shell passthrough: run the raw command through the executor's
/// process runner (same safety rails as `run_command` — timeout, output
/// caps, sanitization), then commit the result so the model sees it.
async fn shell_passthrough(engine: Arc<ChatEngine>, cwd: PathBuf, command: String) {
    let started = std::time::Instant::now();
    let opts = crate::tools::executor::ProcessOpts {
        cwd: Some(cwd),
        timeout_ms: 120_000,
        ..Default::default()
    };
    let run = crate::tools::executor::run_process(&["bash", "-c", command.as_str()], &opts).await;
    let report = match run {
        Ok(r) => Some(ShellRunReport {
            command,
            stdout: r.stdout,
            stderr: r.stderr,
            exit_code: r.exit_code,
            timed_out: r.timed_out,
            duration_ms: started.elapsed().as_millis() as u64,
        }),
        Err(e) => {
            engine.add_system_message(format!("⚠️ Shell command failed to start: {e:#}"));
            None
        }
    };
    if let Some(report) = report {
        engine.commit_shell_command(&report);
    }
    let _ = engine.events.send(ChatEvent::PassthroughDone);
}

/// `processAndSendPrompt` port (attachments + permission flow).
async fn process_and_send_prompt(engine: Arc<ChatEngine>, cwd: PathBuf, text: String) {
    let processed = crate::utils::file_attachments::parse_attachments_from_prompt(&text, &cwd).await;
    if !processed.errors.is_empty() {
        for err in &processed.errors {
            engine.add_system_message(format!("⚠️ **Attachment Error:** {err}"));
        }
        // All files failed and the user wrote nothing else → halt.
        let remaining = crate::utils::file_attachments::strip_attachment_refs(&text);
        if processed.attachments.is_empty() && remaining.is_empty() {
            return;
        }
    }
    // Context-window budget for the attachment bundle: the COMBINED size of
    // every `@` file must fit `min(200k tokens, remaining window)` — a 1M
    // model window never gets silently overfilled by fat attachments.
    let bundle = ChatEngine::attachment_bundle_tokens(&processed);
    if let Err(notice) =
        ChatEngine::check_attachment_budget(engine.remaining_context_tokens(), bundle)
    {
        engine.add_system_message(notice);
        return;
    }
    let options = SendMessageOptions {
        prompt_for_model: processed.prompt_for_model.clone(),
        attachments: processed.attachments,
        ..Default::default()
    };
    engine.send_message(processed.clean_text, options).await;
}

/// `/model`/`/mode` with an inline prompt (context bridging + overrides).
async fn with_prompt_bridge(engine: Arc<ChatEngine>, cwd: PathBuf, prompt: String, mut options: SendMessageOptions) {
    let processed =
        crate::utils::file_attachments::parse_attachments_from_prompt(&prompt, &cwd).await;
    if !processed.errors.is_empty() {
        for err in &processed.errors {
            engine.add_system_message(format!("⚠️ **Attachment Error:** {err}"));
        }
        let remaining = crate::utils::file_attachments::strip_attachment_refs(&prompt);
        if processed.attachments.is_empty() && remaining.is_empty() {
            return;
        }
    }
    // Combined-attachment context budget (same rule as plain submits).
    let bundle = ChatEngine::attachment_bundle_tokens(&processed);
    if let Err(notice) =
        ChatEngine::check_attachment_budget(engine.remaining_context_tokens(), bundle)
    {
        engine.add_system_message(notice);
        return;
    }
    options.prompt_for_model = options
        .prompt_for_model
        .or_else(|| processed.prompt_for_model.clone());
    options.attachments = processed.attachments;
    engine.send_message(processed.clean_text, options).await;
}

/// `/redo [what was wrong]` — re-solve the most recent prompt from scratch:
/// the previous answer is branded flawed, the user's feedback (if any) rides
/// along, and the sticky self-review depth applies as usual.
async fn redo_task(engine: Arc<ChatEngine>, focus: String) {
    if get_api_key().is_none() {
        engine.add_system_message(
            "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to re-solve answers.",
        );
        return;
    }
    let raw = engine.snapshot_history();
    let Some((request, answer)) = crate::chat::last_exchange(&raw) else {
        engine.add_system_message(
            "Nothing to re-solve yet — `/redo` needs at least one answered prompt in this conversation.",
        );
        return;
    };
    let display = if focus.is_empty() {
        "🔁 /redo".to_string()
    } else {
        format!("🔁 /redo · {focus}")
    };
    engine.add_system_message(format!(
        "🔁 **Re-solving**{} — the next answer re-examines the task and produces a corrected, complete solution.",
        if focus.is_empty() { String::new() } else { format!(" · 🎯 {focus}") }
    ));
    let prompt = crate::chat::build_redo_prompt(&request, &answer, &focus);
    engine
        .send_message(
            display,
            SendMessageOptions { prompt_for_model: Some(prompt), ..Default::default() },
        )
        .await;
}

/// `/review <arg>` (App.handleReviewCommand port + focus extension).
/// `arg` splits into a target spec (`staged`, `commit <ref>`, `last <n>`,
/// `branch <name>`, a raw ref) and an optional free-text focus hint that the
/// model must prioritize: `/review last 3 watch the migration edge cases`.
async fn review_task(engine: Arc<ChatEngine>, cwd: PathBuf, arg: String) {
    if get_api_key().is_none() {
        engine.add_system_message(
            "⚠️ **GEMINI_API_KEY not set.** Please configure it in your `.env` to run code reviews.",
        );
        return;
    }
    let (target, focus) = split_review_args(&arg);
    let data = {
        let cwd = cwd.clone();
        tokio::task::spawn_blocking(move || gather_git_review_data(&target, &cwd))
            .await
            .unwrap_or_else(|e| {
                crate::types::GitReviewData {
                    is_repo: false,
                    branch: String::new(),
                    target_description: String::new(),
                    files_changed: Vec::new(),
                    stat_summary: String::new(),
                    diff: String::new(),
                    commit_message: None,
                    commit_author: None,
                    commit_date: None,
                    has_changes: false,
                    error: Some(format!("review task failed: {e}")),
                }
            })
    };
    if !data.is_repo {
        engine.add_system_message(format!(
            "⚠️ **Git Review Error:** {}",
            data.error.clone().unwrap_or_else(|| "Not a git repository.".into())
        ));
        return;
    }
    if !data.has_changes {
        engine.add_system_message(format!(
            "ℹ️ **Git Review:** {} — no changes found to review.\n\
             - Run `/review commit HEAD` to review the last commit\n\
             - Run `/review last 3` to review recent commits\n\
             - Run `/review branch main` to review against main",
            data.target_description
        ));
        return;
    }
    let review_prompt = build_review_prompt_with_focus(&data, focus.as_deref());
    let focus_note = focus.map(|f| format!(" · 🎯 {f}")).unwrap_or_default();
    let user_summary = format!(
        "🔍 /review {} — {}{}",
        if arg.is_empty() { "changes".to_string() } else { arg.clone() },
        data.target_description,
        focus_note
    );
    let options = SendMessageOptions {
        prompt_for_model: Some(review_prompt),
        ..Default::default()
    };
    engine.send_message(user_summary, options).await;
}

impl App {
    fn on_chat_event(&mut self, ev: ChatEvent) {
        match ev {
            ChatEvent::HistoryCommitted(item) => {
                if let HistoryItem::Message(m) = &item {
                    if m.role == Role::Assistant {
                        self.stream = None;
                        self.thought = None;
                    }
                }
                self.transcript.push(item);
                self.dirty = true;
            }
            ChatEvent::StreamDelta(delta) => {
                let msg = self.stream.get_or_insert_with(|| {
                    let mut m = crate::types::Message::new(Role::Assistant, String::new());
                    m.is_streaming = true;
                    m
                });
                msg.content.push_str(&delta);
                self.dirty = true;
            }
            ChatEvent::ThoughtDelta(delta) => {
                let t = self.thought.get_or_insert_with(String::new);
                t.push_str(&delta);
                // Bounded tail window: reasoning summaries can be far longer
                // than the 5 preview rows — keep just the last slice (the
                // UI renders the tail) so unbounded turns can't grow the
                // buffer nor re-wrap megabytes every repaint. Trimmed at
                // whole deltas (deferred past 2×tail) to amortize the
                // memmove away from per-delta hot path.
                const THOUGHT_TAIL_CHARS: usize = 4_096;
                if t.len() > THOUGHT_TAIL_CHARS * 2 {
                    let mut start = t.len() - THOUGHT_TAIL_CHARS;
                    while !t.is_char_boundary(start) {
                        start += 1;
                    }
                    t.replace_range(..start, "");
                }
                self.dirty = true;
            }
            ChatEvent::Thinking(active) => {
                if active {
                    self.thinking_started = Instant::now();
                    self.thought = None; // fresh turn → fresh thinking preview
                    // Fresh turn → fresh stream-parse cache (the stream
                    // buffer never spans turn boundaries).
                    crate::ui::streaming::clear_stream_parse_cache();
                }
                self.thinking = active;
                self.dirty = true;
            }
            ChatEvent::ToolCallsUpdated(calls) => {
                self.tool_calls = calls;
                self.dirty = true;
            }
            ChatEvent::TokensUpdated(t) => {
                self.tokens = t;
                self.dirty = true;
            }
            ChatEvent::PermissionRequested(req) => {
                self.permission = Some((PermissionPrompt { request: *req }, 0));
                self.dirty = true;
            }
            ChatEvent::GoalUpdated(goal) => {
                let terminal = matches!(
                    goal.status,
                    GoalStatus::Completed | GoalStatus::Failed | GoalStatus::Aborted
                );
                if terminal {
                    self.goal = None;
                    self.goal_cancel = None;
                } else {
                    self.goal = Some(*goal);
                }
                self.dirty = true;
            }
            ChatEvent::TodoUpdated(todos) => {
                self.todos = (*todos).clone();
                self.dirty = true;
            }
            ChatEvent::QuestionAsked(req) => {
                self.questions = Some(QuestionUi::new(*req));
                self.dirty = true;
            }
            ChatEvent::PlanReady(plan) => {
                // Approval picker opens while idle (fired after TurnFinished).
                // The plan text itself is already committed in the transcript
                // as the planning turn's answer — announce + offer execution.
                let objective = plan.objective.clone();
                let options = vec![
                    PickerOption {
                        id: "__execute__".into(),
                        label: "🚀 Execute with /go".into(),
                        description: Some("Convert the plan into the todo list and run each task as its own focused round".into()),
                        badge: None,
                        icon: None,
                        is_current: true,
                    },
                    PickerOption {
                        id: "__refine__".into(),
                        label: "✍️ Refine first".into(),
                        description: Some("Keep the plan; ask follow-up changes in chat and `/plan` again when ready".into()),
                        badge: None,
                        icon: None,
                        is_current: false,
                    },
                    PickerOption {
                        id: "__discard__".into(),
                        label: "🗑️ Discard".into(),
                        description: Some("Drop the plan without executing".into()),
                        badge: None,
                        icon: None,
                        is_current: false,
                    },
                ];
                self.engine.add_system_message(format!(
                    "🧭 **Plan ready:** {objective}\n\nRun `/go` to execute it task-by-task, or choose below."
                ));
                self.open_picker(PickerKind::PlanApprove, options, 0);
                self.dirty = true;
            }
            ChatEvent::TurnFinished => {
                self.thinking = false;
                self.stream = None;
                self.thought = None;
                self.tool_calls = Arc::new(Vec::new());
                self.dirty = true;
            }
            ChatEvent::PassthroughDone => {
                self.passthrough = None;
                self.dirty = true;
            }
            ChatEvent::SessionReset => {
                // Engine-driven fresh-session roll (auto-compaction at the
                // 85% line): re-mount a clean `<Static>` exactly like
                // `/new`. The carried todo list arrives in the follow-up
                // `TodoUpdated`, the fresh-session notice in a follow-up
                // `HistoryCommitted`.
                self.reset_transcript();
            }
        }
    }
}

// ─────────────────────────────────────────────
// Entry point called by main() — wires the engine to this app.
// ─────────────────────────────────────────────

/// Spawn the engine loop owner? No: `ChatEngine` is driven by callers via
/// `send_message`; here we simply run the app against the given engine.
pub async fn run_app(engine: Arc<ChatEngine>, cwd: PathBuf, rx: mpsc::UnboundedReceiver<ChatEvent>) -> anyhow::Result<()> {
    App::new(engine, rx, cwd).run().await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// App for command-discovery tests: no TUI touched, cwd passed in.
    /// (App owns the receiver; the test inspects committed messages through
    /// the engine's history snapshot instead.)
    pub(super) fn discovery_app(cwd: PathBuf) -> App {
        let (tx, _rx) = mpsc::unbounded_channel();
        let engine = Arc::new(ChatEngine::new(tx));
        App::new(engine, _rx, cwd)
    }

    fn last_committed_system(app: &App) -> String {
        let history = app.engine.snapshot_history();
        history
            .iter()
            .rev()
            .find(|m| m.role == Role::System)
            .map(|m| m.content.clone())
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn doctor_reports_catalog_and_environment_sections() {
        let app = discovery_app(PathBuf::from("."));
        app.command_doctor();
        let body = last_committed_system(&app);
        // Stable substrings regardless of ambient env (key/mongo may or may
        // not be set on the machine running tests).
        assert!(body.contains("🩺 Doctor — 19 slash commands registered, all wired"), "{body}");
        assert!(body.contains("`/commands` for the picker with descriptions"), "{body}");
        assert!(body.contains("`/help <command>`"), "{body}");
        assert!(body.contains("MONGODB"), "{body}");
        assert!(body.contains("Project memory"), "{body}");
        assert!(body.contains("**✅ Always ready:**"), "{body}");
        assert!(body.contains("`/doctor`"), "{body}");
        // The limited section only appears when something is blocked.
        if !body.contains("**⚠️ Limited here:**") {
            assert!(body.contains("✅ **GEMINI_API_KEY set**"), "{body}");
        }
    }

    #[test]
    fn session_reset_event_remounts_transcript_and_recarries_todos() {
        let mut app = discovery_app(PathBuf::from("."));
        app.push_welcome();
        // Pre-roll transcript (welcome + a committed notice) and a live todo.
        app.on_chat_event(ChatEvent::HistoryCommitted(HistoryItem::Message(
            crate::types::Message::new(Role::System, "old session notice"),
        )));
        assert_eq!(app.transcript.len(), 2);
        app.on_chat_event(ChatEvent::TodoUpdated(Arc::new(vec![TodoItem {
            content: "Wire the toggle".into(),
            active_form: "Wiring the toggle".into(),
            status: crate::types::TodoStatus::InProgress,
        }])));
        assert_eq!(app.todos.len(), 1);

        // The engine's roll sequence: `SessionReset` → carried `TodoUpdated`
        // → fresh-session notice.
        app.on_chat_event(ChatEvent::SessionReset);
        assert!(app.dirty);
        assert_eq!(app.transcript.len(), 1, "fresh `<Static>`: welcome only");
        assert!(app.todos.is_empty(), "todos cleared until the re-carry");
        app.on_chat_event(ChatEvent::TodoUpdated(Arc::new(vec![TodoItem {
            content: "Wire the toggle".into(),
            active_form: "Wiring the toggle".into(),
            status: crate::types::TodoStatus::InProgress,
        }])));
        assert_eq!(app.todos.len(), 1, "remaining work rides the roll");
    }

    #[tokio::test]
    async fn help_card_shows_syntax_aliases_and_readiness() {
        let app = discovery_app(PathBuf::from("."));
        app.command_help_card("/plan");
        let plan = last_committed_system(&app);
        assert!(plan.contains("### 🧭 `/plan`"), "{plan}");
        assert!(plan.contains("**Syntax:** `/plan <objective>`"), "{plan}");
        assert!(plan.contains("read-only codebase research"), "{plan}");
        assert!(plan.starts_with("### 🧭 `/plan`\n**Syntax:**"), "{plan}");
        assert!(plan.contains("**Ready:** "), "{plan}");

        // Alias resolution routes to the /go card.
        app.command_help_card("implement");
        let go = last_committed_system(&app);
        assert!(go.contains("### 🚀 `/go`"), "{go}");
        assert!(go.contains("**Aliases:** `/implement`"), "{go}");

        // Unknown command points back to the catalog, no error.
        app.command_help_card("/nope");
        let unknown = last_committed_system(&app);
        assert!(unknown.contains("No command named `/nope`"), "{unknown}");
        assert!(unknown.contains("`/commands`"), "{unknown}");
    }

    // ── Session rename & delete (manage picker + `/sessions` arms) ──────

    fn seed_session_cache(app: &mut App, id: &str, title: &str) {
        app.sessions_cache
            .push(crate::types::StoredSessionSummary {
                id: id.to_string(),
                title: title.to_string(),
                model: GeminiModel::default(),
                mode: TaskMode::default(),
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
                message_count: 3,
                token_count: 10,
            });
    }

    fn picker_ids(app: &App) -> Vec<String> {
        app.picker
            .as_ref()
            .map(|(_, picker)| picker.options.iter().map(|o| o.id.clone()).collect())
            .unwrap_or_default()
    }

    fn press(key: KeyCode) -> Event {
        Event::Key(KeyEvent::new(key, KeyModifiers::empty()))
    }

    fn key(key: KeyCode) -> KeyEvent {
        KeyEvent::new(key, KeyModifiers::empty())
    }

    /// Route a picker selection exactly the way the live event loop does
    /// (`handle_event` clears the open picker before dispatching; calling
    /// `on_picker_select` directly keeps the picker around and its key
    /// gate would swallow follow-up keys).
    fn pick(app: &mut App, kind: PickerKind, id: &str) {
        app.picker = None;
        app.on_picker_select(&key(KeyCode::Enter), kind, id.to_string());
    }

    #[tokio::test]
    async fn sessions_manage_picker_offers_load_rename_delete() {
        let mut app = discovery_app(PathBuf::from("."));
        seed_session_cache(&mut app, "sess-42", "Refactor the parser");
        // Picking a stored session now opens the manage flow (not the
        // load-only shortcut).
        pick(&mut app, PickerKind::Sessions, "sess-42".into());
        let Some((kind, _)) = &app.picker else {
            panic!("manage picker should open");
        };
        assert_eq!(*kind, PickerKind::SessionsManage);
        assert_eq!(
            picker_ids(&app),
            vec!["__load__", "__rename__", "__delete__", "__back__"]
        );
        assert_eq!(
            app.sessions_manage_target,
            Some(("sess-42".into(), "Refactor the parser".into()))
        );
        // Choosing delete promotes to the confirm picker (destructive step).
        pick(&mut app, PickerKind::SessionsManage, "__delete__".into());
        assert_eq!(app.picker.as_ref().map(|(k, _)| *k), Some(PickerKind::SessionsDelete));
        assert_eq!(picker_ids(&app), vec!["__confirm__", "__cancel__"]);
        // Backing out keeps the session.
        pick(&mut app, PickerKind::SessionsDelete, "__cancel__".into());
        assert!(app.sessions_manage_target.is_none());
        assert!(app.pending_submit.is_none());
        // The old shortcut still exists as an explicit manifest choice.
        app.sessions_manage_target = Some(("sess-42".into(), "t".into()));
        pick(&mut app, PickerKind::SessionsManage, "__load__".into());
        assert_eq!(app.pending_submit, Some("/sessions load sess-42".to_string()));
    }

    #[tokio::test]
    async fn rename_flow_prefills_and_intercepts_submit() {
        let mut app = discovery_app(PathBuf::from("."));
        seed_session_cache(&mut app, "sess-42", "Refactor the parser");
        *app.engine.session_id.write() = "sess-42".to_string(); // renamed = current
        pick(&mut app, PickerKind::Sessions, "sess-42".into());
        pick(&mut app, PickerKind::SessionsManage, "__rename__".into());
        // Input is prefilled with the current title, cursor at the end.
        assert_eq!(app.rename_pending, Some("sess-42".to_string()));
        assert_eq!(app.input.value, "Refactor the parser");
        assert_eq!(app.input.cursor, "Refactor the parser".chars().count());

        // Enter submits the (edited) title instead of dispatching a prompt.
        app.input.value.clear();
        app.input.value.push_str("Rewrite the parser");
        app.handle_event(press(KeyCode::Enter));
        assert!(app.rename_pending.is_none());
        assert!(app.sessions_manage_target.is_none());
        assert!(app.input.value.is_empty());
        assert_eq!(app.engine.session_title(), "Rewrite the parser");
        // The title never became a prompt/command: no user turn committed.
        assert!(
            !app.engine.snapshot_history().iter().any(|m| m.role == Role::User),
            "rename must not commit a user message",
        );
        // Nothing further was queued for the slash ladder either.
        assert!(app.pending_submit.is_none());
    }

    #[tokio::test]
    async fn esc_cancels_rename_and_new_sessions_dissolve_it() {
        let mut app = discovery_app(PathBuf::from("."));
        seed_session_cache(&mut app, "sess-42", "t");
        pick(&mut app, PickerKind::Sessions, "sess-42".into());
        pick(&mut app, PickerKind::SessionsManage, "__rename__".into());
        app.handle_event(press(KeyCode::Esc));
        assert!(app.rename_pending.is_none());
        assert!(app.sessions_manage_target.is_none());
        assert_eq!(last_committed_system(&app), "✏️ Rename cancelled — the title is unchanged.");
        // A session reset dissolves a rename flow silently: the next
        // submit is a prompt again, not a title.
        pick(&mut app, PickerKind::Sessions, "sess-42".into());
        pick(&mut app, PickerKind::SessionsManage, "__rename__".into());
        assert!(app.rename_pending.is_some());
        app.handle_submit("/sessions new".into()).await;
        assert!(app.rename_pending.is_none(), "dissolved by a session reset");
        // …and the fresh session accepts prompts normally.
        assert!(app.pending_submit.is_none());
    }

    #[tokio::test]
    async fn sessions_rename_and_delete_text_arms_report_correctly() {
        let mut app = discovery_app(PathBuf::from("."));
        // Empty args keep the actionable usage texts.
        app.handle_submit("/sessions rename".into()).await;
        assert_eq!(
            last_committed_system(&app),
            "Usage: `/sessions rename <new title>` — renames the current session.",
        );
        app.engine
            .session_id
            .write()
            .clone_from(&"sess-1".to_string());
        // Deleting a non-existent (offline) id keeps the TS parity text.
        app.handle_submit("/sessions delete dead-id".into()).await;
        assert_eq!(
            last_committed_system(&app),
            "Session `dead-id` not found in MongoDB.",
        );
        // `/sessions rename <title>` renames the CURRENT session engine-side
        // even though MongoDB is offline (it persists with the next save).
        app.handle_submit("/sessions rename Better Title".into()).await;
        assert_eq!(app.engine.session_title(), "Better Title");
        // Non-current renames never touch the active session's title.
        app.finish_rename("other-sess".into(), "Unrelated".into());
        assert_eq!(app.engine.session_title(), "Better Title");
    }
}
