# Nexus Studio Web Client (`webui`)

Browser application for **Nexus Studio** — an autonomous AI workspace and coding co-driver. Built on Next.js 16 (App Router), React 19, Tailwind v4, and Bun, backed by the asynchronous Rust engine (`nexus-rs`) over REST and a unified Server-Sent Events (SSE) stream.

This directory contains the browser client only. The project also ships the
interactive Rust terminal client (`nexus-tui`) and the one-shot Rust CLI
(`nexus`). The browser and terminal clients can run together against the same
backend and share the active session; see [`../docs/TERMINAL_UI.md`](../docs/TERMINAL_UI.md).

Implemented in strict accordance with the **Nexus Studio Design Guideline (Version 1.0, November 2026)**.

---

## Design System & Architecture

Nexus Studio adheres to an Apple-grade, calm, and distraction-free design philosophy:

- **Two Voices of Color**:
  - **Cool Tide** (`--live` / `oklch(0.78 0.12 215)` dark, `oklch(0.48 0.14 215)` light): Reserved strictly for agent activity (signature 1px RunLine, pulse dots, active tab indicators, streaming highlights).
  - **Warm Brass** (`--attn` / `oklch(0.78 0.12 75)` dark, `oklch(0.48 0.14 75)` light): Reserved strictly for waiting user decisions (permission gate, question sheet, unapproved plans).
  - **Graphite & Bone Neutrals**: `canvas`, `surface-1`, `surface-2`, `surface-3`, and `surface-inset` with crisp hairline borders (`line`, `line-strong`, `field-edge`). No brand gradients or purple washes.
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
- **The Thread**:
  - 1px vertical hairline connecting conversational turns. Multi-state nodes indicate status: Live Tide pulse (working), Warm Brass (waiting decision), Solid Graphite (user turn), Ring (assistant response), Dotted (system notices).
- **The RunLine**:
  - 1px signature hairline directly under the 44px Header with a 1.9s non-linear sweep animation (`anim-runline`) during active turns.
- **Zero-Emoji Chrome Compliance**:
  - 100% of emojis in the chrome have been eliminated. All actions, modes, router paths, and commands use Lucide SVG icons (stroke width 1.5) with sentence-case labels.
- **Welcome Screen & Floating Composer**:
  - **Unboxed Welcome Canvas**: Replaced 2×2 card grid with The Thread suggestions list (1. Build a feature, 2. Design a system, 3. Find a root cause, 4. Write documentation) with keys `1` to `4` keyboard shortcuts to fill composer. Removed boxed card container, all-caps "WORKSPACE" label, and chip row.
  - **Floating Composer Dock**: Centered 22px dock with quiet chip row (`Flash Lite ⌵`, `Coding ⌵`, `Auto ⌵`), action chips (`/`, `#`, `📎`), single send button (`↑` / stop square), and placeholder "Ask Nexus to plan, build or review".
  - **12px Status Line & API Indicator**: Clean 12px status line with API connected indicator dot, context token ratio bar, and permissions state.
  - **Avatar Clearance & Mode Sync**: Guaranteed 10px vertical clearance between rail avatar and window baseline; Header segmented control Chat tab maps to Coding (`code`), ensuring 100% mode chip synchronization.
- **Interactive Component Gallery**:
  - Live design system reference available at `http://localhost:3000/gallery` exhibiting all tokens, buttons, inputs, thread nodes, cards, and diffs.

---

## Workspace Layout

```
┌─────────────────────────────────────────────────────────────────────────────┐
│ Header (44px) [Session Rename]    [Chat | Plan | Build]   [RunState] [⌘K]   │
│ 1px RunLine (anim-runline sweep when active)                                │
├──────────────┬───────────────────────────────────────────────┬──────────────┤
│ Rail         │ Transcript Area (max-w 46rem)                 │ SidePanel    │
│ (56px →      │   The Thread (1px hairline + status nodes)    │ (420–640px   │
│ 232px on     │   User / Assistant turns (24px gaps)          │ resizable)   │
│ hover/pin)   │   Collapsible tool activity cards             │              │
│              │                                               │ - Sessions   │
│ - New Chat   │   Floating Composer Dock (22px radius, glass) │ - Canvas     │
│ - Sessions   │   [Textarea with @ files and # symbols]       │ - Git Review │
│ - Canvas     │   [ModelChip] [ModeChip] [RouterChip]  [Send] │ - Files      │
│ - Git Review ├───────────────────────────────────────────────┤ - Tasks      │
│ - Files      │ StatusLine (28px, hidden md:flex)             │              │
│ - Tasks      │ [Model Switcher] [Context Gauge 2px bar]      │              │
│ - Scratchpad │                                               │              │
│ - Theme      │ (On mobile <768px: Rail becomes bottom bar;   │              │
│ - Shortcuts  │  StatusLine hidden; Context Gauge in Header)  │              │
└──────────────┴───────────────────────────────────────────────┴──────────────┘
```

