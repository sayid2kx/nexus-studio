# nexus — Web UI Blueprint & Build Record

> Surface guide for building **nexus web**: a browser-native
> ChatGPT-class assistant driven by the Rust engine (`ChatEngine`, tool
> harness, sessions, plan mode).
>
> **Owner mandate:** premium + unique design language — *not* a ChatGPT or
> Claude.ai clone. This document covers the browser client. The project also
> ships a native Rust terminal UI and a one-shot CLI; see
> [`TERMINAL_UI.md`](TERMINAL_UI.md).
>
> Surface model updated: 2026-12-21 · Last browser verification (2026-11-27):
> Rust: **473 unit + 5 integration passed** · web:
> `bun test` **117 passed** · `tsc --noEmit` **0 errors** · `next build` clean · Playwright audit: **`audit:ux` 0 findings across all 8 device viewports (1920×1080 down to 360×740)** ·
> `audit:visual` **0 contrast issues across 8 surfaces × 2 themes** · `audit:connecting` **PASS** · `audit:markdown` **PASS** ·
> Full implementation of the Nexus Studio Design Guideline (Version 1.0, November 2026).

---

## 1. Locked decisions (do not re-litigate)

| Decision | Choice |
|---|---|
| Engine | **Rust** — `ChatEngine` owns the turn lifecycle, persistence and model/tool loop; production event delivery is bounded and browser history is paged. |
| Server | axum 0.8 in-repo (`src/web/` + `nexus-server` bin target) — REST for actions, ONE SSE stream for events |
| Frontend | **Next.js (App Router) + Bun**, Tailwind **v4**, `webui/` folder (monorepo) |
| Data | Optional MongoDB (`SessionStore`) for sessions shared by connected clients |
| v1 scope | Streaming, tools + permission/question dialogs, todos, plan→go, sessions |
| Auth | Loopback bearer token and HttpOnly session cookie; SSE query tokens are accepted only on GET/HEAD |
| Fonts styling | Tailwind v4 `@theme` tokens; no UI-kit clone |

The browser and terminal are separate clients of the same Rust engine and
backend. When pointed at the same server they share the active workspace state;
the server's turn latch prevents overlapping generations.

Why Rust core won: the TS tree (`nexus-cli`) no longer exists on disk;
nexus-rs is the live, most-advanced engine (think_again, ask_user, todo_write,
plan→go, compaction/distillation, checkpoints). Re-porting it to TS would be
engine work #3 with zero behavioral gain. The engine's own
`UiGate`/`UiQuestions` parked-resolver design is exactly what the web
permission/question modals need — `POST /api/permission` /
`POST /api/question` resolve the same oneshots.

---

## 2. Architecture

```
Browser (Next.js + Bun)              axum server (src/web/)                engine (src/chat.rs)
──────────────────────              ─────────────────────────              ──────────────────────────────
POST /api/message            ───▶   busy latch → spawn send_message   ───▶ turn loop (stream · tools ·
GET  /api/events (SSE)       ◀───   event pump: queue → coalesce → bus ◀───  think_again · permission pauses)
POST /api/permission|question       ChatEvent → JSON envelopes             UiGate (oneshot per request)
POST /api/plan  (execute/discard)   (conv.rs) — plus synthetic             SessionStore → shared MongoDB
GET  /api/state                 ◀───  envelopes: bounded state,                welcome/context helpers
session CRUD: /api/session/…         sessionStarted, historyBatch
```

Key invariants worth keeping:
- **One engine per server process.** Browser and terminal clients load sessions into it
  (`load_stored_session`) and share its turn state.
- **Single-turn latch** (`AppState.busy`): claim → 409 "A turn is already
  running"; released exactly when the spawned turn/plan task completes
  (permission pauses keep connected client composers disabled).
- **Cancel mirrors Esc priority**: `post_cancel` clears any goal handle and triggers `cancel_plan()` or `cancel_turn()`, while `ToolContext.cancel` aborts running subprocesses/fetches immediately and `requestStop()` freezes UI stream deltas on the first click / `Esc` press (partial text commits; `TurnFinished` still fires — cancellation is never shown as an error).
- **Reconnection = re-open SSE + bounded state snapshot.** The snapshot also
  carries the in-flight turn (`liveDraft`, `liveThought`, `liveTools`), so a
  fresh tab or a reconnect mid-answer renders the partial turn instead of a
  bare spinner (SSE has no replay). Transcript history is paged and older
  messages load on demand. Every mutation is a small idempotent POST.
- **One ordered event queue.** Presentation deltas are shed under
  backpressure (with a `lagged` notice); every state-bearing event is always
  delivered in engine order. The transcript is append-only, so reordering is
  not recoverable.

---

## 3. Wire protocol (as implemented in Rust)

### SSE — `GET /api/events`
First data frame: `{"type":"state", …bounded snapshot…}`. Then envelopes.

| `type` | Payload | Source |
|---|---|---|
| `state` | snapshot with the latest 100 messages, a history cursor (see below), and the live turn (`liveDraft`, `liveThought`, `liveTools`) | boot / reconnect / lag recovery |
| `busy` | `busy: bool` | server turn latch |
| `historyCommitted` | `item` = full `HistoryItem` serde (`type:"welcome"\|"message"` + fields) | engine |
| `streamDelta` | `text` | engine |
| `thoughtDelta` | `text` | engine |
| `thinking` | `active: bool` | engine |
| `toolCalls` | `calls: ToolCallEntry[]` (id, name, args, status, output?, error?, durationMs?, startedAt?) | engine |
| `tokens` | `used` | engine |
| `permission` | `id, tool, action, target, preview?` | engine gate |
| `question` | `request: {id, questions: [{header, question, options:[{label, description?}], multiSelect}]}` | engine gate |
| `todos` | `todos: [{content, activeForm, status}]` | engine |
| `planReady` | `objective, planText` | engine |
| `goal` | goal state (statuses lowercase: idle/planning/running/verifying/completed/failed/aborted; steps: pending/running/completed/failed) | engine |
| `turnFinished` | — | engine |
| `passthroughDone` | — | engine |
| `sessionReset` | — | engine (85% auto-roll) |
| `sessionStarted` | `welcome: {model, modelId, hasApiKey, mode, modeIcon, cwd?, gitBranch?, contextFile?}` | server |
| `historyBatch` | `sessionId, items: HistoryItem[]` (welcome + latest page), `before`, `hasMore` | server |
| `lagged` | `missed: n` — hint to re-`GET /api/state` | server |

### REST

| Endpoint | Method | Body | Notes |
|---|---|---|---|
| `/api/health` | GET | — | cheap readiness probe `{ok:true}`; no MongoDB or workspace scan |
| `/api/state` | GET | — | session metadata plus `history` (latest 100), `historyBefore`, `historyHasMore`, the in-flight turn (`liveDraft`/`liveThought`/`liveTools`), todos, pending plan, and up to 100 session summaries |
| `/api/history?sessionId=…&before=…&limit=100` | GET | — | preceding transcript page; limit is clamped to 1–100 and stale sessions get 409 |
| `/api/sessions?limit=20` | GET | — | `StoredSessionSummary[]` |
| `/api/message` | POST | `{content, model?, mode?, planObjective?}` | 409 while busy/plan; **`classify()` runs FIRST** — `/`-prefixed submits resolve through the server-side slash ladder (`src/web/slash.rs`) and never reach the model as chat text; plain text drives `send_message` |
| `/api/cancel` | POST | — | Esc parity |
| `/api/permission` | POST | `{decision: "once"\|"always"\|"no"}` | resolves parked gate |
| `/api/question` | POST | `{answers: string[]}` | `""` per skipped question (engine contract) |
| `/api/plan` | POST | `{action: "execute"\|"discard", focus?}` | execute = `/go` (engine consumes pending plan itself) |
| `/api/model` | POST | `{model}` | FlashLiteLatest / Hydrogen4 ids |
| `/api/mode` | POST | `{mode}` | code/architect/debug/general/creative |
| `/api/title` | POST | `{title}` | current session title |
| `/api/session/new` | POST | — | fresh session; broadcasts `sessionStarted` |
| `/api/session/load` | POST | `{id}` | broadcasts `sessionReset` → bounded `historyBatch` → `sessionStarted` |
| `/api/session/rename` | POST | `{id, title}` | Mongo + live engine title |
| `/api/session/{id}` | DELETE | — | Mongo delete |

