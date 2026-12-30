# Nexus Studio

An autonomous AI workspace with a high-performance asynchronous **Rust** core
(`nexus-rs`) and two interactive clients: a **Ratatui terminal UI** and a
**Next.js 16 / React 19 web UI**. Both connect to the same REST + SSE backend
and can run at the same time. A separate Rust CLI supports one-shot and piped
prompts for shell workflows.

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

- **Interactive terminal workspace** (`nexus-tui`): a dark Rust TUI with
  Ask/Plan/Build modes, a Diff/Tests/Plan/Files workbench, streaming turns,
  permission prompts, and keyboard-driven navigation.
- **Browser workspace** over the same loopback-only Rust sidecar: streaming
  markdown, tool cards, permission dialogs, todo/plan panels, attachment chips,
  a session sidebar, and a live design-system gallery at `/gallery`.
- **One-shot CLI** (`nexus`): one prompt in, the streamed answer out on stdout;
  accepts piped prompts and can target the backend shared with both UIs.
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
- **Branch & edit**: every user turn in the browser UI has an **Edit**
  action — it forks the transcript at that turn (server-side, all clients
  converge) and loads the original prompt into the composer to resend.
- **Semantic workspace search**: the `semantic_search` tool ranks code/text
  chunks with BM25 (camelCase/snake_case aware) so natural-language
  questions ("where do we handle SSE reconnects?") find the right files
  without guessing exact identifiers for `grep`.
- **Secret redaction**: tool outputs and `!` shell passthrough are scrubbed
  of credential-shaped material (vendor keys, JWTs, `Bearer` tokens,
  `key = value` secrets, PEM blocks) before they reach the model, the
  transcript, or a saved session.
- **Golden evals**: `nexus eval evals/golden.json` runs a deterministic
  prompt suite against the live workspace (fresh session per case),
  scores `must_contain` / `must_match` / latency budgets, prints a report,
  optionally writes JSON, and exits non-zero on any failure — CI-ready
  prompt regression testing.
- **Harness-standard configuration**: layered `.nexus/settings.json`
  (permission modes + per-tool rules, lifecycle shell hooks, MCP servers,
  format-on-edit) with a matching web settings surface.
- **MCP client**: stdio MCP servers from settings or `.mcp.json` join the
  tool registry as `mcp__<server>__<tool>` under the same hooks,
  permission, and redaction pipeline as native tools.
- **Subagents, skills & custom commands**: isolated read-only `task`
  subagents (built-in explore/general + `.nexus/agents/*.md`), on-demand
  `SKILL.md` bundles via the `skill` tool, and user-defined
  `.nexus/commands/*.md` slash templates.
- **Performance-first backend**: zero-copy SSE framing, ordered bounded event
  queue with coalescing, precompiled regexes, and a dependency-free benchmark
  suite (`cargo bench --bench hot_paths`).

---

## Web Design System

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

The terminal client has its own dark charcoal and warm orange palette, sized for
terminal cells. Its layout and keyboard controls are documented in
[docs/TERMINAL_UI.md](docs/TERMINAL_UI.md).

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
| `/model` | `/model [name]` | Switch model (`flash-lite`, `hydrogen`, `helium`) |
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
`glob`, `file_tree`, `code_symbols`, `semantic_search`, `run_code`.

**Domain intelligence** — `web_search`, `web_fetch`, `calc_eval`,
`content_metrics`, `clinical_reference`, `quiz_generator`, `flashcard_builder`,
`prompt_templates`, `data_visualize`.

**Agentic control** — `think_again`, `ask_user`, `todo_write`, `task`
(isolated subagents), `skill` (on-demand SKILL.md bundles), `complete_goal`.
Plus dynamic `mcp__<server>__<tool>` declarations from configured MCP servers.

---

## Quick Start

**Prerequisites**

- **Rust** 1.99+ (edition 2024)
- **Bun** 1.4+ (for the web UI and `bun run studio`)
- **MongoDB** (optional — sessions fall back to in-memory when unavailable)
- A **Gemini API key**

```bash
# 1. Install web dependencies (skip for terminal-only use)
cd webui && bun install && cd ..

# 2. Configure the environment
cp .env.example .env    # then edit .env and set GEMINI_API_KEY

# 3. Run the web client and backend
bun run dev

# Or launch the backend, Web UI, and terminal UI together
bun run studio
```

`bun run dev` reuses a running backend or starts one on `127.0.0.1:7421`, then
serves the web UI on the first free port of `3000, 3100, …` and prints the URL.

