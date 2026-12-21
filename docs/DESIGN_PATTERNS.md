# 🎨 Design Patterns & Engineering Principles — nexus-rs

This document details the architectural patterns, trade-offs, and engineering
principles used across the shared `nexus-rs` engine and its native terminal
client. The browser client is implemented separately in `webui/` and connects
to the same engine through `src/web/`. Each shared pattern is the Rust
translation of a pattern documented for the TypeScript original
([`../nexus-cli/docs/DESIGN_PATTERNS.md`](../../nexus-cli/docs/DESIGN_PATTERNS.md)),
adjusted for Tokio and Ratatui idioms.

The terminal presentation belongs in `src/tui/`; browser components belong in
`webui/`. Keep UI-specific rendering in those clients while preserving the
shared chat lifecycle, session state, tool safety, and permission behavior in
the Rust engine.

---

## 1. Immutable Transcript + Dynamic Working Zone

### Problem
Redrawing the whole terminal (or clearing the screen per frame) flickers
aggressively on every keystroke and stream chunk.

### Solution
Two distinct lifecycles, mirrors of Ink's `<Static>`:

1. **Permanent transcript** — completed items are printed once into terminal
   scrollback through the paint path and never re-rendered.
2. **Dynamic scratchpad** — in-progress state (spinner, stream, tools, goal,
   permission prompt) repaints below the scroll anchor in atomic frames:
   buffered through a `BufWriter` and bracketed by DECSET 2026 synchronized
   output so the terminal presents each frame whole.

Frame-stacking cannot occur: every row is hard-clipped to terminal width
grapheme-wise, anchors are clamped to the viewport, and same-pass engine
events coalesce into a single repaint.

---

## 2. Strategy Pattern: Task Harness Modes

### Problem
Different tasks need different personas, instructions, and tool biases.

### Solution
`TaskMode` (`code | architect | debug | general | creative`) with TS-verbatim
configs in `src/config/modes.rs`: switching modes (`/mode architect`) swaps the
system prompt at runtime without rebuilding history or restarting. The layered
prompt structure (shared harness core + per-mode overlay) is preserved exactly.
Frosted mode *colors* (Code teal, Architect violet, Debug ember, General blue,
Creative pink) live in `ui/theme.rs` — the UI layer owns presentation.

---

## 3. Resilient Repository Pattern: MongoDB Session Store

### Problem
An external database must never crash an interactive terminal session.

### Solution
`services::session_store` keeps the TS contract: short connection timeout,
graceful offline mode (operations fail silently to `Ok(false)`), and
asynchronous persistence decoupled from streaming. Saves serialize through a
single chained task, so the app never opens a save race while remaining
fire-and-forget from the engine's perspective:

```rust
// resilient save: caller never awaits a DB failure
tokio::spawn(store.clone().save_session_chain(doc));
```

Documents serialize `camelCase` (`StoredSession` in `types.rs`), keeping
sessions byte-compatible with the TS app's MongoDB content.

---

## 4. Autonomous Goal Loop Pattern

### Problem
Complex multi-step tasks ("add tests and fix failures") should not need a
manual prompt at every micro-step.

### Solution
The **Decompose → Act → Verify → Self-Correct** loop (`services::goal_engine`)
with the abort contract formalized in the port:

- The engine runs its own cancellation token; abort checks execute *before*
  the generic iteration-error path, and like `stream_generate`, an aborted
  goal unwinds as `Ok`-on-cancel — an `Esc` press is a user action, not a
  pipeline error.
- Milestones render live via `ui::goal_display` (`[Iteration 3/15]`,
  checklist, spinner).

---

## 5. Pure Renderers + Injected Clock

### Problem
React components read `Date.now()` internally, forcing UI modules to run on
wall clock and making throttling/benchmarks guesswork.

### Solution
Every `ui` module is a pure function `(input, width[, now]) -> Vec<Line<'static>>`.
`now`/tick values are passed by `app.rs`, which owns the frame cadence. Renderers
measure widths via `unicode_width` grapheme iteration per row and never scan the
same text twice — that is both the flicker guard and the perf contract.

---

## 6. Stream Coalescing Pattern

