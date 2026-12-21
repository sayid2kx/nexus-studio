# 🏛️ Nexus Studio Architecture & System Blueprint

Nexus Studio is an autonomous intelligence workspace with a shared asynchronous
**Rust core (`nexus-rs`)** and three clients: the **Ratatui terminal UI**
(`nexus-tui`), the **Next.js 16 / React 19 browser UI** (`webui`), and the
one-shot/piped **Rust CLI** (`nexus`). The interactive terminal and browser
clients can connect to the same backend at the same time.

---

## 1. High-Level System Topology

```mermaid
flowchart TD
    subgraph Browser["Browser Client (Next.js 16 + React 19 + Bun)"]
        UI[Apple Liquid UI: Composer, Turns, Hero, Rail]
        Store[Zustand Store: lib/store.ts]
        SSE_Client[Event Stream Consumer: lib/sse.ts]
        Shiki[Shiki Core + JS Regex Engine + LRU Cache]
    end

    subgraph Terminal["Interactive Terminal Client (Rust + Ratatui)"]
        Tui[nexus-tui: Home, Conversation, Workbench]
        TuiNet[REST + SSE client: src/tui/net.rs]
    end

    subgraph Headless["One-shot CLI (Rust)"]
        Cli[nexus: prompt / stdin → streamed stdout]
    end

    subgraph Transport["Local Transport Boundary (Loopback Only)"]
        REST[REST API: /api/message, /api/state, /api/tree...]
        SSE_Stream[Server-Sent Events: GET /api/events]
    end

    subgraph Backend["Rust Core Engine (nexus-rs)"]
        Axum[Axum 0.8 Web Adapter: src/web/]
        Bus[Pre-serialized Arc&lt;str&gt; Broadcast Bus]
        Engine[ChatEngine: src/chat.rs]
        Gemini[GeminiClient: src/gemini/client.rs]
        Executor[Tool Executor: src/tools/executor.rs]
        Perms[PermissionGate & Security: src/services/permission.rs]
        Sessions[SessionStore: src/services/session_store.rs]
        GoalEng[GoalEngine: src/services/goal_engine.rs]
    end

    subgraph Storage["External Storage & Environment"]
        Mongo[(MongoDB 3.0: sessions collection)]
        FS[Workspace Filesystem & Git]
        GeminiAPI[Google Gemini REST SSE API (Flash Lite / 4 Hydrogen)]
    end

    UI --> Store
    Store --> REST
    Tui --> TuiNet
    TuiNet --> REST
    Cli --> REST
    REST --> Axum
    Axum --> Bus
    Bus --> SSE_Stream
    SSE_Stream --> SSE_Client
    SSE_Stream --> TuiNet
    SSE_Stream --> Cli
    SSE_Client --> Store
    Store --> Shiki

    Axum --> Engine
    Engine --> Gemini
    Gemini --> GeminiAPI
    Engine --> Executor
    Executor --> Perms
    Executor --> FS
    Engine --> Sessions
    Sessions --> Mongo
    Engine --> GoalEng
```

---

## 2. Core Architectural Pillars

### 2.1 Asynchronous Rust Core (`nexus-rs`)
The Rust backend is built on Tokio's multi-threaded runtime (`tokio = "1"`). It provides:
- **Lock-Free / Low-Contention Concurrency**: State shared using `parking_lot::{RwLock, Mutex}` and atomic primitives (`AtomicBool`, `AtomicU64`).
- **Zero-Allocation Hot Paths**: String builders with exact pre-allocated capacities, `std::borrow::Cow` usage, and structural JSON equality checks over allocations.
- **Ordered Event Queue**: One unified `ChatEventQueue` holding state events and presentation deltas, backed by Tokio `Notify`.
- **Fault-Tolerant Tool Runner**: Spawns detached process groups (`setpgid(0,0)`) with automatic SIGTERM-to-SIGKILL escalation, preventing runaway zombie background processes from locking I/O pipes.

