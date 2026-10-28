# 🏛️ Architecture Blueprint — nexus-rs

This document outlines the system architecture, module hierarchy, data flow, and
runtime mechanics of `nexus-rs` — the Rust port of
[`nexus-cli`](../../nexus-cli). The TypeScript original remains the behavioral
source of truth; where behavior parity is binding, it is enforced by tests
ported 1:1 from `*.test.ts`.

---

## 1. System Overview

`nexus-rs` is an autonomous coding assistant and multi-task agent harness for
the terminal, built on **tokio** (async runtime), **ratatui** (frame rendering),
**crossterm** (`event-stream` for input), and **Google Gemini** (REST + SSE
streaming over `reqwest`).

```mermaid
graph TD
    subgraph Entry ["Entry (main.rs)"]
        Env[".env → dotenvy"] --> Rt["tokio runtime"] --> ChatEngine
    end

    subgraph Proc ["Presentation & Control Loop"]
        ChatEngine[chat::ChatEngine] -->|ChatEvent| AppLoop[app.rs event loop]
        AppLoop --> Paint["draw(): BufWriter + DECSET 2026 sync paint"]
        AppLoop --> Input[ui::input / ui::picker]
        AppLoop --> Status[ui::status_bar]
        Paint --> Scrollback["Scrollback (printed once)"]
        Paint --> Zone["Dynamic zone (repainted)"]
    end

    subgraph Core ["Core Engine"]
        ChatEngine --> GeminiLoop["Multi-round tool loop (chat.rs)"]
        GeminiLoop --> Client[gemini::client::GeminiClient]
        GeminiLoop --> History[gemini::history::build_gemini_history]
        GeminiLoop --> Exec[tools::executor::execute_tool]
        GeminiLoop --> Goal[services::goal_engine]
        AppLoop --> Perm[services::permission]
        ChatEngine --> Store[services::session_store]
    end

    subgraph Renderers ["Pure UI renderers (ui/*)"]
        Welcome[welcome] -->|hello| Scrollback
        Messages[messages] -->|completed turns| Scrollback
        Zone --> Streaming[streaming / markdown_view]
        Zone --> ToolGroup[tool_group]
        Zone --> GoalDisplay[goal_display]
        Zone --> PermissionUI[permission_prompt]
    end

    Client <--> API["Gemini API (SSE)"]
    Store <--> Mongo[("MongoDB localhost:27017 / nexus_cli")]
    Exec <--> FS[("Local filesystem & Git")]
```

---

## 2. Module Map

| Module | Role | TS counterpart |
|---|---|---|
| `src/main.rs` | `.env` load → tokio runtime → `ChatEngine` → `run_app`; non-TTY hardening (`stdin_is_terminal()`) | `src/cli.tsx` |
| `src/types.rs` | Shared vocabulary: `Message`, `HistoryItem`, `ToolCall`, `ToolResult`, `PermissionRequest/Decision`, `PickerOption`… (serde `camelCase` for Mongo parity) | `src/types.ts` (inferred) |
| `src/chat.rs` | Turn lifecycle, multi-round tool loop, self-review budget, context bridges, cancel token | `src/hooks/useChat.ts` |
| `src/app.rs` | Event loop: input decode, slash ladder, pickers, inspector, frame math | `src/App.tsx` |
| `src/config/` | Gemini model ids, task modes (TS-verbatim prompts), commands | `src/config/*.ts` |
| `src/gemini/` | REST client + SSE parser + `Content`-history mapping | `@google/genai` + `useChat` history building |
| `src/tools/` | 8 tool declarations + executor (caps, timeouts, permission points) | `src/tools/*.ts` |
| `src/services/` | Permission gate, MongoDB session store, git review, goal engine | `src/services/*.ts` |
| `src/utils/` | Markdown normalization, syntax highlighting, attachments, context bridge, tool-output shaping | `src/utils/*.ts` |
| `src/ui/` | Pure renderers `(input, width) -> Vec<Line<'static>>` + theme | `src/components/*.tsx` |

---

## 3. Rendering Paradigm: Scrollback-Safe Transcript

Ink's `<Static>` has no direct ratatui equivalent, so the port replicates the
rendered-once semantics explicitly:

1. **Scrollback zone (printed once).** Completed conversational items — welcome
   card, user headers + bodies, assistant turns, attachments — are converted to
   timestamped lines once, written through the `BufWriter` paint path, and never
   re-rendered. The paint anchor advances; scrollback keeps its copy
   indistinguishable from native terminal output.
2. **Dynamic working zone (repainted).** Everything below the anchor — thinking
   spinner, streaming markdown, live tool group, goal widget, permission
   prompt, inspector, input — is re-laid-out and repainted on engine events,
   bracketed by `Clear(FromCursorDown)` and DECSET 2026 synchronized-output
   escape codes (atomic frames ⇒ no flicker, no partial paints).
3. **Frame-stacking defense.** Every painted row is hard-clipped to terminal
   width grapheme-wise (`unicode_width`), so no renderer can overflow into a
   wrap row and corrupt scroll accounting. Coalesced engine events collapse
   into one frame per loop pass; `Event::Resize` marks the frame dirty.
4. **Fixed bottom area.** Input bar (or picker), status rail `◆ nexus · ⚙ model
   · ⚡ Coding · ✦ 5.2k tokens`, and hints.
5. **Ctrl+O output inspector.** The 20 most recent completed tool calls with a
   fixed-height scroll viewport; input stays mounted and non-capturing while
   the inspector scrolls.

---