`bun run studio` starts or reuses the Rust backend, starts the browser app, and
attaches `nexus-tui`. Both clients show the same workspace session. Exiting the
TUI stops only the processes that `studio` started; a backend that was already
running is left alone.

### Services in the background (web + `nexus` keyword)

```bash
bun run services          # backend + web UI detached; the terminal returns
bun run services:status   # show what is running
bun run services:stop     # stop what `services` started
```

The services keep running after the command exits (and after either client
closes): open the web UI at `http://localhost:3000`, and type `nexus` in any
terminal to open the interactive TUI against the same session. Quitting the
TUI leaves the services up. A backend that was already running is reused and
is not stopped by `services:stop`. Bare `nexus` finds `nexus-tui` next to the
`nexus` binary, on PATH, or in `./target/{debug,release}` — install all three
once with `cargo install --path . --force` so the keyword works everywhere.

To run the clients separately:

```bash
cargo run --bin nexus-server          # Terminal 1: Rust API on 127.0.0.1:7421
cd webui && bun run dev               # Terminal 2: Web UI on localhost:3000
cargo run --bin nexus-tui             # Terminal 3: interactive terminal UI
```

Open `http://localhost:3000` (or `/gallery` for the component gallery).

### Web and terminal, at the same time

The web UI and `nexus-tui` attach to the same backend and mirror the active
session and transcript. They can stay open together; the backend turn latch
allows one generation at a time.

```bash
bun run studio                    # backend + browser UI + interactive TUI
```

The headless `nexus` CLI is available separately for automation. It talks to
`NEXUS_BACKEND_URL` (default `http://127.0.0.1:7421`) and reuses the running
backend when available:

```bash
cargo run --bin nexus -- -p "explain this repo" | head -20
echo "summarize README.md" | cargo run --bin nexus -- -p -
cargo run --bin nexus -- --mode architect "review the auth flow"
```

### Production build

```bash
bun run build                                      # Rust backend + Web UI
cargo build --release --bin nexus-tui              # interactive terminal UI
bun run start                                      # serve the built Web UI
```

---

## Repository Layout

```
src/                     Rust engine, backend, and terminal clients
  bin/nexus-server.rs    REST/SSE backend server
  bin/nexus-tui.rs       interactive Ratatui client
  bin/nexus.rs           one-shot/piped CLI client
  chat.rs                Chat engine: turn lifecycle, tools loop, events
  gemini/                Gemini REST streaming client + history builder
  tools/                 Tool registry, executor, definitions, verification
  services/              Sessions (MongoDB), permissions, goals, checkpoints…
  web/                   Axum REST/SSE adapter (router, handlers, slash ladder)
  tui/                   Ratatui terminal UI, state reducer, and workbench
  config/                Models, modes & system prompts, command catalog
  crypto/                Post-quantum crypto engine + keystore
  utils/                 Attachments, sanitizers, text/workspace helpers
webui/                   Next.js 16 / React 19 browser workspace
  app/                   App Router entry (/ and /gallery)
  components/            Transcript, composer, panels, modals, ShadCN primitives
  lib/                   Store (zustand), SSE client, REST client, markdown…
docs/                    architecture, shared features, terminal UI, and web UI docs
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
| `cargo test` | Rust unit & integration tests | **605 unit + 5 integration** passing |
| `cargo bench --bench hot_paths` | Hot-path micro-benchmarks | SSE framing, envelopes, pump, sanitizers |
| `bun run typecheck` (webui) | TypeScript compiler check | 0 type errors |
| `bun test` (webui) | Web unit tests | **149 tests** across 19 files |
| `bun run audit:ux` | Chrome UX audit, 8 viewports | 0 serious findings (1920×1080 → 360×740) |
| `bun run audit:visual` | Theme contrast probe (light + dark) | 0 contrast issues across 8 surfaces |
| `bun run audit:connecting` | Connecting-state resilience | Connecting hero, never a blank void |
| `bun run audit:markdown` | GFM table rendering | Valid delimiter rows render as `<table>` |
| `bun run build` | Production build | Prerenders `/`, `/_not-found`, `/api/auth-token`, `/gallery` |

See [docs/TERMINAL_UI.md](docs/TERMINAL_UI.md) for the interactive terminal UI,
[docs/WEB_UI.md](docs/WEB_UI.md) for the browser client,
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for shared system topology, and
[docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md) for the changelog.

---

## License

MIT — see [LICENSE](LICENSE).
