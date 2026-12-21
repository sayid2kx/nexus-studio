# 📈 Improvements & Changelog — nexus-rs

A record of the port's milestones, refinements beyond behavioral parity, and a
roadmap. The behavioral baseline is the TypeScript original
([`../nexus-cli`](../../nexus-cli)); where the two differ, this page explains
why.

---

## 1. Changelog

### Dual interactive clients and terminal UI refresh (2026-12-21)

- **Terminal UI retained as a product feature**: `nexus-tui` is the native
  Ratatui client in `src/tui/`, with a dark charcoal and orange palette,
  Ask/Plan/Build mode navigation, a two-column home screen, and a Build
  workbench for Diff, Tests, Plan, and Files.
- **Web and terminal can run together**: both interactive clients connect to
  the same Rust backend and reflect the same workspace session. The server's
  turn latch serializes generation. `bun run studio` launches the backend,
  browser app, and TUI; the one-shot `nexus` CLI remains available for shell
  automation and piped prompts.
- **Documentation split by surface**: `TERMINAL_UI.md` covers the native
  client, `WEB_UI.md` covers browser-specific behavior, and `ARCHITECTURE.md`
  describes their shared engine and transport.

### Hot-path performance & backend hardening pass (2026-12-07)

Measured with `cargo bench --bench hot_paths` (best of 9, release profile):

| Hot path | Before | After | Change |
|---|---|---|---|
| sanitize tool output (ANSI, 4 KiB) | 39.29 µs | **5.13 µs** | **7.7×** |
| sanitize tool output (clean, 3 KiB) | 3.06 µs | **1.72 µs** | 1.8× |
| sanitize model text (2 KiB) | 3.21 µs | **~1.9 µs** | 1.7× |
| sse payload → round | 2.24 µs | **~0.47 µs** | ~4.7× |
| pump: queue → SSE frames | 288.33 ns/delta | **67.08 ns/delta** | **4.3×** (2000 deltas → 2 frames, was 9) |
| sse framing (200 B reads) | 9.86 µs | 7.97 µs | 1.24× |
| envelope: stream delta | 223 ns | 173 ns | 1.29× |

