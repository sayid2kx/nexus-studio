# Nexus Studio v1.1.0 — SOTA Autonomous Intelligence Workspace

Nexus Studio is a state-of-the-art (SOTA), browser-based autonomous AI intelligence platform. Backed by a high-performance asynchronous Rust engine (`nexus-rs`) and a modern Next.js 16 / React 19 interface, Nexus Studio empowers:
- 💻 **Software Developers & Systems Architects**: Full-stack coding, architecture reviews (ADRs), systematic debugging, and expectation-ladder testing.
- ✍️ **Content Creators & Digital Strategists**: High-retention scriptwriting (Hook-Value-CTA), multi-channel adaptation, and publishing playbooks.
- 🩺 **Medicine & Healthcare Practitioners**: Evidence-based clinical reasoning, standardized SOAP synthesis, differential diagnosis ranking, and pharmacovigilance checks.
- 🎓 **Education & Academic Tutoring**: Socratic inquiry, cognitive scaffolding (Bloom's taxonomy), progressive 3-tier hints, and active-recall quizzes.

---

## ⚡ Task Harness Modes

| Mode | Icon | Color | Focus Area |
|---|---|---|---|
| **Coding** | ⚡ | `#00D4AA` | Full-stack engineering, refactoring, and code review |
| **Architect** | 🏗️ | `#A855F7` | System design, trade-offs, ADRs, and migration planning |
| **Debugger** | 🐛 | `#EF4444` | Root-cause analysis, reproduction, and invariant verification |
| **General** | 💬 | `#3B82F6` | Universal assistant, conversational reasoning, and tool execution |
| **Creative** | 🎨 | `#EC4899` | Content creation, digital storytelling, video scripts, and copy |
| **Medical** | 🩺 | `#10B981` | Evidence-based clinical decision support, SOAP notes, drug safety |
| **Tutor** | 🎓 | `#F59E0B` | Socratic tutoring, concept mastery, 3-tier hints, active recall |

---

## 🧭 Slash Command Catalog

| Command | Syntax | Description |
|---|---|---|
| `/export` | `/export [format]` | Export current conversation to Markdown, HTML, or JSON |
| `/stats` | `/stats` | View active session telemetry, token usage, and tool metrics |
| `/tree` | `/tree [path]` | Generate an interactive ASCII workspace file directory tree |
| `/calc` | `/calc <expr>` | Precision math evaluation, clinical formulas, or unit conversions |
| `/templates` | `/templates [query]`| Open domain prompt template library (Code, Content, Med, Edu) |
| `/quiz` | `/quiz <topic>` | Interactive active-recall diagnostic quiz & flashcards (alias `/study`) |
| `/soap` | `/soap <case>` | Standardized clinical SOAP note synthesis & differential diagnoses (alias `/clinical`) |
| `/script` | `/script <topic>` | High-retention multi-platform script scaffolding: Hook, Value, CTA (alias `/content`) |
| `/plan` | `/plan <objective>` | Read-only codebase research pass producing an implementation plan |
| `/go` | `/go [focus]` | Execute the approved plan task-by-task with live todo checklist |
| `/goal` | `/goal <objective>` | Autonomous multi-step goal engine (G-Engine) with milestone tracking |
| `/review` | `/review [target]` | Deep code review across commits, branches, staged changes, or working tree |
| `/redo` | `/redo [feedback]` | Re-solve the previous turn with corrected approach and instructions |
| `/doctor` | `/doctor` | System environment diagnostics (API keys, MongoDB, Git, checkpoints) |
| `/compact` | `/compact` | Summarize session history to preserve context-window space |
| `/todo` | `/todo [clear]` | Live task checklist management |
| `/sessions` | `/sessions` | Interactive chat sessions vault stored in MongoDB |
| `/model` | `/model [name]` | Switch between Gemini models (`flash-lite`, `flash`) |
| `/mode` | `/mode [name]` | Switch between the 7 task harness modes |
| `/new` | `/new` | Start a fresh conversation session |
| `/help` | `/help [cmd]` | Command cards and full interactive usage guide |

---

## 🧰 Autonomous Tool Architecture (20 Tools)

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

### SOTA Domain Intelligence
- `web_fetch`: Size-bounded, timeout-capped safe HTTP fetcher with automated HTML-to-markdown text cleanup.
- `calc_eval`: Precision arithmetic evaluator, unit conversions, and clinical formulas (CrCl, BMI, BSA, MAP, GFR, CHA₂DS₂-VASc).
- `content_metrics`: Reading ease (Flesch, Fog), grade level, reading/speaking time, social limits, and keyword analysis.
- `clinical_reference`: Standard lab reference ranges (CBC, CMP, Cardiac, Coagulation), 80+ abbreviations, and high-risk drug-drug interaction checker.
- `quiz_generator`: Socratic active-recall quiz builder with distractor rationales and expandable disclosure widgets.
- `flashcard_builder`: Spaced-repetition Leitner flashcard deck generator with progressive hints.
- `prompt_templates`: Curated domain prompt library across Software, Content, Clinical Medicine, and Education.

### Agentic Control
- `think_again`: Chain-of-thought scratchpad for complex multi-turn deliberation.
- `ask_user`: Interactive multi-choice clarifying questions with UI radio/checkbox sheets.
- `todo_write`: Real-time task checklist updater with live progress bar.

---

## 🌐 Extended REST API Endpoints

Nexus Studio provides a rich REST API alongside SSE event streaming:

| Endpoint | Method | Description |
|---|---|---|
| `/api/export?format=...` | `GET` | Export session transcript as Markdown, standalone styled HTML, or JSON |
| `/api/stats` | `GET` | Retrieve session telemetry: token counts, turns, latencies, and tool usage |
| `/api/tree` | `GET` | Retrieve workspace file hierarchy (JSON and ASCII tree) |
| `/api/file/read` | `GET` | Safe file reader with offset and line limits |
| `/api/templates` | `GET` | Search curated prompt template library |
| `/api/tools` | `GET` | Complete catalog of available tools, JSON schemas, icons, and risk levels |
| `/api/content/analyze` | `POST` | Instant text readability metrics, speaking time, and platform limits |
| `/api/calc/eval` | `POST` | Math expressions, unit conversions, and clinical calculations |
| `/api/clinical/lookup` | `GET` | Lab reference ranges, medical abbreviations, and drug interaction checks |
| `/api/education/quiz` | `POST` | Generate interactive quiz decks from any topic or material |
| `/api/state` | `GET` | In-flight engine state, active turn, draft text, and live tool calls |
| `/api/events` | `GET` | Server-Sent Events (SSE) stream for live turn generation and updates |

---

## 🖥️ Modern Web UI Features

- 🎙️ **Voice Dictation**: Web Speech API speech-to-text recording in the composer with visual pulsing waveform.
- 🔍 **In-Chat Transcript Search**: Instant full-text search across all turns with match highlights and jump-to-turn navigation (`⌘F`).
- 📁 **Workspace File Explorer**: Interactive file tree drawer with file preview and 1-click prompt attachment (`⌘B`).
- 📚 **Prompt Templates Modal**: 1-click domain prompt injection for engineering, writing, medicine, and tutoring.
- 📊 **Visual Session Stats**: Telemetry dialog tracking tokens, tool invocations, and response times (`⌘S`).
- 📥 **Multi-Format Export**: 1-click transcript export to Markdown, standalone Dark-Mode HTML, or JSON (`⌘E`).
- 🔔 **Synthesized Audio Chimes**: Web Audio API completion sounds and tactile clicks (toggleable in header).
- ⌨️ **Keyboard Shortcut Hub**: Interactive shortcuts overlay (`?` or `⌘/`).

---

## 🚀 Quick Start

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
bun run dev
```

Open `http://localhost:3000`. The Rust server operates at `http://127.0.0.1:7421`.

---

## 🛠️ CLI & Bun Commands

| Command | Purpose |
|---|---|
| `bun run dev` | Start the Rust API and Next.js browser app together |
| `bun run check` | Run `cargo check` + TypeScript typecheck + web unit tests |
| `bun run test` | Run the complete Rust unit test suite |
| `bun run test:web` | Run the web UI unit tests (`bun:test`) |
| `bun run bench` | Run hot-path microbenchmarks |
| `bun run lint` | Lint the web application |
| `bun run build` | Optimized production build of backend binary and frontend |

The app supports streamed chat, Markdown and code rendering, tool execution
with permission prompts, structured questions, task plans, session history,
model/mode selection, and dark/light themes.

The transport is a single ordered event queue: state-bearing events are never
dropped, presentation deltas are coalesced (or shed under backpressure with a
`lagged` resync), and `/api/state` carries the in-flight turn so a reconnect
mid-answer renders the partial text instead of a spinner.

## Configuration

- `GEMINI_API_KEY` — required to generate model responses.
- `MONGODB_URI` — optional session storage; the engine remains usable if the
  database is offline.
- `NEXUS_WEB_ADDR` — server bind address (default `127.0.0.1:7421`).
- `NEXUS_ALLOW_REMOTE` — set to `1` to allow a non-loopback bind. The API has
  no authentication and can run tools with your privileges, so only do this
  behind a trusted proxy.
- `NEXUS_CORS_ORIGINS` — comma-separated extra browser origins allowed to
  call the API (loopback origins are always allowed).
- `NEXT_PUBLIC_NEXUS_API` — optional API base URL for the browser app.

See [docs/WEB_UI.md](docs/WEB_UI.md) for the API protocol and web architecture.
