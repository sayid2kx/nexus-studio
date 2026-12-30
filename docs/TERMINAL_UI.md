# Nexus Terminal UI

`nexus-tui` is the interactive terminal client for Nexus Studio. It is a
first-class Rust product surface built with Ratatui and Crossterm in
`src/tui/`. It connects to the same Rust backend as the browser app, so both
interactive UIs can stay open together and show the same active session and
transcript.

The separate `nexus` binary is a non-interactive CLI for one-shot and piped
prompts. Use it for scripts. Typed with no arguments in a terminal, `nexus`
opens the interactive workspace by launching `nexus-tui` (found next to the
`nexus` binary, on PATH, or in `./target/{debug,release}`); piped with no
arguments it still reads the prompt from stdin.

## Start the terminal UI

```bash
cp .env.example .env   # set GEMINI_API_KEY
cargo run --bin nexus-server   # Terminal 1, unless the backend is already running
cargo run --bin nexus-tui      # Terminal 2
```

The TUI connects to `NEXUS_BACKEND_URL` (default `http://127.0.0.1:7421`). If
the backend is not running, it can start a built sibling `nexus-server`; if
that binary is absent, start the server as shown above. MongoDB is optional;
the workspace can fall back to in-memory sessions when it is unavailable.

## Run the terminal and web clients together

To start the services once and reach each client by keyword — web at
`http://localhost:3000`, terminal by typing `nexus` — run them detached:

```bash
bun run services          # backend + web UI in the background; terminal returns
nexus                     # any terminal: interactive TUI, same session as the web UI
bun run services:status
bun run services:stop     # stops what `services` started (a reused backend stays up)
```

Quitting the TUI or closing the browser leaves the services running. For
the `nexus` keyword to work from any directory, install all three binaries
once (`cargo install --path . --force`); from the workspace root, a
`./target/debug/nexus` build finds its sibling `nexus-tui` automatically.

The one-command path starts the backend, browser app, and terminal UI in one
command:

```bash
cd webui && bun install && cd ..
bun run studio
```

`bun run studio` prints the browser URL and attaches `nexus-tui` in the
foreground. Both clients use the same backend and workspace. Exiting the TUI
stops processes that `studio` started; an already-running backend is left
running.

To start them independently, run the web workspace and attach the TUI in a
second terminal:

```bash
# Terminal 1: backend + browser UI
bun run dev

# Terminal 2: interactive terminal UI
cargo run --bin nexus-tui
```

When both clients use the same backend URL, session changes and streamed turns
are visible in both. The backend allows one generation at a time, so the
clients cannot run overlapping turns.

## Terminal layout

- **Home**: quick-start prompts arranged as a two-column grid.
- **Header**: Ask, Plan, and Build mode indicators, workspace and Git branch
  context, run/approval status, and the command-palette hint.
- **Conversation**: streamed transcript, tools, and composer.
- **Build Workbench**: Diff, Tests, Plan, and Files views beside the
  conversation, with available details derived from current tool results and
  task state.
- **Approval strip**: pending tool requests appear inline at the bottom with
  the command, target, risk, choices, and key hints; the prompt is locked until
  the request is resolved.
- **Theme**: dark charcoal surfaces with warm orange brand and focus colors,
  cream foreground text, and a dark 256-color fallback.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Alt+A` | Switch to Ask mode |
| `Alt+P` | Switch to Plan mode |
| `Alt+B` | Switch to Build mode |
| `Alt+1`–`Alt+4` | Open Diff, Tests, Plan, or Files in the Workbench |
| `Alt+←` / `Alt+→` | Move between Workbench tabs |

## One-shot CLI

The headless `nexus` binary supports prompts from arguments or stdin and
streams the answer to stdout:

```bash
cargo run --bin nexus -- -p "explain this repository"
echo "summarize README.md" | cargo run --bin nexus -- -p -
cargo run --bin nexus -- --mode architect "review the auth flow"
```

It also uses `NEXUS_BACKEND_URL`, so a prompt can be sent through the same
backend used by the open browser and terminal clients.

## Related documentation

- [Architecture](ARCHITECTURE.md) — shared engine and client topology.
- [Features](FEATURES.md) — commands and capabilities across clients.
- [Web UI](WEB_UI.md) — browser-specific layout and behavior.