---

## Development & Verification

### Running Locally

The web UI connects to the Rust backend (default `http://127.0.0.1:7421`).

```bash
# Terminal 1: Start Rust backend
cargo run --bin nexus-server

# Terminal 2: Start Next.js development server
cd webui && bun run dev
# Open http://localhost:3000 (or http://localhost:3000/gallery for the component gallery)
```

Production build & serve:

```bash
cd webui
bun run build
bun run start
```

### Scripts

| Command | Purpose | Verification Standard |
|---|---|---|
| `bun run dev` | Local development server with Turbopack | Hot reload on port 3000 |
| `bun run build` | Next.js production build | Prerenders `/`, `/_not-found`, `/gallery` |
| `bun run typecheck` | TypeScript compiler (`tsc --noEmit`) | 0 type errors |
| `bun test` | Unit tests (`bun:test`) | 117 tests passed across 15 files |
| `bun run audit:ux` | Playwright Google Chrome UX audit (8 viewports) | 0 findings across 1920×1080 down to 360×740 |
| `bun run audit:visual` | Headless visual theme probe (light + dark) | 0 contrast issues across 8 major surfaces |
| `bun run audit:connecting` | Connecting state resilience test | Transcript renders connecting hero, never blank void |
| `bun run audit:markdown` | GFM table syntax parser test | Valid 5-column delimiter rows parsed into `<table>` |

---

## File Structure

```
webui/
├── app/
│   ├── layout.tsx         # Google Fonts (Instrument Sans & JetBrains Mono), viewport theme-color
│   ├── page.tsx           # Workspace shell (Rail, Header, Transcript, Composer, StatusLine, SidePanel)
│   ├── gallery/page.tsx   # Interactive Design System Gallery (/gallery)
│   ├── globals.css        # OKLCH semantic tokens, RunLine animations, typography classes
│   ├── error.tsx          # Segment error boundary with in-place recovery
│   └── global-error.tsx   # Root fail-safe error boundary
├── components/
│   ├── Header.tsx         # 44px header, inline rename, segmented pillar switcher, RunLine
│   ├── Rail.tsx           # 56px vertical dock expanding to 232px, mobile bottom bar
│   ├── SidePanel.tsx      # 420–640px resizable side panel hosting views
│   ├── StatusLine.tsx     # 28px bottom status line (hidden md:flex, 28px touch targets)
│   ├── Composer.tsx       # Floating 22px dock, model/mode/router chips, inverted primary Send
│   ├── Transcript.tsx     # Left-aligned column, max-width 46rem, 24px turn gaps
│   ├── Turns.tsx          # The Thread, UserTurn (route badge parsing), AssistantTurn, InlineNoticeCard, NoOutputCard
│   ├── TasksView.tsx      # Goal milestones, live todo checklist, background process logs & stop monitor
│   ├── StatsView.tsx      # Session metrics, active mode, and sampling profile
│   ├── Modals.tsx         # PermissionModal, QuestionModal, PlanCard, export/compute/auth dialogs
│   ├── Scratchpad.tsx     # Slide-over drafting sheet with auto-local storage
│   ├── CommandPalette.tsx # ⌘K dialog with search, arrow-key navigation, Esc dismissal
│   ├── InteractiveTable.tsx # 12px radius, tabular numbers, CSV/Table toggle
│   ├── InteractiveChart.tsx # Constrained palette (Cool Tide, Warm Brass, Mint, Coral)
│   └── ui/                # ShadCN UI primitives (Button, Badge, Card, Dialog, Tabs, etc.)
├── lib/
│   ├── store.ts           # Zustand store, delta batching (50ms window), history merge by id
│   ├── sse.ts             # SSE EventSource lifecycle, auto-reconnect, state re-sync
│   ├── api.ts             # Typed REST API client (15s timeout, including /api/process/*)
│   ├── commands.ts        # 36 slash command catalog with clean monochrome glyphs
│   ├── errors.ts          # Error/no-output/user-route parsing, model fallback & toast tone inference
│   ├── risk.ts            # Tool risk & permission classification (writes, shell, background processes)
│   ├── highlighter.ts     # On-demand lazy Shiki syntax highlighter (JS regex engine)
│   └── markdown.ts        # Compact GFM pipe-table auto-repair
└── test/                  # Test suites and Playwright Google Chrome audit harnesses
```
