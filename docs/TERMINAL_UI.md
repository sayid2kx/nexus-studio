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

## Rebuilding after code, feature, or UI changes

`cargo check` / `cargo test` verify code but do **not** update the binaries
you launch. There are three copies of each binary, and launchers pick
different ones:

| Copy | Used by |
|---|---|
| `target/debug/*` | `bun run studio` (rebuilds server + TUI itself), `cargo run --bin …` |
| `target/release/*` | `./target/release/nexus-tui` run manually; a fallback in `nexus`'s finder |
| `~/.cargo/bin/*` (PATH) | bare `nexus` / `nexus-tui` in any terminal — `nexus` finds the sibling `nexus-tui` **next to itself first**, then PATH, then `./target` |

For shared engine, backend, or headless CLI changes, refresh all installed
binaries together:

```bash
cargo build                      # target/debug/{nexus,nexus-server,nexus-tui}
cargo build --release            # target/release/{...}
cp target/release/nexus target/release/nexus-tui target/release/nexus-server ~/.cargo/bin/
```

For a TUI-only change, use the shorter incremental install command:

```bash
bun run install:tui
```

It rebuilds and installs only `nexus-tui`; the `nexus` launcher already
prefers that sibling binary. For CLI or backend changes, use
`bun run install:cli` to rebuild and install all three release binaries.
Both commands reuse Cargo's release target cache and copy the built artifacts
directly instead of invoking `cargo install`.

(Copy the release artifacts: `cargo install --path .` recompiles every
dependency from scratch in a temp dir (~6 min) instead of reusing
`target/release/`; the copy is instant and equivalent. All three binaries
must sit side by side — `nexus` execs its sibling `nexus-tui`, which
spawns its sibling `nexus-server`.)

Then restart anything already running — a reused backend is **not** rebuilt
or restarted by `bun run studio` (it attaches as-is), so backend changes
only apply after a restart:

```bash
bun run services:stop   # if services are up; or quit the old TUI / kill the old server
bun run studio          # or: cargo run --bin nexus-server + cargo run --bin nexus-tui
```

Web UI changes (`webui/`): `cd webui && bun run build` for the production
build (the dev server hot-reloads instead).

Verify you are launching the new binary, not a stale copy:

```bash
ls -la ~/.cargo/bin/nexus-tui target/debug/nexus-tui target/release/nexus-tui
which nexus nexus-tui
strings ~/.cargo/bin/nexus-tui | grep -c "What are we building today?"   # > 0 = new UI
```

If the terminal still shows the old UI, whichever binary launched predates
the source — compare timestamps above and reinstall.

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
the `nexus` keyword to work from any directory, install all three Rust
binaries once (`cargo build --release` + copy `target/release/{nexus,nexus-tui,nexus-server}`
to `~/.cargo/bin/`, as above — no web UI install involved); from the
workspace root, a `./target/debug/nexus` build finds its sibling
`nexus-tui` automatically.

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

The UI is a single thread (no header/sidebar chrome) in the night-thread
design: deep blue-slate surfaces, periwinkle-blue accents, mint for done,
amber for attention, soft red for failures.

- **Home**: `◆ nexus` wordmark, the workspace/branch/model context line, the
  composer, ask/plan/build pills (`Tab` cycles modes), and the
  `/resume` · `/init` · `/help` quick commands.
- **Thread**: every entry is a node on a vertical rail — `○` user turns,
  `◆` replies and finished tools, `◐` running tools (amber), `✗` failures.
  Tool rows are `verb target note duration` with diff panels (line numbers,
  `+` mint / `-` red) under edits and a two-line output preview under
  commands (`ctrl+o` expands). Finished turns close with a `≡ Changes`
  table (file · +a −d · status). Long threads scroll (`PgUp`/`PgDn`, mouse
  wheel; `Ctrl+End` returns to the tail) — scrolling up mid-stream holds
  your place instead of following the new text.
- **Composer**: one rounded panel (`›` prompt); while a turn runs it reads
  "Type to steer while nexus works" and accepts steering text, `esc` stops.
- **Approval node**: pending tool requests render inline in the thread
  (`▲`, amber rail) with the exact command, its reason, a risk label, and
  `y`/`a`/`e`/`n` choices. The prompt opens on **No** and ignores keys for
  500 ms (type-ahead guard); `↑`/`↓` move, `enter` confirms, `esc` denies.
  `e` denies the original and preloads the composer with the command text
  for editing (the permission protocol carries decisions only).
- **Questions**: `ask_user` batches render as a `?` node in the thread; the
  composer becomes the answer field (`enter` answers, `esc` skips).
- **Footer**: one muted line of contextual hints — mode + context % while
  running, `done in Xs · N files read, M edited` after a turn, key hints
  while a prompt is open.
- **Theme**: truecolor night palette with a 256-color fallback; `NO_COLOR`
  forces the monochrome theme.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Tab` / `Shift+Tab` | Cycle mode (ask → plan → build → …) |
| `Alt+A` / `Alt+P` / `Alt+B` | Ask / Plan / Build mode |
| `Ctrl+O` | Expand / collapse tool output previews |
| `Ctrl+K` | Command palette |
| `PgUp` / `PgDn`, mouse wheel, `Shift+↑`/`Shift+↓`, `↑`/`↓` (empty composer) | Scroll the thread back through long answers (works while streaming; the view stays put as new text arrives) |
| `Ctrl+Home` / `Ctrl+End` | Jump to the top / back to the latest line |
| `Esc` | Stop the turn (or deny / skip / close the open prompt) |
| `Ctrl+C` | Quit |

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