### Problem
SSE yields micro-chunks every few ms; repainting per byte exhausts the frame
budget.

### Solution
`ChatEngine` emits `ChatEvent::Delta(String)` etc. onto an unbounded
`mpsc` channel; the event loop drains and coalesces everything queued into
**one frame per loop pass**. Paint itself is cheap: the frame multi-buffer
write goes through a `BufWriter` (line-buffered `Stdout` once flushed per
`"\r\n"`, showing mid-paint blanks) plus DECSET 2026, so partial frames never
reach the glass either way. Streamed text accumulates in one `String` with
capacity — no per-chunk buffer growth.

---

## 7. State-Preserving Modal Swap

### Problem
Overlays (pickers, inspector) traditionally replace the input widget; typed
draft state would be lost or keys double-captured.

### Solution
`app.rs` keeps the input value as *app state*, not widget-local state. While
the inspector or a picker is active, the input simply isn't drawn and its key
events aren't routed — the draft survives, and closing the overlay restores
input exactly as it was. (Rust equivalent of React `<Activity mode="hidden">`
without any framework support.)

---

## 8. Runtime Scroll Viewport Pattern (Ctrl+O)

`ui::inspector` lists the 20 most recent completed tool calls and renders the
selected call's output in a fixed-height viewport: line-numbered, scrollable
per `↑/↓` and `PgUp/PgDn`, tracking a `scrollTop` clamped to
`content_height − viewport_height`, pinned to the tail by default. Long outputs
stay bounded by the same caps the executor uses; scroll controls take the
input while open.

---

## 9. Safe Mutation Tool Pattern (Uniqueness Gate + Parallel-Safe Search)

### Problem
Surgical edits can silently repaint every occurrence of a snippet the model
reconstructed from memory; meanwhile read-only tools run back-to-back and
waste latency.

### Solution
- **Uniqueness gate** — `edit_file` counts matches at each tolerance tier
  (exact → line-ending normalized → trailing-whitespace tolerant) and fails
  with a count + remediation text unless `replace_all: true`. Failures are
  data the model can act on, not stack traces.
- **Gate partition** — `chat.rs` splits each tool batch by
  `PermissionService::find_permission_request`: ungated read-only calls
  (`read_file`, `grep`, `glob`, `list_directory`, `search_files`) run
  concurrently via `futures_util::future::join_all`; gated calls
  (`write_file`, `edit_file`, destructive `run_command`) run sequentially
  through the single-slot permission prompt. Results return to the model in
  the model's original call order.

---

## 10. Terminate-Controlled Concurrency (`CancellationToken` woven through a turn)

### Problem
Mid-stream `Esc` in async Rust typically means `abort()`, which leaves
history, sockets, and UI state in limbo.

### Solution
Each turn refreshes a `CancellationToken` (`tokio_util`), passed down into
`GeminiClient::stream_generate`. The SSE loop breaks **gracefully** on cancel
and returns the partial round as `Ok`; every layer checks
`cancel.is_cancelled()` and finalizes cooperatively (partial text committed,
permission prompt resolved to *No*, input re-enabled). The same token reaches
the goal engine's abort checks. Cancellation is thus rendered as a user
action, never as an error — the parity anchor for the whole app's interrupt UX.

---

## Appendix: Port Discipline

Cross-cutting rules enforced by review and tests (from `AGENTS.md` §4):

- **Zero-allocation hot paths** — `String::with_capacity` + `push_str`
  instead of `format!`/`to_string()` in per-chunk/per-line loops.
- **Precompiled regexes** via `once_cell::sync::Lazy`; trivial parses done
  manually.
- **Bounded memory** — tool-output ring buffers with the TS caps; SSE payload
  buffer self-shrinks.
- **Cheap caching** — workspace index behind `parking_lot::RwLock` +
  `once_cell::Lazy`, explicitly invalidated; `node_modules`, `.git`, `target`,
  `dist`, `venv`, dotfiles skipped.
- **Terminal hygiene** — tool output and args pass `sanitize_tool_bytes`, so
  escape sequences in model-produced content cannot inject control characters
  into a painted frame.
