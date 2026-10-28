# 🛠️ nexus-rs — Port Workbook for Agents

> **Read me first.** This is the single-source-of-truth contract for every agent
> porting **nexus-cli** (TypeScript/Bun/Ink) into **nexus-rs** (Rust).
> The TS tree is the behavioral source of truth; this crate is the port.

| Role | Path |
|---|---|
| TypeScript original (source of truth) | `/home/sayid2kx/Documents/nexus-cli/` |
| Rust port (this crate) | `/home/sayid2kx/Documents/nexus-rs/` |
| TS architecture doc | `/home/sayid2kx/Documents/nexus-cli/docs/ARCHITECTURE.md` |
| TS design-pattern doc | `/home/sayid2kx/Documents/nexus-cli/docs/DESIGN_PATTERNS.md` |

Build & verify (run from `/home/sayid2kx/Documents/nexus-rs`):

```bash
cargo check                # must be error-free before you finish
cargo test                 # your module's tests must pass
cargo test <module_name>   # e.g. cargo test markdown
```

rustc 1.99.1 / cargo 1.96. Edition 2024.

---

## 1. Module ownership (STRICT)

You may **edit only** the files in your assigned row (adding new files inside
your module directory is fine). Shared files below are **locked**:

Locked (main agent only): `Cargo.toml`, `Cargo.lock`, `src/lib.rs`,
`src/main.rs`, `src/types.rs`, `src/chat.rs`, `src/app.rs`,
`src/services/permission.rs`, `src/ui/theme.rs`, `src/gemini/types.rs`,
`src/gemini/mod.rs`, all `mod.rs` files.

| Agent | Files owned | TS source files to port |
|---|---|---|
| **A config** | `src/config/gemini.rs`, `src/config/modes.rs`, `src/config/commands.rs` | `src/config/gemini.ts`, `system-prompts.ts`, `commands.ts` + their `.test.ts` |
| **B tools** | `src/tools/executor.rs`, `src/tools/definitions.rs`, (may add `src/tools/*.rs` helpers) | `src/tools/executor.ts`, `tools/definitions.ts`, `tools/executor.test.ts` |
| **C utils-core** | `src/utils/markdown.rs`, `src/utils/syntax.rs`, `src/utils/model_text.rs`, `src/utils/tool_output.rs`, (may add `src/utils/text.rs`) | `src/utils/markdown.ts`, `syntax-highlight.ts`, `model-text.ts`, `tool-output.ts` + `.test.ts` files |
| **D attachments** | `src/utils/file_attachments.rs`, `src/utils/context_bridge.rs` | `src/utils/file-attachments.ts`, `context-bridge.ts` + `.test.ts` files |
| **E services** | `src/services/session_store.rs`, `src/services/git_review.rs`, `src/services/goal_engine.rs` | `src/services/session-store.ts`, `git-review.ts`, `goal-engine.ts` + `.test.ts` files |
| **F gemini** | `src/gemini/client.rs`, `src/gemini/history.rs`, (may add `src/gemini/sse.rs`) | `src/hooks/useChat.ts` (buildGeminiHistory + stream aggregation), `src/utils/tool-protocol.ts`, Gemini REST API semantics |
| **G markdown-ui** | `src/ui/markdown_view.rs`, `src/ui/welcome.rs`, `src/ui/streaming.rs` | `src/components/MarkdownRenderer.tsx`, `CodeBlock.tsx`, `Table.tsx`, `Blockquote.tsx`, `Divider.tsx`, `Header.tsx`, `WelcomeScreen.tsx`, `StreamingTail.tsx` |
| **H1 bottom-ui** | `src/ui/input.rs`, `src/ui/picker.rs`, `src/ui/status_bar.rs`, `src/ui/toast.rs`, `src/ui/messages.rs` | `src/components/InputArea.tsx`, `OptionPicker.tsx`, `StatusBar.tsx`, `ShortcutToast.tsx`, `UserMessage.tsx`, `AssistantMessage.tsx`, `SystemMessage.tsx`, `Duration.tsx` |
| **H2 status-ui** | `src/ui/tool_group.rs`, `src/ui/goal_display.rs`, `src/ui/permission_prompt.rs`, `src/ui/inspector.rs` | `src/components/ToolCallGroup.tsx`, `ToolCallDisplay.tsx`, `GoalDisplay.tsx`, `PermissionPrompt.tsx`, `OutputInspector.tsx` |

