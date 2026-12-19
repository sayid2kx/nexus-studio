# Nexus Studio

A browser-based autonomous AI workspace: a high-performance asynchronous **Rust**
engine (`nexus-rs`) serving REST + SSE, and a **Next.js 16 / React 19** interface
designed around the Nexus Studio Design Guideline.

Nexus Studio is built for deep computer work across domains:

- **Software developers & systems architects** — full-stack coding, architecture
  reviews (ADRs), systematic debugging, and expectation-ladder testing.
- **Content creators & digital strategists** — high-retention scriptwriting
  (Hook-Value-CTA), multi-channel adaptation, and publishing playbooks.
- **Medicine & healthcare practitioners** — evidence-based clinical reasoning,
  standardized SOAP synthesis, differential diagnosis ranking, and
  pharmacovigilance checks.
- **Education & academic tutoring** — Socratic inquiry, cognitive scaffolding
  (Bloom's taxonomy), progressive 3-tier hints, and active-recall quizzes.

---

## Highlights

- **One browser workspace** over a loopback-only Rust sidecar: streaming markdown,
  tool cards, permission dialogs, todo/plan panels, attachment chips, a session
  sidebar, and a live design-system gallery at `/gallery`.
- **A CLI for the same workspace** (`nexus`): one prompt in, the streamed answer
  out on stdout. It drives the same running backend, so the browser and the
  terminal share one session and can be used at the same time by one person.
- **Seven task modes** (Coding, Architect, Debugger, General, Creative, Medical,
  Tutor), each with its own mission and system-prompt doctrine.
- **Schema-validated tool registry** with permission gating and mode-scoped
  declarations.
- **Plan / Build / Goal harness**: `/plan` researches read-only, `/go` executes a
  plan task-by-task with a live checklist, `/goal` runs an autonomous milestone
  engine with verification-gated completion.
- **Post-quantum cryptography studio**: ML-KEM, ML-DSA, hybrid X25519+ML-KEM-768,
  and a sealed local secret vault.
- **Context engineering**: compaction at the context-window limit, rolling
  distillation, checkpointed `/undo`, and MongoDB-backed sessions.
- **Performance-first backend**: zero-copy SSE framing, ordered bounded event
  queue with coalescing, precompiled regexes, and a dependency-free benchmark
  suite (`cargo bench --bench hot_paths`).

---

## Design System

Nexus Studio features a calm, distraction-free interface engineered for deep work:

- **Two Voices of Color**:
  - **Cool Tide** (`--live`): reserved strictly for active agent execution
    (1px RunLine sweep, live pulse indicators, active tab markers, streaming
    highlights).
  - **Warm Brass** (`--attn`): reserved strictly for waiting human decisions
    (permission gate, question sheet, unapproved plans).
  - **Graphite & Bone Neutrals**: `canvas`, `surface-1`, `surface-2`,
    `surface-3`, and `surface-inset` with crisp hairline borders (`line`,
    `line-strong`, `field-edge`). No brand gradients or purple washes.
- **Dual Typeface System**: Instrument Sans for chrome and prose; JetBrains Mono
  for code, tokens, diffs, line numbers, and tabular data.
- **Strict Radii Scale**: 4px keycaps · 6px buttons/inputs · 8px menus ·
  12px panels/cards · 16px dialogs · 22px floating composer dock.
- **The Thread & The RunLine**: the 1px Thread connects turns with multi-state
  nodes (Tide pulse, Warm Brass waiting, Graphite user turn, Ring assistant turn,
  Dotted notice); the RunLine sweeps under the 44px header during active turns.
- **Zero-Emoji Chrome**: Lucide SVG icons (stroke 1.5) and sentence-case labels.

---

## Task Harness Modes

| Mode | Token variable | Focus area |
|---|---|---|
| **Coding** | `var(--color-mode-code)` | Full-stack engineering, refactoring, code review |
| **Architect** | `var(--color-mode-architect)` | System design, trade-offs, ADRs, migration planning |
| **Debugger** | `var(--color-mode-debug)` | Root-cause analysis, reproduction, invariant verification |
| **General** | `var(--color-mode-general)` | Universal assistant, reasoning, and tool execution |
| **Creative** | `var(--color-mode-creative)` | Content creation, storytelling, video scripts, copy |
| **Medical** | `var(--color-mode-medical)` | Evidence-based clinical support, SOAP notes, drug safety |
| **Tutor** | `var(--color-mode-tutor)` | Socratic tutoring, mastery checks, 3-tier hints, recall |

---

## Workflows & Server Slash Endpoints

Browser users drive work through natural-language prompts, UI panels (Context
menu, Diff Viewer, Tasks, Stats), or the `⌘K` command palette. The server-side
slash ladder (`src/web/slash.rs`) remains available for internal UI actions:

| Command | Syntax | Description |
|---|---|---|
| `/export` | `/export [format]` | Export the conversation to Markdown, HTML, or JSON |
| `/stats` | `/stats` | Session telemetry, token usage, tool metrics |
| `/tree` | `/tree [path]` | Interactive workspace directory tree |
| `/calc` | `/calc <expr>` | Precision math, clinical formulas, unit conversions |
| `/templates` | `/templates [query]` | Domain prompt template library |
| `/quiz` | `/quiz <topic>` | Active-recall quiz & flashcards |
| `/soap` | `/soap <case>` | Clinical SOAP note synthesis |
| `/script` | `/script <topic>` | Multi-platform script scaffolding |
| `/plan` | `/plan <objective>` | Read-only research pass producing an implementation plan |
| `/go` | `/go [focus]` | Execute the approved plan task-by-task |
| `/goal` | `/goal <objective>` | Autonomous multi-step goal engine |
| `/review` | `/review [target]` | Code review across commits, branches, staged, or working tree |
| `/redo` | `/redo [feedback]` | Re-solve the previous turn with corrected approach |
| `/undo` | `/undo [list]` | Restore checkpointed files |
| `/doctor` | `/doctor` | Environment diagnostics (API key, MongoDB, Git, checkpoints) |
| `/compact` | `/compact` | Summarize history to reclaim context window |
| `/todo` | `/todo [clear]` | Live task checklist |
| `/sessions` | `/sessions` | Session vault stored in MongoDB |
| `/model` | `/model [name]` | Switch model (`flash-lite`, `hydrogen`) |
| `/mode` | `/mode [name]` | Switch task harness mode |
| `/new` | `/new` | Start a fresh session |
| `/clear` | `/clear` | Wipe the visible transcript |
| `/help` | `/help [cmd]` | Command cards and usage guide |

---

## Tool Architecture

The assistant gets a schema-validated tool registry
(`tool_declarations_for_chat` scopes domain tools by mode and reserves
`complete_goal` for autonomous goal turns):

**Workspace & core engineering** — `read_file`, `write_file`, `edit_file`,
`run_command`, `manage_process`, `list_directory`, `search_files`, `grep`,
`glob`, `file_tree`, `code_symbols`, `run_code`.

**Domain intelligence** — `web_fetch`, `calc_eval`, `content_metrics`,
`clinical_reference`, `quiz_generator`, `flashcard_builder`, `prompt_templates`,
`data_visualize`.

**Agentic control** — `think_again`, `ask_user`, `todo_write`,
`complete_goal`.

---

## Quick Start

**Prerequisites**

- **Rust** 1.99+ (edition 2024)
- **Bun** 1.4+
- **MongoDB** (optional — sessions fall back to in-memory when unavailable)
- A **Gemini API key**

```bash
# 1. Install web dependencies
cd webui && bun install && cd ..

# 2. Configure the environment
cp .env.example .env    # then edit .env and set GEMINI_API_KEY

# 3. Run everything (Rust backend + Next.js UI)
bun run dev

# …or the whole studio in one command: backend + Web UI (printed URL)
# plus the terminal UI (`nexus-tui`) attached in your shell, all on the
# same shared session. Ctrl+C inside the TUI stops everything it started.
bun run studio
```

`bun run dev` reuses a running backend or starts one on `127.0.0.1:7421`, then
serves the web UI on the first free port of `3000, 3100, …` and prints the URL.

Or run the two halves yourself:

```bash
cargo run --bin nexus-server          # Terminal 1: Rust API on 127.0.0.1:7421
cd webui && bun run dev               # Terminal 2: Web UI on localhost:3000
```

Open `http://localhost:3000` (or `/gallery` for the component gallery).

### Web and CLI, at the same time

The web UI and the CLI are two faces of one workspace: they share the same
session, transcript and turn latch, so one person can drive both at once.

```bash
bun run dev                     # web workspace (backend + browser UI)
bun run cli -p "explain this"    # CLI: one prompt, streamed answer on stdout
```

The CLI talks to `NEXUS_BACKEND_URL` (default `http://127.0.0.1:7421`): if a
backend is already running it is reused (so a CLI prompt lands in the session
open in the browser); otherwise the CLI starts one for the command and stops it
on exit. Useful forms:

```bash
bun run cli -p "explain this repo" | head -20
echo "summarize README.md" | bun run cli -p -
bun run cli --mode architect "review the auth flow"
```

### Production build

```bash
bun run build     # cargo build --release + next build
bun run start     # serve the built app
```

---

## Repository Layout

```
src/                     Rust backend (library + nexus-server binary)
  chat.rs                Chat engine: turn lifecycle, tools loop, events
  gemini/                Gemini REST streaming client + history builder
  tools/                 Tool registry, executor, definitions, verification
  services/              Sessions (MongoDB), permissions, goals, checkpoints…
  web/                   Axum REST/SSE adapter (router, handlers, slash ladder)
  config/                Models, modes & system prompts, command catalog
  crypto/                Post-quantum crypto engine + keystore
  utils/                 Attachments, sanitizers, text/workspace helpers
webui/                   Next.js 16 / React 19 browser workspace
  app/                   App Router entry (/ and /gallery)
  components/            Transcript, composer, panels, modals, ShadCN primitives
  lib/                   Store (zustand), SSE client, REST client, markdown…
docs/                    ARCHITECTURE.md, DESIGN_PATTERNS.md, WEB_UI.md, FEATURES.md
benches/                 Dependency-free hot-path benchmarks
tests/                   Integration tests
```

---

## Security Model

Nexus Studio's backend is a **localhost sidecar**: it can read/write files and
run shell commands with the privileges of the user who started it. Accordingly:

- It binds to **loopback only** (`NEXUS_ALLOW_REMOTE=1` required to override,
  and only behind a trusted proxy).
- Requests are gated by a **bearer token** (`~/.nexus-cli/auth_token`), an
  HttpOnly session cookie, and query tokens accepted **only on GET/HEAD**
  (the SSE stream cannot set headers).
- **Host and Origin headers are validated** (DNS-rebinding/CSRF protection);
  CORS accepts loopback origins plus exact `NEXUS_CORS_ORIGINS` entries.
- A **per-IP token-bucket rate limiter** bounds request floods
  (`NEXUS_RATE_LIMIT`, `NEXUS_RATE_BURST`).
- Tool calls are **permission-gated** in the UI (once / always / deny) before
  mutating the filesystem or running commands.

Never expose the server to an untrusted network without an authenticating
reverse proxy in front of it.

---

## Verification & Audits

| Command | Purpose | Standard |
|---|---|---|
| `cargo check` | Compile the Rust backend | 0 errors, 0 warnings |
| `cargo clippy --all-targets` | Lint the Rust backend | 0 warnings |
| `cargo test` | Rust unit & integration tests | **504 unit + 5 integration** passing |
| `cargo bench --bench hot_paths` | Hot-path micro-benchmarks | SSE framing, envelopes, pump, sanitizers |
| `bun run typecheck` (webui) | TypeScript compiler check | 0 type errors |
| `bun test` (webui) | Web unit tests | **139 tests** across 19 files |
| `bun run audit:ux` | Chrome UX audit, 8 viewports | 0 serious findings (1920×1080 → 360×740) |
| `bun run audit:visual` | Theme contrast probe (light + dark) | 0 contrast issues across 8 surfaces |
| `bun run audit:connecting` | Connecting-state resilience | Connecting hero, never a blank void |
| `bun run audit:markdown` | GFM table rendering | Valid delimiter rows render as `<table>` |
| `bun run build` | Production build | Prerenders `/`, `/_not-found`, `/api/auth-token`, `/gallery` |

See [docs/WEB_UI.md](docs/WEB_UI.md) for UI architecture,
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for system topology, and
[docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md) for the changelog.

---

## License

MIT — see [LICENSE](LICENSE).
