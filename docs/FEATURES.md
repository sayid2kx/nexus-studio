# ⚡ Features Catalog — nexus-rs

A complete reference of user-facing capabilities, commands, and tools. The port
is 1:1 with the TypeScript original: same user-facing texts, caps, truncations,
regex behaviors, error strings, and ordering
([Features Catalog of `nexus-cli`](../../nexus-cli/docs/FEATURES.md)) — this
page lists them with Rust-side pointers.

---

## 1. Slash Commands

Type `/` in the input bar for autocomplete suggestions, or run bare `/` to open
the full interactive command picker (paged, 10 per page).

| Command | Syntax | Description |
|---|---|---|
| **`/new`** | `/new` | Start a fresh session and reset the screen. |
| **`/review`** | `/review [target]` | Code review on uncommitted changes, staged files, commits, or branches. |
| **`/goal`** | `/goal <objective>` | Multi-turn autonomous task with planning, tools, and verification; `Esc` aborts. |
| **`/sessions`** | `/sessions [subcommand]` | Interactive MongoDB session picker, or `list` / `load <id>` / `delete <id>` / `clear` subcommands. |
| **`/model`** | `/model [model-id]` | Switch Gemini model (`gemini-flash-lite-latest` default, `gemini-flash-latest`); context preserved. |
| **`/mode`** | `/mode [mode-name]` | Switch task harness mode (`Coding`, `Architect`, `Debugger`, `General`, `Creative`); context preserved. |
| **`/compact`** | `/compact` | Compact the transcript into a summary; auto-runs at 85% context usage. |
| **`/init`** | `/init` | Ask the model to generate a `NEXUS.md` project-memory file and write it on approval. |
| **`/memory`** | `/memory` | Open `NEXUS.md` in `$EDITOR`; the cache reloads when saved. |
| **`/undo`** | `/undo [list]` | Restore the last file checkpoint (toggle); `list` shows the snapshot ring. |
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
- Attachment chips render size, line count, and truncation indicators
  (`[📎 name · 1.0 KB · 12L]` in the frost transcript style).
- Oversized files truncate with informative notices; attachment content is
  injected as prompt context (`context_bridge`) — switching models/modes keeps
  it bundled.

---

## 6. Built-in Autonomous Tools

Eight tools (`tools::definitions`, executor in `tools::executor`):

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
| `Esc` | **Interrupt the running turn** (mid-stream or mid-tool loop); abort a `/goal`; otherwise dismiss suggestions, close overlay |

Pasted text is handled via bracketed paste (`\x1b[?2004h/l`) — newlines inside a
paste stay literal instead of submitting the draft.

### Turn interrupt (`Esc`)

Pressing `Esc` while a turn is running stops it cleanly: everything already
streamed is committed as the assistant message (a `⏹ Response stopped.`
notice if nothing arrived), a pending permission prompt resolves to *No*, and
input re-enables immediately — never rendered as a pipeline error, never
waiting on a retry backoff.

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

## 15. Visual Identity

The UI uses the **Obsidian frost** design system (`ui/theme.rs`): deep-slate
neutral field, frost-teal primary, frosted-violet secondary, warm amber accent;
`❯` input chevron, `◆ nexus` assistant rail, fine `·` separators, risk-colored
dots on tool rows, and teal→frost-blue gradient wordmark on the welcome screen
and status rail.
