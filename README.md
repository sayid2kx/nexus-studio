# Nexus Studio v1.2.0 — SOTA Autonomous Intelligence Workspace

Nexus Studio is a state-of-the-art (SOTA), browser-based autonomous AI intelligence platform. Backed by a high-performance asynchronous Rust engine (`nexus-rs`) and a modern Next.js 16 / React 19 interface, Nexus Studio empowers:
- **Software Developers & Systems Architects**: Full-stack coding, architecture reviews (ADRs), systematic debugging, and expectation-ladder testing.
- **Content Creators & Digital Strategists**: High-retention scriptwriting (Hook-Value-CTA), multi-channel adaptation, and publishing playbooks.
- **Medicine & Healthcare Practitioners**: Evidence-based clinical reasoning, standardized SOAP synthesis, differential diagnosis ranking, and pharmacovigilance checks.
- **Education & Academic Tutoring**: Socratic inquiry, cognitive scaffolding (Bloom's taxonomy), progressive 3-tier hints, and active-recall quizzes.

Implemented in strict accordance with the **Nexus Studio Design Guideline (Version 1.0, November 2026)**.

---

## Nexus Studio Design System

Nexus Studio features a calm, distraction-free interface engineered for deep work:

- **Two Voices of Color**:
  - **Cool Tide** (`--live`): Reserved strictly for active agent execution (signature 1px RunLine sweep, live pulse indicators, active tab markers, streaming highlights).
  - **Warm Brass** (`--attn`): Reserved strictly for waiting human decisions (permission gate, question sheet, unapproved plans).
  - **Graphite & Bone Neutrals**: `canvas`, `surface-1`, `surface-2`, `surface-3`, and `surface-inset` with crisp hairline borders (`line`, `line-strong`, `field-edge`). Brand gradients and purple washes are eliminated.
- **Dual Typeface System**:
  - **Instrument Sans** (`--font-sans`): Primary font for chrome, navigation, headings, and assistant prose.
  - **JetBrains Mono** (`--font-mono`): Monospace font for code blocks, tokens, diffs, line numbers, and tabular data (`tabular-nums`).
- **Strict Radii Scale**:
  - `4px` (`rounded`): Keycaps (`kbd`).
  - `6px` (`rounded-md`): Buttons, form inputs, segmented control items.
  - `8px` (`rounded-lg`): Menus, popovers, segmented control containers.
  - `12px` (`rounded-xl`): Panels, code cards, metric cards, inline decision cards.
  - `16px` (`rounded-2xl`): Dialogs, modal sheets, command palette (`⌘K`).
  - `22px` (`rounded-[22px]`): Floating composer dock.
- **The Thread & The RunLine**:
  - **The Thread**: 1px vertical hairline connecting conversational turns. Multi-state nodes indicate status (Tide pulse, Warm Brass waiting, Graphite user turn, Ring assistant turn, Dotted notice).
  - **The RunLine**: 1px signature hairline directly under the 44px Header with a 1.9s non-linear sweep animation (`anim-runline`) during active turns.
- **Zero-Emoji Chrome Compliance**:
  - 100% of emojis in chrome have been eliminated. All actions, modes, router paths, and commands use Lucide SVG icons (stroke width 1.5) with sentence-case labels.
- **Welcome Screen & Composer Redesign**:
  - **Unboxed Welcome Canvas**: Replaced 2×2 card grid with The Thread suggestions list (1. Build a feature, 2. Design a system, 3. Find a root cause, 4. Write documentation) with keys `1` to `4` keyboard shortcuts to fill composer. Removed boxed card container, all-caps "WORKSPACE" label, and chip row.
  - **Floating Composer Dock**: Centered 22px dock with quiet chip row (`Flash Lite ⌵`, `Coding ⌵`, `Auto ⌵`), action chips (`/`, `#`, `📎`), single send button (`↑` / stop square), and placeholder "Ask Nexus to plan, build or review".
  - **12px Status Line & API Indicator**: Clean 12px status line with API connected indicator dot, context token ratio bar, and permissions state.
  - **Avatar Clearance & Mode Sync**: Guaranteed 10px vertical clearance between rail avatar and window baseline; Header segmented control Chat tab maps to Coding (`code`), ensuring 100% mode chip synchronization.
- **Interactive Component Gallery**:
  - Live design system reference available at `http://localhost:3000/gallery` exhibiting all tokens, buttons, inputs, thread nodes, cards, and diffs.

---

## Task Harness Modes

| Mode | Icon | Token Variable | Focus Area |
|---|---|---|---|
| **Coding** | Code | `var(--color-mode-code)` | Full-stack engineering, refactoring, and code review |
| **Architect** | Compass | `var(--color-mode-architect)` | System design, trade-offs, ADRs, and migration planning |
| **Debugger** | Bug | `var(--color-mode-debug)` | Root-cause analysis, reproduction, and invariant verification |
| **General** | MessageSquare | `var(--color-mode-general)` | Universal assistant, conversational reasoning, and tool execution |
| **Creative** | PenTool | `var(--color-mode-creative)` | Content creation, digital storytelling, video scripts, and copy |
| **Medical** | Stethoscope | `var(--color-mode-medical)` | Evidence-based clinical decision support, SOAP notes, drug safety |
| **Tutor** | GraduationCap | `var(--color-mode-tutor)` | Socratic tutoring, concept mastery, 3-tier hints, active recall |

---

## Slash Command Catalog

| Command | Syntax | Description |
|---|---|---|
| `/export` | `/export [format]` | Export current conversation to Markdown, HTML, or JSON |
| `/stats` | `/stats` | View active session telemetry, token usage, and tool metrics |
| `/tree` | `/tree [path]` | Generate an interactive workspace directory tree |
| `/calc` | `/calc <expr>` | Precision math evaluation, clinical formulas, or unit conversions |
| `/templates` | `/templates [query]`| Open domain prompt template library (Code, Content, Med, Edu) |
| `/quiz` | `/quiz <topic>` | Interactive active-recall diagnostic quiz & flashcards |
| `/soap` | `/soap <case>` | Standardized clinical SOAP note synthesis & differential diagnoses |
| `/script` | `/script <topic>` | High-retention multi-platform script scaffolding: Hook, Value, CTA |
| `/plan` | `/plan <objective>` | Read-only codebase research pass producing an implementation plan |
| `/go` | `/go [focus]` | Execute the approved plan task-by-task with live todo checklist |
| `/goal` | `/goal <objective>` | Autonomous multi-step goal engine (G-Engine) with milestone tracking |
| `/review` | `/review [target]` | Deep code review across commits, branches, staged changes, or working tree |
| `/redo` | `/redo [feedback]` | Re-solve the previous turn with corrected approach and instructions |
| `/undo` | `/undo [list]` | Restore checkpointed files |
| `/doctor` | `/doctor` | System environment diagnostics (API keys, MongoDB, Git, checkpoints) |
| `/compact` | `/compact` | Summarize session history to preserve context-window space |
| `/todo` | `/todo [clear]` | Live task checklist management |
| `/sessions` | `/sessions` | Interactive chat sessions vault stored in MongoDB |
| `/model` | `/model [name]` | Switch between Gemini models (`flash-lite`, `flash`) |
| `/mode` | `/mode [name]` | Switch between the 7 task harness modes |
| `/new` | `/new` | Start a fresh conversation session |
| `/clear` | `/clear` | Wipe the visible transcript |
| `/help` | `/help [cmd]` | Command cards and full interactive usage guide |

---

## Autonomous Tool Architecture (20 Tools)

Nexus Studio equips Gemini with a suite of 20 secure, schema-validated tools:

### Workspace & Core Engineering
- `read_file`: Line-offset sliced reads with automatic binary/large file protections.
- `write_file`: Atomic, verified workspace file creation.
- `edit_file`: Exact surgical pattern-matching replacement with multi-occurrence guard.
- `run_command`: Sandboxed shell execution with execution timeouts, output truncation, and kill switches.
- `list_directory`: Directory contents inspection with entry counts.
- `search_files`: Workspace file search with glob pattern filtering.
- `grep`: Regex-powered content search across source files.
- `glob`: Fast globbing across directory hierarchies.
- `file_tree`: Full workspace directory tree generator with depth limits and ignore rules.
- `code_symbols`: Multi-language code symbol extractor (Rust, TS/JS, Python, Go, Java).

### Domain Intelligence
- `web_fetch`: Size-bounded, timeout-capped safe HTTP fetcher with automated HTML-to-markdown text cleanup.
- `calc_eval`: Precision arithmetic evaluator, unit conversions, and clinical formulas (CrCl, BMI, BSA, MAP, GFR, CHA₂DS₂-VASc).
- `content_metrics`: Reading ease (Flesch, Fog), grade level, reading/speaking time, social limits, and keyword analysis.
- `clinical_reference`: Standard lab reference ranges (CBC, CMP, Cardiac, Coagulation), 80+ abbreviations, and drug interaction checker.
- `quiz_generator`: Socratic active-recall quiz builder with distractor rationales and expandable disclosure widgets.
- `flashcard_builder`: Spaced-repetition Leitner flashcard deck generator with progressive hints.
- `prompt_templates`: Curated domain prompt library across Software, Content, Clinical Medicine, and Education.

### Agentic Control
- `think_again`: Chain-of-thought scratchpad for complex multi-turn deliberation.
- `ask_user`: Interactive multi-choice clarifying questions with UI radio/checkbox sheets.
- `todo_write`: Real-time task checklist updater with live progress bar.

---

## Quick Start

Install web dependencies:

```bash
cd webui && bun install
```

Configure environment in `.env`:

```env
GEMINI_API_KEY=your_key_here
MONGODB_URI=mongodb://localhost:27017/nexus # optional
```

Start both backend and browser frontend:

```bash
cargo run --bin nexus-server        # Terminal 1: Rust API on 127.0.0.1:7421
cd webui && bun run dev             # Terminal 2: Web UI on localhost:3000
```

Open `http://localhost:3000` (or `http://localhost:3000/gallery` for the component gallery).

---

## Verification & Audits

| Command | Purpose | Verification Standard |
|---|---|---|
| `cargo check` | Compile Rust backend | 0 errors, 0 warnings |
| `cargo test` | Run Rust unit & integration tests | 444 tests passing |
| `bun run typecheck` | TypeScript compiler check | 0 type errors |
| `bun run test` | Run web unit tests (`bun:test`) | 67 tests passing |
| `bun run audit:ux` | Playwright Google Chrome UX audit (8 viewports) | 0 findings (1920×1080 down to 360×740) |
| `bun run audit:visual` | Headless visual theme probe (light + dark) | 0 contrast issues across 8 major surfaces |
| `bun run audit:connecting` | Connecting state resilience probe | Transcript renders connecting hero, never blank void |
| `bun run audit:markdown` | GFM table syntax parser test | Valid 5-column delimiter rows parsed into `<table>` |
| `bun run build` | Next.js production build | Prerenders `/`, `/_not-found`, `/gallery` |

See [docs/WEB_UI.md](docs/WEB_UI.md) for detailed UI architecture and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for full system topology.
