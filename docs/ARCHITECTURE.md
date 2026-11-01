# Nexus architecture

Nexus has two runtime pieces: a Next.js browser app managed with Bun and an
async Rust backend. The Rust crate contains no terminal renderer or CLI.

```mermaid
flowchart LR
  Browser[Next.js + Bun web UI] <-->|REST actions + SSE events| Web[src/web axum adapter]
  Web --> Engine[ChatEngine]
  Engine --> Gemini[Gemini REST + SSE client]
  Engine --> Tools[Tool executor + permission gates]
  Engine --> Services[Sessions, plans, goals, project context]
  Services <--> Mongo[(MongoDB, optional)]
  Tools <--> Workspace[Workspace files + Git]
```

## Rust backend

- `src/chat.rs` owns turn lifecycle, streaming, tool rounds, cancellation,
  plans, context management, and session state.
- `src/gemini/` handles Gemini requests, streaming responses, and history
  conversion.
- `src/tools/` defines and executes workspace tools with bounded output and
  permission gates.
- `src/services/` provides sessions, checkpoints, project context, goals, and
  reviews.
- `src/web/` exposes the engine over REST routes and one
  reconnectable server-sent event stream.
- `src/utils/` contains markdown, syntax, attachment, path, and text helpers.

The server entry point is `src/bin/nexus-server.rs`. It binds to
`127.0.0.1:7421` by default. Set `NEXUS_WEB_ADDR` to change the bind address.
Authentication is deferred; keep the server on localhost for now.

## Browser app

`webui/` contains the Next.js App Router application. It owns all presentation,
including streaming transcripts, tool-call details, permission and question
dialogs, generated code, Markdown tables, themes, session navigation, and
responsive layout. `docs/WEB_UI.md` documents the wire protocol and frontend.

From the repository root, `bun run dev` launches both services;
`bun run build` produces a release backend and production web build.
