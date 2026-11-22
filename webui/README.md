# nexus webui

Browser client for **nexus** — a local coding agent. Next.js (App Router) +
React 19 + Tailwind v4 + Zustand, talking to the Rust backend in `..` over
REST + one SSE stream.

## Run it

The web UI needs the Rust server (default `http://127.0.0.1:7421`).

```bash
# from the repository root — builds the backend, starts both processes
bun run dev
# open http://localhost:3000
```

Or run the two halves yourself:

```bash
cargo run --bin nexus-server        # terminal 1 (repo root)
cd webui && bun run dev             # terminal 2 → http://localhost:3000
```

Production:

```bash
bun run build                       # repo root: release backend + web build
bun run start:backend               # terminal 1
bun run start:web                   # terminal 2 → http://localhost:3000
```

### Backend URL

The client reads `NEXT_PUBLIC_NEXUS_API` at build time (default
`http://127.0.0.1:7421`). Point it elsewhere with a `.env.local`:

```
NEXT_PUBLIC_NEXUS_API=http://127.0.0.1:7421
```

The Rust server only accepts browser calls from loopback origins unless
`NEXUS_CORS_ORIGINS` lists yours.

## Scripts

| Command | What it does |
|---|---|
| `bun run dev` | Next dev server (hot reload) |
| `bun run build` | Production build |
| `bun run start` | Serve the production build |
| `bun run lint` | ESLint (next/core-web-vitals + TS) |
| `bun run typecheck` | `tsc --noEmit` |
| `bun run test` | Unit tests (bun:test) |
| `bun run audit:ux` | Playwright Google Chrome UX audit (8 viewports) |
| `bun run audit:visual` | Visual theme contrast probe (light + dark) |
| `bun run audit:connecting` | Connecting hero resilience probe |
| `bun run audit:markdown` | GFM table parsing audit |

## Layout

```
app/
  layout.tsx        fonts, metadata, inline theme bootstrap (no flash)
  page.tsx          boot probe → SSE open → workspace shell
  error.tsx         segment error boundary (retry in place)
  global-error.tsx  root failure page (self-contained document)
  not-found.tsx     404
  globals.css       design tokens (sage paper / moss night) + prose styles
components/
  Rail / Sessions / WorkspacePanel  workspace dock chrome + chats vault
  Transcript / Turns                transcript, live zone, tool cards
  Markdown                          GFM + lazy shiki code cards
  Composer                          input, slash palette, model/mode/router
  Modals                            permission, question, plan card
  TodoPanel / GoalPanel             live harness surfaces
  ui/                               ShadCN UI design system primitives:
                                    Button, Badge, Card, Dialog, Tabs,
                                    Tooltip, Separator, Input, DropdownMenu,
                                    Skeleton
lib/
  utils.ts          canonical `cn()` utility (clsx + tailwind-merge)
  store.ts          zustand store, envelope reducer, delta batching
  sse.ts            EventSource lifecycle + reconnect
  api.ts            REST client (15s timeout, typed)
  highlighter.ts    lazy shiki (JS regex engine, per-language chunks)
  markdown.ts       compact-pipe-table repair
  commands.ts       slash catalog + suggestions
  risk.ts           tool-risk classification shared by cards + modals
  use-modal-focus.ts dialog focus management
types/wire.ts       exact mirror of the Rust wire protocol
test/               bun:test suites for pure logic + Playwright audit harnesses
components.json     ShadCN configuration
```

## Behavior notes

- **Streaming**: SSE deltas are batched per 50 ms window in the store and
  flushed before any ordering-bearing envelope, so the transcript stays
  append-only. A reconnect re-syncs via `GET /api/state`; the snapshot
  includes the in-flight turn (`liveDraft`/`liveThought`/`liveTools`).
- **Slash palette**: selecting a command inserts `/{id} ` for you to add
  arguments; bare interactive commands (`/review`, `/plan`, `/sessions`, …)
  open their picker/form client-side instead of hitting the server's CLI
  usage notices.
- **Theme**: `data-theme` on `<html>`, set before first paint by an inline
  script (saved choice, else system preference). Code highlighting uses
  shiki's `light-dark()` output, so theme switches never re-highlight.
- **Keyboard**: `Esc` stops the active turn (or denies a permission prompt),
  `1/2/3` answer permission dialogs, `⌘K`/`Ctrl+K` opens the chats vault,
  `Enter` sends, `Shift+Enter` adds a newline.

## Tests

Pure logic is covered with `bun test` (markdown repair, slash suggestions,
store merging, the lazy highlighter). Suite lives in `test/`; run with
`bun test` from `webui/`, or `bun run check` from the repo root (cargo check
+ tsc + web tests).