### 2.2 Calm Nexus Studio Design Guideline v1.0 Frontend (`webui`)
The browser app in `webui/` provides a calm, distraction-free workspace experience built on the **Nexus Studio Design Guideline (Version 1.0, November 2026)**:
- **Two Voices of Color**: Cool Tide (`--live`) strictly reserved for active agent execution; Warm Brass (`--attn`) strictly reserved for waiting user decisions; graphite and bone neutrals throughout.
- **Dual Typeface System**: Google Fonts `Instrument_Sans` (`--font-sans`) for chrome and assistant prose; `JetBrains_Mono` (`--font-mono`) for code, tokens, line numbers, and tabular data.
- **Strict Radii Scale**: 4px keycaps, 6px buttons/inputs, 8px menus/controls, 12px panels/cards, 16px dialogs/sheets, 22px floating composer dock.
- **The Thread & The RunLine**: 1px vertical hairline connecting turns with multi-state nodes (pulse, brass, graphite, ring, dotted); 1px signature header hairline with a 1.9s sweep animation during active turns.
- **Zero-Emoji Chrome Compliance**: 100% of emojis in chrome replaced with stroke-1.5 Lucide SVG icons and clean monochrome glyphs.
- **Delta Batching & Flush Windows**: Streamed text deltas are queued and flushed at 50ms intervals (`FLUSH_MS`), cutting DOM reflows and Markdown AST reconciliations by ~20x.
- **LRU Syntax Highlighting Cache**: Dynamic Oniguruma-free JavaScript regex highlighting via Shiki with a 200-entry LRU cache, enabling synchronous, zero-flicker re-rendering of code blocks.
- **Micro-Paged Transcript Navigation**: Session transcripts are paginated in 100-message windows (`loadOlderHistory`), maintaining high 60fps scrolling even with multi-thousand-turn conversation histories.
- **Interactive Component Gallery**: Live reference at `/gallery` showcasing all tokens, buttons, inputs, thread nodes, cards, and diffs.

### 2.3 Native Terminal Client (`nexus-tui`)

The Ratatui client is a first-class interactive surface implemented in Rust
under `src/tui/`. It attaches to the same backend over REST and SSE as the
browser client, so either UI can stay open while sharing the active session
and transcript. A backend turn latch serializes generation when both are open.

- **Dark terminal theme**: charcoal surfaces, warm orange emphasis, and
  terminal-safe contrast.
- **Workspace flow**: Ask, Plan, and Build modes; Build sessions show the
  Conversation beside a Workbench with Diff, Tests, Plan, and Files tabs.
- **Inline decisions**: permission approvals stay in the terminal frame while
  the prompt is locked.
- **Keyboard navigation**: `Alt+A/P/B` selects a workspace mode;
  `Alt+1–4` or `Alt+←/→` selects a Workbench tab.
- **One-shot CLI**: `nexus` is a separate non-interactive client for shell
  scripts and piped prompts; it writes streamed answers to stdout.

See [TERMINAL_UI.md](TERMINAL_UI.md) for launch commands and client-sharing
details.

---

## 3. Directory & Module Structure

