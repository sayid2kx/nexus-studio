# ⚡ Features Catalog — nexus-rs

A shared reference of user-facing capabilities, commands, and tools for the
interactive terminal UI, one-shot Rust CLI, and browser UI. Engine behavior
keeps parity with the TypeScript reference where applicable: user-facing texts,
caps, truncations, regex behaviors, error strings, and ordering
([Features Catalog of `nexus-cli`](../../nexus-cli/docs/FEATURES.md)) — this
page lists them with Rust-side pointers. The clients share a backend when
configured with the same `NEXUS_BACKEND_URL`, and the terminal and browser UIs
can be open together.

## Client surfaces

| Surface | Launch | Best for |
|---|---|---|
| Interactive terminal UI | `cargo run --bin nexus-tui` | Keyboard-driven workspace, streaming chat, Build workbench, and approvals |
| One-shot CLI | `cargo run --bin nexus -- -p "…"` | Shell scripts, pipes, and streamed stdout |
| Browser UI | `bun run dev` | Browser workspace, responsive panels, and visual tools |
| All interactive surfaces | `bun run studio` | Start or reuse the backend and launch the browser UI with `nexus-tui` |

The TUI uses a dark charcoal and orange theme. Its Ask/Plan/Build mode keys,
workbench tabs, and shared-session behavior are covered in
[`TERMINAL_UI.md`](TERMINAL_UI.md).

---

## 1. Slash Commands

Type `/` in the input bar for autocomplete suggestions, or run bare `/` to open
the full interactive command picker (paged, 10 per page).

| Command | Syntax | Description |
|---|---|---|
| **`/new`** | `/new` | Start a fresh session and reset the screen. |
| **`/plan`** | `/plan <objective>` | Research-only codebase planning pass producing an implementation plan. |
| **`/go`** | `/go [focus]` | Execute the approved plan task-by-task with live todo checklist. |
| **`/goal`** | `/goal <objective>` | Multi-turn autonomous task with planning, tools, and verification; `Esc` aborts. |
| **`/review`** | `/review [target] [focus]` | Code review on uncommitted changes, staged files, commits, or branches — bare `/review` opens an interactive scope picker; text after the target becomes a focus prompt. |
| **`/redo`** | `/redo [what was wrong]` | Re-solve the last prompt from scratch with a corrected approach — the previous answer is branded flawed (alias `/retry`). |
| **`/undo`** | `/undo [list]` | Restore the last file checkpoint (toggle); `list` shows the snapshot ring. |
| **`/todo`** | `/todo [clear]` | Live task checklist management. |
| **`/sessions`** | `/sessions [subcommand]` | Interactive MongoDB session picker, or `list` / `load <id>` / `delete <id>` / `clear` subcommands. |
| **`/export`** | `/export [format]` | Export current conversation to Markdown, HTML, or JSON. |
| **`/stats`** | `/stats` | View active session telemetry, token usage, and tool metrics. |
| **`/tree`** | `/tree [path]` | Generate an interactive workspace directory tree. |
| **`/calc`** | `/calc <expr>` | Precision math evaluation, clinical formulas, or unit conversions. |
| **`/templates`** | `/templates [query]`| Open domain prompt template library (Code, Content, Med, Edu). |
| **`/quiz`** | `/quiz <topic>` | Interactive active-recall diagnostic quiz & flashcards. |
| **`/soap`** | `/soap <case>` | Standardized clinical SOAP note synthesis & differential diagnoses. |
| **`/script`** | `/script <topic>` | High-retention multi-platform script scaffolding: Hook, Value, CTA. |
| **`/chart`** | `/chart <topic>` | Generate interactive charts and data tables. |
| **`/diagram`** | `/diagram <flow>` | Generate interactive Mermaid diagrams. |
| **`/router`** | `/router [mode]` | Adaptive cognitive router path selection. |
| **`/doctor`** | `/doctor` | System environment diagnostics (API keys, MongoDB, Git, checkpoints, settings/hooks/MCP/skills/agents). |
| **`/mcp`** | `/mcp` | MCP server status: connects configured servers lazily and lists their tools. |
| **`/compact`** | `/compact` | Compact the transcript into a summary; auto-runs at 85% context usage. |
| **`/init`** | `/init` | Ask the model to generate a `NEXUS.md` project-memory file and write it on approval. |
| **`/memory`** | `/memory` | Open `NEXUS.md` in `$EDITOR`; the cache reloads when saved. |
| **`/model`** | `/model [model-id]` | Switch model (`gemini-flash-lite-latest` default, `gemini-4-hydrogen`, `gemini-helium`); context preserved. |
| **`/mode`** | `/mode [mode-name]` | Switch task harness mode (`Coding`, `Architect`, `Debugger`, `General`, `Creative`, `Medical`, `Tutor`); context preserved. |
| **`/clear`** | `/clear` (or `Ctrl+L`) | Clear transcript and start fresh. |
| **`/help`** | `/help` | Full documentation for commands, modes, tools, attachments. |
| **`/exit`** | `/exit` (or `Ctrl+C`) | Graceful shutdown. |