If you need a change in a locked/type file → **do not edit it**; implement
against the documented signature and report the gap in your final summary.

## 2. Shared interface contract (already compiled, locked)

Everything agents share lives in `src/types.rs` (read it in full). Mapping of
TS shapes:

- `Message { id, role, content, model_prompt, timestamp: DateTime<Utc>, is_streaming, tool_calls: Vec<ToolCallEntry>, attachments, turn_started_at, thinking_ms, total_ms, model_id, mode_id }` — serde `camelCase` (Mongo parity).
- `HistoryItem` enum: `Welcome(WelcomeInfo) | Message(Message)`; serde tag `type` = `welcome|message`.
- `GeminiModel` (`FlashLiteLatest` default, `as_str()`, `parse()` accepts ids + `lite`/`flash`) · `TaskMode` (`Code` default).
- `ContentBlock` enum ↔ TS flat object (variant fields documented in types.rs).
- `InlineSegment`, `Token { token_type, text }`, `TokenType`, `LanguageProfile`.
- `PermissionRequest { id, tool, action, target, preview }`, `PermissionDecision { Once, Always, No }`, `trait PermissionGate { async fn request(&self, PermissionRequest) -> PermissionDecision }`.
- `ToolContext { cwd: PathBuf, prompt: Arc<dyn PermissionGate> }`, `ToolCall { name, args }`, `ToolResult { success, output, error, duration_ms }` (+ `model_output()`).
- `StoredSession`, `StoredSessionSummary`, `GitReviewData/Target`, `GoalState/Step`, `PickerOption`, `Suggestion` — all in types.rs.

`src/gemini/types.rs` (locked): `FunctionDeclaration` (serde `name/description/parameters`),
`FunctionCall { name: String, args: Value }`, `Part` (text/function_call/function_response),
`Content { role, parts }` + helpers `user_text/model_text/function_responses`,
`GenerateRequest { model, system_instruction, tools, temperature, top_p, max_output_tokens }`,
`GenerateRound { text, function_calls, total_tokens }`.

Key function signatures you implement or consume (from the compiled stubs):

```rust
// gemini/client.rs (agent F)
impl GeminiClient {
    pub fn new(api_key: impl Into<String>) -> Self;
    pub async fn stream_generate(&self, req: &GenerateRequest, contents: &[Content],
        cancel: &CancellationToken, on_chunk: &mut (dyn FnMut(&str) + Send))
        -> anyhow::Result<GenerateRound>;
}
// gemini/history.rs (agent F)
pub fn build_gemini_history(messages: &[Message]) -> Vec<Content>;

// tools/executor.rs (agent B)
pub async fn execute_tool(call: &ToolCall, ctx: &ToolContext) -> ToolResult;

// services/permission.rs (locked, already implemented)
PermissionService::find_permission_request(&self, tool, args) -> Option<PermissionRequest>;
PermissionService::has_grant / grant_always / key_for(...);

// chat engine (main agent; consumes E/B/F/D/C)
ChatEngine::send_message(content, options) — port of useChat.sendMessage lifecycle.
```

## 3. Port rules (behavior parity)

1. **Port 1:1.** Same user-facing texts, caps, truncations, regex behaviors,
   error strings, formatting, ordering. Copy strings verbatim (emoji included).
2. **Port tests.** Every `*.test.ts` covering your TS files becomes a
   `#[cfg(test)] mod tests` with equivalent assertions. bun:test mocks → plain
   Rust. Tests that depend on a sibling module still showing `unimplemented!()`
   → mark `#[ignore = "… integration pending"]`.
3. **Async = tokio.** No blocking calls in async contexts (`tokio::fs`,
   `tokio::process`, `tokio::time`, or `spawn_blocking` for heavy CPU/IO).
4. **No unsafe, no new dependencies.** Available: anyhow, thiserror, tokio,
   tokio-util (CancellationToken), reqwest (rustls/json/stream), serde/serde_json,
   chrono, uuid, dirs, dotenvy, unicode-width, unicode-segmentation, regex,
   globset, walkdir, once_cell, ratatui, crossterm (incl. `event-stream`),
   mongodb 3, parking_lot, async-trait, futures-util.
5. Stub files document the required signatures — **keep them** (names, params,
   return types); add extra `pub` items freely.