The engine-to-web path is ONE bounded, ordered queue (soft cap 256 events;
hard cap 4 096). `send` never blocks: once the soft cap is reached,
presentation deltas (`streamDelta`/`thoughtDelta`) are shed and counted, and
the browser receives `lagged` to fetch a fresh snapshot. Every other event —
commits, turn boundaries, permission and question prompts, todos, plans — is
always enqueued in order. At the hard cap the oldest event is evicted with
the same `lagged` report, so a dead consumer cannot grow the queue without
bound or strand the input latch.

The pump drains in bursts (`pop_batch(256)`) and coalesces them before
fan-out: adjacent deltas merge into one frame and superseded full snapshots
(tool calls, tokens, todos, goals) collapse to the newest, while every other
event acts as an ordering barrier. A 2 000-delta burst becomes ~9 SSE
frames. The fan-out bus carries `Arc<str>` (zero-copy across tabs) and is
bounded at 512 envelopes; per-client lag uses the same recovery path.

History snapshots and session-load batches contain at most 100 messages.
`GET /api/history` fetches older pages by an exclusive message index, so a
long session is not copied into every reconnect response or rendered into
the browser at once. This bounds transport and UI memory; the engine and
MongoDB still retain the complete transcript for model context and
persistence. The engine still holds the full history in memory for
generation.

These bounds are measured, not assumed: `cargo bench --bench hot_paths`
(`bun run bench`) is a dependency-free release-profile harness covering SSE
framing, request-body serialization, history building, envelope encoding,
burst coalescing, sanitizers, and the pump end-to-end. Current numbers live
in `AGENTS.md` ("Browser-hardening & performance pass").

The web client authenticates with the local token and session-cookie flow
described above; query-token access is restricted to GET/HEAD for SSE.

Response shim: `{"ok":true}` / `{"ok":false,"error":"…"}` with 400/409.

---

## 4. Rust implementation inventory (done)

- `Cargo.toml` — `axum = "0.8"`, `tower-http = {0.6, cors}`, bin target
  `nexus-server` (`src/bin/nexus-server.rs`).
- `src/web/mod.rs` — module docs + re-exports (`router`, `spawn_pump`,
  `AppState`, `DEFAULT_ADDR = "127.0.0.1:7421"`).
- `src/web/conv.rs` — engine event → JSON envelope mapper (manual shapes for
  `PermissionRequest`, `PlanProposal`, `GoalState` which carry no serde;
  `PermissionDecision` parsed from `once|always|no`; direct serde for hot
  streamed event shapes). 9 tests.
- `src/web/state.rs` — `AppState` (engine + broadcast bus 512 + busy latch +
  workspace cwd), welcome builders (boot + engine-live;
  model detail, mode chip, env key,
  `abbreviate_home`, `get_current_branch_raw`, `project_context::load`,
  short-TTL workspace-facts cache), the ordered engine-event pump
  (`pop_batch` → `coalesce` → `broadcast`), `BusyGuard` RAII latch,
  `build_state` latest-100 snapshot with the live turn, session summaries,
  and history-page serde. 10 tests.
- `src/web/routes.rs` — router assembly, security middleware (Host /
  origin validation, Bearer + cookie + GET-only query-token auth, per-IP
  token-bucket rate limiting → 429 + `Retry-After`), loopback-only CORS
  (`localhost`, `127.0.0.0/8`, `[::1]`, any port, plus `NEXUS_CORS_ORIGINS`
  exact origins), request logging, and the shared `ConsoleResult` response
  shim (`ok`/`error` + codes).
- `src/web/handlers_*.rs` — handler families split out of the former
  monolithic routes file: `handlers_workspace` (file/tree/search/git/
  symbols/stats/templates reads), `handlers_turn` (message, cancel,
  permission, question), `handlers_sse` (the one live event stream),
  `handlers_plan`, `handlers_settings` (model/mode/title),
  `handlers_sessions` (CRUD + new/load flows shared with the slash ladder),
  `handlers_process` (managed background processes + fingerprint),
  `handlers_auth` (login/logout/status) and `handlers_pqc` (post-quantum
  studio). Handler tests stay together in `routes.rs` (they share one
  `test_state` helper and span several modules).
- `src/web/rate_limit.rs` — dependency-free per-IP token bucket
  (`NEXUS_RATE_LIMIT` req/s, `NEXUS_RATE_BURST`; `0` disables). 3 tests.
- `src/web/slash.rs` — **server-side slash ladder** (port of the CLI
  `App::handle_submit`): `classify(&str) -> Option<Action>` (roots, aliases
  `/h` `/?` `/cls`, `/g` prefix) → `handle(state, Action)`; notice arms
  commit through `engine.add_system_message` (stream via the event pump,
  persisted in Mongo); turn arms (`/go` `/redo` `/review` `/plan x` `/go x`)
  claim the busy latch → 409 `"A turn is running"`; `/model` `/mode` switch
  the live engine with established command notices; bare `/sessions` + `/commands`
  are text arms (web deviations, §7.5); `/help` `/doctor` `/todo`
  `format_sessions_list` etc. keep familiar command wording.
  `post_message` dispatches `classify` before chat, so a
  `/`-command can never reach the model as text. All spawned turn/plan/goal
  flows hold a `BusyGuard` so a panic cannot leave the composer disabled.
  13 tests.
- `src/lib.rs` — `pub mod web;` registered.
- `cargo check --bin nexus-server` ✅ clean.

Engine integration points (including the bounded event sender and page API):
`ChatEngine::{new, send_message, resolve_permission, resolve_question,
cancel_turn, cancel_plan, plan_running, snapshot_history, todos,
update_todo_state, clear_todo_state, pending_plan, clear_pending_plan,
execute_plan, switch_model, switch_mode, start_new_session,
restore_stored_session, snapshot_history_page, token_count, session_id_snapshot, session_title,
set_session_title, auto_mode}`, `ChatEngine::store`
(`list_sessions/load_session/rename_session/delete_session`),
`CONTEXT_WINDOW_TOKENS`, `config::gemini::{get_api_key, get_model_detail,
MODEL_DETAILS, DEFAULT_MODEL}`, `config::modes::get_mode_config`,
`services::git_review::get_current_branch_raw`,
`services::project_context::load`, `utils::path::abbreviate_home` (public),
`SendMessageOptions {plan_objective, …}`.

---

## 5. How to run (today)

```bash
# once, for browser dependencies
cd webui && bun install

# from the repository root, start Rust + Next.js together
bun run dev
# then open http://localhost:3000
```

Dev notes: `NEXT_PUBLIC_NEXUS_API` overrides the API base (default
`http://127.0.0.1:7421`). CORS accepts loopback origins only (any port), plus
exact origins from `NEXUS_CORS_ORIGINS`; this API runs tools with the user's
privileges, so a random web page must not be able to call it. The server
refuses non-loopback binds unless `NEXUS_ALLOW_REMOTE=1`.

The Rust backend runs quietly in the terminal. Fatal startup errors still
surface; request, model, tool, and offline-session diagnostics stay out of
the terminal.

**Smoke-verified (curl, browser-less):**
- `GET /api/state` → bounded snapshot without a token; scrollback is fetched
  through `GET /api/history`
- `POST /api/message` → SSE frames: `state` → `historyCommitted(user)` →
  `historyCommitted(system, "GEMINI_API_KEY not set")` →
  `turnFinished`