---

## 2. Code Review Engine (`/review`)

Gathers git diffs + stats + commit metadata (`services::git_review`) and sends
them to Gemini with the specialized review prompt. **Targets**: working-tree
changes (`/review`, `/review changes`), `staged`, `commit [hash]`,
`last [N]`, `branch [name]`. Review structure and verdict brackets
(`[✅ Ready to merge]` / `[⚠️ Needs minor improvements]` / `[❌ Needs revision]`)
are verbatim TS strings — covered by string-lock tests.

**Choosing a scope**: bare `/review` opens an interactive picker —
`Changes` / `Staged` / `HEAD commit` / `Last 3 commits` / `Pick a commit…`
(30 recent commits prefetched) / `Pick a branch…` — so any commit or branch
in the log can be reviewed, not just the working tree.

**Focus prompts**: everything typed after the target is a focus hint —
`/review last 3 keep the migration edge cases in mind` adds a
`### 🎯 Review Focus` section to the prompt; the model prioritizes it in
every review section while still flagging anything critical outside it.
Free text with no recognized target (`/review focus on the auth module`)
reviews the working tree with that focus.

---

## 3. Autonomous Goal Engine (`/goal`)

```bash
/goal Add unit tests for git-review and session-store
/goal Fix all build errors and verify with cargo test
```

Decomposes the objective into milestones, renders the live
`ui::goal_display` widget (`[Iteration 3/15]`, spinner, checklist),
autonomously executes tools, verifies with the project's own test/build
machinery, self-corrects on failures, and emits a completion report. `Esc`
aborts at the next abort check (milestones included); see
[DESIGN_PATTERNS.md](DESIGN_PATTERNS.md) §4 for the Ok-on-cancel semantics.

---

## 4. Persistent Sessions with MongoDB (`/sessions`)

Auto-connects to `mongodb://localhost:27017` (db `nexus_cli`, overridable via
`MONGODB_URI`), matching the TS app's document shape exactly:

- **Automatic persistence** — every turn saved in the background, serialized
  save chain, silent degradation when the DB is offline.
- **Auto-generated titles** from the first prompt.
- **Interactive picker** — loads up to 100 sessions, each page showing 10 rows
  plus `« Previous 10` / `Next 10 »` navigation rows; `←/→` flip pages,
  `PgUp/PgDn` jump to first/last page; `+ Start New Chat Session` starts a new
  session (not a fake id).
- **Subcommands** — `list` (capped at 15 rows), `load <id>` (restores history +
  saved model/mode), `delete <id>`, `clear`.
- **Live-DB tests** exist but are `#[ignore]`d by default (need local MongoDB).

---

## 5. Universal File Attachments (`@` operator)