## 4. Data Flow & Turn Lifecycle

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant App as app.rs
    participant Engine as chat::ChatEngine
    participant Gemini as gemini::client (SSE)
    participant Tools as tools::executor
    participant Mongo as services::session_store

    User->>App: types prompt / slash command / @file
    alt Slash command
        App->>App: executes handler directly (picker goes interactive)
    else Prompt
        App->>Engine: send_message(content, options) [spawned task]
        Engine->>Engine: commit user message → history
        Engine-->>Mongo: fire-and-forget serialized save
        loop Stream rounds
            Gemini->>Gemini: stream_generate(text chunks + function_calls)
            Gemini-->>Engine: on_chunk → ChatEvent → app paints stream
            opt function_calls present
                Engine->>Tools: execute_tool(call, ctx)
                Tools->>User: permission prompt (gated calls)
                Tools-->>Engine: ToolResult (ring-buffered output)
                Engine->>Gemini: next round (thought_signature replayed)
            end
        end
        Engine->>Engine: finalize message, thinking_ms/total_ms, tokens
        Engine->>App: TurnFinished → stream committed to scrollback
        Engine-->>Mongo: persist turn & token count
    end
```

Key mechanics:

- **Turns are spawned tasks.** The engine run happens off the event loop so
  streaming paints continuously; `thinking_ms` measures genuine first-token
  latency (spinner stops at first chunk).
- **Cancel token per turn.** `ChatEngine.turn_cancel` is a
  `parking_lot::Mutex<CancellationToken>` refreshed each turn and threaded into
  `stream_generate`. `Esc` cancels gracefully: the partial round returns as
  `Ok` (callers check `is_cancelled()`), partial text commits, a pending
  permission prompt resolves to *No*, and the turn finalizes like any other —
  never rendered as a pipeline error.
- **Persistent model context.** Model/mode switches and restored sessions
  trigger a context bridge, preserving conversation continuity.

---

## 5. Multi-round Gemini Session Architecture

The Gemini REST API enforces strict conversation invariants (alternating
`user`/`model` contents; no empty parts; function-call parts require
`thoughtSignature` on models ≥3). `gemini::history::build_gemini_history`
enforces them:

- Excludes system notices and merges consecutive same-role turns as extra text
  **parts** within one `Content` (O(n) parts-append instead of O(n²) re-copy).
- Prunes unfulfilled trailing user turns.
- Synthesizes model summaries when an assistant turn had no text.
- Replays `Part.thoughtSignature`/`text_signature` captured from SSE payloads
  into replayed model turns — fixing the Gemini ≥3
  `Function call is missing a thought_signature` HTTP 400 in multi-round waits.

### Client & streaming (gemini/client.rs)

- **Cached shared HTTP client**, one `reqwest::Client` per API key.
- **SSE consumed as raw lines** split on `b'\n'` at the byte level: `event:`,
  `id:`, `retry:` and `:` comments are ignored; payloads are owned exactly once
  into a capacity-managed `String` (no per-chunk concatenation growth; parser
  scratch buffer self-shrinks).
- **Retry ownership lives in the chat layer**: the client surfaces raw stream
  errors; `chat.rs` pattern-matches 503 / 429 / "high demand" transient
  failures and re-runs the round with backoff.

### Tool expansion & batching

- 8 TS-parity tools declared in `tools/definitions.rs`, served by
  `tools::executor` with the TS caps: ring-buffered outputs, process-group
  timeouts and SIGTERM→SIGKILL escalation, `edit_file` uniqueness tiers,
  read-only tool set eligible for concurrent batching (`join_all`), gated
  calls sequential.
- **`think_again` control tool** (Rust-only, model-decided self-review): turn
  drivers declare 9 tools (`tool_declarations_with_control()`); the chat
  engine enforces the per-turn rethink budget (`RETHINK_MAX_ROUNDS = 4`, the
  ack rewritten in-place via `rethink_response` so the function response
  reports the round count), and the agent cycle lives in
  `continue_with_tools` (`ToolLoopEnv`).

---

## 6. Storage & Persistence: MongoDB Engine

Handled by `services::session_store`:

- **URI**: `process.env.MONGODB_URI`, default `mongodb://localhost:27017`;
  database `nexus_cli`, collection `sessions`.
- **Doc shape**: `StoredSession` serializes `camelCase` — structurally equal to
  documents written by the TS CLI, making sessions portable across ports.
- **Indexes**: unique on `id`, sort on `updatedAt: -1`.
- **Resilience**: short connect timeout; offline MongoDB degrades to no-ops
  (never crashes the CLI). Live-DB behaviors are covered by `#[ignore]`d tests
  that run when a local MongoDB is present.
- **Interactive `/sessions` picker** loads up to 100 sessions with 10-per-page
  paging (`ui::picker`); `/sessions list` prints a 15-row capped table.

---

## 7. Output & Wrapping Engine

- **Soft-break normalization** (`utils::markdown::normalize_paragraph_text`):
  single newlines inside paragraphs become spaces so sentences wrap naturally
  at terminal width; Markdown hard breaks (`  \n`) and double newlines survive.
- **Width-first rendering**: markdown tables scale columns proportionally and
  *wrap* overflowing data cells onto extra physical lines (structure/alignment
  preserved per line); headers truncate with `…`. Every line is measured with
  `unicode_width` grapheme iteration — never the same text twice.
- **Pure renderers**: each `ui` module is a function `(input, width[, now]) ->
  Vec<Line<'static>>` with no wall-clock reads, letting the app throttle ticks
  and keep hot paths allocation-free.