6. Guard rails from the TS AGENTS.md still apply: resilient MongoDB ops
   (never crash the CLI), tool safety caps, context continuity on model/mode
   switches, `Enter` resolving highlighted suggestions, `<Static>` transcript
   rendered-once semantics, minimal welcome screen, hidden mode only when
   `width < 55`.

## 4. Performance contract (why we ported to Rust — measure & keep it)

- **Zero-allocation hot paths.** No `format!`/`to_string()`/`collect()` inside
  per-chunk or per-line loops unless the string is actually needed downstream.
  Build strings with `String::with_capacity` + `push_str`.
- **Precompile regexes** with `once_cell::sync::Lazy` (never `Regex::new` at
  call time). If a regex is avoidable with trivial parsing, parse manually.
- **Stream without re-copies (agent F):** consume `bytes::BytesStream` as raw
  lines split on `b'\n'`; own each SSE payload exactly once; no per-chunk
  String concatenation buffer growth (aggregate into one `String` with
  capacity, or push per-round).
- **Bounded memory for unbounded input (agent B):** output ring buffers with
  the TS caps; don't buffer entire stdout beyond cap.
- **Cheap caching (agent D):** workspace index in a `parking_lot::RwLock`
  behind `once_cell::Lazy`, invalidated explicitly; skip `node_modules`,
  `.git`, `target`, `dist`, `venv`, dotfiles; join with `WalkDir` caps.
- **Render discipline (agents G/H1/H2):** pure functions `(input, width) ->
  Vec<Line<'static>>`; take `now`/`tick` as parameters (no wall-clock in
  renderers so the app can throttle); measure widths via `unicode_width`
  grapheme iteration per row, and never scan the same text twice.
- **Concurrency (agent E/B at integration):** read-only tools run concurrently
  (`futures_util::future::join_all`), gated calls sequential; MongoDB saves
  fire-and-forget with a serialized save chain (already in SessionStore stub).
- Everything compiles with `cargo check` before finish; use
  `cargo clippy -- -W clippy::nursery` opportunistically, don't fight warnings.

## 5. Integration sequence (after agents land)

Main agent: `chat.rs` turn lifecycle → `app.rs` event loop (ratatui inline
viewport + `insert_before` transcript, dynamic zone: spinner/stream/tool
group/goal/permission/input/status) → `main.rs` real entry → full `cargo test`
→ docs (`README.md`, status in this file).

---

## ✅ Status — INTEGRATION COMPLETE (2026-10-25)

- All agents A–H2 landed: `cargo check` clean, `cargo test` = 382 unit + 7
  integration (offline) passing; 4 MongoDB-live tests remain `#[ignore]`.
- `main.rs` real entry: `.env` load → tokio runtime → `ChatEngine` → `run_app`.
- Non-TTY hardening: input/terminal-raw handling gated behind
  `stdin_is_terminal()` (parity with TS `process.stdin.isTTY`); piped runs
  render and wait on engine events instead of panicking.
- Docs: `README.md` added.

### Post-integration fixes (2026-10-26)

- **Live streaming**: prompt turns now run on a spawned task (was awaited
  inline, starving the event loop) → the answer renders chunk-by-chunk,
  the thinking spinner stops at the first token and `thinking_ms` reports
  genuine first-token latency; the no-API-key path emits `TurnFinished`.
- **Suggestions**: `refresh_suggestions` runs whenever the input value
  changes (plain typing used to skip it) → `/`-command popup works;
  value-change gating keeps arrow-key highlight intact.
- **thought signatures**: `Part.thoughtSignature` / round `text_signature`
  captured from SSE payloads and echoed in replayed model turns
  (`model_turn_content` + goal engine) → fixes Gemini ≥3 HTTP 400
  `INVALID_ARGUMENT: Function call is missing a thought_signature` in
  multi-round tool loops.
- **Tips toast removed**: `ShortcutToast` no longer wires into the dynamic
  zone (module stays for the port record).
- **Flicker-free paint**: `draw()` accumulates the frame in a `BufWriter`
  (`Stdout` line-buffering used to flush per `"\r\n"`, showing mid-paint
  blanks) and brackets frames with DECSET 2026 synchronized output.