```bash
Explain @README.md and suggest improvements for @src/main.rs
Inspect @"path with spaces/file.txt"
```

- `@` opens an instant Tab-autocomplete popup backed by the cached workspace
  index (`utils::file_attachments`) — `WalkDir`-built, `RwLock`-cached,
  explicit invalidation, skipping `node_modules`, `.git`, `target`, `dist`,
  `venv`, dotfiles.
- **Draft chips + detach**: while typing, every distinct `@ref` in the draft
  renders as a numbered chip row above the input
  (`📎 1· src/main.rs · 📎 2· README.md · Alt+1..9 detach`) — derived straight
  from the draft text (single source of truth, no filesystem IO).
  `Alt+1..9` removes the nth token from the draft before sending; the caret
  stays on its visible character.
- Attachment chips render size, line count, and truncation indicators
  (`[📎 name · 1.0 KB · 12L]` in the frost transcript style).
- Oversized files truncate with informative notices; attachment content is
  injected as prompt context (`context_bridge`) — switching models/modes keeps
  it bundled.

---

## 6. Built-in Autonomous Tools

Eight TS-parity tools (`tools::definitions`, executor in `tools::executor`) —
plus one Rust-only **control tool**, `think_again`, documented below:

| Tool | Category | Safety | Description |
|---|---|---|---|
| `read_file` | Filesystem | Safe | `cat -n`-style line numbers; `offset`/`limit` targeted ranges for large files |
| `write_file` | Filesystem | Moderate | Write/overwrite with automatic directory creation |
| `edit_file` | Code | Moderate | Surgical find-and-replace with uniqueness enforcement (`replace_all` for global edits) |
| `list_directory` | Filesystem | Safe | Structured listings with file sizes |
| `search_files` | Filesystem | Safe | Combined file-name or content search |
| `grep` | Filesystem | Safe | Content search with output modes (`content` / `files_with_matches` / `count`), ignore-case, context lines, glob filtering, result caps |
| `glob` | Filesystem | Safe | Structured path matching (`src/**/*.rs`), sorted, capped |
| `run_command` | System | Moderate | Shell commands with detached process groups, SIGTERM→SIGKILL escalation, hard timeouts, output ring buffers |

Behavioral guarantees (parity-tested from `*.test.ts`):

- **Parallel batching** — read-only calls of one turn run concurrently
  (`join_all`); mutating calls run sequentially through the permission gate.
- **Permission gate** — `write_file`, `edit_file`, and destructive
  `run_command` (danger patterns like `rm`/`dd`/`sed -i`/redirects) pause for
  an interactive approval — **Once / Always / No**; "Always" persists in
  `~/.nexus-cli/permissions.json` keyed by exact path or command, shared with
  the TS grant format.
- **Edit safety** — ambiguous edit targets fail with occurrence counts and
  remediation guidance unless `replace_all: true`.
- **Arg hygiene** — tool args pass `sanitize_tool_bytes`; multi-line diff
  bodies (edit/write) render as labeled `-`/`+` blocks capped at 3 lines with
  `… +M more lines` notes.
