# ◆ nexus-rs

> The Rust port of **Nexus CLI** — autonomous AI task harness & coding assistant
> CLI with a flicker-free, scrollback-safe terminal UI.
> Built with **Rust** (edition 2024) · **tokio** · **ratatui** · **crossterm** · **Google Gemini**.
> The TypeScript original lives in [`../nexus-cli`](../nexus-cli) and remains the
> behavioral source of truth (see [`AGENTS.md`](AGENTS.md)).
> **v0.2.0** adds Claude-Code-class harness features on top of the 1:1 port:
> project memory, context compaction, checkpoints, shell passthrough and a
> headless mode. Recent refinements: model-decided self-review (`think_again`)
> with `/redo`, real thinking-time chips, long-code collapse, an interactive
> `/review` scope picker with focus prompts, and `Alt+1..9` attachment detach.

---

## Quickstart

```bash
# 1. Enter the project
cd ~/Documents/nexus-rs

# 2. Add your Gemini API key (same .env contract as the TS original)
# (Get a free key at https://aistudio.google.com/apikey)
echo 'GEMINI_API_KEY="your-api-key-here"' > .env

# 3. Build & launch
cargo build --release
./target/release/nexus
```

Dev loop: `cargo check` · `cargo test` · `cargo run`.

---

## Documentation