- **Frame-stacking fix**: every painted row is hard-clipped to the terminal
  width (grapheme-wise) so no renderer can overflow into a wrap row and
  break the scroll accounting; anchors (`zone_top`, `paint start`) are
  clamped to the viewport; queued engine events are coalesced into one
  frame per loop pass; `Event::Resize` marks the frame dirty. Together
  these kill the repeated-thinking-spinner artifacts during long turns.
- **Tool-call UI refresh**: `│ CATEGORY` text chips dropped in favor of a
  single risk-colored dot per row; multi-line arg values (edit_file
  old_text/new_text) collapse to their first line `(+N more lines)`; the
  live output preview caps at 3 rows (full output via `Ctrl+O`) with error
  bodies rendered dim red.
- **Permission prompt refresh**: divider + tool chip take the tool's
  danger color (green/amber/red risk at a glance); the highlighted choice
  is bold with a readable hint while unselected rows recede.
- **Esc-to-stop (turn interrupt)**: `ChatEngine.turn_cancel` (parking_lot
  `Mutex<CancellationToken>`, refreshed per turn) is bound through
  `stream_round` into `GeminiClient::stream_generate`, which now breaks the
  SSE loop **gracefully** on cancel and returns the partial round as `Ok`
  (callers distinguish via `cancel.is_cancelled()`); `cancel_turn()` also
  resolves a pending permission prompt as `No`. The turn then finalizes
  like any other: partial text committed, `TurnFinished` sent, input
  re-enabled — cancellation is never rendered as a pipeline error and
  never waits out a retry backoff. Goal engine abort-checks run before the
  generic iteration-error path (Ok-on-cancel parity there too).

### Output & UI refinements (2026-10-27)

- **Multi-row markdown tables (`markdown_view.rs`)**: data cells that still
  overflow their column after proportional scaling now *wrap* onto extra
  physical lines (full column structure, padding and alignment preserved
  per line) instead of being chopped at `…` — wide table content stays fully
  readable. Headers keep the one-line ellipsis truncation. When any data row
  wraps, thin `BORDER_DIM` separators are drawn between logical rows;
  single-line tables render byte-identical to the TS original (parity tests
  unchanged and passing).
- **Multiline tool-call args (`tool_group.rs`)**: `edit_file`
  `old_text`/`new_text` and `write_file` `content` render as labeled
  diff-style blocks — `old_text (N lines):` label, dim `-` old lines, green
  `+` new lines, bodies wrapped with a hanging indent, capped at 3 lines per
  block with a `… +M more lines` note. Other multiline keys keep the
  scalar `k: v (+N more lines)` collapse. Arg values are also run through
  `sanitize_tool_bytes` so escape sequences in args can no longer inject
  terminal control characters into the painted frame.

### Obsidian frost UI restyle (2026-10-27)

- **New design system (`theme.rs`)**: deep-slate neutral field (`TEXT` frost
  white `#D9E4F6`, `BORDER` slate `#2C3B55`), frost-teal primary `#45E3C8`,
  frosted-violet secondary `#B48CF2`, warm amber accent `#E9B45A`; semantics
  softened to frost tones (mint/amber/ember). New glyphs: `MIDDOT (·)`,
  `CHEVRON (❯)`, `RAIL (▎)`.
- **Identity**: the `NEXUS`/`nexus` wordmark is now a teal→frost-blue
  gradient (shared helper in `welcome.rs`), bold, worn by both the welcome
  header and the status rail. Input prompt is the `❯` chevron.
- **Status rail (`status_bar.rs`)**: single calm line
  `◆ nexus · ⚙ model · ⚡ Coding · ✦ 5.2k tokens` — no `mode:` label (the
  frosted mode chip color carries it), tokens tinted amber. Frosted mode
  colors (Code teal, Architect violet, Debug ember, General blue, Creative
  pink) live in the UI layer; `config::modes` keeps TS-verbatim data.
- **Transcript (`messages.rs`)**: `❯ you · 14:02` user headers (role blue),
  `◆ nexus · 14:02` assistant headers (violet) with fine `· streaming` /
  `· 840ms think` chips, attachment chips `[📎 name · 1.0 KB · 12L]`, and a
  middot-separated turn footer `▸ 2.5s · ⚙ model · ⚡ Coding`.
- **Chrome texture**: all meta separators across tool-call pills, pickers,
  permission hints, inspector/goal/status hints and the hidden-blocks
  indicator switched from heavy `•` to fine `·`; session badges in `app.rs`
  match. Body text, pickers, permission prompt, goal panel, inspector and
  code panels inherit the frost palette via `theme`.