- **`semantic_search`** (extended tool, read-only) — BM25 ranking over
  line-window chunks of the workspace (`utils::semantic`): identifiers are
  split on camelCase/snake_case and lowercased, so concept queries ("where
  do we handle SSE reconnects?") return ranked `path:line` snippets without
  guessing exact symbols. Bounded walk (skips `node_modules`/`.git`/`target`/
  dotfiles, 512 KB/file, 2 000 files); ungated, so it runs in the parallel
  read-only batch.
- **Secret redaction** — every tool result (and `!` passthrough output) is
  passed through `utils::tool_output::redact_secrets` at the registry
  chokepoint before it reaches the model, the transcript, or MongoDB:
  vendor token shapes (`sk-…`, `AIza…`, `ghp_…`, AWS ids, JWTs), `Bearer`
  credentials, PEM private keys, and `key = value` assignments for known
  secret names. Benign near-misses (`token_count = 12345678`) are untouched.

### `think_again` — model-decided self-review (control tool, Rust-only)

`think_again` is not in the TS original: the **model itself** decides how much
a problem needs to be rethought — no user command, no depth guessing. Calling
it grants one extra full agent round (native thinking + tools allowed) inside
the same turn:

- **When the model calls it** — complex or multi-part requirements it may have
  missed or only partially implemented, tricky logic that must compile and run
  correctly, or a suspected bug / better structure in its own draft. It must
  *not* call it for simple questions, quick lookups, or answers it already
  verified — finishing without a call means the answer is considered correct.
- **The granted round** — re-reads the user's exact request, re-verifies every
  requirement and edge case against the previous answer, and outputs the
  **complete corrected solution** (full files/commands — never a change
  summary alone) under a `♻ Rethink` header with a short `Changes:` list; if
  everything holds it finishes plainly (optionally ending with `VERIFIED`).
- **Budget** — up to 4 grants per turn (`chat::RETHINK_MAX_ROUNDS`); the ack
  (`chat::rethink_response`) reports the round count and echoes the model's
  one-line focus reason. Past the cap the ack flips to a finalize directive so
  the loop cannot run away; the tool loop's own 10-iteration cap stays the
  outer bound, and `Esc` interrupts mid-rethink like any other round.
- **Ungated & instant** — the control tool never touches the filesystem; the
  executor acks immediately and the chat engine rewrites the slot output with
  the budget-aware text so the UI row and the function response agree.
- **Goal engine rounds** (`/goal`) expose `think_again` too, letting the model
  spend an extra self-review round on a milestone it is unsure about.

---

## 7. Task Harness Modes (`/mode`)

Same persona overlays, prompt cores, icons and descriptions as the TS app
(`config::modes`, string-locked):

1. **Coding (`code`)** `⚡` — senior engineer, complete implementations, test verification.
2. **Architect (`architect`)** `🏗️` — system design, trade-offs, ADR-style docs.
3. **Debugger (`debug`)** `🐛` — hypothesis-driven, root-cause verification.
4. **General (`general`)** `💬` — fast concise answers with tool access.
5. **Creative (`creative`)** `🎨` — technical writing, docs, voice calibration.

---

## 8. Keyboard Shortcuts & Input Experience

| Shortcut | Action |
|---|---|
| `Enter` | Submit; resolves the highlighted `/`-command or `@`-file suggestion first |
| `Ctrl+L` | Clear transcript and conversation history |
| `Ctrl+O` | Open the scrollable tool output inspector |
| `Ctrl+C` | Exit |
| `↑ / ↓` | Navigate input history; page/pick inside pickers & inspector |
| `PgUp / PgDn` | Jump first/last page in pickers; page-scroll in the inspector |
| `← / →` | Flip pages in paginated pickers (e.g. `/sessions`) |
| `Tab` | Autocomplete the highlighted suggestion |
| `Ctrl+A / Ctrl+E` | Jump to input start / end |
| `Ctrl+U / Ctrl+K` | Kill to input start / end |
| `Ctrl+W` | Kill the previous word |
| `Alt+1..9` | Detach the nth `@`-attachment from the draft |
| `Esc` | **Interrupt the running turn** (mid-stream or mid-tool loop); abort a `/goal`; otherwise dismiss suggestions, close overlay |

Pasted text is handled via bracketed paste (`\x1b[?2004h/l`) — newlines inside a
paste stay literal instead of submitting the draft.

### Turn interrupt (`Esc` / Stop button)

Pressing `Esc` (which prioritizes stopping active generation over closing non-modal side drawers like Codex Canvas) or clicking Stop in the Composer/Header immediately enters `stopping` state in the browser (`store.ts` clears buffered deltas and ignores late stream chunks), sends `POST /api/cancel`, aborts in-flight HTTP connects, retry backoffs, and running tool subprocesses/fetches via `ToolContext.cancel`, commits any partial streamed text (or a `⏹ Response stopped.` notice if nothing arrived), resolves pending permission prompts to *No*, and re-enables input cleanly.

### Real thinking time & long-code collapse

- **Thinking-time chips** — assistant headers and turn footers show the
  model's *actual* thinking time, measured from the first streamed reasoning
  byte to the first answer token (`StreamChunk::Thought → StreamChunk::Text`
  in `gemini::client`; for tool-only rounds it spans thought → round end, and
  with no thoughts streamed no chip appears — never a turn-start timer
  posing as thinking). Header: `◆ nexus · 14:02 · ⏳ 840ms think`; footer:
  `▸ 2.5s · ⏳ 840ms think · ⚙ model · ⚡ Coding`. While thinking, streamed
  reasoning summaries render live as a dim, tail-capped preview.
- **Long-code collapse** — fenced code blocks longer than **20 lines**
  collapse in the transcript to the head plus a dim `… +N more lines` footer
  (syntax highlighting runs on the shown slice only — a real render win for
  100–1000-line dumps; the full code lives in the file it came from).

### Output inspector (`Ctrl+O`)

The 20 most recent completed tool calls, selectable, with the selected call's
full output in a scrollable line-numbered viewport (`↑/↓`, `PgUp/PgDn`); failed
calls show complete error text instead of the one-line preview. The draft
input is preserved while it is open.

---

## 10. Shell Passthrough (`!`)

```bash
! cargo test --lib chat::
! git diff --stat
```

`! <command>` runs the command in the project directory immediately. Combined
stdout+stderr (with the exit status) is shown inline — capped at 4k display
chars — and committed as the *next model turn's* context (8k cap), so you can
paste a failing test right to the assistant. Terminal escape sequences are
sanitized before display.

---

## 11. Project Memory (`NEXUS.md`)

At startup the engine looks for `NEXUS.md` in the working directory, then the
parent chain up to the git root, falling back to `AGENTS.md` → `CLAUDE.md` →
`GEMINI.md`. The first hit is cached and injected into the system prompt of
every turn, so repository conventions steer the model automatically. `/init`
generates one from the codebase (write gated through the permission prompt);
`/memory` edits it in `$EDITOR`; successful writes invalidate the cache.

---

## 12. Context Window Management

The status rail shows live context usage (`✦ 8.4k · 1% ctx`) against the
1,048,576-token window. At **80%** a one-shot warning notice appears; at
**85%** the transcript is compacted automatically — the model summarizes the
conversation, the summary rides in the system prompt, and the visible
transcript plus persisted session remain untouched. `/compact` forces a manual
compaction.

---

## 13. Checkpoints & Undo

Every gated file write/edit (`write_file`, `edit_file`) first snapshots the
previous bytes to `~/.nexus-cli/checkpoints/` (collision-proof names
`{millis}_{uuid8}_{basename}`, ring-pruned to 50). `/undo` restores the most
recent snapshot — re-snapshotting the current state first, so a second `/undo`
toggles back. `/undo list` shows the snapshots.

---

## 14. Headless Mode

```bash
nexus -p "Summarize src/chat.rs"      # one-shot turn → stdout
nexus -p -                            # prompt from stdin (pipe-friendly)
nexus --version | nexus --help
```

Runs the same `ChatEngine` against the real API with all tools auto-approved —
each gated call resolves `Once` and is never persisted as a grant. Streamed
answer text goes to stdout; system notices go to stderr; failures exit `1`.

---

## 15. Visual Identity & Design System

Nexus Studio implements the **Nexus Studio Design Guideline (Version 1.0, November 2026)**:
- **Two voices of color**: **Cool Tide** (`--live`) reserved strictly for agent execution (1px RunLine sweep, live pulse, active tab indicator, streaming highlights); **Warm Brass** (`--attn`) reserved strictly for waiting human decisions (permission gate, question sheet, unapproved plans).
- **Graphite & bone neutrals**: Crisp hairline borders (`line`, `line-strong`, `field-edge`), zero brand gradients or purple washes.
- **Dual typography**: Google Fonts `Instrument_Sans` (`--font-sans`) for chrome and prose; `JetBrains_Mono` (`--font-mono`) for code, tokens, line numbers, and tabular values.
- **Strict radii ladder**: 4px keycaps (`kbd`), 6px buttons/inputs, 8px menus/controls, 12px panels/cards, 16px dialogs/sheets, 22px floating composer dock.
- **The Thread**: 1px vertical hairline connecting turns with multi-state nodes (Tide pulse, Warm Brass waiting, Graphite user turn, Ring assistant turn, Dotted notice).
- **The RunLine**: 1px signature hairline directly under the 44px Header with 1.9s sweep animation during active turns.
- **Zero-emoji chrome**: 100% Lucide SVG icons (stroke width 1.5) and sentence case throughout.
- **Interactive Component Gallery**: Live reference surface at `/gallery`.

---

## 16. Branch & Edit (browser UI)

Every user turn carries an **Edit** action (hover/focus; disabled while a
turn, plan, or goal is running). It calls `POST /api/session/branch`
(`{ messageId }`): the engine truncates the raw history to just before that
user turn (dropping its answer and everything after, plus the pending plan
and todo list), persists the truncated session, and fans out
`sessionReset` → `historyBatch` → `sessionStarted` so every connected
client converges. The response returns the turn's original prompt text,
which the composer loads for editing — resend to continue on the new
branch. Branching at an assistant/system message or an unknown id is
rejected; no separate branch copy is kept (ChatGPT/Claude edit semantics).

---

## 17. Golden Evals (`nexus eval`)

```bash
nexus eval evals/golden.json                 # human report, exit 1 on any failure
nexus eval evals/golden.json --json report.json
```

A suite is JSON: `{ "name": "...", "cases": [...] }` where each case has a
`prompt` and deterministic expectations — `mustContain` / `mustNotContain`
substrings (case-insensitive unless `caseSensitive`), `mustMatch` regex,
`maxLatencyMs` budget, and optional per-case `model` / `mode` overrides.
Each case runs against the shared backend in a **fresh session** (no
cross-case contamination); gated tool calls auto-approve once like the
one-shot CLI, and interactive questions are skipped. Scoring is pure and
offline (`src/eval.rs` — unit-tested without any API key). Progress goes to
stderr, the report to stdout; exit code is `0` when every case passes and
`1` otherwise, so suites gate CI. A runnable starter suite lives at
`evals/golden.json`.

---

## 18. Settings, Permission Profiles & Hooks

Configuration is layered (later wins for scalars; lists concatenate):
`~/.nexus/settings.json` → workspace `.nexus/settings.json` →
`.nexus/settings.local.json` (the web UI writes permission mode /
format-on-edit here via `POST /api/settings`; `GET /api/settings` returns
the effective view with MCP env values withheld).

- **`permissionMode`**: `default` (interactive Once/Always/No gate),
  `accept-edits` (file writes auto-approve, shell/network still ask),
  `plan` (read-only — writes and shell denied), `bypass-permissions`
  (everything auto-approves). Evaluated with explicit
  **`toolPermissions`** rules first (`{tool, pattern?, decision:
  allow|ask|deny}`; tool and pattern are globs matched against the
  call's path/command/url/query — deny-first by convention).
- **`formatOnEdit`** (default `true`): after a successful write/edit the
  ecosystem formatter runs before verification (`rustfmt`, `gofmt`,
  `ruff format`/`black`, local-or-PATH `prettier`), with the result fed
  back to the model.
- **Lifecycle hooks**: shell commands (`sh -c`) per event —
  `sessionStart`, `userPromptSubmit`, `preToolUse`, `postToolUse`,
  `stop` — receiving a JSON payload on stdin (`hook_event_name`, `cwd`,
  `session_id`, plus `tool_name`/`tool_input`/`prompt`/…). A hook blocks
  by printing `{"decision":"block","reason":"…"}` or exiting `2`;
  `{"additionalContext":"…"}` (or plain text, for prompt/session/post
  events) is injected where the model reads it. Timeouts, spawn failures,
  and non-zero exits fail **open** (logged, never wedging a turn).

```json
{
  "permissionMode": "accept-edits",
  "toolPermissions": [
    { "tool": "run_command", "pattern": "cargo test*", "decision": "allow" },
    { "tool": "*", "pattern": "*rm -rf*", "decision": "deny" }
  ],
  "hooks": {
    "preToolUse": [{ "command": ".nexus/hooks/guard.sh", "timeout": 10 }]
  }
}
```

---

## 19. MCP Servers (`/mcp`)

Any MCP server (Claude Code / Codex / OpenCode interop format) can be
declared in settings `mcpServers` or a workspace `.mcp.json`:

```json
{ "mcpServers": [
  { "name": "docs", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "."] }
] }
```

Servers spawn lazily over stdio (`initialize` → `tools/list` →
`tools/call`, JSON-RPC, 30s request timeout, cancellation-aware). Their
tools join every turn as `mcp__<server>__<tool>` declarations and run
through the same pipeline as native tools: PreToolUse/PostToolUse hooks,
permission rules/mode, the interactive gate (synthesized request,
grantable per server/tool), post-hooks, and secret redaction. A dead
server only loses its own tools; it respawns on next use. `/mcp`
connects and reports status; `/doctor` and the Stats panel's Studio
settings section summarize the configuration. Remote HTTP/SSE MCP
transports are not supported yet (stdio only).

---

## 20. Subagents, Skills & Custom Commands

- **`task` tool (subagents)**: delegates a self-contained subtask to an
  isolated subagent (`agent="explore"` read-only investigator,
  `agent="general"` default researcher, or a custom agent) and returns
  only its final report — the subagent's context never pollutes the main
  turn, and independent `task` calls run concurrently. Built-ins are
  read-only (mutating tools are not even declared; the gate answers
  `No`). Custom agents live in `.nexus/agents/*.md` (or
  `~/.nexus/agents/`) with frontmatter `description`, `model`, `mode`,
  `tools` allowlist, and `mutating: true` — the last is honored only
  under `permissionMode: bypass-permissions`. `ask_user`, `todo_write`,
  `complete_goal`, `manage_process`, and nested `task` are never
  declared to subagents.
- **`skill` tool (skills)**: `.nexus/skills/<name>/SKILL.md` (or
  `~/.nexus/skills/…`) bundles with `name`/`description` frontmatter.
  Only the index (name + description) rides the system prompt; the body
  loads on demand via `skill(name)`.
- **Custom slash commands**: `.nexus/commands/<name>.md` prompt
  templates (`$ARGUMENTS`, `$1`..`$9`, `$$`, optional frontmatter
  `model`/`mode` overrides) are consulted when the built-in ladder
  doesn't know a command, appear in `GET /api/commands` (flagged
  `"custom": true`), and list under `/commands`. Built-ins win collisions.

---

## 21. Web Search & JSONL CLI

- **`web_search` tool**: ranked web results (title/URL/snippet) via Brave
  (`BRAVE_API_KEY`), Tavily (`TAVILY_API_KEY`), or a keyless DuckDuckGo
  fallback. Pair with `web_fetch` for full text.
- **`nexus --json -p "…"`: JSONL mode** — every SSE event envelope is
  printed as one JSON line on stdout (notices stay on stderr), for
  scripting and CI log processing; exit codes mirror plain mode.