```
nexus-rs/
├── src/
│   ├── bin/
│   │   ├── nexus-server.rs       # HTTP/SSE sidecar binary (127.0.0.1:7421)
│   │   ├── nexus-tui.rs          # Interactive Ratatui client
│   │   └── nexus.rs              # One-shot/piped CLI client
│   ├── cli.rs                    # Headless CLI HTTP + SSE workflow
│   ├── chat.rs                   # Turn orchestration, lifecycle, and multi-round loops
│   ├── config/
│   │   ├── commands.rs           # Slash commands catalog and lookup ladder
│   │   ├── gemini.rs             # Gemini models (Flash Lite, 4 Hydrogen), thinkingConfig & temp tuning
│   │   └── modes.rs              # 7 Task Modes (Coding, Architect, Debug, Medical...)
│   ├── gemini/
│   │   ├── client.rs             # Direct reqwest SSE parser, thinkingConfig, thoughtSignature & cancel-aware HTTP
│   │   ├── history.rs            # Alternating history compiler with tool output truncation
│   │   └── types.rs              # Wire models, ThinkingConfig, function declarations, and round types
│   ├── services/
│   │   ├── background_process.rs # Detached background process manager (spawn, logs, stop, list)
│   │   ├── checkpoints.rs        # Git/file rollback checkpoints
│   │   ├── fingerprint.rs        # Cached polyglot stack & workspace tooling detector
│   │   ├── git_review.rs         # Deep commit, branch, and diff reviews
│   │   ├── goal_engine.rs        # Multi-step autonomous G-Engine
│   │   ├── permission.rs         # Interactive tool permission grants and persistence
│   │   ├── project_context.rs    # NEXUS.md project memory discovery and caching
│   │   ├── session_store.rs      # MongoDB session vault with offline degradation
│   │   ├── todo.rs               # Checklist and progress tracker
│   │   └── web_fetch.rs          # Safe HTTP reader with HTML-to-markdown extraction
│   ├── tools/
│   │   ├── definitions.rs        # 23 schema-validated tool declarations and mode-scoped chat sets
│   │   ├── executor.rs           # Cancel-aware, cwd-anchored tool dispatcher & validated visualizer
│   │   ├── need.rs               # Tool necessity analyzer (strips router headers, matches workspace/workflow cues)
│   │   └── verify.rs             # Post-edit compiler/typecheck verifier (Rust, TS/Bun, Python, Go)
│   ├── utils/
│   │   ├── calc.rs               # Scientific math, clinical equations (CrCl, BMI, GFR)
│   │   ├── content.rs            # Readability analytics (Flesch, Fog), word counts
│   │   ├── context_bridge.rs     # Context transfer across model/mode switches
│   │   ├── file_attachments.rs   # @file references parser and workspace BFS index
│   │   ├── model_text.rs         # Zero-allocation non-text API leak scrubber
│   │   ├── symbols.rs            # Code symbol outline extractor (Rust, TS, Py, Go)
│   │   ├── templates.rs          # Curated domain prompt templates
│   │   ├── tool_output.rs        # Fast ANSI/OSC/C0 escape code sanitizer
│   │   └── tree.rs               # Workspace directory hierarchy and ASCII tree builder
│   ├── web/
│       ├── conv.rs               # Event-to-JSON wire envelope serializers
│       ├── handlers_auth.rs      # Login / logout / auth-status endpoints
│       ├── handlers_plan.rs      # Plan approval card (execute / discard)
│       ├── handlers_pqc.rs       # Post-quantum crypto studio endpoints
│       ├── handlers_process.rs   # Managed background processes + project fingerprint
│       ├── handlers_sessions.rs  # Session CRUD + new/load flows
│       ├── handlers_settings.rs  # Model / mode / title switches
│       ├── handlers_sse.rs       # The one live SSE event stream
│       ├── handlers_turn.rs      # Turn lifecycle (message, cancel, permission, question)
│       ├── handlers_workspace.rs # Workspace reads (files, git, search, symbols, stats …)
│       ├── rate_limit.rs         # Per-IP token-bucket rate limiter
│       ├── routes.rs             # Axum router, security middleware, shared response shim
│       ├── slash.rs              # Server-side slash command dispatcher
│       └── state.rs              # Shared AppState, burst coalescer, and welcome builder
│   └── tui/
│       ├── app.rs                # Terminal state reducer and key handling
│       ├── net.rs                # REST/SSE client for nexus-server
│       ├── theme.rs              # Dark terminal palette and glyph choices
│       └── ui/                   # Home, conversation, dialogs, and workbench
└── webui/
    ├── app/                      # Next.js 16 App Router (layout, page, error boundaries)
    │   ├── gallery/page.tsx      # Interactive Design System Gallery (/gallery)
    │   └── globals.css           # OKLCH semantic tokens, RunLine animations, typography
    ├── components/
    │   ├── Header.tsx            # 44px header, inline rename, segmented pillar switcher, RunLine
    │   ├── Rail.tsx              # 56px vertical dock expanding to 232px, mobile bottom bar
    │   ├── SidePanel.tsx         # 420–640px resizable side panel hosting views
    │   ├── StatusLine.tsx        # 28px bottom status line (hidden md:flex, 28px touch targets)
    │   ├── Composer.tsx          # Floating 22px dock, model/mode/router chips, inverted primary Send
    │   ├── Transcript.tsx        # Left-aligned column, max-width 46rem, 24px turn gaps
    │   ├── Turns.tsx             # The Thread, UserTurn, AssistantTurn, InlineNoticeCard, NoOutputCard, InlineDecisionCard
    │   ├── TasksView.tsx         # Goal milestones, live todo checklist, background process logs/stop monitor
    │   ├── StatsView.tsx         # Session metrics and active sampling profile
    │   ├── Modals.tsx            # PermissionModal, QuestionModal, PlanCard, export/compute/auth dialogs
    │   ├── Scratchpad.tsx        # Slide-over drafting sheet with auto-local storage
    │   ├── CommandPalette.tsx    # ⌘K dialog with search, arrow-key navigation, Esc dismissal
    │   ├── InteractiveTable.tsx  # 12px radius, tabular numbers, CSV/Table toggle
    │   ├── InteractiveChart.tsx  # Constrained palette (Cool Tide, Warm Brass, Mint, Coral)
    │   └── ui/                   # ShadCN UI primitives (Button, Badge, Card, Dialog, Tabs, etc.)
    └── lib/
        ├── api.ts                # REST client wrapper (including /api/process/*)
        ├── commands.ts           # Palette command suggestions with monochrome glyphs
        ├── errors.ts             # Error/no-output/user-route parsing, model fallback & toast tone inference
        ├── highlighter.ts        # Shiki lazy loader with LRU HTML memoization
        ├── markdown.ts           # Compact table repair and GFM cleanup
        ├── risk.ts               # Tool safety risk & permission kicker classification
        ├── sse.ts                # Auto-reconnecting SSE subscriber
        └── store.ts              # Zustand global application store
```