Docs live in [`docs/`](docs/) (modeled on the TS app's documents):

| Doc | Contents |
|---|---|
| [`ARCHITECTURE.md`](docs/ARCHITECTURE.md) | System & module map, data flow, turn lifecycle, SSE client, storage engine |
| [`DESIGN_PATTERNS.md`](docs/DESIGN_PATTERNS.md) | Rust idiomatic patterns: transcript zones, resilient store, cancel tokens, render discipline |
| [`FEATURES.md`](docs/FEATURES.md) | Features catalog: slash commands, tools, modes, shortcuts, permission gate |
| [`IMPROVEMENTS.md`](docs/IMPROVEMENTS.md) | Port changelog, performance contract, roadmap |

---

## Feature parity

The port is 1:1 with the TypeScript app — same texts, caps, truncations,
regex behaviors, error strings and ordering:

- 🎯 **Task harness modes**: `code` · `debug` · `creative` · `architect` · `general`
- 🛠️ **Tool calling**: `read_file`, `write_file`, `edit_file`, `list_directory`,
  `search_files`, `run_command`, `grep`, `glob` — read-only calls run
  concurrently, gated calls prompt through the in-terminal permission prompt
- 🔒 **Permission gate**: `permission.rs` service (Once / Always / No) bridging
  the executor ↔ UI prompt
- ♊ **Gemini REST streaming**: SSE consumed as raw lines with transient
  503/429 retry; latest-round token accounting
- 💬 **Markdown rendering**: headings, wrapped paragraphs, lists (✔/☐), tables
  with proportional scaling, blockquote alerts (NOTE / TIP / IMPORTANT /
  WARNING / CAUTION), bordered code blocks with syntax highlighting + gutters
- 📎 **`@file` attachments** with Tab autocomplete and workspace indexing;
  numbered draft chips (`📎 1· file.rs · 📎 2· notes.md`) above the input and
  `Alt+1..9` to detach an attachment before sending
- ⏳ **Real thinking time**: assistant headers and footers show the model's
  actual reasoning time (first streamed thought → first answer token), with a
  live dim preview while it thinks
- 📜 **Long-code collapse**: fenced code blocks longer than 20 lines render
  as the head + a dim `+N more lines` footer (highlighting runs on the shown
  slice only)
- 🔍 **Ctrl+O output inspector**, 📊 **token tracking**, 💬 **MongoDB session
  persistence** (resilient — the app keeps running when the DB is offline)
- 📝 **Turn lifecycle polish**: the answer streams chunk-by-chunk into the
  dynamic zone (the thinking spinner stops at the first token), `/`-command
  and `@`-file suggestions pop while typing, multi-round tool loops replay
  streamed `thoughtSignature`s verbatim (Gemini ≥3 rejects function-call
  parts without them), and frames paint atomically (`BufWriter` +
  DECSET 2026 synchronized output, every row width-clipped — no flicker,
  no frame stacking on chunk repaints or terminal resizes)
- ⏹ **Esc interrupts the model**: mid-stream or mid-tool-loop, Esc stops the
  in-flight turn — whatever streamed so far is committed as the assistant
  message (a `⏹ Response stopped.` notice if nothing arrived), a pending
  permission prompt resolves to *No*, and input re-enables immediately.
  `Esc` keeps its other meanings: abort a running goal first, dismiss the
  suggestion popup when idle

### Harness features (v0.2.0 — SOTA upgrade)

- 🧠 **Project memory**: `NEXUS.md` is discovered at startup (falling back to
  `AGENTS.md` / `CLAUDE.md` / `GEMINI.md`, then the git root) and injected into
  the system prompt with a cached read. `/init` asks the model to generate one
  and writes it on approval; `/memory` opens it in `$EDITOR` and reloads the
  cache when saved
- 📉 **Context compaction**: the status rail shows live `ctx %` against the
  1M-token window; at **80%** a one-shot warning appears and at **85%** the
  transcript is auto-compacted into a summary that rides in the system prompt
  (history and session persistence stay untouched). `/compact` forces it
- ↩️ **Checkpoints + `/undo`**: every gated file write/edit snapshots the
  previous bytes under `~/.nexus-cli/checkpoints/`; `/undo` restores the last
  snapshot (re-snapshotting current state first, so `/undo` toggles) and
  `/undo list` shows the ring
- ⚡ **Shell passthrough**: `! <command>` runs any shell command directly —
  combined stdout+stderr feeds the model for the next turn (8k cap) and is
  displayed inline (4k cap)
- 🖥️ **Headless mode**: `nexus -p "prompt"` (or `nexus -p -` / piped stdin) runs
  one turn against the real API with all tools auto-approved (`Once` per call,
  never persisted) and streams the answer to stdout — script- and CI-friendly.
  `--version`, `--help`, non-zero exit on failure
- ⌨️ **Terminal polish**: bracketed paste (pasted newlines stay literal),
  readline keys (`Ctrl+A/E/U/K/W`), a rich welcome header with
  `cwd · git branch · mode · context file`

### Model-decided self-review (`think_again`) & `/redo`

- ♻ **`think_again`**: the model autonomously decides when a problem needs
  another reasoning round — complex requirements to re-verify, tricky logic
  that must run, a suspected bug in its own draft. Each call grants one extra
  full agent round (thinking + tools) that must output the *complete corrected
  solution* (or a plain finish when everything already holds). No commands, no
  depth guessing — thinking depth tracks the problem, capped at 4 rethink
  rounds per turn; `Esc` interrupts any time
- 🔁 **`/redo [what was wrong]`**: spotted a bug yourself after delivery?
  Re-solves the most recent prompt from scratch with the previous answer
  branded flawed and your feedback riding along (alias `/retry`)

### Claude-class planning harness (`ask_user`, `todo_write`, `/plan` → `/go`)

- ❓ **`ask_user`** (AskUserQuestion parity): when a request under-specifies a
  decision that changes what gets built, the model pauses once with 1–4
  structured multiple-choice questions (2–4 concrete options each, one-line
  trade-offs, short header chips) rendered as an interactive modal —
  `↑/↓` navigate · `Enter` send · `1-4` quick-pick · `Space` toggles on
  multi-select · an implicit **Other** row takes free text · `Esc` skips the
  remaining questions, keeping what you already answered. Skipped questions
  mean *"proceed with your best default"* — never re-asked
- 📋 **`todo_write`** (TodoWrite parity): multi-step work is tracked in a
  live checklist panel (`n/m done`, exactly one task `in_progress` while
  working, completed rows checked off as they are verified — statuses are
  harness-enforced so the panel never drifts from reality). `/todo` inspects
  the list, `/todo clear` resets it
- 🧭 **`/plan <objective>`**: visible plan mode — the model researches the
  codebase **read-only** (no edits, no state changes), reports the current
  condition, commits to a strategy, and emits a task-by-task plan
  (`Current State / Strategy / Tasks / Risks`). Questions ride `ask_user`;
  the answer records as a pending plan and an approval picker opens
  (execute / refine / discard)
- 🚀 **`/go [focus]`**: executes the approved plan — the plan converts into
  the todo list, then each task runs as its own focused agent round with the
  checklist flipping live. Each task decides its approach *internally*
  ("pseudo plan": never printed, skipped when trivial) — the user sees work,
  not plans. `Esc` stops between or during tasks; completed tasks stay
  marked and `/go` resumes the rest. Alias `/implement`
- 🩺 **Command discovery & readiness**: the `/commands` picker now carries a
  description + `[syntax]` badge on every row (pick = exactly what you would
  have typed), `/help <command>` renders a focused card (syntax, aliases,
  live readiness against the current environment), and `/doctor`
  (alias `/diag`) reports the full catalog — all 19 commands verified wired
  by a compile-time ladder test — with ✅/⚠️ per environment finding
  (GEMINI_API_KEY, MongoDB, git + checkpoints, project memory). Typing `/`
  still shows the live suggestions popup

### Session lifecycle & context pressure (v0.4.0)

- 🚦 **Context rail reads pressure plainly**: `✦ 5.2k used · 1.0M free`
  (the percentage shows through the rail color — blue → yellow ≥80% →
  red ≥92%, no `ctx` label)
- 🚀 **85% auto-roll**: at the 85% line the session auto-compacts and then
  rolls into a **fresh session** — new id, empty transcript, and the
  compaction handoff plus the harness's remaining tasks (`/todo`) riding
  the new session's system prompt. The user sees a 🚀 notice with how many
  tasks carried; manual `/compact` stays in-place; failures never roll
- 📉 **Rolling distillation**: every 3 completed exchanges the older
  history distills into a digest so long sessions keep the model window
  small (the 1M-token budget stays genuinely 1M)
- 🗂️ **Session management**: `/sessions` picker pages through up to 100
  stored sessions (10 per page) and covers rename (pre-filled input) and
  delete (deleting the current one opens a fresh session)
- 📎 **Attachment budget**: one submit's attachments are budgeted as a
  single bundle — `min(200k tokens, remaining window)`, rejections say
  which bound was hit
- ⚙️ **Performance pass**: incremental stream rendering (completed
  markdown block prefixes parse once per stream, each frame re-parses
  only the open tail — triple-checked against a byte-prefix property
  test), one-pass gemini request serialization, incremental MongoDB saves
  (`$push`-tail / meta-only), `edit_file` replace-all as anchored
  back-to-front splices, single git-branch spawn for the welcome header,
  tool-group row memoization

### UI architecture (Ink ↔ ratatui mapping)

| TS/Ink (nexus-cli) | Rust (nexus-rs) |
|---|---|
| Ink `<Static>` rendered-once transcript | completed rows printed once into terminal scrollback, dynamic zone re-painted below (relative chain + `Clear(FromCursorDown)`) |
| `useChat` hook state | `chat::ChatEngine` (turn lifecycle, tool loop, context bridge) |
| `App.tsx` slash-command ladder | `app.rs` slash ladder + pickers + inspector |
| Inline doc (`console`) | `ui::welcome` / `ui::messages` / `ui::status_bar` (the shortcut-tips toast is intentionally not wired into the frame) |

---

## Commands

| Command | Action |
|---|---|
| `/new` | Fresh chat session, reset screen |
| `/review [target]` | Review uncommitted changes / commits / branches |
| `/goal <objective>` | Autonomous multi-step goal engine (Esc aborts) |
| `/plan <objective>` | Plan mode: read-only research → implementation plan → approve |
| `/go [focus]` | Execute the approved plan task-by-task (alias `/implement`) |
| `/todo [clear]` | Show the live todo checklist / reset it |
| `/doctor` | Command readiness check: full catalog + environment diagnostics (alias `/diag`) |
| `/help <command>` | Focused card for one command: syntax, aliases, live readiness |
| `/redo [what was wrong]` | Re-solve the last prompt from scratch with a corrected approach |
| `/sessions` | Interactive MongoDB session picker (paged, 10 per page) |
| `/model` / `/mode` | Interactive selectors or direct switch with context preserved |
| `/compact` | Compact the transcript into a summary (auto at 85% ctx) |
| `/init` | Generate a `NEXUS.md` project-memory file from the codebase |
| `/memory` | Open `NEXUS.md` in `$EDITOR`, reload on save |
| `/undo [list]` | Restore the last file checkpoint (toggle) / list snapshots |
| `! <command>` | Run a shell command; output feeds the next model turn |
| `/clear`, `Ctrl+L` | Reset transcript & screen |
| `/help` | Full help message |
| `/exit`, `Ctrl+C` | Exit |

### Headless / CLI

```bash
nexus -p "Summarize the changes in src/chat.rs"   # one-shot turn → stdout
nexus -p -                                        # read the prompt from stdin
echo "Reply with PONG" | nexus -p -               # pipe-friendly, exit 0/1
nexus --version                                   # print version & exit
nexus --help                                      # usage & flags
```

---

## Performance contract

The reason for the port is kept and enforced in review:
precompiled regexes (`once_cell::Lazy`), zero-allocation hot paths
(`String::with_capacity` + `push_str`), stream consumption without re-copies,
tool-output ring buffers with the TS caps, cached workspace index behind a
`RwLock`, pure renderers `(input, width, now) -> Vec<Line<'static>>` with
`unicode_width` grapheme measurement. Terminal painting diffs SGR state between
adjacent spans and writes one reset per line; the live thought preview only
wraps a bounded tail of long reasoning streams.

## Visual design

The interactive UI uses a graphite-and-blue palette: crisp blue for focus,
cool silver for content, and familiar yellow/red/green state colors. The
welcome wordmark, selected input caret, completion highlight, assistant
identity and context rail share this system, with compact completion windows
that keep the active choice visible while navigating.

## Testing

- `cargo test` — 460 unit tests (every ported `*.test.ts` counterpart + the
  v0.2.0 harness features) + 7 end-to-end integration tests (offline engine
  lifecycle, binary smoke test, full UI pipeline composition), zero compiler
  warnings. MongoDB-live tests are `#[ignore]`d by default (they need a local
  MongoDB on `localhost:27017`).
