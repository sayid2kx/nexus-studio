# Nexus

Nexus is a browser-based AI coding assistant. The web client is built with
Next.js and Bun; the Rust backend provides chat orchestration, Gemini
streaming, tool execution, permissions, plans, and session persistence.
There is no terminal UI or CLI binary.

## Quick start

Install the browser dependencies once:

```bash
cd webui && bun install
```

Set `GEMINI_API_KEY` in `.env` (and optionally `MONGODB_URI`), then run both
services from the repository root:

```bash
bun run dev
```

Open `http://localhost:3000`. The Rust server listens on
`http://127.0.0.1:7421` by default. `NEXUS_WEB_ADDR` changes the address;
authentication is deferred for now, so keep the server on localhost.

## Bun commands

| Command | Purpose |
|---|---|
| `bun run dev` | Start the Rust API and Next.js browser app together |
| `bun run dev:web` | Start only the browser app |
| `bun run dev:backend` | Start only the Rust API |
| `bun run build` | Release-build the Rust server and build the web app |
| `bun run check` | cargo check + type-check and web unit tests |
| `bun run test` | Run the Rust backend test suite |
| `bun run test:web` | Run the web UI unit tests (bun:test) |
| `bun run bench` | Run the release-profile hot-path benchmarks |
| `bun run lint` | Lint the web app |
| `bun run start:backend` | Start the optimized Rust server |
| `bun run start:web` | Start the production Next.js server |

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