- busy latch: 2nd message while a turn runs → 409; released after
  `send_message` completes (2nd POST succeeded right after turn 1)
- `POST /api/session/new` → new id; `/api/title` → ok; unknown-id load →
  parity error `Could not find session <id>`; persisted sessions are listed
  in `/api/state`.

---

## 6. Known issues & immediate next steps (resume here)

1. ~~`history_committed` / `todos` test failures~~ — **fixed**: whole-item
   serialization keeps the HistoryItem `type` tag; todos map through
   `TodoStatus::as_str()` ("pending" | "in_progress" | "completed"; the
   enum's plain-lowercase serde form "inprogress" is deliberately not used
   on the web wire). Web tests now 28/28.
2. ~~Smoke test the server end-to-end~~ — **done** (2026-11-01): with the
   real key the SSE flow is `state → historyCommitted(user) → thinking →
   streamDelta → historyCommitted(assistant) → tokens → turnFinished`.
3. ~~Scaffold `webui/`~~ — **done**, and the chat loop is live and
   headless-verified (§7.5).
4. **The root-cause page bug (fixed, remember it):** `app/page.tsx`'s boot
   effect returned `closeNexusStream()` with deps `[phase]` — the
   `setPhase("ready")` re-render killed the EventSource one tick after
   opening and `wantOpen=false` forever → "prompt sent, no response ever".
   Rule now: the stream is owned by `lib/sse.ts`; only a real unmount
   closes it.
5. Next engine-adjacent surfaces worth wiring: `POST /api/compact` (manual
   `/compact`), `/init` & `/memory` equivalents (project memory),
   attachments (bundle budget already lives in `chat.rs`), `/undo` turns
   (currently notice "not wired in web v1"), tool-card height-morph CSS.
   Slash-palette arguments are solved (selection inserts the command;
   arguments follow it, `/review the last commit` works verbatim).

Deviations to remember: Mongo unavailable → `list_sessions` error is
swallowed (`unwrap_or_default`) in `build_state` only; `/api/sessions`
returns the error string (browser toast).

---

## 7. Frontend blueprint — `webui/` *(status: shell built — see §7.5)*

### Stack
Next.js (App Router, client components for everything interactive) · Bun
(bun install/run) · Tailwind v4 (`@import "tailwindcss"` + `@theme`
tokens; `@tailwindcss/postcss`) · `react-markdown` + `remark-gfm` ·
`shiki` (server-highlighter or `shiki/stream` chunks) · Typed API client +
`EventSource` hook (direct stream connection; auth can be added later).

Suggested scaffold:
```
webui/
  app/page.tsx            # single-page shell (no routes needed)
  components/transcript/  # WelcomeHero, MessageCard, MarkdownStream,
                          #   ToolCallCard, ShellCarrier, TurnFooter
  components/composer/    # Composer, SlashAutocomplete, ModeModelPicker
  components/modals/      # PermissionModal, QuestionModal, PlanCard
  components/rail/        # SessionList, TodoPanel, ContextRail
  lib/api.ts  lib/sse.ts  lib/store.ts (zustand)  types/wire.ts
```

### Design language — "Obsidian Frost"
The CLI's frost identity carried to glass and light:

**Palette (Tailwind `@theme`)**
- `--color-ink-900/950`: #0B1120 / #070B14 — app field; panels `#10183099`
  with `backdrop-blur`.
- `--color-frost-text`: #D9E4F6 · secondary text `#8CA3C7` · hairlines
  `white/6`.
- `--color-teal-core`: #45E3C8 (primary CTA, streaming caret, focus ring).
- `--color-violet-frost`: #B48CF2 (nexus identity, mode Architect).
- `--color-amber-hint`: #E9B45A (tokens/ctx pressure, warnings).
- Risk: mint #5EEAB4 / amber #E9B45A / ember #F87C6A.
- Mode chips: Code teal · Architect violet · Debug ember · General blue
  #6AA5F8 · Creative pink #E58FD1 (carried from status_bar.rs).

**Type**
- Display: `Instrument Serif` italic — hero wordmark, empty-state lines.
- Body: `Manrope` (400/500/600) or `Inter Tight` — transcript prose.
- Code: `JetBrains Mono` (shiki theme darkened to the palette).
- Rhythm: 8-pt scale; transcript measure `max-w-[46rem]`; composer
  measure matches.

**Surfaces**
- Left rail 260px: sessions (today/earlier groups, active row glow), mode·
  model chips, context file, token/ctx bar.
- Main transcript: generous air; user turns sit in a frosted chip aligned
  right; assistant prose full-measure; system notices as quiet center
  pills; tool groups = accordions with risk dot + timing chips (⏳ think,
  ▸ total). Turn footer grammar from the CLI kept verbatim:
  `▸ 2.5s · ⚙ model · ⚡ Coding`.
- Composer: floating pill, inner shadow when idle, teal focus ring +
  subtle lift when streaming; Stop button replaces send while streaming;
  slash autocomplete card (19-command catalog ported from
  `config/commands.rs` for hints only — the server owns semantics).
- Welcome hero: unboxed canvas presentation with "What are we building?", workspace/git line, and The Thread suggestion list (1 to 4 keyboard shortcuts to fill composer).

**Motion** (respect `prefers-reduced-motion`)
- Stream: caret block that breathes; assistant block slides in once, then
  pure content flow (no per-token repaint jank; batch paints on rAF).
- Thinking: shimmer on `thoughtDelta` preview line (mono, italic, dim).
- Modals: 150–200ms fade + 8px rise; permission choices keyboard-first
  (1/2/3, Esc=deny).
- Tool card transitions: height morph 180ms; new tool slides from top.

**Interaction details to nail (parity):**
- Permission modal shows the SAME three choices + content preview; `Always`
  persists server-side automatically.
- Question modal: `Question n of total · header` chip, 1–4 questions,
  multi-select checkboxes, free-text "Other" (engine appends implicitly),
  per-question skip = `""` answer.
- Plan card after `/plan`: objective, collapsible plan text, buttons
  Execute / Discard (refine later via `/redo`-style prompt in v1.1).
- Todo panel: in_progress first (activeForm), completed dim with ✓,
  pending □, fold `… N more tasks` past 8, hidden when empty/all done.
- Sessions: relative dates, rename inline (same title rules), delete with
  confirm; load replaces transcript via `sessionReset`→`historyBatch`.

### Non-goals for v1
Attachments bundle UI, `!` shell passthrough composer, `/review` scopes,
goal-engine panel (wire exists), sessions picker pagination subtleties,
multi-tab concurrent turns (single active turn per session, 409 otherwise).

---

## 7.5 Frontend shell — BUILT (this session)

Stack confirmed on disk: `next@16.4.3` · `react@19.3.0` · `tailwindcss@4` ·
`react-markdown@10` · `zustand@5` · `shiki@4.5` (theme **vesper**).

**Next 16 specifics learned:** `LayoutProps<"/">`/`PageProps` typed helpers
are global; generated `next.config.ts` ships `cacheComponents: true`,
`partialPrefetching: true`, Tailwind via `@tailwindcss/turbopack`; metadata
API unchanged. (`webui/AGENTS.md` mandates reading
`node_modules/next/dist/docs/` before coding — keep doing that on API
doubts.)

Files written (all under `webui/`):

