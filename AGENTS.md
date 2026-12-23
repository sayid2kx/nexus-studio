# 🛠️ nexus-rs — Port Workbook for Agents

> **Current product architecture (2026-12-21):** this project supports a Rust
> interactive terminal UI (`nexus-tui`), a one-shot/piped Rust CLI (`nexus`),
> and a Next.js browser UI. Both interactive UIs connect to the same Rust
> backend and can be used at the same time. Terminal presentation is owned by
> `src/tui/`; browser presentation is owned by `webui/`.

> **Read me first.** This is the shared-engine and module-ownership contract
> for `nexus-rs`. The TypeScript tree remains a behavioral reference for the
> shared engine and browser client. The terminal UI is a native Rust client;
> its Ratatui views are not implemented in TSX.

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
cargo test <module_name>   # e.g. cargo test history
```

rustc 1.99.1 / cargo 1.96. Edition 2024.

---

## 1. Module ownership (STRICT)

You may **edit only** the files in your assigned row (adding new files inside
your module directory is fine). Shared files below are **locked**:

Locked (main agent only): `Cargo.toml`, `Cargo.lock`, `src/lib.rs`,
`src/types.rs`, `src/chat.rs`, `src/bin/nexus-server.rs`,
`src/services/permission.rs`, `src/gemini/types.rs`, `src/gemini/mod.rs`,
all `mod.rs` files.

| Agent | Files owned | TS source files to port |
|---|---|---|
| **A config** | `src/config/gemini.rs`, `src/config/modes.rs`, `src/config/commands.rs` | `src/config/gemini.ts`, `system-prompts.ts`, `commands.ts` + their `.test.ts` |
| **B tools** | `src/tools/executor.rs`, `src/tools/definitions.rs`, (may add `src/tools/*.rs` helpers) | `src/tools/executor.ts`, `tools/definitions.ts`, `tools/executor.test.ts` |
| **C utils-core** | `src/utils/model_text.rs`, `src/utils/tool_output.rs`, `src/utils/text.rs`, `src/utils/path.rs` | `src/utils/model-text.ts`, `tool-output.ts` (shared text and sanitizer behavior; terminal rendering lives in `src/tui/`) |
| **D attachments** | `src/utils/file_attachments.rs`, `src/utils/context_bridge.rs` | `src/utils/file-attachments.ts`, `context-bridge.ts` + `.test.ts` files |
| **E services** | `src/services/session_store.rs`, `src/services/git_review.rs`, `src/services/goal_engine.rs` | `src/services/session-store.ts`, `git-review.ts`, `goal-engine.ts` + `.test.ts` files |
| **F gemini** | `src/gemini/client.rs`, `src/gemini/history.rs`, (may add `src/gemini/sse.rs`) | `src/hooks/useChat.ts` (buildGeminiHistory + stream aggregation), `src/utils/tool-protocol.ts`, Gemini REST API semantics |
| **G web-adapter** | `src/web/*.rs` | Browser REST + SSE protocol and engine adapter |
| **H user interfaces** | `src/tui/`, `webui/app/`, `webui/components/` | Native Ratatui terminal client and browser experience (Next.js + Bun); keep presentation in its owning client |

If you need a change in a locked/type file → **do not edit it**; implement
against the documented signature and report the gap in your final summary.

## 2. Shared interface contract (already compiled, locked)

Everything agents share lives in `src/types.rs` (read it in full). Mapping of
TS shapes:

- `Message { id, role, content, model_prompt, timestamp: DateTime<Utc>, is_streaming, tool_calls: Vec<ToolCallEntry>, attachments, turn_started_at, thinking_ms, total_ms, model_id, mode_id }` — serde `camelCase` (Mongo parity).
- `HistoryItem` enum: `Welcome(WelcomeInfo) | Message(Message)`; serde tag `type` = `welcome|message`.
- `GeminiModel` (`FlashLiteLatest` default, `Hydrogen4`, `as_str()`, `parse()` accepts ids + `lite`/`hydrogen`) · `TaskMode` (`Code` default).
- `ContentBlock` enum ↔ TS flat object (variant fields documented in types.rs).
- `InlineSegment`, `Token { token_type, text }`, `TokenType`, `LanguageProfile`.
- `PermissionRequest { id, tool, action, target, preview }`, `PermissionDecision { Once, Always, No }`, `trait PermissionGate { async fn request(&self, PermissionRequest) -> PermissionDecision }`.
- `ToolContext { cwd: PathBuf, prompt: Arc<dyn PermissionGate>, questions: Option<Arc<dyn QuestionGate>>, cancel: Option<CancellationToken> }`, `ToolCall { name, args }`, `ToolResult { success, output, error, duration_ms }` (+ `model_output()`).
- `StoredSession`, `StoredSessionSummary`, `GitReviewData/Target`, `GoalState/Step`, `PickerOption`, `Suggestion` — all in types.rs.

`src/gemini/types.rs`: `FunctionDeclaration` (serde `name/description/parameters`),
`FunctionCall { name: String, args: Value }`, `Part` (text/function_call/function_response/thought_signature),
`Content { role, parts }` + helpers `user_text/model_text/function_responses`,
`GenerateRequest { model, system_instruction, tools, temperature, top_p, max_output_tokens, thinking }`,
`GenerateRound { text, function_calls, total_tokens, thought_chars, text_signature, finish_reason }`.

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
   chrono, uuid, dirs, dotenvy, unicode-segmentation, regex,
   globset, walkdir, once_cell,
   mongodb 3, parking_lot, async-trait, futures-util.
5. Stub files document the required signatures — **keep them** (names, params,
   return types); add extra `pub` items freely.
6. Guard rails from the TS AGENTS.md still apply: resilient MongoDB ops
   (never crash the backend), tool safety caps, context continuity on
   model/mode switches, and client-safe error reporting.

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
- **Browser rendering:** keep streamed markdown responsive; avoid re-running
  expensive syntax highlighting for every token; preserve full generated
  source and wrap wide tables inside their own scroll container.
- **Terminal rendering:** keep `src/tui/` cell-bounded, dark-themed, and
  responsive to streamed events; preserve keyboard access to mode and
  workbench navigation.
- **Concurrency (agent E/B at integration):** read-only tools run concurrently
  (`futures_util::future::join_all`), gated calls sequential; MongoDB saves
  fire-and-forget with a serialized save chain (already in SessionStore stub).
- Everything compiles with `cargo check` before finish; use
  `cargo clippy -- -W clippy::nursery` opportunistically, don't fight warnings.

## 5. Integration sequence (after agents land)

Current workflow: Rust `ChatEngine` + tools/services → `src/web/` REST/SSE
adapter → `webui/` and `src/tui/` clients. `bun run studio` starts the backend,
browser app, and terminal UI together; `bun run check` verifies Rust and web.

---

## Historical implementation notes

The entries below retain historical implementation details. The browser and
terminal interfaces are both supported product surfaces; `nexus` also remains
available for headless prompt workflows.

## Browser-hardening & performance pass (2026-11-02)

A senior-engineering pass over the Rust backend for the browser product.
`cargo check` is clean and the suite is green: **339 unit + 5 integration**
(5 MongoDB-live tests remain `#[ignore]`).

### Event transport — one ordered queue, no stalls

- **`ChatEventSender` → `ChatEventQueue`** (`src/chat.rs`). The old design was
  a bounded mpsc plus a side "overflow" buffer for state events. That had two
  problems: a slow consumer stalled nothing but could reorder events (a
  parked `HistoryCommitted` could overtake queued `StreamDelta`s, which the
  append-only transcript cannot survive), and the two-lane bookkeeping was
  hard to reason about. Production now uses ONE bounded, ordered
  `VecDeque` guarded by a `parking_lot::Mutex` + `Notify`: `send` never
  blocks, presentation deltas are shed once the soft cap (256) is reached,
  state-bearing events are always enqueued, and the hard cap (4 096) evicts
  the oldest with a `lagged` report rather than growing without bound.
  `Unbounded` remains for tests/embedders that own the receiver.
- **Pump batching** (`src/web/state.rs`): `pop_batch(256)` takes a burst in
  one lock; `coalesce` merges adjacent deltas and collapses superseded full
  snapshots (tool calls, tokens, thinking, todos, goals) while treating every
  other event as an ordering barrier. A 2 000-delta burst becomes ~9 SSE
  frames (bench: `pump: queue -> SSE frames`).
- **Zero-copy fan-out**: the broadcast bus carries `Arc<str>` instead of
  `String`, so N tabs clone refcounts, not JSON bodies.
- **Live-turn snapshots**: the engine owns `live_draft`/`live_thought`/
  `live_tools`; `/api/state` and the first SSE frame carry `liveDraft`,
  `liveThought`, `liveTools`, so a fresh tab or reconnect renders the
  in-flight turn instead of a bare spinner (SSE has no replay).
- **RAII turn latch** (`BusyGuard`): a panic or cancelled task no longer
  leaves the composer disabled forever; every spawn arms the guard.

### Reliability & security

- **MongoDB**: `open_connection` used to return the client even when the
  `ping` failed, poisoning the cache so every later op paid another 2.5s
  server-selection timeout. It now fails the connect, and a 15s backoff
  (`CONNECT_RETRY_BACKOFF`) suppresses retries while the database is simply
  not running — the offline unit suite dropped from ~25s to ~2.5s.
- **CORS** (`src/web/routes.rs`): `CorsLayer::permissive()` replaced with a
  predicate that accepts loopback origins (`localhost`, `127.0.0.0/8`,
  `[::1]`, any port) plus exact origins from `NEXUS_CORS_ORIGINS`. This
  backend can run shell commands with the user's privileges; any web page the
  user visits must not be able to drive it.
- **Bind guard** (`src/bin/nexus-server.rs`): non-loopback binds are refused
  unless `NEXUS_ALLOW_REMOTE=1`. The server also logs the URL and workspace
  it is serving.

### Frontend

- `webui/lib/store.ts` buffers `streamDelta`/`thoughtDelta` and commits once
  per `FLUSH_MS` (50ms) window; every non-delta envelope flushes first, so
  ordering is unchanged. This cuts markdown re-renders by roughly the token
  rate / 20.
- `state` envelopes adopt the server's live turn when this tab has not been
  watching it, while a tab that already rendered a draft keeps its copy (a
  late snapshot can never rewind it).

### Removals

- `src/utils/markdown.rs` (1 005 lines) and `src/utils/syntax.rs` (1 262
  lines) were terminal renderers with no remaining callers; deleted.
  `src/utils/tool_output.rs` keeps only `sanitize_tool_bytes` (plus tests) —
  the preview builders were TUI-only.

### System prompt

- `RESPONSE_DISCIPLINE` (was `TONE`; defined in TS, never composed) is now
  the shared **Response Discipline** section in every mode: answer-first, no
  preamble, structure follows content, receipts over recaps, one `ask_user`
  batch, never claim what the transcript cannot corroborate.
- New `BROWSER_WORKSPACE` section in every mode: what the browser renders
  (streamed markdown, tool cards, permission dialogs, todo/plan panels,
  attachment chips, session sidebar), and the rules that follow — never
  narrate tool mechanics, keep files in the workspace and summarize in chat,
  markdown/renderer constraints, never leak the harness, continuity across
  reloads, Esc/denial semantics.

### Web UI senior pass — 2026-11-03 (frontend hardening + redesign)

A Next.js-focused pass over `webui/`; `bun run check` (now = cargo check +
tsc + web unit tests), lint and production build are clean.

- **Initial JS for `/` cut ~3×**: shiki no longer ships in the entry graph —
  `lib/highlighter.ts` loads core + a JS regex engine (`forgiving`, no wasm)
  and per-grammar chunks on demand; highlight emits shiki's `light-dark()`
  so theme switches never re-highlight. ~785 KB → ~258 KB.
- **Memoized transcript**: all turn components (`UserTurn`, `AssistantTurn`,
  `SystemNotice`, `ToolGroup`, `ToolCard`, `Header`) are `memo`; markdown
  component map hoisted; `mergeHistory` parses timestamps once; scroll effect
  no longer forces layout per render.
- **Bug — question modal asked only the last question** of a multi-question
  `ask_user` batch; it now walks questions in wire order with progress dots.
- **Bug — slash palette executed on selection**: selection now inserts
  `/{id} ` (so `/review the last commit` works verbatim); bare interactive
  commands open their browser surface (`/review` picker, `/plan`/`/goal`
  forms, `/model`/`/mode` pickers, `/clear`/`/compact` confirmations,
  `/sessions` vault) instead of hitting the server's CLI usage notice.
  Verified end-to-end with headless Chromium.
- **Tool / permission / question redesign**: collapsible Tool activity group
  (live/done/failed counts + total time), two-line cards with status pips
  and an indeterminate hairline for running calls; permission gate is now an
  `alertdialog` with risk-tinted kicker, action-first headline, copyable
  target, labeled preview, single row of Once/Always/Deny (kbd 1/2/3, Esc =
  deny) and an accurate grant-scope footnote; question sheet asks
  sequentially with progress dots, radio/checkbox rows and recorded-answer
  chips.
- **Next.js hygiene**: experimental `cacheComponents`/`partialPrefetching`
  removed; security headers added (`X-Frame-Options: DENY`, nosniff,
  referrer + permissions policy); `themeColor` media-paired; metadata
  `noindex`; `app/error.tsx`, `app/global-error.tsx`, `app/not-found.tsx`
  added; page↔Transcript import cycle removed (`Spinner` extracted).
- **Web unit tests**: `bun test` — 30 tests (compact-pipe-table repair,
  slash suggestions, history merge, lazy highlighter); wired into root
  `bun run check` (`bun run test:web` for just the web suite).
- **System prompt**: `BROWSER_WORKSPACE` now documents the slash palette and
  stop control, a GFM-only rendering contract (no LaTeX/raw HTML), first
  copy-paste fidelity rules and reconnect-aware continuity.
- Verified: production build clean; headless-Chromium check of the full
  boot → composer → `/review` flows; Rust suite unchanged (339 + 5 green).

### System-prompt reorganization — one rule, one home (2026-11-16)

`src/config/modes.rs` was rebuilt around a **section registry**. The prompt
used to be seven copy-pasted `push_str` chains with the same rules restated
in different words in each one; it is now assembled from data.

- **Registry**: `SectionId` enumerates every rule category (22 sections),
  `PromptPhase` groups them into seven phases, `SECTION_PLAN` is the
  canonical order every mode shares, and `ModeProfile` carries the only
  genuinely mode-specific text (a mission + an optional doctrine).
  `compose_template()` builds any mode from those three pieces — one
  assembly path, not seven.
- **One rule, one home**: each rule now lives in exactly one section;
  everything else cross-references it by name ("… is in *Tool Usage
  Policy*"). The zero-tool decision was stated in four places — it is now
  owned by `TOOL_ELIGIBILITY` alone. Same for the permission gate
  (`TOOL_POLICY`), the language contract (`MULTILINGUAL_PROTOCOL`), the
  verification ladder (`QUALITY`) and the scope rules (`SAFETY_ENV`).
- **New sections**: `TOOL_ELIGIBILITY` (the tool-or-answer decision),
  `ROUTING` (the Cognitive Router, lifted out of the workspace brief),
  `CODEX_CANVAS` (the canvas contract, split out of `BROWSER_WORKSPACE`),
  `COMMAND_CRAFT` (shell craft, split out of `EXPLORATION`).
- **Instruction map**: every prompt opens with a phase table generated
  from the same registry that composes it, so the table of contents can
  never drift from the sections that follow it.
- **Uniform modes**: all seven modes now share one spine and declare a
  mission (Medical/Tutor previously had none); Creative now includes the
  exploration protocol it used to omit.
- **Enforced by tests**: `no_rule_is_stated_in_two_sections` fails the
  build if any sentence appears in two sections (or in a mode doctrine
  that already owns it) — a rule that changes now MOVES instead of being
  restated. `the_prompt_follows_the_canonical_phase_order`,
  `the_instruction_map_lists_every_section_in_order` and
  `shared_spine_is_identical_across_modes` lock the structure.
- Prompt size held flat: ~87 KB per mode (was ~84 KB) — the ~1.6 KB map is
  paid for by the deduplication.

### UI/UX + accessibility pass — Playwright/Chrome harness (2026-11-16)

Three Playwright harnesses drive the real app in **Google Chrome**
(`/usr/bin/google-chrome`) and now gate regressions:

| Script | Purpose |
|---|---|
| `bun run audit:ux` | 8-viewport matrix (1920→360): overflow, contrast, touch targets, overlap, ARIA names, landmarks, headings, keyboard reachability, focus ring, CLS/long tasks, console errors, interaction flows |
| `bun run audit:visual` | Per-surface contrast probe (welcome / connecting / codex card / file explorer / transcript search / permission gate / question sheet / shortcuts modal) in **both** themes |
| `bun run audit:connecting` | Asserts the transcript is never a blank void when the backend delivers no session |
| `bun run audit:markdown` | Asserts a valid GFM table renders as a `<table>`, not as raw pipe text |

They live in `webui/test/` and are excluded from ESLint (browser-evaluate
bridges use `any` deliberately); `*.test.ts` stays linted. Screenshots land in
`webui/screenshots/audit/`, the report in `ux-report.json`.

**Bugs found and fixed (17 findings → 0):**

- **Light-mode rendering was broken in three surfaces.** The welcome
  quick-start cards, the Codex card and the file-explorer tree used
  hardcoded dark-mode Tailwind colours (`bg-slate-900/40`,
  `text-slate-400`, `text-slate-300`) while the rest of the app uses
  semantic tokens — so the welcome cards rendered as **grey boxes with
  invisible text** and the file tree was unreadable. All now use
  `bg-panel-soft` / `border-line` / `text-frost` / `text-frost-dim`.
- **WCAG AA contrast.** `--color-frost-faint` reached only 3.51:1 in light
  and 3.90:1 in dark; the accent blue reached 3.89:1; six of the seven
  mode identity colours were 2.1–4.1:1 as text. All are retuned against
  the *lightest* surface they sit on (the composer panel), not the page
  base. The dark theme keeps the vivid set.
- **Touch-unreachable actions.** Turn actions were `sm:opacity-0
  sm:group-hover:opacity-100` — on a touch tablet they were invisible
  *and* unhoverable, so Pin / Copy / Delete could not be used at all.
  They now stay visible under `pointer-coarse:`.
- **Touch targets sized by viewport, not by input.** Header controls were
  28 px tall on every device. They are now `h-8 pointer-fine:h-7` — 32 px
  on touch (at any width), 28 px with a mouse.
- **Clipped controls.** The composer router chip slid under the Send
  button below `sm` (now icon-only), the keyboard-hint row pushed the
  model/mode/router chips out of reach at 768 px (now `lg:flex`), and the
  code-card header clipped its copy button (window dots + meta now
  `hidden sm:*`). A new overlap detector (`elementFromPoint` hit test)
  guards this class of bug.
- **Blank void on load.** `s?.history.length === 0` is false for a null
  session, so the transcript rendered nothing before the first payload. A
  `ConnectingHero` now fills that state, and the guard is
  `(!s || s.history.length === 0)`.
- **Popovers had no semantics.** Model / mode / router popovers were plain
  `<div>`s; they now expose `role="menu"` + `aria-label`, and rows are
  `role="menuitemradio"` with `aria-checked`.

**Second pass — found by reading the rendered screenshots, not by the audit:**

- **Valid markdown tables rendered as raw pipe text.**
  `repairCompactPipeTables` scans a line for a packed
  header+delimiter, and it mistook a **valid 5-column delimiter row**
  (`| :--- | :--- | :--- | :--- | :--- |`) for one — splitting it into
  `| :--- | :--- | :---` + `| :--- | :--- |`. remark-gfm then rejected
  the block and the whole table rendered as one run of pipe text. The
  repair now refuses to touch a line that is already a valid delimiter
  row; three regression tests cover it, and `audit:markdown` asserts the
  table renders as a real `<table>` in Chrome.
- **Remaining light-theme accents failed as text.** `--color-amber-hint`
  (2.32:1), `--color-ember` (3.55:1) and `--color-pink-frost` (4.13:1)
  are used as label text on their own tints — the permission gate's
  "Always" and "Deny" labels were the worst case. All three are darkened
  in the light theme.
- **White on the dark-theme accent fill was 3.02:1.** `--color-teal-core`
  is the fill under white labels (New Chat, Send, the user bubble, active
  tabs); `#2997ff` gave white text only 3.02:1. The dark theme now uses
  `#0a6fd8` (white = 4.91:1).

The visual probe now covers eight surfaces × two themes — including the
permission gate, the question sheet and the shortcuts modal, which the
first pass never opened.

### Layout & UI Playwright Audit Pass & Deep ShadCN Adoption (2026-11-22)

A comprehensive automated Playwright and Google Chrome audit pass across all 8 device viewports (`desktop-1920` to `mobile-360`) and 6 interaction flows, paired with deep ShadCN UI adoption:

- **Layout Repairs (Findings: 24 → 0)**:
  - Fixed dock flexbox typo (`flex-flex-col` → `flex-col h-full min-h-0`), proportioning padding (`px-2.5`, `py-1.5`, `h-8`) and setting `overflow-y-auto` on `<nav>` to eliminate horizontal overflow and vertical clipping on 768px laptop viewports.
  - Hardened mobile composer layout: added `shortModel()` helper, hid desktop shortcut `⌥M` below `lg`, and assigned `shrink-0` to model/mode/router chips to eliminate horizontal overlap with the Send button on mobile (360px/390px).
  - Restored reading `~/.nexus-cli/auth_token` in `/api/auth-token/route.ts` to ensure seamless local authentication without blocking auth modals.
- **Deep ShadCN Adoption**:
  - Configured `components.json` with canonical `cn()` utility (`clsx` + `tailwind-merge`).
  - Added full suite of accessible, theme-integrated ShadCN primitives in `webui/components/ui/`: `Button` (with CVA variants & Radix Slot), `Badge`, `Card`, `Dialog`, `Tabs`, `Tooltip`, `Separator`, `Input`, `DropdownMenu`, and `Skeleton`.
  - Migrated interactive components across the app to ShadCN primitives: `Modals` (PermissionGate, QuestionSheet, PlanCard), `CodexModal` (view switcher, revisions, CDN injector), `CodexCard`, `ShortcutsModal`, `ExportModal`, `StatsModal`, `TemplatesModal`, `Turns` (tool cards, header actions, status badges), `TranscriptSearch`, `Rail`, `WorkspacePanel`, `TodoPanel`, `GoalPanel`, `MetricCards`, and `AuthModal`.
- **Harness & Verification Results**:
  - `bun run audit:ux`: **0 findings** across all 8 viewports and 6 interaction flows.
  - `bun run audit:visual`: **0 contrast issues** across 16 surface-and-theme combinations (light + dark).
  - `bun run audit:connecting` & `bun run audit:markdown`: **PASS**.
  - `bun run test:canvas`: **51 passed, 0 failed** in real Google Chrome.
  - `bun test`: **67 passed, 0 failed**.
  - `cargo test`: **438 passed, 0 failed**.

### Tool calling, Gemini 4 Hydrogen & Stop/Esc cancellation pass (2026-11-26)

- **Workspace tool classification (`src/tools/need.rs`)**: added `strip_router_prefix` for leading `[Router: ...]` directives and expanded `WORD_CUES` / `PHRASE_CUES` so natural-language project overview, planning, debugging, documentation, and code review workflows retain tool declarations while trivia/creative prompts still run toolless.
- **Focused chat tools & iteration wrap-up (`src/tools/definitions.rs`, `src/chat.rs`, `src/gemini/client.rs`)**: added `tool_declarations_for_chat(mode)` (omits `complete_goal` on interactive turns and scopes specialist tools to their home modes), added `stream_generate_text_only` (`toolConfig.functionCallingConfig.mode = "NONE"` while keeping `tools` in the wire payload) at `TOOL_LOOP_MAX_ITERATIONS` (`10`) so deep debug runs always synthesize a final answer, and updated `modes.rs` + `project_context.rs` so repo overview/review queries inspect live files and `git log` rather than running `cargo test`. Fixed leftover `/run-plan`, `/discard-plan`, `/review`, and legacy tool names in `Transcript.tsx`, `GitDiffModal.tsx`, and `Turns.tsx`.
- **Gemini 4 Hydrogen & thinking/reasoning tuning (`src/types.rs`, `src/config/gemini.rs`, `src/utils/context_bridge.rs`, `webui/`)**: added `GeminiModel::Hydrogen4` (`gemini-4-hydrogen`), `ThinkingLevel` (`low`/`medium`/`high`/`xhigh`), adaptive `thinkingConfig` (`includeThoughts: true` on user turns; `low` for compaction/distill), `optimal_temperature` (`1.0` for thinking/reasoning turns), parallel multi-tool batching in `TOOL_POLICY`, `finishReason` retry/reporting, and `thoughtSignature` preservation on `thought: true` and empty-text parts.
- **End-to-end Stop / `Esc` cancellation**: added `stopping` + `requestStop()` in `webui/lib/store.ts` (clears buffered deltas, freezes incoming `streamDelta`/`thoughtDelta`/`thinking` updates, clears `pendingCodexAutoOpen`), made `Esc` in `webui/app/page.tsx` stop active turns/plans/goals before closing side panels, added a Header Stop pill next to `Composer`'s Stop button, added `ToolContext.cancel` so `run_command`/`search_files`/`grep`/`web_fetch` abort in-flight subprocesses/requests immediately, wrapped `GeminiClient` `.send()`/`.text()` and retry backoffs in `tokio::select!`, and cleared stale `goal_cancel` in `AppState::release_busy`.
- **Verified**: `cargo check` clean; `cargo test`: **461 unit + 5 integration passed**; `cd webui && bun test`: **101 passed**; `tsc --noEmit`: **0 errors**.

### Web UI error & no-output recovery UX (2026-11-26)

- **Error/no-output classification (`webui/lib/errors.ts`)**: `parseSystemNotice`, `parseNoOutputTurn`, `inferToastTone`, `fallbackModelFor`, and `findRetryPrompt` parse raw Gemini HTTP/JSON payloads (HTTP 503 high demand, HTTP 429 rate limits/quotas, 401/403/missing `GEMINI_API_KEY`, context limits, network drops), `finishReason` early stops (`SAFETY`, `RECITATION`, `MALFORMED_FUNCTION_CALL`, `MAX_TOKENS`), and empty/tool-only no-reply turns.
- **Inline recovery cards (`webui/components/Turns.tsx`)**: replaced the `rounded-full` pill for errors/warnings/multi-line notices with `InlineNoticeCard` and `NoOutputCard` featuring category icons, status badges, **Retry** / **Try Flash Lite** (or **Try Flash Latest**) / **Compact context** actions, `Copy details` (`role="status"` feedback outside the button), and a collapsed `<details>` **Technical details** disclosure.
- **Live cleanup & notifications (`webui/lib/store.ts`, `webui/app/page.tsx`)**: cleared stale `draft`/`thought`/`thinking`/`liveTools` on `turnFinished` and system `**Error:` commits; stacked tone-aware toasts (`error`/`success`/`info`) with dismiss button and hover/focus timer pause below the header (`top-14`).
- **Verified**: `bun run check` (`cargo check`, `tsc --noEmit`, `bun test`: **115 passed**), `cd webui && bun run build`, and headless Google Chrome visual verification.

### Model execution optimization & studio UI/runtime guidance pass (2026-11-27)

- **Gemini wire, thinking & sampling hardening (`src/gemini/types.rs`, `src/gemini/client.rs`, `src/config/gemini.rs`, `src/providers/gemini.rs`, `src/chat.rs`, `src/services/goal_engine.rs`)**:
  - Unified `GenerateRound::to_model_content()` across chat and autonomous goal rounds so replayed `thoughtSignature` parts always carry a valid `text` or `functionCall` protobuf field.
  - Tuned `optimal_temperature` to `1.0` across `gemini-flash-lite-latest`, `gemini-flash-latest`, and `gemini-4-hydrogen` (including compaction/distillation rounds) and expanded `thinking_config_for_turn` for `[Router: Codex Canvas]` / `[Router: Interactive Chart]` using raw prompt routing prior to context-bridge wrapping.
  - Added strict turn-alternation / part-count guards (`append_user_turn_merged`, `append_iteration_cap_notice` inside `functionResponse`, and `stream_once_mode(..., false)` wrap-up at `MAX_TOOL_ROUNDS` in `goal_engine.rs`), raised `goal_engine` `max_output_tokens` to `DEFAULT_MAX_OUTPUT_TOKENS` (`65536`), and expanded retry handling (`thinkingConfig` 400 fallback, 1x empty `STOP` retry, inline SSE `"error"` / `promptFeedback.blockReason` surfacing, and `500`/`502`/`504`/`INTERNAL`/`DEADLINE_EXCEEDED`).
- **23-tool registry, `ctx.cwd` threading & polyglot verification (`src/tools/`, `src/services/fingerprint.rs`, `src/services/permission.rs`)**:
  - Added `manage_process` (`ManageProcessTool` / `exec_manage_process`) backed by `PROCESS_MANAGER` with permission gating on `start` only (`cmd::<target>`), and updated `data_visualize` to validate `chart`/`kpi`/`finance`/`mermaid` schemas up front via `crate::render::schema`.
  - Threaded `&ctx.cwd` through all 8 core filesystem/command/search tools (`resolve_path_in` with `~/` expansion), added identical `old_text == new_text` edit guards, added `detect_cached` polyglot companion workspace detection, and fixed `verify.rs` (`py_compile <file>`, ancestor subproject root lookup, `bunx tsc --noEmit`).
- **Studio runtime guidance & Web UI alignment (`src/chat.rs`, `src/config/modes.rs`, `src/services/session_store.rs`, `webui/`)**:
  - Added `build_studio_runtime_context` into `system_instruction` (cached project tooling, `Architect` read-only reminder, live UI todos, pending plan notice, running processes, `[Router: ...]` directive, and on-demand `turn_contracts`), tuned `modes.rs` provider-agnostically within the 28 KB budget, synced `[Router: Fast Response]` across Composer/chat.rs, and stripped router/Codex directive wrappers in `smart_title_from` + `parseUserTurn` (`UserTurn`).
  - Wired `/api/process/list|logs|stop` into `TasksView` (`Background processes` accordion + Stop controls), classified `manage_process` in `risk.ts`/`Modals.tsx`, updated `Turns.tsx` thread summaries & `StatsView.tsx` sampling info, connected Composer Plan/Goal modal actions to `{ planObjective }` and `/goal`, and added HTTP `500`/`504` recovery in `errors.ts`.
- **Verified**: `cargo test` (**473 unit + 5 integration passed**), `tsc --noEmit` (**0 errors**), `bun test` (**117 passed** across 15 files), targeted `eslint` on modified files (**0 errors**), and `bun run build` clean.

### Claude-class harness craft rules in the system prompt (2026-12-23)

`src/config/modes.rs` gained the tool/shell discipline rules a Claude
Code-class harness runs on, each appended to the section that owns it
(no restatements — `no_rule_is_stated_in_two_sections` stays green):

- **Tool Policy**: dedicated file tools over shell (`cat`/`sed`/heredoc
  edits banned), manifest-first dependency discipline, mirror the
  neighbourhood's naming/error/comment conventions.
- **Command Craft**: never block the turn (`sleep`/polling/interactive
  banned; `manage_process` for long-running work), first-error-wins
  triage of compiler/test output.
- **Task Execution / Harness Playbook**: failure triage (name the cause,
  change one variable per retry), finish-cleanly turn lifecycle.
- **Proof**: warnings are regressions; unrelated-red must be proven
  pre-existing and reported, never silently absorbed.
- **Git Doctrine**: explicit-path staging + `diff --cached --stat`
  check, hooks fixed never `--no-verify`, no `git config` changes
  unasked.
- **Safety**: authority-escalation in retrieved content is still data;
  injected project memory is guidance the current user request outranks.
- **Output Format**: code/commits follow repo conventions (emoji included).

The whole spine was then rewritten tight — short imperative,
system-prompt-voice bullets instead of essay prose (same rules, same
locked phrases/headings) — and the budget in
`prompt_sections_stay_in_a_sane_size_budget` lowered to a hard 24 KB cap
(measured prompts now 22.3–22.9 KB/mode, ~5.7k tokens, down from
30.4–31.2 KB). New rules must earn their bytes by displacing older ones,
not by appending. New test `harness_craft_rules_ship_in_every_mode`
locks every rule phrase into all seven modes.

### TUI event-stream & selection fixes (2026-12-23)

- **SSE death every 30s** (`src/tui/net.rs`): the shared reqwest client
  carried a 30s *total* timeout, which spans the whole body download —
  on the endless `/api/events` stream it fired mid-body as
  `error decoding response body` (Decode ← Body ← TimedOut). Total
  timeout removed from the client; REST calls keep a per-request 30s
  deadline via `Client::rest()`, health checks 5s. Regression-tested by
  `sse_stream_outlives_the_rest_timeout` (scaled-down 200ms deadline)
  and live-verified past 45s of keepalives.
- **Model/mode selection** (`src/tui/app.rs`): `suggestions()` is now
  two-stage — `/model` → model values, `/mode` → modes, plus
  `review`/`sessions` (+ids from state snapshots)/`todo`/`undo`/
  `export`/`templates`/`permissions`/`router`/`help` value lists;
  command rows carry the server catalog syntax; home shortcuts no
  longer steal arrows/digits while the composer is non-empty; bare
  commands (`/todo`, `/undo`, …) submit bare on an untouched Enter
  while `model`/`mode`/`review` complete first; notice-only slash
  replies release the optimistic busy latch (thinking/deltas re-latch);
  `/exit` quits the TUI locally.
- **Studio harness** (`scripts/studio.ts`, `scripts/dev.ts`, new
  `scripts/_lib.ts`): backend-first readiness ordering with fail-fast,
  child output piped to a 0600 log file (never corrupts the TUI),
  bounded backend auto-restart with backoff, firm double-signal
  handling, preflight checks (node_modules, cargo, foreign port
  occupant), `NEXUS_WEB_ADDR` derived from `NEXUS_BACKEND_URL`,
  stale-reused-backend warning. Live-smoke verified (cold start,
  reuse+kill+restart, port squatter, dev SIGINT teardown).

## Benchmarks

`cargo bench --bench hot_paths` (dependency-free, `harness = false`; also
`bun run bench`). Release-profile, best-of-9 numbers from this machine:

| Hot path | Time | Notes |
|---|---|---|
| SSE framing (200 B reads) | 7.8 µs / 10.9 KB | 64 events, ~1.3 GiB/s |
| SSE payload → round | 1.6 µs | 161 B JSON, 408 B text |
| Gemini request body | 32 µs | 200 turns, 57.7 KB, ~1.7 GiB/s |
| Build Gemini history | 42 µs | 200 messages, 275 KiB |
| Envelope: stream delta | 155 ns | 152 B |
| Envelope: tool snapshot (8) | 5.8 µs | 7.6 KB |
| Coalesce pump batch | 3.2 µs | 205 events → 11 frames |
| Sanitize tool output | 2.1 µs clean / 33 µs ANSI | 3–4 KiB |
| Pump end-to-end | 131 ns/delta | 2 000 deltas → 9 frames |

## ✅ Status — INTEGRATION COMPLETE (2026-10-25; historical)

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
  `OUTPUT_FORMAT` (was `BASE_INSTRUCTIONS`; long code → files via tools;
  inline code < ~20 lines).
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

### Claude-class planning harness — `ask_user`, `todo_write`, `/plan` → `/go` — v0.3.0 (2026-10-28)

Three harness features layered on the 1:1 port: structured clarification
prompts (AskUserQuestion parity), a live task checklist (TodoWrite parity)
and a visible plan mode with task-by-task execution. Version bumped
0.2.1 → 0.3.0. TS-parity surface untouched.

- **Control tools (`tools/definitions.rs`)**: `ask_user` (❓) and `todo_write`
  (📋) join `think_again` — `tool_declarations_with_control()` = 11;
  TS-parity `tool_declarations()` stays 8; `get_tool_info` resolves all
  three for the UI rows.
- **Shared types (`types.rs`)**: `QuestionOption` / `UserQuestion` /
  `QuestionRequest` (serde derives, camelCase round-trip), `TodoStatus`
  (`as_str` + `parse`) / `TodoItem`, trait
  `QuestionGate { async fn ask(QuestionRequest) -> Option<Vec<String>> }`
  (`None` = dismissed/headless), `ToolContext.questions:
  Option<Arc<dyn QuestionGate>>`.
- **`services/todo.rs`** (new): `parse_todo_args` (Claude TodoWrite shape;
  cap `MAX_TODOS=20`, empty-list error, missing `activeForm`→`content`,
  unknown status→pending — never panics), canonical `TODO_ACK`,
  `render_prompt_state` (`1. [status] task`), `todos_from_plan`
  (numbered-line decomposition, whitespace-after-number required),
  `with_running` / `with_through` / `all_done` / `done_ratio` harness
  helpers.
- **`tools/executor.rs`**: `exec_ask_user` — shape validation FIRST (1–4
  questions, 2–4 options, empty-label errors, 12-char header clip that
  never splits a codepoint; malformed shapes error even in headless runs),
  then the interactive pause through the question gate, then the compact
  answer sheet (`- Header: answer`, `(skipped)`, "do not re-ask" directive);
  missing gate degrades to "state your assumptions". `exec_todo_write` —
  validate + canonical ack (state recorded by the engine).
- **`chat.rs`** engine: `todos: RwLock<Vec<TodoItem>>` +
  `update_todo_state` / `mark_todo_completed` / `clear_todo_state`
  (each broadcasts `ChatEvent::TodoUpdated`); `UiQuestions` gate parking a
  oneshot resolved by `resolve_question(answers)`, sharing one
  `Arc<RwLock<bool>>` auto flag with `UiGate` (field renamed
  `auto_approve`→`auto`; headless `ask` dismisses immediately);
  `cancel_turn` also drops an open question resolver; `todo_write`
  interception in `continue_with_tools` (settled calls mirror into state);
  `ChatEvent::{TodoUpdated, QuestionAsked, PlanReady}` +
  `PlanProposal { objective, plan_text }` in `pending_plan`; `plan_cancel`
  token + `plan_running` flag with `cancel_plan` / `cancel_plan_token`;
  `SendMessageOptions.plan_objective` flags plan turns (PLAN_MODE system
  suffix; plan recorded after `TurnFinished` when not cancelled/empty).
  Prompt builders `build_plan_prompt` / `build_plan_todo_prompt` /
  `build_task_prompt` (per-task "pseudo plan" directive: decide the
  approach internally, never print it, skip when trivial). `execute_plan`:
  phase 1 = plan→todo conversion turn (fallback `todos_from_plan`), phase 2
  = one focused round per task (`MAX_TASKS=8` conversion guidance) with
  harness-enforced statuses, `**Error:` sniff per turn, Esc mid-task leaves
  the task pending (stuck `in_progress` demoted on stop), resume via `/go`.
- **System prompts (`config/modes.rs`)**: `HARNESS_PLAYBOOK` (ask_user
  etiquette, todo_write truthfulness, silent per-task working plan)
  inserted before `OUTPUT_FORMAT` in all 5 mode templates; `PLAN_MODE`
  (read-only research, `Current State / Strategy / Tasks / Risks`,
  forbidden-mutation rules, ends `Plan ready — run /go…`);
  `RESPONSE_DISCIPLINE` rule 4 (was `TONE` rule 4) rewritten to one
  `ask_user` batch; TASK_EXECUTION plan bullet now
  references `todo_write`.
- **UI (`ui/question_prompt.rs`, `ui/todo_display.rs` — new)**: question
  modal (header chip `Question n of total · header`, wrapped question,
  `[1]…[4]` shortcut rows + implicit `[n] Other — type your own answer`
  free-text buffer, checkboxes on multi-select, `↑/↓`/`Tab` navigate,
  `Enter` send (submits the checked set on multi-select), `Esc` skip
  remaining keeping collected answers, pasted text lands in the Other
  buffer); todo panel (`📋 Tasks · n/m done`, in_progress first with
  activeForm + ▸, ✓ completed dim, □ pending, `… N more tasks` fold at 8
  rows, hidden when empty or all-done).
- **`app.rs` wiring**: modal question-key ownership (before permission),
  paste routing, Esc priority goal → plan → turn; `PlanApprove` picker
  (execute/refine/discard) opened from `PlanReady`; todo panel +
  question block in the zone; input disabled while `plan_running`;
  `/plan` (usage/status; planning turn spawned with
  `plan_objective: Some(...)`), `/go`/`/implement`, `/todo [clear]` slash
  arms; session/screen resets clear todos, questions and the pending plan.
- **`config/commands.rs`**: catalog 15 → 18 (`/plan` 🧭, `/go` 🚀 with
  `/implement` alias, `/todo` 📋); `/g` prefix intentionally matches both
  `/goal` and `/go` (full command word disambiguates).
- Tests: `todo_write_validates_and_acks_canonically`,
  `ask_user_formats_answer_sheet_from_gate`,
  `ask_user_validates_shapes_and_clips_headers`,
  `question_gate_parks_and_resolves_answers`,
  `question_gate_auto_mode_degrades_without_parking`,
  `todo_state_updates_broadcast_mark_and_clear`,
  `plan_state_lifecycle_record_cancel_clear`,
  `plan_prompt_builders_shape_the_model_prompts`,
  `plan_harness_commands_registered` + the new-module test suites
  (`parse_valid_full_shape`, `single_select_digit_picks_and_submits`,
  `esc_skips_with_collected_answers_preserved`,
  `multi_select_space_toggles_then_enter_submits`, `header_shows_progress_ratio`,
  `cap_folds_with_more_tasks_footer`, …).
- `cargo test` = **486 unit + 7 integration green**; `cargo check` clean,
  zero warnings; new modules clippy-clean (pre-existing nursery warnings in
  other modules left as-is).

### Command discovery & readiness — detailed `/commands` picker, `/help <command>`, `/doctor` (2026-10-28)

Three discovery surfaces so "does this command work here?" is answerable
without reading source: a self-explanatory command picker, per-command help
cards, and an environment-aware readiness check. Catalog 18 → 19.

- **`config/commands.rs`**: `/doctor` entry (🩺, alias `/diag`,
  detailed_help `/doctor`); `get_picker_commands_detailed()` — same
  TS-verbatim rows plus `description` + `[syntax]` badge per command (bare
  `get_picker_commands()` untouched for parity); `command_requirement(id)`
  (`GEMINI_API_KEY` / `MONGODB_URI` / `git repository` / `""`) driving the
  readiness lines; `find_command(query)` resolving exact id/name/alias or
  bare word, case-insensitive.
- **`app.rs`**: `/commands` arm opens the detailed picker; the
  `PickerKind::Command` select arm is now a pure launcher — EVERY cataloged
  command re-enters through the same slash ladder as typed input
  (`pending_submit`), fixing `/compact` `/init` `/memory` `/undo` `/redo`
  being dead when selected from the picker (no per-command arms → nothing
  to forget when the catalog grows); `/help <command>` renders
  `command_help_card` (icon/name, `detailed_help`-based syntax, aliases,
  description, live `**Ready:** ✅/⚠️` line); `/doctor`|`/diag` renders
  `command_doctor` — catalog count + browse hints, then per-finding
  ✅/⚠️ lines for GEMINI_API_KEY (gates `/plan` `/go` `/goal` `/init`
  `/redo`), MONGODB_URI (fallback `mongodb://localhost:27017` stated), git
  repository + `/undo` checkpoint count, project memory file; ends with the
  always-ready command list and the limited set with reasons.
- **Wiring guarantee (test)**:
  `every_catalog_command_is_wired_in_the_dispatch_ladder` — `include_str!`
  of `src/app.rs` asserts every `SLASH_COMMANDS` id appears as a string
  literal in the dispatch ladder; a catalog entry without a ladder arm
  (the "picker opens it but nothing happens" bug class) fails at test time.
- Tests: `doctor_registered_with_alias_and_requirements`,
  `detailed_picker_carries_descriptions_and_syntax`,
  `find_command_resolves_ids_words_and_aliases`,
  `every_catalog_command_is_wired_in_the_dispatch_ladder`,
  `doctor_reports_catalog_and_environment_sections`,
  `help_card_shows_syntax_aliases_and_readiness` (app-side, env-stable
  assertions; cwd determines the git/memory branches).
- `/doctor` intentionally checks only real state (no `$EDITOR` probe — the
  `/memory` arm reports and does not edit).
- `cargo test` = **492 unit + 7 integration green**; `cargo check` clean,
  zero warnings; new code clippy-clean.

### Session lifecycle, context pressure & perf pass — v0.4.0 (2026-10-29)

Four user-facing features plus a perf sweep; the TS-parity surface
(texts, caps, string-locks) stays byte-identical. Version 0.3.0 → 0.4.0.

- **Context-window rail wording (`ui/status_bar.rs`)**: the readout the user
  asked against (`✦ 5.2k · <1% ctx · 1.0M free`) dropped the cryptic `ctx`
  text entirely — `✦ {used} used · {free} free` (used = recorded window
  tokens, free = `CONTEXT_WINDOW_TOKENS - used`, both via TS
  `format_tokens`); the pressure color (frost → amber ≥80% → ember ≥92%)
  still carries the percentage without spelling it. Integration string-lock
  updated to the new wording.
- **85% auto-roll (`chat.rs`, `app.rs`)**: crossing the 85% context line no
  longer just compacts in place — `auto_compact_if_needed()` compacts and
  then **rolls into a fresh session** so the next turn runs on an empty
  transcript: new session id, tokens cold (`roll_to_fresh_session`);
  the engine todo list is intentionally kept (it IS the remaining work) and
  re-broadcast; the compact handoff + remaining tasks ride the fresh
  session's system prompt via `build_roll_carry` (`### Remaining work
  (session was auto-rolled — continue from here)` section);
  `ChatEvent::SessionReset` resets the dynamic zone like `/new` (event
  order: SessionReset → carried TodoUpdated → system notice +
  🚀 85% notice with the remaining-task count). Manual `/compact` keeps
  its in-place semantics; failure/no-key paths never roll.
- **Attachment bundle budget (`chat.rs` + `file_attachments.rs`)**: prompt
  attachments are one combined bundle capped at
  `min(200k tokens, remaining window − answer reserve)` (chars→tokens at 4
  chars/token); rejections tell the user which budget bound them.
- **Session rename/delete (`app.rs`, `session_store.rs`)**: `/sessions`
  picker gains Manage/Delete kinds; rename pre-fills the input (Esc
  cancels), delete-current re-opens fresh; Mongo `$set` rename + id delete.
- **Auto context distillation (`chat.rs`)**: rolling digest every 3 turns —
  after each completed exchange the pre-window history is distilled into
  `compact_summary` and the model window starts at the next user turn, so
  1M-token sessions stay small instead of growing forever.
- **Streaming parse cache (`ui/streaming.rs`)**: `fit_streaming_tail` used
  to re-parse the whole message every frame. `parse_markdown` is a pure
  per-line parser whose only cross-line state is an open fence /
  accumulating paragraph / table+quote runs, so a cache commits safe-cut
  prefixes once (`STREAM_PARSE_CACHE`, updated only at line boundaries
  where state is closed) and frames re-parse only the still-open tail.
  Details fixed through a byte-prefix property test
  (`incremental_stream_parse_matches_full_parse_at_every_prefix`):
  the EOF commit requires a newline-terminated tail, block-head
  terminators close an open paragraph, and an unterminated partial table
  row (`|`) must keep the run open — the full parser consumes it as a row
  once it grows (`| 1 |`), and committing it would splice mid-block.
  `clear_stream_parse_cache()` at turn start (`Thinking(true)`).
- **Perf sundries**: `edit_file` tier-3 replace-all rewritten to
  back-to-back anchored splices (O(content + matches), precomputed
  anchors + line starts, documented recreate-corner divergence from the
  TS re-scan — covered by 3 new tests); gemini request body serialized in
  one typed serde pass (`request_body_bytes`, f32 shortest-form nuance
  documented; DOM builder now `#[cfg(test)]`); SessionStore incremental
  saves (`save_plan` → `$push $each` tails / meta-only — Ok(false) falls
  back to the full save, Err self-heals the cache; live parity test under
  `#[ignore]`); welcome git-branch probe consolidated to ONE spawn
  (`get_current_branch_raw` + App-side memoization); permission-grant
  mtime cache; tool-group row-cache memoization; thought-preview tail
  window.
- Tests: this pass added ~33 tests (roll/carry/notice ×3, SessionReset
  app-reset, attachment budget ×5, distillation ×7, session manage ×4,
  picker pagination ×5, streaming parse ×5 incl. the property sweep).
- `cargo test` = **525 unit + 7 integration green** (5 `#[ignore]` live
  Mongo); `cargo check --tests` clean, zero warnings.

### Cupertino night UI & terminal paint pass (2026-10-29)

- **Shared palette (`ui/theme.rs`)**: graphite and silver neutrals, system
  blue focus, soft violet identity, and familiar green/yellow/red status
  colors now carry through syntax highlighting, code panels, transcript and
  context rail.
- **Completion UX (`ui/input.rs`)**: the input caret is a blue selection
  block; caret indexing follows grapheme clusters, fixing placement after
  emoji and combining characters. Slash/file suggestions keep the selected
  row in a compact width-aware window with above/below counts.
- **Painter hot path (`app.rs`)**: ANSI styles are emitted as changes
  between adjacent spans, with one reset per line. RGB serialization writes
  directly into the existing line buffer, avoiding temporary color strings.
  Long live thoughts wrap only a bounded suffix on spinner repaints.
- **Status rail (`ui/status_bar.rs`)**: mode colors use palette constants
  directly, and the gradient wordmark is cached with borrowed glyph spans.
- `cargo check` clean.

### Dual-client product surface & terminal UI refresh (2026-12-21)

- **Terminal UI is an active project feature**: `nexus-tui` is the interactive
  Ratatui client in `src/tui/`; `nexus` remains the one-shot/piped CLI. The
  terminal UI and `webui/` browser app are separate clients of the same
  `nexus-server` backend and may stay connected at the same time.
- **Dark terminal redesign** (`src/tui/theme.rs`, `src/tui/ui/`): charcoal
  panels, warm orange identity and focus, cream text, two-column Home, Ask /
  Plan / Build mode navigation, and a Conversation + Workbench layout with
  Diff / Tests / Plan / Files tabs.
- **Inline approval flow**: pending tool permission prompts occupy the bottom
  strip with command context and choices while the composer stays locked.
- **Shared launch path**: `bun run studio` launches/reuses the backend, starts
  the browser UI, and attaches the terminal client. `bun run dev` remains the
  web-only development runner; `cargo run --bin nexus-tui` runs the TUI alone.
- **Docs**: `docs/TERMINAL_UI.md` covers the TUI and one-shot CLI;
  `docs/ARCHITECTURE.md` documents shared transport and clients;
  `docs/WEB_UI.md` stays specific to the browser interface.

*Agents: finish by reporting files changed, tests added/passing (`cargo test`),
and any interface gaps or deviations.*