---

## 4. Turn Execution Lifecycle & State Machine

Every turn proceeds through a deterministic state machine:

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant Browser as Next.js Web UI
    participant Axum as REST / SSE
    participant Engine as ChatEngine
    participant Gemini as GeminiClient
    participant Tools as ToolExecutor
    participant Perms as PermissionGate

    User->>Browser: Enters prompt / slash command
    Browser->>Axum: POST /api/message
    Axum->>Engine: Claim turn latch (busy = true)
    Engine-->>Axum: Emit StreamDelta / ThoughtDelta
    Axum-->>Browser: SSE push (coalesced 50ms batch)
    Browser->>Browser: Render live draft & thinking spinner

    loop Multi-round Tool Loop (max 10 iterations + mode=NONE synthesis wrap-up)
        Engine->>Gemini: Stream request (prompt + history)
        Gemini-->>Engine: FunctionCall parts received
        alt Mutating Tool (write_file, edit_file, destructive command)
            Engine->>Perms: Check existing grant (Once / Always)
            opt No Existing Grant
                Perms-->>Browser: SSE push (PermissionRequested)
                Browser->>User: Displays alertdialog modal
                User->>Browser: Selects Once / Always / Deny
                Browser->>Axum: POST /api/permission
                Axum->>Perms: Resolve oneshot channel
            end
        end
        Engine->>Tools: Execute tool (async / blocking threadpool)
        Tools-->>Engine: ToolResult (stdout, stderr, duration)
        Engine-->>Axum: Emit ToolCallsUpdated snapshot
        Axum-->>Browser: SSE push tool card updates
    end

    Engine->>Engine: Final answer generation
    Engine-->>Axum: Emit HistoryCommitted
    Engine-->>Axum: Release busy latch (busy = false)
    Axum-->>Browser: Emit TurnFinished
    Browser->>Browser: Finalize assistant bubble & play sound
```

---

## 5. Security & Boundary Isolation

1. **Loopback-Only Origin Verification**: `cors_layer()` accepts requests exclusively from loopback origins (`localhost`, `127.0.0.0/8`, `[::1]`) or exact matches in `NEXUS_CORS_ORIGINS`. Malicious websites visited by the user cannot issue requests to the local engine.
2. **Process Group Sandboxing**: Shell commands execute in independent process groups (`cmd.process_group(0)`). When timeouts (default 30s) or user cancellations trigger, the entire group is signaled with `-TERM` and escalated to `-KILL`.
3. **Payload Inspection & Preview Capping**: Large file reads are restricted to 512KB for tool execution and 1MB for preview. Tool outputs are sliced at 2,000 characters before inclusion in model context.
4. **Interactive Permission Gates**: File modifications and destructive shell actions require explicit human clearance unless previously granted for the active session.