| File | Role |
|---|---|
| `app/globals.css` | **Obsidian Frost tokens** — ink/frost/teal/violet/amber scales, mode-chip colors, radii, `glass`/`glass-soft`/`text-gradteal` utilities, ambient aurora field + grain, motion keyframes (reduced-motion aware), full markdown prose CSS |
| `app/layout.tsx` | fonts (`Manrope` body, `Instrument Serif` display, `JetBrains Mono`), metadata/themeColor |
| `app/page.tsx` | shell: boot (state fetch) → stream open; reconnect toast and server-unavailable retry card |
| `types/wire.ts` | complete TS mirror of the Rust wire (§3) |
| `lib/api.ts` | REST client and typed helpers |
| `lib/sse.ts` | EventSource lifecycle: connect/reconnect backoff (0.5→4s), resync via `GET /api/state` on error and `lagged` |
| `lib/store.ts` | zustand reducer — every envelope → immutable slices: history, welcome, draft/thought/thinking, liveTools, permission, question, todos, pendingPlan, tokens, busy |
| `lib/commands.ts` | 19-command slash catalog + fuzzy suggest |
| `components/Rail.tsx` | brand + workspace chips, New chat, session list (Today/week/month grouping, rename dbl-click, delete, load), context-pressure bar (amber ≥80 / ember ≥92) |
| `components/Transcript.tsx` | scroll container, stick-to-bottom w/ `↓ jump` chip, live zone (thought shimmer, live tool cards, draft markdown, thinking spinner), live-zone `Header` reusing turn header grammar |
| `components/Turns.tsx` | WelcomeHero (unboxed canvas, The Thread suggestions 1-4, git/workspace facts), UserTurn, SystemNotice, AssistantTurn, The Thread tool group |
| `components/Markdown.tsx` | react-markdown + gfm; shiki async highlighting w/ memo + fallback pre; copy button; frost-prose skin |
| `components/Composer.tsx` | pill composer: autogrow, Enter send / Shift-Enter newline, global Esc→stop, command-specific slash actions, keyboard-accessible pickers |
| `components/GoalPanel.tsx` | autonomous-goal progress, milestones, recent activity, and stop control |
| `components/Modals.tsx` | PermissionModal (Once/Always/Deny, keys 1/2/3+E) · QuestionModal (sequential questions, numbered options, free-text Other, Esc-skip answers as `""`) · PlanCard (execute/discard, collapsible text) |
| `components/TodoPanel.tsx` | task checklist above the composer — `📋 tasks · n/m done`, in_progress first (activeForm + teal dot), ✓ dim completed, □ pending, fold at 8, hidden when empty/all-done (CLI parity) |

Validation state: `bunx tsc --noEmit` **clean**; the app opens directly into
the workspace and shows a retry state if the Rust server is unavailable.

**Next UI steps (browser pass):**
1. Open :3000 with a real key — verify streaming text, thought shimmer, tool cards vs CLI behavior.
2. ~~TodoPanel~~ — **built** (`components/TodoPanel.tsx`, mounted above the composer; CLI-identical fold/status/glyph rules). Remaining: verify it follows `todo_write` + plan rounds live.
3. Attachments UI and a dedicated `/commands` browser — §7 non-goals list.
4. Install Playwright + a couple of headless e2e assertions (gate→stream→stop).

### 7.6 Chat loop — LIVE + browser-verified (2026-11-01, evening)

Playwright (headless chromium, real key) against `nexus-server` + `next dev`:

- **Plain turn renders end-to-end**: thinking spinner → streaming draft
  (`main > section` grows 164→549→623 chars while streaming) → `.nexus-caret`
  visible mid-stream → finalize footer `▸ 1.8s · ⚙ model`, caret cleared.
- **Slash ladder notices verbatim** in the transcript: `/todo` →
  `📋 No todo list yet — …`, `/new` →
  `✨ Started a new chat session.` + transcript reset (verified the section
  is empty of the previous turn).
- **Zero console errors** across all probes. One correct 409 seen once in
  the e2e probe because its `text=` locator matched the user's own message
  echo before the turn finished — wait for assistant-only text in probes.

## Frontend hardening landed in this session

| Area | Change |
|---|---|
| `app/page.tsx` | boot effect no longer owns the stream (cleanup guards `alive` only); `useEffect(() => () => closeNexusStream(), [])` is the sole closer — the "no response ever" root cause |
| `lib/sse.ts` | stream owned by the module (`wantOpen` + superseded-connection rule); reconnect resync via `resyncState()` before reopening |
| `lib/store.ts` | `resyncState()` (GET → `state` envelope) + `lagged` merge; `sessionStarted` clears history/todos/pendingPlan; `pushToast` slice (auto-clear 4.2s) |
| `components/Composer.tsx` | Enter activates the highlighted command, Tab fills it; `/mode`, `/model`, `/sessions`, and `/review` open Web UI pickers; other commands run or fill required arguments; picker choices are keyboard navigable; bare `/` opens the catalog and letters narrow it |
| `components/Rail.tsx` | refresh after every mutation; two-step delete confirm (✓/✕); relative dates (`now/2m/4h/3d/Oct 21`) |
| `components/Modals.tsx` | QuestionModal multiSelect rewritten: ☑/☐ checkboxes, Enter submits `label1, label2[, other]`, skip always available (button + Esc), free-text Other rides with multi |
| `app/globals.css` | `.nexus-caret` breathing teal block; `.composer-lift` when busy; measure tightened to `max-w-[46rem]` |

---

## Frontend senior pass — 2026-11-03

Performance, correctness and UX overhaul of `webui/`. Verified with
`bunx tsc`, `eslint`, `bun test` (30 passed), production build, and
headless-Chromium (Playwright) runs against the real stack.

### Bundle & rendering

| Change | Effect |
|---|---|
| Shiki is fully lazy: `lib/highlighter.ts` — core + **JavaScript regex engine** (`forgiving`, no wasm) + per-language chunks loaded on first code block | initial JS for `/` ≈ **785 KB → 258 KB**; a transcript with no code never pays for highlighting |
| Highlight output uses shiki's `light-dark()` default color | one pass serves both themes; theme switches never re-highlight |
| ReactMarkdown component map hoisted to module scope; turn components (`UserTurn`, `AssistantTurn`, `SystemNotice`, `ToolGroup`, `ToolCard`, `Header`, `Markdown`) memoized | streaming deltas no longer re-render the whole history |
| `mergeHistory` parses timestamps once (was: `Date.parse` inside the comparator) | O(n log n) with n parses total |
| Stick-to-bottom effect no longer forces layout on every render; live-header timestamp frozen per turn; sessions grouping via `Map` | fewer forced reflows, no jitter |
| `api.ts`: 15s `AbortSignal.timeout` on every REST call; SSE reconnect backoff now time-bounded | hung `/api/state` can no longer block reconnection forever |

### Next.js hygiene

- Removed experimental `cacheComponents` / `partialPrefetching` (no value on a
  single-route local tool); turbopack rule kept; `poweredByHeader: false`.
- Security headers on all routes (`nosniff`, `X-Frame-Options: DENY`,
  `Referrer-Policy`, `Permissions-Policy`); `themeColor` is media-paired
  light/dark; `robots: noindex`.
