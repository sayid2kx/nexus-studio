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
`NEXUS_WEB_TOKEN` enables bearer-token authentication.

## Bun commands

| Command | Purpose |
|---|---|
| `bun run dev` | Start the Rust API and Next.js browser app together |
| `bun run dev:web` | Start only the browser app |
| `bun run dev:backend` | Start only the Rust API |
| `bun run build` | Release-build the Rust server and build the web app |
| `bun run check` | Check Rust and type-check the web app |
| `bun run test` | Run the Rust backend test suite |
| `bun run lint` | Lint the web app |
| `bun run start:backend` | Start the optimized Rust server |
| `bun run start:web` | Start the production Next.js server |

The app supports streamed chat, Markdown and code rendering, tool execution
with permission prompts, structured questions, task plans, session history,
model/mode selection, and dark/light themes.

## Configuration

- `GEMINI_API_KEY` — required to generate model responses.
- `MONGODB_URI` — optional session storage; the engine remains usable if the
  database is offline.
- `NEXUS_WEB_ADDR` — server bind address (default `127.0.0.1:7421`).
- `NEXUS_WEB_TOKEN` — optional shared bearer token for API requests.
- `NEXT_PUBLIC_NEXUS_API` — optional API base URL for the browser app.

See [docs/WEB_UI.md](docs/WEB_UI.md) for the API protocol and web architecture.
