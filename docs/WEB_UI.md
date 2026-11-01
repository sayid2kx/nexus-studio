# nexus — Web UI Blueprint & Build Record

> Single source of truth for building **nexus web**: a browser-native
> ChatGPT-class assistant driven by the same battle-tested Rust engine as
> the CLI (`ChatEngine`, tool harness, sessions, plan mode).
>
> **Owner mandate:** premium + unique design language — *not* a ChatGPT or
> Claude.ai clone. Browser is now the primary (and only) surface.
>
> Last updated: 2026-11-01 (evening) · Full Rust suite: **553 unit + 7
> integration, 0 failed** · `bunx tsc` clean · **Chat loop live in the
> browser, headless-verified**: streaming draft + caret, tool/thinking
> surfaces, slash ladder notices, `/new` reset, zero console errors.

---

## 1. Locked decisions (do not re-litigate)

| Decision | Choice |
|---|---|
| Engine | **Rust** — `ChatEngine` wrapped, never modified. Zero engine edits so far; all adapter code. |
| Server | axum 0.8 in-repo (`src/web/` + `nexus-server` bin target) — REST for actions, ONE SSE stream for events |
| Frontend | **Next.js (App Router) + Bun**, Tailwind **v4**, `webui/` folder (monorepo) |
| Data | Shared MongoDB (`SessionStore`) — terminal sessions and web sessions are the same store |
| v1 scope | **Full parity**: streaming, tools + permission modal, ask_user, todos, plan→go, sessions |
| Auth | `NEXUS_WEB_TOKEN` bearer / cookie / `?token=` (EventSource can't send headers); localhost bind by default |
| Fonts styling | Tailwind v4 `@theme` tokens; no UI-kit clone |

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
Browser (Next.js + Bun)              axum server (src/web/)                engine (src/chat.rs, untouched)
──────────────────────              ─────────────────────────              ──────────────────────────────
POST /api/message            ───▶   busy latch → spawn send_message   ───▶ turn loop (stream · tools ·
GET  /api/events (SSE)       ◀───   event pump: rx → broadcast        ◀───  think_again · permission pauses)
POST /api/permission|question       ChatEvent → JSON envelopes             UiGate (oneshot per request)
POST /api/plan  (execute/discard)   (conv.rs) — plus synthetic             SessionStore → shared MongoDB
GET  /api/state                 ◀───  envelopes: state,                       welcome/context helpers
session CRUD: /api/session/…         sessionStarted, historyBatch
```

Key invariants worth keeping:
- **One engine per server process.** Sessions load *into* it
  (`load_stored_session`); the browser is a view over one brain.
- **Single-turn latch** (`AppState.busy`): claim → 409 "A turn is already
  running"; released exactly when the spawned turn/plan task completes
  (permission pauses count as "turn running" — input stays disabled, same
  as the TUI).
- **Cancel mirrors Esc priority**: `plan_running` → `cancel_plan()`, else
  `cancel_turn()` (graceful; partial text commits; `TurnFinished` still
  fires — cancellation is never shown as an error).
- **Reconnection = re-open SSE + `GET /api/state`.** Every mutation is a
  small idempotent POST.

---

## 3. Wire protocol (as implemented in Rust)

### SSE — `GET /api/events`
First data frame: `{"type":"state", …full snapshot…}`. Then envelopes.

| `type` | Payload | Source |
|---|---|---|
| `state` | full snapshot (see below) | boot / reconnect |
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
| `historyBatch` | `items: HistoryItem[]` (replaces transcript wholesale) | server |
| `lagged` | `missed: n` — hint to re-`GET /api/state` | server |

### REST

| Endpoint | Method | Body | Notes |
|---|---|---|---|
| `/api/state` | GET | — | snapshot: `sessionId, sessionTitle, model, modelName, mode, modeName, tokensUsed, contextWindow(1048576), busy, planRunning, autoMode, hasApiKey, cwd, gitBranch, contextFile, history[Message], todos, pendingPlan?, sessions[]` |
| `/api/sessions?limit=20` | GET | — | `StoredSessionSummary[]` |
| `/api/message` | POST | `{content, model?, mode?, planObjective?}` | 409 while busy/plan; **`classify()` runs FIRST** — `/`-prefixed submits resolve through the server-side slash ladder (`src/web/slash.rs`) and never reach the model as chat text; plain text drives `send_message` |
| `/api/cancel` | POST | — | Esc parity |
| `/api/permission` | POST | `{decision: "once"\|"always"\|"no"}` | resolves parked gate |
| `/api/question` | POST | `{answers: string[]}` | `""` per skipped question (engine contract) |
| `/api/plan` | POST | `{action: "execute"\|"discard", focus?}` | execute = `/go` (engine consumes pending plan itself) |
| `/api/model` | POST | `{model}` | FlashLiteLatest / FlashLatest ids |
| `/api/mode` | POST | `{mode}` | code/architect/debug/general/creative |
| `/api/title` | POST | `{title}` | current session title |
| `/api/session/new` | POST | — | fresh session; broadcasts `sessionStarted` |
| `/api/session/load` | POST | `{id}` | broadcasts `sessionReset` → `historyBatch` → `sessionStarted` |
| `/api/session/rename` | POST | `{id, title}` | Mongo + live engine title |
| `/api/session/{id}` | DELETE | — | Mongo delete |

Auth: any of `Authorization: Bearer <t>` / cookie `nexus_token=<t>` /
`?token=<t>`; no token configured → open (localhost).

Response shim: `{"ok":true}` / `{"ok":false,"error":"…"}` with 400/409.

---

## 4. Rust implementation inventory (done)

- `Cargo.toml` — `axum = "0.8"`, `tower-http = {0.6, cors}`, bin target
  `nexus-server` (`src/bin/nexus-server.rs`).
- `src/web/mod.rs` — module docs + re-exports (`router`, `spawn_pump`,
  `AppState`, `DEFAULT_ADDR = "127.0.0.1:7421"`).
- `src/web/conv.rs` — engine event → JSON envelope mapper (manual shapes for
  `PermissionRequest`, `PlanProposal`, `GoalState` which carry no serde;
  `PermissionDecision` parsed from `once|always|no`). 8 tests.
- `src/web/state.rs` — `AppState` (engine + broadcast bus 512 + busy latch +
  workspace cwd + optional token), welcome builders (boot + engine-live;
  parity with `App::push_welcome`: model detail, mode chip, env key,
  `abbreviate_home`, `get_current_branch_raw`, `project_context::load`),
  event pump (`mpsc rx → broadcast`), `build_state` snapshot, session
  summaries, history batch serde. 7 tests.
- `src/web/routes.rs` — full router above with token middleware
  (bearer/cookie/query), CORS (permissive for dev), SSE (`stream::unfold`
  over broadcast receiver + keepalive + lagged resync), turn/plan/permission/
  question/model/mode/title handlers, session CRUD. Response shim
  `ConsoleResult` (`ok`/`error` + codes). `new_session_flow` /
  `load_session_flow` / `broadcast_session_started` are `pub(crate)` so the
  slash arms reuse the exact REST flows. 1 test.
- `src/web/slash.rs` — **server-side slash ladder** (port of the CLI
  `App::handle_submit`): `classify(&str) -> Option<Action>` (roots, aliases
  `/h` `/?` `/cls`, `/g` prefix) → `handle(state, Action)`; notice arms
  commit through `engine.add_system_message` (stream via the event pump,
  persisted in Mongo); turn arms (`/go` `/redo` `/review` `/plan x` `/go x`)
  claim the busy latch → 409 `"A turn is running"`; `/model` `/mode` switch
  the live engine with CLI-verbatim notices; bare `/sessions` + `/commands`
  are text arms (web deviations, §7.5); `/help` `/doctor` `/todo`
  `format_sessions_list` etc. are byte-identical text ports from
  `src/app.rs`. `post_message` dispatches `classify` before chat, so a
  `/`-command can never reach the model as text. 28 tests.
- `src/lib.rs` — `pub mod web;` registered.
- `cargo check --bin nexus-server` ✅ clean.

Engine helpers consumed (all public, zero engine edits):
`ChatEngine::{new, send_message, resolve_permission, resolve_question,
cancel_turn, cancel_plan, plan_running, snapshot_history, todos,
update_todo_state, clear_todo_state, pending_plan, clear_pending_plan,
execute_plan, switch_model, switch_mode, start_new_session,
load_stored_session, token_count, session_id_snapshot, session_title,
set_session_title, auto_mode}`, `ChatEngine::store`
(`list_sessions/load_session/rename_session/delete_session`),
`CONTEXT_WINDOW_TOKENS`, `config::gemini::{get_api_key, get_model_detail,
MODEL_DETAILS, DEFAULT_MODEL}`, `config::modes::get_mode_config`,
`services::git_review::get_current_branch_raw`,
`services::project_context::load`, `app::abbreviate_home` (public),
`SendMessageOptions {plan_objective, …}`.

---

## 5. How to run (today)

```bash
# terminal 1 — Rust core (REST + SSE on :7421)
cargo run --bin nexus-server
# optionally: NEXUS_WEB_TOKEN=secret nexus-server

# terminal 2 — web UI (Next 16 + Bun on :3000)
cd webui && bun install && bun run dev
# then open http://localhost:3000 and paste the token once
```

Dev notes: `NEXT_PUBLIC_NEXUS_API` overrides the API base (default
`http://127.0.0.1:7421`); a `?token=` in the URL is consumed once and moved
into localStorage + cookie (EventSource cannot send headers). CORS is
permissive server-side for dev only.

While the Rust server is running, its terminal logs each API route as it
starts and returns, including the HTTP status and elapsed time. Model logs
show the selected model/mode, first-token latency, turn completion or error,
and tool status changes. Prompt text, generated text, tool arguments, and
tool output are not printed.

```text
[web 14:22:01] → POST /api/message
[web 14:22:01] ✓ POST /api/message · 200 OK · 2ms
[model 14:22:01] turn started · gemini-flash-lite-latest · code
[model 14:22:02] first response token · 740ms
[model 14:22:04] turn finished · 3100ms
```

**Smoke-verified (curl, browser-less):**
- `GET /api/state` without token → 401; with `?token=smoketest` → full snapshot
- `POST /api/message` → SSE frames: `state` → `historyCommitted(user)` →
  `historyCommitted(system, "GEMINI_API_KEY not set" — CLI-identical text)` →
  `turnFinished`
- busy latch: 2nd message while a turn runs → 409; released after
  `send_message` completes (2nd POST succeeded right after turn 1)
- `POST /api/session/new` → new id; `/api/title` → ok; unknown-id load →
  parity error `Could not find session <id>`; Mongo sessions (from the CLI)
  listed in `/api/state` — **shared store confirmed working**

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
   attachments (bundle budget already lives in `chat.rs`), `/goal` + `/undo`
   turns (currently notice "not wired in web v1"), tool-card height-morph
   CSS, slash hints while typing `/` after the first word.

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
`EventSource` hook (token in cookie for dev proxy; `?token=` for prod SSE).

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
- Welcome hero: gradient `NEXUS` wordmark + one-line identity + env chips
  (cwd · branch · 🧠 memory file · key state).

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
| `app/page.tsx` | shell: token gate → boot (state fetch) → stream open; reconnect toast; TokenGate/Card, Spinner |
| `types/wire.ts` | complete TS mirror of the Rust wire (§3) |
| `lib/api.ts` | REST client (token bootstrap `?token=` → localStorage+cookie, URL-strip), typed helpers |
| `lib/sse.ts` | EventSource lifecycle: connect/reconnect backoff (0.5→4s), resync via `GET /api/state` on error and `lagged` |
| `lib/store.ts` | zustand reducer — every envelope → immutable slices: history, welcome, draft/thought/thinking, liveTools, permission, question, todos, pendingPlan, tokens, busy |
| `lib/commands.ts` | 19-command slash catalog + fuzzy suggest (UI hints only) |
| `components/Rail.tsx` | brand + workspace chips, New chat, session list (Today/week/month grouping, rename dbl-click, delete, load), context-pressure bar (amber ≥80 / ember ≥92) |
| `components/Transcript.tsx` | scroll container, stick-to-bottom w/ `↓ jump` chip, live zone (thought shimmer, live tool cards, draft markdown, thinking spinner), live-zone `Header` reusing turn header grammar |
| `components/Turns.tsx` | WelcomeHero (wordmark + env chips), UserTurn (frost chip right), SystemNotice (quiet/warn pills), AssistantTurn (Header + ToolGroup + prose + footer `▸ 2.5s · ⏳ … · ⚙ model`), tool accordion w/ risk dots (mint read-only / amber mutating / ember dangerous) |
| `components/Markdown.tsx` | react-markdown + gfm; shiki async highlighting w/ memo + fallback pre; copy button; frost-prose skin |
| `components/Composer.tsx` | pill composer: autogrow, Enter send / Shift-Enter newline, Esc→stop (plan-aware), Stop button while busy, slash autocomplete card, model/mode popovers with mode colors |
| `components/Modals.tsx` | PermissionModal (Once/Always/Deny, keys 1/2/3+E) · QuestionModal (sequential questions, numbered options, free-text Other, Esc-skip answers as `""`) · PlanCard (execute/discard, collapsible text) |
| `components/TodoPanel.tsx` | task checklist above the composer — `📋 tasks · n/m done`, in_progress first (activeForm + teal dot), ✓ dim completed, □ pending, fold at 8, hidden when empty/all-done (CLI parity) |

Validation state: `bunx tsc --noEmit` **clean**; `next dev` SSR returned the
token-gate HTML with zero compile errors; full interactive loop needs a real
browser pass (EventSource→store→composer→plan card).

**Next UI steps (browser pass):**
1. Open :3000 with a real key — verify streaming text, thought shimmer, tool cards vs CLI behavior.
2. ~~TodoPanel~~ — **built** (`components/TodoPanel.tsx`, mounted above the composer; CLI-identical fold/status/glyph rules). Remaining: verify it follows `todo_write` + plan rounds live.
3. Attachments UI, goal panel, `/commands` browser — §7 non-goals list.
4. Install Playwright + a couple of headless e2e assertions (gate→stream→stop).

### 7.6 Chat loop — LIVE + browser-verified (2026-11-01, evening)

Playwright (headless chromium, real key) against `nexus-server` + `next dev`:

- **Plain turn renders end-to-end**: thinking spinner → streaming draft
  (`main > section` grows 164→549→623 chars while streaming) → `.nexus-caret`
  visible mid-stream → finalize footer `▸ 1.8s · ⚙ model`, caret cleared.
- **Slash ladder notices verbatim** in the transcript: `/todo` →
  `📋 No todo list yet — …`, `/model` → composer-chip guidance, `/new` →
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
| `components/Composer.tsx` | Enter now SUBMITS slash (ladder owns semantics), Tab fills hint; POST failures toast instead of console.error; model/mode popovers patch the store optimistically; bare `/` opens the full 19-row catalog (was: empty `suggest("")` → starved popup), letters narrow, no-match closes, ↑↓/Tab/click fill, legend footer `↑↓ browse · Tab fill · Esc close` |
| `components/Rail.tsx` | refresh after every mutation; two-step delete confirm (✓/✕); relative dates (`now/2m/4h/3d/Oct 21`) |
| `components/Modals.tsx` | QuestionModal multiSelect rewritten: ☑/☐ checkboxes, Enter submits `label1, label2[, other]`, skip always available (button + Esc), free-text Other rides with multi |
| `app/globals.css` | `.nexus-caret` breathing teal block; `.composer-lift` when busy; measure tightened to `max-w-[46rem]` |

### v1 deviations (web vs CLI), documented on purpose

| CLI | Web v1 | Why |
|---|---|---|
| bare `/sessions`, `/commands` | picker → **text list commits as a system notice** | no native picker surface server-side; same data |
| `/goal`, `/undo` | notice `not wired in web v1` | checkpoint/goal UI pending |
| `/model` bare, `/mode` bare | notice pointing at the composer's ⚙/⚡ chips | popovers replace the CLI picker |
| picker pagination colors etc. | n/a — web has no picker | — |

---

## 8. Documentation habit

Every session that touches the web build updates this file (status line at
top + relevant sections). Full `cargo test` must be green before a phase is
declared done; new wire fields get a row in §3.