- Inline theme bootstrap now sets `colorScheme` alongside `dataset.theme`
  (matches shiki's `light-dark()` switching); FOUC-free first paint kept.
- Added `app/error.tsx` (in-place retry), `app/global-error.tsx`
  (self-contained root failure page), `app/not-found.tsx`; removed empty
  `app/preview/` and the page↔Transcript import cycle (`Spinner` extracted).
- Circular dependency `app/page.tsx` ↔ `components/Transcript.tsx` eliminated.

### Correctness fixes

1. **Question modal asked the wrong question** — it always rendered the
   *last* entry in the batch and skipped earlier ones. Now it walks questions
   in wire order (`questions[answers.length]`), with progress dots and
   sequential commit semantics; digit shortcuts select options; Esc skips
   (always available); recorded answers shown as chips.
2. **Slash palette no longer executes on selection** — selecting a command
   inserts `/{id} ` into the composer (keyboard discovery = completion), so
   `/review the last commit` works verbatim. Bare interactive commands
   submitted as text open their browser surface instead of hitting the
   server's CLI usage notice: `/sessions` (vault), `/review` (scope picker),
   `/plan`/`/goal` (objective forms), `/model`/`/mode`/`/clear`/`/compact`
   (pickers/confirmations). Verified headless end-to-end.
3. Session reset now clears a stale welcome hero.
4. Store: delta batching retained (ordering barrier semantics), toast timer,
   snapshot merging — behavior unchanged, allocation-tightened.

### UI redesign — tool calls / permission / question

- **Tool activity**: collapsible group header (live/done/failed counts,
  aggregate duration, `useId`-scoped body); two-line cards — name + SVG
  status pip (breathing teal bar while running / pause glyph while awaiting
  approval) and full-width mono args row; risk tier as quiet uppercase
  trailing text; status pill right; teal/amber/ember border by state; an
  indeterminate 2 px progress hairline on running cards; output/error bodies
  capped with internal scroll; "completed with no output" ghost row; file
  edits still open side-by-side by default.
- **Permission gate**: `role="alertdialog"`, focus captured + restored,
  risk-tinted kicker (file change = amber, destructive command = ember) with
  tool glyph, action-first headline (`Run this command?` / `Apply this
  edit?`), target in a scrollable mono block with a copy button, labeled
  4-line preview for file tools, single row of actions —
  **Allow once** (solid teal, `kbd 1`), **Always** (mint, `kbd 2`),
  **Deny** (ember, `kbd 3`) — and an accurate footnote naming what Always
  remembers (this exact command / this file) and where
  (`~/.nexus-cli/permissions.json`).
- **Question sheet**: sequential flow with progress dots, header chip,
  two-or-one column options with number/check affordance and descriptions,
  `role="radiogroup|group"` + `aria-checked`, multi-select submits the
  checked set with the button showing the count, footer kbd hints, focus
  management throughout.
- Chats vault: `role="dialog"` + `aria-modal` + `aria-labelledby`, focus
  restored to the opener on close.

### Tests

- `bun run test` (bun:test, zero new runtime deps; `@types/bun` added for
  typing): **30 tests** — compact-pipe-table repair, slash suggestions,
  history merge/sort, lazy highlighter (incl. `light-dark()` output).
  Root `bun run check` now runs cargo check + tsc + web tests.

---

### Web and terminal interaction differences

| Terminal client | Web client | Why |
|---|---|---|
| bare `/sessions`, `/review` | chats vault / review scope picker | Web UI owns these interactive surfaces |
| `/commands` | text list commits as a system notice | composer suggestions provide keyboard command discovery |
| `/undo` | notice `not wired in web v1` | checkpoint UI pending |
| `/model`, `/mode`, `/review`, `/goal`, `/clear`, `/compact` | Web UI picker, objective form, or confirmation before dispatch | Web UI owns command interaction and progress |
| picker pagination colors etc. | n/a — web has no picker | — |

---

### 7.8 Layout & UI Playwright Audit Pass & ShadCN Adoption (2026-11-22)

Comprehensive automated audit with Playwright driving real Google Chrome (`/usr/bin/google-chrome`) across 8 device viewports (`desktop-1920` to `mobile-360`). Findings: **24 → 0**.

1. **Rail dock flex-direction bug:**
   - `<aside>` had `flex-flex-col` typo in class declaration, defaulting to `flex-row`. `<nav>` and `<footer>` laid out horizontally, overflowing the 280px sidebar and overlapping the main section.
   - Fixed to `flex-col h-full min-h-0`, with `min-h-0 flex-1 overflow-y-auto no-scrollbar` on `<nav>` and `shrink-0` on `<footer>`.
2. **Composer chips mobile layout:**
   - On narrow mobile viewports (360px and 390px), model/mode labels were too long and the desktop keyboard shortcut (`⌥M`) was unhidden (`flex shrink-0`), pushing the `RouterChip` under the send button's hit box.
   - Fixed by adding `shortModel()` helper (`max-w-[4.8rem] sm:max-w-[9rem]`), hiding `⌥M` on viewports below `lg` (`hidden lg:flex`), and adding `shrink-0` to chip containers.
3. **Automated flow triggers & attributes:**
   - Added `aria-label="Open command palette and chats"` and `title="Toggle Scratchpad..."` triggers to the Chats and Scratchpad dock buttons to support keyboard/palette automation.
   - Added `aria-label="Toggle light and dark appearance"` to `ThemeDockButton` for automated theme testing.
4. **Local auth discovery:**
   - Restored reading `~/.nexus-cli/auth_token` in `/api/auth-token/route.ts` so local frontend startups auto-authenticate without triggering modal backdrops.
5. **ShadCN UI Deep Adoption:**
   - Configured `components.json` with `@/components`, `@/components/ui`, and `@/lib/utils`.
   - Added canonical `cn()` helper (`clsx` + `tailwind-merge`).
   - Implemented foundational ShadCN primitives in `webui/components/ui/`:
     - `Button` (`components/ui/button.tsx`): CVA variants (`default`, `teal`, `destructive`, `outline`, `secondary`, `ghost`, `link`, `subtle`) and sizes (`default`, `sm`, `lg`, `icon`, `icon-sm`) with Radix Slot support.
     - `Badge` (`components/ui/badge.tsx`): Variants for statuses and tiers (`default`, `secondary`, `destructive`, `outline`, `teal`, `amber`, `violet`, `mint`).
     - `Card` (`components/ui/card.tsx`): `Card`, `CardHeader`, `CardTitle`, `CardDescription`, `CardContent`, `CardFooter`.
     - `Dialog` (`components/ui/dialog.tsx`): Accessible `@radix-ui/react-dialog` modal overlay and content.
     - `Tabs` (`components/ui/tabs.tsx`): `@radix-ui/react-tabs` view switchers.
     - `Tooltip` (`components/ui/tooltip.tsx`): `@radix-ui/react-tooltip` helper tags.
     - `Separator` (`components/ui/separator.tsx`): Accessible `@radix-ui/react-separator`.
     - `Input` (`components/ui/input.tsx`): Styled, accessible input field with focus ring tokens.
     - `DropdownMenu` (`components/ui/dropdown-menu.tsx`): Full Radix UI dropdown suite (Trigger, Content, Item, Label, Separator, etc.).
     - `Skeleton` (`components/ui/skeleton.tsx`): Accessible pulse-animated placeholder loading primitive.
   - Deeply migrated interactive components across the frontend:
     - `Modals.tsx`: PermissionGate choice buttons and target copy (`Button`, `Badge`, `Separator`), QuestionSheet option flow (`Badge`, `Input`, `Button`), PlanCard actions (`Badge`, `Button`).
     - `CodexModal.tsx`: Canvas desktop view switcher (`Tabs`, `TabsList`, `TabsTrigger`), revision selector and CDN injector (`DropdownMenu`), language/project badge (`Badge`), control actions (`Button`).
     - `CodexCard.tsx`: Inline artifact action buttons (`Button`, `Badge`).
     - `ShortcutsModal.tsx`: Filter search (`Input`), total badge (`Badge`), close/clear/done actions (`Button`).
     - `ExportModal.tsx`: Header and copy/download/close actions (`Button`), character/line count telemetry (`Badge`).
     - `StatsModal.tsx`: Telemetry cards (`Card`), compact context actions (`Button`), usage status tags (`Badge`).
     - `TemplatesModal.tsx`: Framework filter categories (`Button`), prompt search (`Input`), category badges (`Badge`), action triggers (`Button`).
     - `Turns.tsx`: Assistant header pin and copy (`Button`), Ground Truth badge (`Badge`), Tool activity and status pills (`Badge`).
     - `TranscriptSearch.tsx`: Search query input (`Input`), matches badge (`Badge`), navigation actions (`Button`).
     - `Rail.tsx`: Chat count indicator and session chip (`Badge`).
     - `WorkspacePanel.tsx`, `AuthModal.tsx`, `TodoPanel.tsx`, `GoalPanel.tsx`, `MetricCards.tsx`: Deeply powered by ShadCN `Button`, `Input`, `Badge`, `Card`.

---

### 7.9 Slash Suggestions Repair, ShadCN Dropdowns, and Inline Chats Sidebar (2026-11-22)

UI repair and feature pass focused on composer usability and sidebar simplicity:

1. **Slash Command Suggestions Restored (`webui/components/Composer.tsx`):**
   - **Root Cause 1 (Positioning Anchor):** The outer composer container `<div className="mx-auto w-full max-w-[62rem]...">` lacked the `relative` CSS positioning rule. As a result, the suggestions list with `absolute bottom-[calc(100%+10px)] left-0` positioned itself relative to the chat `<section>` container with `overflow-hidden`, placing the menu above the entire viewport where it was clipped and completely invisible.
   - **Root Cause 2 (Stale Escape Suppression):** `dismissedQuery !== value` caused suggestions to remain permanently suppressed after an initial Escape keypress on `/`.
   - **Fix:** Added `relative` to the composer container (`relative mx-auto w-full max-w-[62rem]`), positioned the suggestions with `bottom-[calc(100%+8px)] left-4 right-4 sm:left-4 sm:right-auto sm:w-[28rem] z-40 border border-line`, and replaced rigid string matching with a clean `dismissedSlash` state that automatically resets whenever `value` changes.
2. **Model, Mode, and Router ShadCN Dropdown Migration (`webui/components/Composer.tsx`):**
   - **Root Cause (Conflicting Menus & No Outside-Click):** Clicking `ModelChip`, `ModeChip`, or `RouterChip` simultaneously opened two uncoordinated menus (an inline dropdown with `bottom-full` inside the chip and a duplicate `<Popover>` on the bottom-left of the composer), neither of which possessed click-outside dismissal handlers.
   - **Fix:** Replaced both implementations with ShadCN `DropdownMenu` (`@/components/ui/dropdown-menu`). Used `modal={false}`, `side="top"`, `align="start"`, and `sideOffset={8}`. This provides automatic Popper positioning, smooth keyboard navigation, item selection, and instant outside-click/Escape dismissal without locking pointer events. Removed the duplicate `<Popover>` blocks from the composer.
   - Added backdrop outside-click dismissal to the remaining modal surfaces (`/review`, `/plan`, `/goal`, `/clear`, `/compact`).
3. **Simplified Sidebar with Inline Recent Chats (`webui/components/Rail.tsx`):**
   - Restructured the left navigation rail into a clean, modern layout:
     - **Header & Actions:** Brand mark + prominent `New Chat` (`+ New Chat`, `⌘N`) and `Chats Vault` (`⌘L`/`⌘K`).
     - **Inline Recent Chats:** Displays the session list (`s?.sessions`) directly in the sidebar with active conversation highlighting (`bg-teal-bright/12 border-teal-bright/25`), glowing indicator dot, mode pill, turn counts, relative timestamps (`timeAgo`), one-click instant loading, and quick-delete on hover.
     - **Simplified Workspace:** Retains essential tools (`Workspace`, `Scratchpad`, `Git Branch`, `Canvas`, active `Tasks`/`Goal`) while consolidating secondary tools (`Compute`, `Stats`, `Export`, `Templates`) into a clean ShadCN `DropdownMenu` (`More Tools`).
     - **Footer:** Compact actions for Theme toggle (`aria-label="Toggle light and dark appearance"`), Keyboard Shortcuts (`?`), and Sign Out.
4. **Automated Verification (`webui/test/composer-sidebar-audit.ts`):**
   - Added automated Playwright test suite running in Google Chrome asserting:
     - Slash command suggestions appear upon typing `/` (35 commands populated, positioned above composer).
     - Escape key dismisses suggestions.
     - Model, Mode, and Router chips open ShadCN DropdownMenus and close on outside click.
     - Recent chats render inline in the rail sidebar with metadata and delete actions.
     - Secondary tools dropdown functions properly.
   - **Result:** 17 passed, 0 failed. All 67 web unit tests and 443 Rust engine tests remain 100% green.

### 7.10 Sidebar UI & UX Overhaul: Temporal Grouping, Filter Search, and Inline Safety (2026-11-22)

Comprehensive UX and interaction polish for the left Rail sidebar (`webui/components/Rail.tsx`):

1. **Temporal Chat Grouping (`groupSessions`):**
   - Automatically categorizes conversation history into temporal buckets: **Today** (< 24h), **Yesterday** (24h–48h), **Previous 7 Days** (2d–7d), and **Older** (> 7d).
   - Provides clean section dividers with uppercase tracking, matching industry-standard navigation patterns (Cursor, Claude, ChatGPT).
2. **Instant Search & Real-Time Filter:**
   - Dedicated filter input (`Filter chats… (⌘L)`) directly in the sidebar with magnifying glass glyph and live match count indicator.
   - Filters conversations dynamically across both chat title and mode identity.
   - Seamless one-click clear button (`✕`) to quickly reset to the full chronological list.
   - Displays friendly empty states when no chats match the filter query.
3. **Inline Chat Renaming:**
   - Users can rename conversations inline either by double-clicking the title or clicking the dedicated edit action button on hover.
   - Renders a focused inline text input with teal ring styling:
     - `Enter` submits and commits the rename via `api.renameSession(id, title)`.
     - `Escape` or blur immediately cancels without losing state or causing unwanted page reloads.
4. **Two-Step Safe Delete Confirmation:**
   - Accidental single-click deletion on hover eliminated.
   - Clicking the trash icon switches the item row to an inline confirmation prompt: `Delete chat? [Delete] [Cancel]`.
   - Prevents accidental data loss while avoiding disruptive full-screen modal alerts.
5. **Proportional Status Footer & Refined Dock Buttons:**
   - Added `iconOnly?: boolean` support to `DockButton` and `ThemeDockButton`.
   - Replaced crowded full-width text buttons in the 280px sidebar footer with a clean layout:
     - Live engine readiness status pill on the left (`● Ready` with pulsing mint indicator).
     - Compact 32px square icon buttons on the right for Theme appearance toggle (`aria-label="Toggle light and dark appearance"`), Keyboard Shortcuts (`?`), and Sign Out.
6. **Automated Verification (`webui/test/composer-sidebar-audit.ts`):**
   - Expanded Google Chrome Playwright harness to assert:
     - Temporal grouping ("Today") rendering.
     - Real-time search query filtering and clear button behavior.
     - Inline rename button, text input rendering, and Escape cancellation.
     - Inline two-step safe delete confirmation and cancel dismissal.
     - Footer readiness indicator and accessible theme toggle button.
   - **Result:** **29/29 tests passed** with 0 failures. All 67 web unit tests and 443 Rust engine tests remain 100% green.

---

### 7.11 Dark Mode in More Tools & Sidebar Expand/Collapse (2026-11-22)

1. **Dark Mode Toggle Placed in "More Tools" Dropdown (`webui/components/Rail.tsx`):**
   - Relocated the light/dark appearance toggle from the bottom footer bar into the simplified **More Tools** ShadCN `DropdownMenu`.
   - Displays dynamic Sun (`GlyphSun`) / Moon (`GlyphMoon`) icon with contextual label (`"Light Appearance"` or `"Dark Appearance"`), accessible `aria-label="Toggle light and dark appearance"`, and keyboard badge (`⇧⌘D`).
   - Powered by a reactive `MutationObserver` on `document.documentElement` (`data-theme`) to stay synchronized across all toggling mechanisms (menu clicks, shortcuts, system events).
   - Cleaned up the rail footer to display solely the live engine readiness status (`● Ready`), Keyboard Shortcuts (`?`), and Sign Out.
2. **Sidebar Expand & Close Functionality (`webui/app/page.tsx`, `webui/lib/store.ts`, `webui/components/Rail.tsx`):**
   - Added `sidebarOpen: boolean` (default: `true`), `setSidebarOpen(open: boolean)`, and `toggleSidebar()` to `NexusStore`.
   - **Close Sidebar Control:** Placed a clean 28px close button (`<GlyphSidebarClose />`, `aria-label="Close sidebar"`, tooltip `"Close sidebar (⌘B)"`) directly in the sidebar brand header next to the connection indicator.
   - **Expand Sidebar Control:** When the sidebar is collapsed, an accessible expand button (`<GlyphSidebarExpand />`, `aria-label="Expand sidebar"`, tooltip `"Expand sidebar (⌘B)"`) mounts at `top-3.5 left-3.5` in the main transcript canvas to allow one-click reopening.
   - **Keyboard Shortcut (`⌘B` / `Ctrl+B`):** Bound the universal sidebar shortcut `⌘B` in `webui/app/page.tsx` to toggle sidebar visibility instantly from anywhere in the application.
3. **Automated Verification (`webui/test/composer-sidebar-audit.ts`):**
   - Tested dark mode toggle in More Tools dropdown, verifying theme switching between dark and light appearance.
   - Tested close sidebar action, verifying rail unmounting and expand button appearance.
   - Tested expand sidebar action, verifying rail restoration.
   - Tested `⌘B` keyboard toggle round-trip (close and reopen).
   - **Result:** **38/38 tests passed** with 0 failures.

---

### 7.12 Batch Selection Deletion & One-Click History Clearing (2026-11-23)

1. **Backend Endpoints (`src/web/routes.rs`):**
   - Added `POST /api/sessions/batch-delete`: Accepts `{ ids: string[] }`, safely initiates a fresh session if the batch contains the active session, deletes each session document and its corresponding file checkpoints, returning `{ deleted: number, ok: true }`.
   - Added `POST /api/sessions/clear`: Invokes `SessionStore::clear_all_sessions`, resets the engine to a clean new chat session via `new_session_flow`, returning `{ deleted: number, ok: true }`.
   - Covered by Rust unit tests (`web::routes::tests::batch_delete_and_clear_sessions`).
2. **Frontend Client API (`webui/lib/api.ts`):**
   - Added `api.batchDeleteSessions(ids: string[])` and `api.clearAllSessions()`.
3. **Multi-Selection Mode (`webui/components/Rail.tsx`):**
   - "Select" action button in the Recent Chats header enters selection mode.
   - Shows top selection toolbar with "Select All" checkbox (dynamically scoped to filtered search results or all chats), selected item counter, and "Cancel" action.
   - Each conversation row displays a selectable checkbox; rows are highlighted on selection (`bg-teal-bright/18 border-teal-bright/40`).
   - "Delete Selected (N)" button prompts with safe inline confirmation `Delete N chats? [Delete] [Cancel]` before committing.
4. **One-Click Clear Whole History (`webui/components/Rail.tsx`):**
   - Trash glyph in the Recent Chats header triggers an immediate, safe inline confirmation card: `Clear entire chat history? This will permanently delete all N chats.`
   - One click on `[Clear All]` wipes history atomically, resets the canvas to a clean new chat, and displays a confirmation toast.
5. **Automated Verification (`webui/test/composer-sidebar-audit.ts`):**
   - Tested entering selection mode, toggling individual and Select All checkboxes, counter updates, and cancellation.
   - Tested triggering Clear Whole History, displaying inline confirmation card, and cancelling safely.
   - **Result:** **46/46 tests passed** with 0 failures. All 67 web unit tests and 444 Rust engine tests remain 100% green.

---

### 7.13 Typography, Sizing, and Alignment Polish (2026-11-23)

1. **Brand Header & Controls Alignment (`webui/components/Rail.tsx`, `webui/app/page.tsx`):**
   - Sized the brand header close button to `h-8 w-8 rounded-[10px]` matching `BrandMark`'s `h-8 w-8 rounded-[10px]` for exact optical symmetry.
   - Polished the Expand Sidebar button in `webui/app/page.tsx` to `left-4 top-3.5 h-8 gap-2 rounded-[10px] bg-panel-soft/90 px-2.5 text-[12px] font-medium backdrop-blur-xl shadow-sm`, matching the sidebar header's `px-3.5 pt-3.5` geometry.
2. **Recent Chats Header & Action Buttons (`webui/components/Rail.tsx`):**
   - Sized Select pill button (`h-6 px-2 text-[11px] font-medium`) and Clear History button (`h-6 w-6 rounded-[6px]`) to align with the section title (`text-[10.5px] uppercase tracking-[0.14em]`) and count pill (`text-[9.5px] font-mono`).
3. **Selection Toolbar & Item Row Geometry (`webui/components/Rail.tsx`):**
   - Standardized selection mode checkboxes to `h-4 w-4 rounded border-line accent-teal-core` across both the toolbar Select All row and individual conversation item rows.
   - Standardized chat title typography to `text-[12.5px] font-medium` in both normal mode and selection mode.
   - Standardized mode pill typography to `font-mono text-[9.5px] uppercase tracking-wide opacity-80` and turns/time metadata to `text-[10px]`.
4. **More Tools Trigger & Keyboard Shortcut Badges (`webui/components/Rail.tsx`):**
   - Replaced custom wrapper with a standardized dock row trigger: `h-8 w-full gap-2 rounded-[10px] px-2.5 text-[12px] font-medium text-frost-dim hover:bg-panel-soft hover:text-frost` with a custom SVG `GlyphTools` icon inside a `grid h-5.5 w-5.5 rounded-[7px] bg-panel-soft` frame.
   - Replaced invalid `py-0.2` in `kbd` badges with standard, crisp `px-1.5 py-0.5 font-mono text-[9.5px] text-frost-faint border border-line`.
5. **Footer Metrics (`webui/components/Rail.tsx`):**
   - Aligned footer padding to `px-3.5 py-2.5` to match header margins, with `text-[11.5px] font-medium` for the status indicator.
6. **Verification:**
   - Playwright headless Google Chrome suite: **46/46 passed**.
   - Bun web unit tests: **67/67 passed**.
   - Rust test suite: **444 passed (439 unit + 5 integration)**.
   - Next.js production build: clean.

---

### 7.14 Nexus Studio Design Guideline v1.0 Implementation & Full Hardening (2026-11-23)

Complete implementation of the **Nexus Studio Design Guideline (Version 1.0, November 2026)** across `webui/`:

1. **Color Tokens & Semantic Palette (`webui/app/globals.css`):**
   - **Two voices of color**:
     - **Cool Tide** (`--live` / `oklch(0.78 0.12 215)` dark, `oklch(0.48 0.14 215)` light) reserved strictly for the agent working (RunLine sweep, live pulse dots, active tab indicators, streaming highlights).
     - **Warm Brass** (`--attn` / `oklch(0.78 0.12 75)` dark, `oklch(0.48 0.14 75)` light) reserved strictly for waiting user decisions (permission gate, question sheet, unapproved plans).
   - **Graphite & Bone Neutrals**: `canvas`, `surface-1`, `surface-2`, `surface-3`, and `surface-inset` with crisp hairline borders (`line`, `line-strong`, `field-edge`). No brand gradients or purple washes.
   - **Signature Animations**: 1.9s non-linear RunLine sweep (`anim-runline`) and 1.8s live pulse (`anim-live-pulse`).
2. **Typography & Strict Radii Ladder (`webui/app/layout.tsx`, `webui/app/globals.css`):**
   - Dual typeface system: Google Fonts `Instrument_Sans` (`--font-sans`) for chrome and prose; `JetBrains_Mono` (`--font-mono`) for code, tokens, line numbers, tabular values, and diffs.
   - Radii scale: `4px` keycaps (`kbd`), `6px` buttons & inputs, `8px` menus & segmented controls, `12px` panels & code cards, `16px` dialogs & modal sheets, `22px` floating composer dock.
3. **Zero-Emoji Chrome Compliance (Section 8):**
   - All emojis eliminated from chrome and commands catalog; replaced with Lucide SVG icons (stroke width 1.5) and sentence-case labels.
   - Mode icons: Coding (`Code`), Architect (`Compass`), Debug (`Bug`), General (`MessageSquare`), Content (`PenTool`), Medical (`Stethoscope`), Tutor (`GraduationCap`).
   - Cognitive router paths: Auto (`Compass`), Fast (`Zap`), Deep Think (`Layers`), Codex (`Layout`), Chart (`BarChart2`).
4. **Shell Architecture & Components:**
   - **Header (`webui/components/Header.tsx`)**: 44px height, inline session renaming, 32px segmented pillar switcher (`Chat`, `Plan`, `Build`), run-state indicator (`Working`, `Waiting for decision`, `Idle`), 1px RunLine, and `⌘K` palette trigger.
   - **Rail (`webui/components/Rail.tsx`)**: 56px wide vertical dock expanding to 232px on hover/pin, 2px tide indicator on active items, Sessions Vault, Codex Canvas, Git Review, File Explorer, Tasks & Goals, Scratchpad, theme toggle, and shortcuts modal. On mobile (< 768px), transitions to a 56px bottom navigation bar.
   - **Composer Dock (`webui/components/Composer.tsx`)**: Floating 22px-radius glass dock (`max-w-[48rem]`), positioned `bottom-16 md:bottom-11` inside the workspace column (eliminating any overlap with Rail or tablet buttons), inverted neutral primary Send button, ember Stop button, drag-to-attach, `@` file chips, and `#` symbol inject.
   - **Status Line (`webui/components/StatusLine.tsx`)**: 28px bottom status line (`hidden md:flex` per Section 4), interactive model toggle and context gauge buttons with full 28px touch targets meeting WCAG 2.5.8.
   - **SidePanel (`webui/components/SidePanel.tsx`)**: 420–640px resizable side panel hosting Sessions, Codex Canvas, Git Review, File Explorer, Tasks & Goals.
   - **Modals & Secondary Surfaces**:
     - `PermissionModal`: 16px radius dialog, inverted neutral primary for Once, secondary for Always, danger for Deny.
     - `QuestionModal`: Option cards with trade-offs in muted typography below.
     - `PlanCard`: Warm Brass badge, inverted neutral primary button ("Execute plan").
     - `Scratchpad`, `ComputeModal`, `TemplatesModal`, `ShortcutsModal`, `FileExplorer`, `GitDiffModal`, `StatsModal`, `ExportModal`, `InteractiveTable`, `InteractiveChart`, and `MetricCards`.
   - **Component Gallery (`webui/app/gallery/page.tsx`)**: Live interactive reference surface at `/gallery` showcasing all tokens, buttons, inputs, thread nodes, cards, and diffs.
5. **Automated Verification:**
   - `bun run audit:ux`: **0 findings across all 8 device viewports** (desktop-1920 to mobile-360).
   - `bun run audit:visual`: **0 contrast issues across 8 surfaces × 2 themes**.
   - `bun run audit:connecting`: PASS (connecting hero verified, never blank void).
   - `bun run audit:markdown`: PASS (GFM 5×4 table rendered as semantic `<table>`).
   - `bun test`: **67 passed, 0 failed**.
   - `tsc --noEmit`: **0 type errors**.
   - `cargo check`: **0 errors (0.16s)**.
   - `next build`: clean production build.

---

### 7.15 Web UI Error & No-Output Recovery UX (2026-11-26)

Upgraded transcript error, empty-output, and notification UX purely in `webui/`:

1. **Error & No-Output Classification (`webui/lib/errors.ts`):**
   - `parseSystemNotice` classifies `Role::System` messages into inline error/warning cards (`high_demand`, `rate_limit`, `auth`, `context_limit`, `network`, `invalid_request`, `generic`), rich markdown cards (for multi-line diagnostics/command output), or compact status pills. Embedded Gemini JSON payloads (`{ "error": { "code", "message", "status" } }`) are extracted into plain summaries while keeping the formatted payload in an expandable disclosure.
   - `parseNoOutputTurn` detects empty assistant turns (including tool-only turns that ended without a reply) and `⚠️ Response stopped early (\`finishReason: ...\`)` turns (`SAFETY`, `RECITATION`, `MALFORMED_FUNCTION_CALL`, `MAX_TOKENS`, etc.).
   - `findRetryPrompt`, `fallbackModelFor`, and `inferToastTone` power turn recovery and toast styling.
2. **Inline Recovery Cards (`webui/components/Turns.tsx`):**
   - `InlineNoticeCard` (`role="alert"`/`"status"`) and `NoOutputCard` display semantic category icons, HTTP/`finishReason` badges, plain-language explanations, **Retry** / **Try Flash Lite** (or **Try Flash Latest**) / **Compact context** buttons, a `Copy details` control (`role="status"` feedback outside the button), and a native `<details>`/`<summary>` **Technical details** block.
3. **Live-Turn Cleanup & Notifications (`webui/lib/store.ts`, `webui/app/page.tsx`):**
   - `historyCommitted` (for `**Error:` system messages) and `turnFinished` clear residual `draft`, `thought`, `thinking`, and `liveTools` so failed turns never leave a stale live zone.
   - Floating toasts and the reconnecting indicator share a stacked `role="region" aria-label="Notifications"` container positioned below the header (`top-14`), styled by tone (`error`/`success`/`info`), with an explicit dismiss button and hover/focus timer pause.
4. **Verified:** `bun run check` (`cargo check`, `tsc --noEmit`, `bun test`: **115 passed** across 15 files), `cd webui && bun run build`, and headless Google Chrome visual verification (`errors-dark`/`errors-light`, 0 page errors, 0 horizontal overflow).

---

### 7.16 Studio Runtime, Background Processes & Route Alignment (2026-11-27)

1. **Background Process Monitor (`webui/components/TasksView.tsx`, `webui/lib/api.ts`, `webui/types/wire.ts`):**
   - Connected `api.processList`, `api.processLogs`, and `api.processStop` to `/api/process/*` endpoints for servers/watchers launched via `manage_process`.
   - Added a `Background processes` section in `TasksView` with status badges (`Running`, `Exited`, `Stopped`), conditional 4s polling while active processes run, one-click `Stop`, and lazy native `<details>`/`<summary>` stdout inspection.
2. **Permission & Thread Parity (`webui/lib/risk.ts`, `webui/components/Modals.tsx`, `webui/components/Turns.tsx`):**
   - Classified `manage_process` as `"dangerous"` (`"Background process"`) and handled `"start background process"` in `PermissionModal` (`$ ` command block + `"this exact command"` grant note + `overscroll-contain` on scrollable modal regions).
   - Updated `UserTurn` (`parseUserTurn` in `webui/lib/errors.ts`) to surface `[Router: ...]` and `[Codex Workspace Directive: ...]` wrappers cleanly as route badges, expanded `getCallPath` summaries in `TheThread` for `manage_process`, `data_visualize`, `todo_write`, `calc_eval`, and query tools, and added `aria-expanded` on step toggles.
3. **Composer, Error Recovery & Stats Sync (`webui/components/Composer.tsx`, `webui/components/StatsView.tsx`, `webui/lib/errors.ts`):**
   - Wired `Composer` Plan/Goal popovers to `{ planObjective }` and `/goal`, added model capability subtitles in `ModelChip`, normalized legacy tokens to OKLCH semantic tokens, updated `StatsView` sampling info (`1.0 · adaptive thinking`), and added HTTP `500`/`502`/`504` (`INTERNAL`/`DEADLINE_EXCEEDED`) recovery cards.
4. **Verified:** `cargo test` (**473 unit + 5 integration passed**), `tsc --noEmit` (**0 errors**), `bun test` (**117 passed** across 15 files), targeted `eslint` on modified files (**0 errors**), and `bun run build` clean.

---

## 8. Documentation habit

Every session that touches the web build updates this file (status line at
top + relevant sections). Full `cargo test` must be green before a phase is
declared done; new wire fields get a row in §3.