- **`sanitize_tool_bytes` without regex** (`utils/tool_output.rs`): the OSC/CSI
  `replace_all` passes are replaced by a single left-to-right byte scanner
  (run copies, OSC terminated by BEL or `ESC \`, CSI `[0-9;]*[A-Za-z]`, C0
  filtering). Exact parity with the regex implementation is enforced by a
  differential test over edge cases plus 2000 deterministic generated inputs.
- **Zero-allocation clean chunks** (`utils/model_text.rs`):
  `sanitize_model_text` now returns `Cow<'_, str>` - the common clean chunk is
  borrowed - and the leak-marker scan dispatches on `n`/`N` bytes instead of
  comparing an 8-byte window at every position.
- **Typed SSE payloads** (`gemini/client.rs`): `apply_payload` deserializes one
  borrowed `PayloadWire` instead of building a `serde_json::Value` DOM per
  streamed event; all collectStream semantics (usage, finishReason,
  PROMPT_BLOCKED, thought parts, function-call dedupe, thought signatures)
  are unchanged and covered by the existing suite.
- **Producer-side delta coalescing** (`chat.rs::ChatEventQueue`): adjacent
  `StreamDelta`/`ThoughtDelta` events merge into the queue tail (reusing its
  `String` capacity) while below the soft cap, so the backlog no longer grows
  one allocation per streamed chunk. Consumer-side coalescing output is
  unchanged; the hard-cap eviction test now exercises real eviction.
- Verified: `cargo test` **504 unit + 5 integration**, `cargo clippy
  --all-targets` **0 warnings**, `tsc --noEmit` clean, web suite **139
  passed**.

### Browser performance pass — lazy KaTeX, streaming scan throttle (2026-12-07)

- **KaTeX out of the entry bundle** (new `components/MathBlock.tsx`): every
  KaTeX import now lives in one module behind `React.lazy` boundaries, and
  `rehype-katex` was replaced by routing remark-math's own
  `<code class="language-math …">` / `<pre>` output through the existing
  markdown component overrides (`code` → `MathInline`, `pre` → `MathDisplay`)
  — no extra tree walk. **First-load JS for `/`: 1.89 MB → 1.33 MB (-28%)**,
  measured from the prerendered HTML's script list. The Chrome LaTeX probe
  passes unchanged (10 KaTeX elements, display blocks, currency protection,
  source toggle, zero overflow at 1440/768/390). `rehype-katex` dropped from
  the dependencies.
- **Codex artifact scan throttle** (`lib/store.ts`): the O(draft) artifact
  extraction that ran on every 50 ms delta flush in Build mode now runs at
  most every 500 ms while streaming, immediately when a fence closes, and
  always on the forced flush before a non-delta envelope.
- **Touch targets** (`components/BlockShell.tsx`): block header buttons are
  32 px on coarse pointers (28 px with a mouse), clearing the last
  `audit:ux` touch findings (only a pre-existing minor Scratchpad flow note
  remains).
- Verified: `tsc --noEmit` clean, web suite **139 passed**, `next build`
  clean, Chrome UX audit across 8 viewports and the LaTeX probe pass.

### Welcome Screen, Floating Composer & Rail Hardening Pass (2026-11-23)

- **Welcome Screen Redesign**:
  - Unboxed, peaceful canvas presentation: completely removed the boxed card container, the all-caps "WORKSPACE" label, and the meta chips row.
  - Replaced the 2×2 card grid with a quiet list of suggestions connected directly by The Thread:
    1. *Build a feature* — "Architect it, run the tests, review the diff"
    2. *Design a system* — "Weigh trade-offs and draft specs or RFCs"
    3. *Find a root cause* — "Investigate panics and reproduce race conditions"
    4. *Write documentation* — "Guides, design docs and manuals"
  - Interactive keyboard injection: pressing keys `1` to `4` (or clicking) immediately populates the composer with the corresponding prompt and focuses the input.
  - Workspace facts: clean branch (`master`) and folder (`nexus-rs`) line under the title.
- **Floating Composer Dock Overhaul**:
  - Floating 22px rounded glass dock with single quiet chip row (`Flash Lite ⌵`, `Coding ⌵`, `Auto ⌵`).
  - Single streamlined Send button (`↑` up-arrow) with error-colored Stop square during active turns.
  - Quick-action buttons: `[/]` (slash palette), `[#]` (symbols), and `[📎]` (file attachment).
  - Updated placeholder to "Ask Nexus to plan, build or review".
- **Status Line Enhancement**:
  - Relocated green "API Connected" status indicator from welcome hero to a dedicated dot in the status bar (`bg-ok` when valid, `bg-attn` when missing).
  - Increased font size to standard 12px (`text-xs`) across all status line elements (model, context gauge, and permissions state).
- **Bug Fixes**:
  - **Model/Mode Chip Sync Bug**: Resolved issue where the mode chip displayed "General" while the welcome hero displayed "Coding". Header segmented control now maps "Chat" to "Coding" (`code`), ensuring 100% synchronization.
  - **Rail Avatar Overlap Bug**: Relocated and padded the avatar badge at the bottom of the 56px Rail with a guaranteed 10px vertical clearance above the status bar baseline.
- **Audit Verification**:
  - Playwright Google Chrome verification test suite (`welcome-redesign-audit.ts`) asserts all elements, removed artifacts, keyboard shortcuts, and contrast in both dark and light modes.

### Port landing — agents A–H2

The port was executed module-by-module by eight agents (A `config`, B `tools`,
C `utils-core`, D `attachments`, E `services`, F `gemini`, G `markdown-ui`,
H1 `bottom-ui`, H2 `status-ui`) under the contract in
[`AGENTS.md`](../AGENTS.md):

- All `*.test.ts` counterparts became Rust `#[cfg(test)]` suites (string-locks
  enforce verbatim texts, caps, and truncations).
- Integration sequence landed the engine shell: turn lifecycle → event loop →
  real entry (`main.rs`) → docs.

### Post-integration fixes

- **Live streaming** — prompt turns run as spawned tasks (previously awaited
  inline, starving the event loop); the answer renders chunk-by-chunk, the
  spinner stops at the first token, and `thinking_ms` reports genuine
  first-token latency; the no-API-key path still emits `TurnFinished`.
- **Suggestions** — `refresh_suggestions` runs whenever the input value
  changes (plain typing used to skip it), so the `/`-command popup works while
  value-change gating keeps arrow-key highlight manipulation intact.
- **Thought signatures** — `Part.thoughtSignature` / round `text_signature`
  are captured from SSE payloads and replayed on model turns, fixing Gemini ≥3
  HTTP 400 `Function call is missing a thought_signature` in multi-round
  tool loops.
- **Esc-to-stop** — `ChatEngine.turn_cancel` (refreshed per turn,
  `parking_lot::Mutex<CancellationToken>`) threads into
  `GeminiClient::stream_generate`, which breaks the SSE loop gracefully and
  returns the partial round as `Ok`; goals abort-check before the generic
  iteration-error path. Cancellation is never rendered as a pipeline error.
- **Non-TTY hardening** — input/terminal-raw handling gated behind
  `stdin_is_terminal()` (parity with `process.stdin.isTTY`); piped runs render
  and drain engine events instead of panicking.

### Flicker-free paint & frame-stack elimination

- `draw()` accumulates the frame in a `BufWriter` (line-buffered `Stdout`
  previously flushed per `"\r\n"`, exposing mid-paint blanks) and brackets
  frames with DECSET 2026 synchronized output.
- Every painted row is hard-clipped to terminal width grapheme-wise — no
  renderer can overflow into a wrap row and corrupt scroll accounting.
- Anchors (`zone_top`, paint start) clamp to the viewport; queued engine
  events coalesce into one frame per loop pass; `Event::Resize` marks the
  frame dirty.

### UI refinements

- **Tool-call UI refresh** — category chips replaced by a single
  risk-colored dot per row; multi-line args collapse (`(+N more lines)`); live
  output preview caps at 3 rows (full output via `Ctrl+O`), error bodies dim
  red.
- **Permission prompt refresh** — divider + tool chip take the tool's danger
  color; highlighted choice bold, unselected rows recede.
- **Tips toast removed** — `ShortcutToast` is no longer wired into the frame
  (module retained for the port record). The TS app shows shortcut hints; the
  Rust UI intentionally stays calmer. Deviations from parity are recorded on
  this page.
- **Multiline tool args** — `edit_file` `old_text`/`new_text` and
  `write_file` `content` render as labeled diff-style blocks capped at 3
  lines; args pass `sanitize_tool_bytes` so escape sequences cannot inject
  terminal control characters into a frame.
- **Obsidian frost restyle** (`ui/theme.rs`) — new design system: deep-slate
  field (`TEXT #D9E4F6`, `BORDER #2C3B55`), frost-teal `#45E3C8`,
  frosted-violet `#B48CF2`, warm amber `#E9B45A`; `❯` chevron prompt, `◆ nexus`
  rails, `·` separators, gradient wordmark. Engine shell, signatures, and
  layout math untouched. (Ink client has no equivalent — Rust-side identity
  pass.)
- **Sessions picker pagination** (`ui/picker.rs`) — lists longer than 10
  render one page at a time with `« Previous 10` / `Next 10 »` navigation rows,
  `←/→` page flipping, `PgUp/PgDn` jumps, per-page number mapping, and a
  `page x/y` header marker; small lists stay byte-identical. The interactive
  `/sessions` picker loads up to 100 sessions (was 15); `/sessions list`
  keeps its 15-row cap. Fixed `+ Start New Chat Session`, which used to
  submit a pseudo-id that could never exist in MongoDB.
- **Multi-row markdown tables** (`ui/markdown_view.rs`) — overflowing data
  cells wrap onto extra physical lines with column structure preserved
  (headers keep one-line ellipsis truncation); row separators appear only when
  wrapping occurs; single-line tables remain byte-identical to the TS render.

### v0.2.0 — SOTA harness upgrade (2026-10-27)

Claude-Code-class harness features layered on top of the 1:1 port; the
TS-parity surface stays untouched:

- **Project memory** (`services/project_context.rs`) — `NEXUS.md` discovery
  (fallbacks `AGENTS.md`/`CLAUDE.md`/`GEMINI.md`, then git root), cached read
  behind an explicit invalidation, system-prompt injection. `/init` asks the
  model to generate the file (write gated through the permission prompt);
  `/memory` opens it in `$EDITOR` and reloads the cache on save.
- **Context compaction** — `CONTEXT_WINDOW_TOKENS = 1_048_576`; the status rail
  shows `ctx %` (amber ≥80%, red ≥92%); a one-shot warning fires at 80% and the
  transcript auto-compacts at 85% (`/compact` forces it). The summary rides in
  the system prompt — history, visible transcript and persisted sessions are
  untouched. `build_gemini_history_opts(messages, keep_trailing_user)` was
  added because the builder pruned the compaction/shell-carrier user turn
  otherwise.
- **Checkpoints + `/undo`** (`services/checkpoints.rs`) — gated file
  write/edits snapshot previous bytes to `~/.nexus-cli/checkpoints/`
  (collision-proof `{millis}_{uuid8}_{basename}` names, ring-pruned to 50);
  `/undo` toggles by re-snapshotting the current state before restore.
- **Shell passthrough** — `! <command>` runs via the tool executor's command
  machinery: combined streams + status, 8k model cap / 4k display cap,
  sanitized output committed as the next turn's context.
- **Headless mode** (`src/headless.rs`) — `-p/--prompt` (incl. `-` for stdin),
  `--version`, `--help`; auto-approve gate resolves every gated call `Once`
  (never persisted) so nothing parks without a UI; streamed answer → stdout,
  notices → stderr, failures exit `1`.
- **Terminal polish** — bracketed paste enable/disable around the TUI
  lifetime (`\x1b[?2004h/l`) with an `Event::Paste` path; readline keys
  `Ctrl+A/E/U/K/W`; rich welcome header (`cwd · git ⎇ branch · mode · key ·
  🧠 memory`, hidden below 60 cols).

### v0.2.1 — thinking time, code collapse, review picker & attachment detach (2026-10-27)

Daily-use UX gaps closed on top of the frozen parity surface; the engine
shell, texts and caps stay untouched.

- **Long-code collapse** (`ui/markdown_view.rs`) — fenced code blocks longer
  than `CODE_BLOCK_MAX_LINES = 20` render the head plus a dim `… +N more
  lines` footer; syntax highlighting runs on the shown slice only (a genuine
  render win for 100–1000-line dumps). `streaming.rs` height estimates cap to
  match, so the layout never over-reserves for a body that will be collapsed.
- **Real thinking time** — `GeminiClient::stream_generate` now emits
  `StreamChunk::{Text, Thought}`: reasoning summaries stream as `Thought`
  deltas and never pollute the answer text. `chat.rs` measures thinking as
  **first reasoning byte → first answer token** (tool-only rounds: thought →
  round end; no thoughts streamed → no chip — never a turn-start timer
  posing as thinking). `ChatEvent::ThoughtDelta` drives a live dim preview
  in the dynamic zone; committed messages show `· ⏳ {d} think` in the
  header and a footer chip before the model (`theme::HOURGLASS`).
- **Tool-call broadcast perf** — `ChatEvent::ToolCallsUpdated` carries
  `Arc<Vec<ToolCallEntry>>` instead of a deep clone per broadcast, and the
  HTTP client sets `tcp_nodelay(true)` (the user chose Rust for performance).
- **Interactive `/review`** — bare `/review` opens a scope picker
  (`Changes` / `Staged` / `HEAD commit` / `Last 3 commits` / `Pick a commit…`
  / `Pick a branch…`) with 30 recent commits and branches prefetched on the
  blocking pool; `split_review_args` consumes the target and hands
  everything after it to a `### 🎯 Review Focus` prompt section (free text
  on the default target works too; the user summary gains `· 🎯 {focus}`).
  The review snippet instruction is now language-neutral ("actionable fenced
  code snippets").
- **Attachment detach** — chips derive from the draft's `@refs`
  (`file_attachments::attachment_ref_spans`: byte spans + display refs,
  deduped like attach-time; no dual state, no filesystem IO) and render
  above the input (`📎 1· a.rs · 📎 2· b.ts · Alt+1..9 detach`);
  `Alt+1..9` splices the nth token out (`InputState::detach_attachment`) —
  the grapheme-indexed caret stays on its visible character.
- **System prompt** — a "Terminal output economy" section in
  `BASE_INSTRUCTIONS` tells the model that long code belongs in files
  (`write_file`/`edit_file`) and inline code stays under ~20 lines,
  matching the renderer's collapse cap.
- **Headless CLI parser** — `parse_cli` restructured (clippy `never_loop`
  deny-lint; semantics unchanged: only the first argument is examined).

### Model-decided self-review — `think_again` & `/redo` (2026-10-28)

First deliberate **Rust-only** engine behavior beyond the frozen parity surface
(like the v0.2.0 features). The gap: a single reasoning pass could commit an
unverified draft, and a buggy answer required re-typing the prompt by hand. A
first command-driven `/think n` prototype was fully reverted in favor of
model-decided rethinking — no user command, no depth guessing.

- **`think_again` control tool** (`CONTROL_TOOLS` in `tools/definitions.rs`) —
  the model decides when its previous answer is not good enough (complex
  multi-part requirements, tricky logic that must compile and run, a suspected
  bug or a better structure) and calls it to grant one more full agent round
  (thinking + tools) inside the same turn. Declared to turn drivers via
  `tool_declarations_with_control()` (9 tools); the TS-parity
  `tool_declarations()` (8) stays byte-identical to the port contract.
- **Budget-aware ack** (`chat::rethink_response`) — each grant costs one extra
  agent round; past `RETHINK_MAX_ROUNDS = 4` per turn the ack flips to a
  finalize directive so the loop cannot run away. The model's one-line focus
  `reason` is echoed back into the granted round. The executor acks the call
  instantly, ungated (no filesystem access), and the chat engine rewrites the
  slot output so the UI row and the function response agree. The tool loop's
  10-iteration cap stays the outer bound; `Esc` interrupts mid-rethink.
- **System prompt** — the `SELF_REVIEW` section in `config/modes.rs` gained
  the think_again protocol: when to call, when *not* to call, and the
  granted-round obligations (re-verify every requirement; output the complete
  corrected solution under a `♻ Rethink` header + `Changes:` list, or finish
  plainly / `VERIFIED`).
- **Goal engine** — `/goal` rounds expose `think_again` too, letting the model
  spend an extra self-review round on a milestone it is unsure about.
- **`/redo [what was wrong]`** (alias `/retry`) — the user-facing complement
  for answers already delivered: re-solves the most recent prompt from scratch
  with the previous answer branded flawed and the user's feedback riding along
  (`chat::last_exchange`, `build_redo_prompt`); slash catalog at 15 commands.
- **Engine refactor** — the agent cycle extracted to `continue_with_tools`
  (`ToolLoopEnv`: slots + tool context + cancel token) and bubble finalize to
  `commit_assistant_bubble` (`TurnIdentity`); identical chat-canvas semantics
  before/after the split.
- **New tests** — executor `think_again_acks_without_touching_fs_or_gate`,
  definitions `control_tool_declared_and_separate_from_ts_parity_surface`,
  chat budget tests (`rethink_grant_includes_budget_and_focus`,
  `rethink_grant_denies_past_the_cap`), catalog `redo_registered_with_alias`.

---

### Universal computer-work system prompt — Skill Calibration + capability maps (2026-11-05)

Nexus Studio is a general computer-work harness (programming in every sector,
office documents, writing, data, automation) for users of every skill level
and language. The browser and terminal clients use this shared engine
contract. The system prompt was reorganized around it. TS-parity sections and
string-locks are untouched; everything new is Rust-native and composed into
all five modes.

- **Skill calibration — `USER_CALIBRATION`** (first section after
  IDENTITY): the model infers the user's expertise from explicit statements,
  vocabulary, error literacy, request structure and register —
  **per domain**, not per person. Beginners get the assistant driving
  (~90% of decisions: one boring default, named reason, teaching cadence,
  numbered execution-order steps); intermediates get a ≤3-option trade-off
  split; experts get their instruction treated as the specification (peer
  register, no teaching mode, disagree at most once with evidence). Ends
  with "reading the room" recovery behaviors.
- **Domain map — `DOMAIN_EXPERTISE`**: how to choose (the universal
  ladder: user constraints › project constraints › boring-mainstream ›
  fewest moving parts › named escape hatch), then per-sector defaults with
  decision criteria — web frontend/backend, SSR-vs-SPA-vs-static, mobile
  (Android/iOS/Flutter/React Native+Expo/KMP/MAUI), desktop, embedded/IoT/
  robotics (ROS 2, PlatformIO, Zephyr/FreeRTOS), GPU/HPC (CUDA, WebGPU,
  MPI/OpenMP/SLURM), data science (pandas/sklearn/DuckDB), data layer
  (Postgres default, ORMs, migrations), DevOps, security baseline, and
  general computer assistance (batch/automation discipline).
- **Scaffolding — `PROJECT_BOOTSTRAP`**: universal greenfield order
  (constraints → `git init` → official generator → checks before features →
  vertical slice), exact commands per stack (Vite/React, create-next-app,
  create-vue, `sv create`, Astro, venv+FastAPI, Django, Spring Initializr
  curl, Go, Cargo, Flutter, Expo, PlatformIO, ROS 2, CUDA/PyTorch cu121,
  python-docx/openpyxl/python-pptx), layout conventions, and the
  "building WITH the user" protocol (their constraint wins; suggest, don't
  block; decisions captured in the README).
- **Office deliverables — `DOCUMENT_WORK`**: universal generate→reopen→
  verify pipeline for .docx/.xlsx/.pptx/.pdf/.csv/.txt (python-docx,
  openpyxl, python-pptx, pandas, pandoc, LibreOffice headless, pypdf) —
  templates are filled, never rebuilt; binary artifacts are reopened before
  "done" is claimed (`QUALITY` gained the matching artifact-verification
  rung).
- **Multi-lingual protocol — `MULTILINGUAL_PROTOCOL`** (after `TONE`):
  reply in the user's language throughout; code/commands stay English even
  inside non-English prose; deliverables follow locale conventions
  (dates/numbers/currency/RTL/CJK); translation preserves structure and
  glossary; natural phrasing over literal rendering; UTF-8 round-trip
  verification.
- **Product coupling**: IDENTITY broadened to the full computer-work
  spectrum; `TONE` rule 10 binds register to calibration; `QUALITY` gained
  artifact verification; `BROWSER_WORKSPACE` gained "final deliverables are
  files"; `General` mission now names document/writing work as
  first-class; `EXPLORATION`'s corrupted quoting line rewritten.
- **Size budget**: prompt cap raised 40 KB → 80 KB (largest mode ~71.3 KB ≈
  17.8k tokens, 1.8% of the 1M-token window); new tests pin the capability
  map into every mode, calibration→map ordering, multilingual placement
  between TONE and BROWSER_WORKSPACE, and absence of stray `{{` template
  markers in the new sections. `cargo test` = 347 unit + 5 integration green.

### Testing doctrine — `TESTING_STRATEGY` (2026-11-05)

A product is its expectations, and each expectation needs a guard. The
system prompt gained a dedicated testing section between `QUALITY` and
`SELF_REVIEW` in every mode, built around one principle: **a test is an
executable statement of a user-visible expectation** — if its failure names
no harmed user, the test is noise.

- **The expectation ladder** — 18 test types, each mapped to whose
  expectation it protects, per-stack tooling, and when to write it: unit,
  integration, contract, component/UI, E2E journeys, acceptance/BDD, visual
  regression, accessibility, property-based, snapshot/golden, regression
  (every bug fix — no exceptions), performance/load, security, migration,
  chaos, HIL/SIL for embedded, Gazebo simulation for robotics, and golden
  artifact reopening for generated office documents.
- **Per-domain playbooks** — web frontend (role/text queries, user-event,
  Playwright journeys, axe), web backend (real/containerized DB, contract
  snapshots, load tests), mobile (unit + emulator journeys + permission
  flows), embedded (host-unit, SIL/QEMU, HIL timing, driver fakes), robotics
  (recorded-data unit tests, rosbag replay, real-target confirmation), GPU
  (CPU-reference parity, compute-sanitizer, perf gate), data/ML (data
  invariants, seeded metric regression), documents (open the docx/xlsx/pptx/
  pdf — structural assertions are the test suite), multi-lingual
  (pseudolocalization, per-locale smoke, RTL, UTF-8 round-trip).
- **Eleven rules that matter** — behavior over implementation, pyramid
  follows risk, red-first regression tests, edge cases are the user's real
  inputs, error paths are features, determinism or death, coverage is a
  floor not a verdict, CI blocks red, weakening a test to go green is
  forbidden, test the artifact not the intention, characterize untested
  code before changing it. Plus the TDD loop and cost discipline (one
  strong test per behavior, never a vanity suite).
- Composition/tests: inserted after `QUALITY` in all five modes; pins into
  the capability-map test, a new `testing_strategy_follows_quality_before_
  self_review` ordering test, and the template-marker guard. Prompt cap
  raised to 80 KB (~71.3 KB largest ≈ 17.8k tokens). `cargo test` = 348
  unit + 5 integration green.

### v1.1.0 — Performance Booster & Architecture Hardening Pass (2026-11-08)

A comprehensive performance, memory, and responsiveness optimization pass across both the Rust backend and Next.js frontend:

1. **Rust Core Sanitizer Fast-Paths**:
   - `sanitize_model_text` (`src/utils/model_text.rs`): Added zero-regex fast-path exits for clean streaming chunks. The sanitizer avoids 4 expensive regex DFA runs (`LEAK_LINE`, `LEAK_TAIL`, `BLANK_RUN`, `EDGE_BLANKS`) when text lacks leak markers and blank runs, dropping chunk sanitization time from **8.41 µs** to **2.66 µs** (a **68% latency reduction**).
   - `sanitize_tool_bytes` (`src/utils/tool_output.rs` & `src/tools/executor.rs`): Replaced unconditional 3-pass regex executions with character-level byte-gated filtering. Clean and standard ANSI text avoids OSC/CSI regex sweeps.
2. **Gemini History & Replay Optimizations**:
   - `push_truncated` (`src/gemini/history.rs`): Slices text using byte-length bounds and `char_indices().nth()`, eliminating double UTF-8 decoding and char-by-char vector reallocations.
   - `args_equal` (`src/gemini/client.rs`): Replaced `serde_json::to_string` serialization on every function call with direct structural `serde_json::Value` comparison.
3. **Async Task Isolation & Non-Blocking I/O**:
   - Directory hierarchy scanning (`build_tree` in `src/utils/tree.rs` and `src/web/routes.rs`) was moved to Tokio's blocking threadpool (`tokio::task::spawn_blocking`), preventing synchronous filesystem traversal from starving async SSE worker threads.
   - File preview reading (`get_file_read` in `src/web/routes.rs`) is capped at 1MB to prevent high memory spikes when inspecting large repository files.
   - Directory entry sorting switched from `sort_by(to_lowercase())` (O(N log N) string allocations) to `sort_by_cached_key` (O(N) allocations).
   - `normalize_path` (`src/utils/file_attachments.rs`) now borrows `&str` path segments directly without heap-allocating `String` components.
4. **Frontend Shiki Highlighting & Table Pipeline**:
   - `highlighter.ts`: Added a 200-entry in-memory LRU cache (`htmlCache`) and synchronous lookup (`getCachedHighlight`). Previously highlighted code blocks re-render instantly without re-invoking the JavaScript regex grammar engine.
   - `Markdown.tsx`: `CodeCard` initializes highlighted state immediately from cache on first mount, eliminating layout shifts and the 120ms debounce delay for cached blocks.
   - `markdown.ts`: Added an early delimiter hyphen check (`!markdown.includes("---")`) to `repairCompactPipeTables`, bypassing line splitting and regex parsing on plain text containing pipe characters.
   - `webui` React 19 / Next.js 16 lint clean: Fixed cascading effect renders across `ExportModal`, `FileExplorer`, `StatsModal`, and `TemplatesModal`, and added strict TypeScript interfaces for voice recognition.

### v1.2.0 — Nexus Studio Design Guideline v1.0 & Zero-Emoji Hardening (2026-11-23)

Comprehensive visual and architectural upgrade bringing `webui/` into 100% strict adherence with the **Nexus Studio Design Guideline (Version 1.0, November 2026)**:

1. **Calm Palette & OKLCH Semantic Tokens (`webui/app/globals.css`)**:
   - Two voices of color: **Cool Tide** (`--live`) strictly for active agent execution; **Warm Brass** (`--attn`) strictly for waiting user decisions.
   - Graphite and bone neutrals (`canvas`, `surface-1`, `surface-2`, `surface-3`, `surface-inset`, `line`, `line-strong`, `field-edge`). Brand gradients and purple washes eliminated.
   - Signature animations: 1.9s non-linear RunLine sweep (`anim-runline`) and 1.8s live pulse (`anim-live-pulse`).
2. **Dual-Typeface System & Strict Radii Scale**:
   - Google Fonts `Instrument_Sans` (`--font-sans`) for chrome and assistant prose; `JetBrains_Mono` (`--font-mono`) for code, tokens, line numbers, and tabular data.
   - Radii ladder: 4px (`rounded`) keycaps, 6px (`rounded-md`) buttons/inputs, 8px (`rounded-lg`) menus/controls, 12px (`rounded-xl`) panels/cards, 16px (`rounded-2xl`) dialogs/sheets, 22px (`rounded-[22px]`) floating composer dock.
3. **Zero-Emoji Chrome Compliance (Section 8)**:
   - 100% of emojis eliminated from chrome navigation, mode selectors, router chips, and slash command suggestions. Replaced with Lucide SVG icons (stroke width 1.5) and clean monochrome typographical glyphs.
4. **Shell & Responsive Ergonomics**:
   - **Header**: 44px height, inline session renaming, 32px segmented pillar switcher (`Chat`, `Plan`, `Build`), run-state indicator (`Working`, `Waiting for decision`, `Idle`), 1px RunLine, and `⌘K` palette trigger.
   - **Rail**: 56px wide vertical dock expanding to 232px on hover/pin, 2px tide active indicator, hosting Sessions, Codex Canvas, Git Review, File Explorer, Tasks & Goals, Scratchpad, theme toggle, and shortcuts modal. On mobile (< 768px), transitions to a 56px bottom navigation bar.
   - **Floating Composer Dock**: 22px radius, centered, `max-w-[48rem]`, positioned `bottom-16 md:bottom-11` inside the workspace column, eliminating tablet-768 overlap with Rail buttons. Inverted neutral primary Send button, ember Stop button, drag-and-drop file attachment, `@` file chips, `#` symbol injection, router path selector.
   - **Status Line**: 28px bottom status line (`hidden md:flex`), interactive model toggle and context gauge buttons with full 28px touch targets meeting WCAG 2.5.8.
   - **The Thread**: 1px hairline connecting turns with multi-state nodes (Live Tide pulse, Warm Brass waiting, Solid Graphite user turn, Ring assistant turn, Dotted system notice).
   - **Component Gallery**: Live reference surface at `/gallery` showcasing all tokens, buttons, inputs, thread nodes, cards, and diffs.
5. **Automated Verification**:
   - `bun run audit:ux`: **0 findings across all 8 device viewports** (desktop-1920 down to mobile-360).
   - `bun run audit:visual`: **0 contrast issues across 8 surfaces × 2 themes**.
   - `bun run audit:connecting`: PASS (connecting hero verified, never blank void).
   - `bun run audit:markdown`: PASS (GFM 5×4 table rendered as semantic `<table>`).
   - `bun test`: **67 passed, 0 failed**.
   - `tsc --noEmit`: **0 type errors**.
   - `cargo check`: **0 errors (0.16s)**.
   - `next build`: clean production build.

---

## 2. Benchmark & Performance Notes (port debt paid)

### Measured Hot-Path Micro-Benchmarks (Release Profile, Best of 9)

| Hot Path | Before Pass | After Pass | Delta / Improvement |
|---|---|---|---|
| **sanitize model text** | `8.41 µs/op` | **`2.66 µs/op`** | **3.16x faster (-68.4% time)** |
| **pump: queue -> SSE frames** | `116.32 ns/op` | **`100.85 ns/op`** | **15.3% faster (227 MiB/s throughput)** |
| **envelope: stream delta** | `231.00 ns/op` | **`188.00 ns/op`** | **18.6% faster** |
| **envelope: tool snapshot (8)** | `7.24 µs/op` | **`6.41 µs/op`** | **11.5% faster** |
| **sse framing (200B reads)** | `9.84 µs/op` | **`8.90 µs/op`** | **9.6% faster (1,170 MiB/s)** |
| **Shiki code re-highlight** | `~27.5 ms/op` | **`< 0.05 ms (sync cache)`** | **> 500x faster (0ms flicker-free)** |

The port exists to remove the TS runtime's costs; the contract lives in
[`AGENTS.md`](../AGENTS.md) §4 and is enforced in review:

| Area | TS (nexus-cli) | Rust (nexus-rs) | Benefit |
|---|---|---|---|
| **Hot paths** | `concat`/string allocs per line | `String::with_capacity` + `push_str` | zero allocation in per-chunk/per-line loops |
| **Regexes** | compiled at call sites | `once_cell::Lazy` precompiles | no re-compilation per call |
| **SSE consumption** | per-chunk string concat in JS | raw `b'\n'` split, payload owned once, self-shrinking scratch | no re-copies, bounded memory |
| **Tool output** | JS array caps | byte-level ring buffers with TS caps | bounded memory for unbounded stdout |
| **Workspace index** | re-walks per render | `parking_lot::RwLock` + `once_cell::Lazy` cache, explicit invalidation | cheap repeats |
| **Rendering** | React reconciler + Yoga layout | pure `(input, width[, now]) -> Vec<Frame>` functions, pre-measured via `unicode_width` | no framework overhead; no wall-clock reads |
| **Frames** | per-line flushes | `BufWriter` + DECSET 2026 atomic paint | zero flicker, no mid-paint blanks |
| **Tool batching** | `Promise.all` partition | `join_all` partition, same gate split | same latency win, native async |
| **Binary size** | Bun runtime, node_modules | single static binary (`lto = "fat"`, strip) | instant startup, no runtime dependency |

---

## 3. Testing

- **460 unit tests + 7 integration tests** green (`cargo test`), zero
  compiler warnings: engine lifecycle offline, binary smoke test, full UI
  pipeline composition.
- 4 MongoDB-live tests remain `#[ignore]`d (need `localhost:27017`).
- Verbatim string-lock tests keep user-facing texts, caps and truncations
  pinned to TS parity — updating UI tokens intentionally edits them.

---

## 4. Roadmap

- **Model Context Protocol (MCP)** — connect external MCP servers to augment
  the built-in tool set.
- **`/export [format]`** — transcript export to Markdown/HTML.
- **`/team` subagents** — background delegation for long-running research or
  compilation.
- **Interactive diff viewer** — inline tool diff review with patch selection.
- **Full-screen alternate-buffer mode** — optional immersive UI; the inline
  viewport stays the default.
- **Shared BSON/serde doc snapshots** — further hardening TS↔Rust session
  portability beyond the current `camelCase` mapping.