- Engine shell untouched: same event loop, signatures and layout math;
  string-lock tests updated to the new tokens (`cargo test` = 396 unit + 7
  integration green).

### Sessions picker pagination (2026-10-27)

- **10-per-page paging (`ui/picker.rs`)**: any picker list longer than 10
  entries renders one page at a time. Each page shows real options
  `[1..10]` plus explicit navigation rows at the bottom —
  `« Previous 10 — show the previous page` (page > 0) and
  `Next 10 » — {N} of {total} remain` (more pages ahead), amber-tinted,
  selectable like any row. `←/→` flip pages directly, PgUp/PgDn jump to the
  first/last page, number keys map to the current page, and the header
  gains a `page x/y` indicator with the footer advertising `[←/→] Page`.
  Small lists (≤10) render byte-identical to before.
- **Sessions fetch (`app.rs`)**: the interactive `/sessions` picker now
  loads up to 100 stored sessions (was 15) so three-plus pages exist to
  page through; the `/sessions list` text output keeps its 15-entry cap.
- **Fixed `+ Start New Chat Session`**: the `__new__` pseudo-option used to
  submit `/sessions load __new__` (a session id that can never exist in
  MongoDB → "Could not find session"). It now actually starts a new
  session and resets the screen.
- Tests: 5 new picker tests (page window + indicator, Next/Prev row Enter
  semantics, arrow/page keys, per-page number mapping, small-list parity)
  — `cargo test` = 401 unit + 7 integration green.

### SOTA harness upgrade — v0.2.0 (2026-10-27)

Claude-Code-class harness features layered on the 1:1 port; the TS-parity
surface (texts, caps, string-locks) untouched. Version bumped 0.1.0 → 0.2.0.

- **Project memory (`services/project_context.rs`)**: `NEXUS.md` discovered
  (fallbacks `AGENTS.md`/`CLAUDE.md`/`GEMINI.md`, then git root), cached and
  injected into the system prompt each turn; `/init` generates it (write gated
  through the permission prompt), `/memory` edits it in `$EDITOR` and reloads
  the cache on save. NEXUS.md `write_file`s invalidate the cache.
- **Context compaction (`chat.rs`)**: `CONTEXT_WINDOW_TOKENS = 1_048_576`;
  status rail shows `ctx %` (amber ≥80%, red ≥92%); one-shot warn at 80%,
  auto-compact at 85% (`/compact` manual). Summary rides in the system prompt
  (`compact_summary` field) — history/transcript/sessions untouched.
  `build_gemini_history_opts(messages, keep_trailing_user)` added: the plain
  builder pruned the compaction/shell-carrier trailing user turn.
- **Checkpoints + `/undo` (`services/checkpoints.rs`)**: gated file
  write/edits snapshot previous bytes to `~/.nexus-cli/checkpoints/`
  (`{millis}_{uuid8}_{basename}`, ring-pruned to 50); `/undo` re-snapshots
  current state before restore so it toggles; `/undo list`.
- **Shell passthrough**: `! cmd` runs via the executor machinery, combined
  streams + status, 8k model / 4k display caps, sanitized; committed as one
  user message (`! cmd` content, output in `model_prompt`) + system notice;
  new `ChatEvent::PassthroughDone` drives the app spinner.
- **Headless (`src/headless.rs`)**: `-p/--prompt` (incl. `-` = stdin),
  `--version`, `--help`; `set_auto_approve` → `UiGate` resolves every gated
  call `Once` (never persisted as grant); streamed answer → stdout, notices →
  stderr, failure exit 1. `main.rs` routes CLI vs interactive.
- **Terminal polish**: bracketed paste (`\x1b[?2004h/l`, `Event::Paste`);
  readline keys `Ctrl+A/E/U/K/W` (`ui/input.rs`); rich welcome header with
  cwd/git branch/mode/key/🧠 context file (hidden < 60 cols). Slash catalog
  grew to 14 commands; `/help` rewritten.
- Warnings cleaned: unnecessary `unsafe` env read (`config/gemini.rs` test),
  unused `mut` (`ui/picker.rs` test), unused `Style` import
  (`ui/markdown_view.rs` test), useless signed comparison
  (`ui/streaming.rs` test).
- `cargo test` = **436 unit + 7 integration green, zero warnings**.

