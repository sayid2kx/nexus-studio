# 🏛️ Nexus Studio Architecture & System Blueprint

Nexus Studio is an ultra-fast, autonomous intelligence workspace and coding co-driver. It combines an asynchronous, zero-allocation **Rust core backend (`nexus-rs`)** with a fluid, Apple-inspired **Next.js 16 / React 19 web application (`webui`)** orchestrated by Bun.

---

## 1. High-Level System Topology

```mermaid
flowchart TD
    subgraph Browser["Client Workspace (Next.js 16 + React 19 + Bun)"]
        UI[Apple Liquid UI: Composer, Turns, Hero, Rail]
        Store[Zustand Store: lib/store.ts]
        SSE_Client[Event Stream Consumer: lib/sse.ts]
        Shiki[Shiki Core + JS Regex Engine + LRU Cache]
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
        GeminiAPI[Google Gemini 2.5/3.0 REST SSE API]
    end

    UI --> Store
    Store --> REST
    REST --> Axum
    Axum --> Bus
    Bus --> SSE_Stream
    SSE_Stream --> SSE_Client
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

### 2.2 Fluid Apple Liquid Frontend (`webui`)
The browser app in `webui/` provides a modern, responsive ChatGPT/Claude-class workspace experience:
- **Delta Batching & Flush Windows**: Streamed text deltas are queued and flushed at 50ms intervals (`FLUSH_MS`), cutting DOM reflows and Markdown AST reconciliations by ~20x.
- **LRU Syntax Highlighting Cache**: Dynamic Oniguruma-free JavaScript regex highlighting via Shiki with a 200-entry LRU cache, enabling synchronous, zero-flicker re-rendering of code blocks.
- **Micro-Paged Transcript Navigation**: Session transcripts are paginated in 100-message windows (`loadOlderHistory`), maintaining high 60fps scrolling even with multi-thousand-turn conversation histories.

---

## 3. Directory & Module Structure

```
nexus-rs/
├── src/
│   ├── bin/
│   │   └── nexus-server.rs       # HTTP/SSE sidecar binary (127.0.0.1:7421)
│   ├── chat.rs                   # Turn orchestration, lifecycle, and multi-round loops
│   ├── config/
│   │   ├── commands.rs           # 32 slash commands catalog and lookup ladder
│   │   ├── gemini.rs             # Gemini models, API keys, temperature/topP defaults
│   │   └── modes.rs              # 7 Task Modes (Coding, Architect, Debug, Medical...)
│   ├── gemini/
│   │   ├── client.rs             # Direct reqwest SSE parser, request builder, client pooling
│   │   ├── history.rs            # Alternating history compiler with tool output truncation
│   │   └── types.rs              # Wire models, function declarations, and round types
│   ├── services/
│   │   ├── checkpoints.rs        # Git/file rollback checkpoints
│   │   ├── git_review.rs         # Deep commit, branch, and diff reviews
│   │   ├── goal_engine.rs        # Multi-step autonomous G-Engine
│   │   ├── permission.rs         # Interactive tool permission grants and persistence
│   │   ├── project_context.rs    # NEXUS.md project memory discovery and caching
│   │   ├── session_store.rs      # MongoDB session vault with offline degradation
│   │   ├── todo.rs               # Checklist and progress tracker
│   │   └── web_fetch.rs          # Safe HTTP reader with HTML-to-markdown extraction
│   ├── tools/
│   │   ├── definitions.rs        # 20 Gemini tool schemas and parameter definitions
│   │   ├── executor.rs           # Tool dispatcher and process group manager
│   │   └── need.rs               # Tool necessity analyzer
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
│   └── web/
│       ├── conv.rs               # Event-to-JSON wire envelope serializers
│       ├── routes.rs             # Axum router (REST endpoints + SSE event stream)
│       ├── slash.rs              # Server-side slash command dispatcher
│       └── state.rs              # Shared AppState, burst coalescer, and welcome builder
└── webui/
    ├── app/                      # Next.js 16 App Router (layout, page, error boundaries)
    ├── components/
    │   ├── Composer.tsx          # Dynamic capsule input, voice dictation, slash palette
    │   ├── FileExplorer.tsx      # Dual-pane workspace explorer and file preview
    │   ├── Markdown.tsx          # Memoized ReactMarkdown with Shiki CodeCard
    │   ├── Rail.tsx              # Workspace status rail, session badges, token meters
    │   ├── Transcript.tsx        # Liquid scroll container, live tools, search overlay
    │   └── Turns.tsx             # Turn renderers: UserTurn, AssistantTurn, ToolGroup
    └── lib/
        ├── api.ts                # REST client wrapper
        ├── commands.ts           # Palette command suggestions
        ├── highlighter.ts        # Shiki lazy loader with LRU HTML memoization
        ├── markdown.ts           # Compact table repair and GFM cleanup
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

    loop Multi-round Tool Loop (max 20 iterations)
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