### UX refinements — thinking time, code collapse, review picker & attachment detach (2026-10-27)

- **Long-code collapse**: `markdown_view::render_code_block` caps bodies at
  `CODE_BLOCK_MAX_LINES = 20` + dim `… +N more lines` footer (highlighting on
  the shown slice only); `streaming.rs` height estimates match the cap.
- **Real thinking time**: `GeminiClient::stream_generate` emits
  `StreamChunk::{Text, Thought}` (thoughts never pollute answer text);
  `thinking_ms` = first thought → first answer token (tool-only rounds:
  thought → round end; `None` without thoughts). `ChatEvent::ThoughtDelta`
  drives a live dim preview in the zone; committed messages show
  `· ⏳ {d} think` in the assistant header and a footer chip before the
  model (`theme::HOURGLASS` added).
- **Tool perf**: `ChatEvent::ToolCallsUpdated(Arc<Vec<ToolCallEntry>>)`
  (was a deep clone per broadcast); `tcp_nodelay(true)` on the HTTP client.
- **`/review` picker + focus**: bare `/review` opens a scope picker
  (`PickerKind::{Review, ReviewCommit, ReviewBranch}`, commits/branches
  prefetched on the blocking pool); `split_review_args(arg)` consumes the
  target and passes the rest as focus to `build_review_prompt_with_focus`
  (`### 🎯 Review Focus` section); review snippet instruction made
  language-neutral ("actionable fenced code snippets").
- **Attachment detach**: `file_attachments::attachment_ref_spans` (byte
  spans + display refs, deduped — chips are the draft's single source of
  truth); `InputState::{attachment_spans, detach_attachment,
  attachment_chip_lines}` + `Alt+1..9` key arm; chips render above the
  input in the zone.
- **System prompt**: "Terminal output economy" section in
  `BASE_INSTRUCTIONS` (long code → files via tools; inline code < ~20 lines).
- Headless `parse_cli` restructured for clippy `never_loop` (semantics
  unchanged).
- `cargo test` = **450 unit + 7 integration green**; `cargo check` clean,
  clippy deny-clean.

### Model-decided self-review — `think_again` & `/redo` (2026-10-28)

The model now decides how much to think: a `think_again` control tool grants
one extra full agent round per call (4/turn budget), replacing a first
command-driven `/think n` prototype (fully reverted — `ui/status_bar.rs` again
byte-identical to HEAD). `/redo [what was wrong]` re-solves a buggy delivered
answer from scratch.

- **`tools/definitions.rs`**: `CONTROL_TOOLS` catalog (Rust-only, outside the
  TS map) + `tool_declarations_with_control()` (9 tools) for turn drivers;
  TS-parity `tool_declarations()` stays at 8; `get_tool_info` resolves both
  surfaces (UI rows get the ♻ icon).
- **`tools/executor.rs`**: `think_again` acks instantly — ungated, no
  filesystem access.
- **`chat.rs`**: `RETHINK_MAX_ROUNDS = 4` + budget-aware
  `rethink_response(ordinal, reason)` (round count, echoed focus reason,
  finalize directive past the cap) rewritten into the tool-call slots inside
  `continue_with_tools`; engine refactor — tool loop extracted to
  `continue_with_tools` (`ToolLoopEnv`), finalize via `commit_assistant_bubble`
  (`TurnIdentity`); `/redo` helpers (`last_exchange`, `build_redo_prompt`).
- **`config/modes.rs`**: `SELF_REVIEW` extended with the think_again protocol
  (when to call, when NOT to call, granted-round obligations).
- **`services/goal_engine.rs`**: goal rounds expose `think_again` for
  milestone re-verification.
- **`app.rs` + `config/commands.rs`**: `/redo` slash arm (alias `/retry`);
  15-command catalog.
- Tests: `think_again_acks_without_touching_fs_or_gate`,
  `control_tool_declared_and_separate_from_ts_parity_surface`,
  `rethink_grant_includes_budget_and_focus`,
  `rethink_grant_denies_past_the_cap`, `redo_registered_with_alias`.
- `cargo test` = **460 unit + 7 integration green**; `cargo check` clean,
  zero warnings; clippy too-many-args fixed via the parameter grouping.

*Agents: finish by reporting files changed, tests added/passing (`cargo test`),
and any interface gaps or deviations.*
