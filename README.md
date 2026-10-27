# ◆ nexus-rs

> The Rust port of **Nexus CLI** — autonomous AI task harness & coding assistant
> CLI with a flicker-free, scrollback-safe terminal UI.
> Built with **Rust** (edition 2024) · **tokio** · **ratatui** · **crossterm** · **Google Gemini**.
> The TypeScript original lives in [`../nexus-cli`](../nexus-cli) and remains the
> behavioral source of truth (see [`AGENTS.md`](AGENTS.md)).

---

## Quickstart

```bash
# 1. Enter the project
cd ~/Documents/nexus-rs

# 2. Add your Gemini API key (same .env contract as the TS original)
# (Get a free key at https://aistudio.google.com/apikey)
echo 'GEMINI_API_KEY="your-api-key-here"' > .env

# 3. Build & launch
cargo build --release
./target/release/nexus
```

Dev loop: `cargo check` · `cargo test` · `cargo run`.

---

## Documentation

Docs live in [`docs/`](docs/) (modeled on the TS app's documents):

| Doc | Contents |
|---|---|
| [`ARCHITECTURE.md`](docs/ARCHITECTURE.md) | System & module map, data flow, turn lifecycle, SSE client, storage engine |
| [`DESIGN_PATTERNS.md`](docs/DESIGN_PATTERNS.md) | Rust idiomatic patterns: transcript zones, resilient store, cancel tokens, render discipline |
| [`FEATURES.md`](docs/FEATURES.md) | Features catalog: slash commands, tools, modes, shortcuts, permission gate |
| [`IMPROVEMENTS.md`](docs/IMPROVEMENTS.md) | Port changelog, performance contract, roadmap |

---

## Feature parity

The port is 1:1 with the TypeScript app — same texts, caps, truncations,
regex behaviors, error strings and ordering:

- 🎯 **Task harness modes**: `code` · `debug` · `creative` · `architect` · `general`
- 🛠️ **Tool calling**: `read_file`, `write_file`, `edit_file`, `list_directory`,
  `search_files`, `run_command`, `grep`, `glob` — read-only calls run
  concurrently, gated calls prompt through the in-terminal permission prompt
- 🔒 **Permission gate**: `permission.rs` service (Once / Always / No) bridging
  the executor ↔ UI prompt
- ♊ **Gemini REST streaming**: SSE consumed as raw lines with transient
  503/429 retry; latest-round token accounting
- 💬 **Markdown rendering**: headings, wrapped paragraphs, lists (✔/☐), tables
  with proportional scaling, blockquote alerts (NOTE / TIP / IMPORTANT /
  WARNING / CAUTION), bordered code blocks with syntax highlighting + gutters
- 📎 **`@file` attachments** with Tab autocomplete and workspace indexing
- 🔍 **Ctrl+O output inspector**, 📊 **token tracking**, 💬 **MongoDB session
  persistence** (resilient — the app keeps running when the DB is offline)
- 📝 **Turn lifecycle polish**: the answer streams chunk-by-chunk into the
  dynamic zone (the thinking spinner stops at the first token), `/`-command
  and `@`-file suggestions pop while typing, multi-round tool loops replay
  streamed `thoughtSignature`s verbatim (Gemini ≥3 rejects function-call
  parts without them), and frames paint atomically (`BufWriter` +
  DECSET 2026 synchronized output, every row width-clipped — no flicker,
  no frame stacking on chunk repaints or terminal resizes)
- ⏹ **Esc interrupts the model**: mid-stream or mid-tool-loop, Esc stops the
  in-flight turn — whatever streamed so far is committed as the assistant
  message (a `⏹ Response stopped.` notice if nothing arrived), a pending
  permission prompt resolves to *No*, and input re-enables immediately.
  `Esc` keeps its other meanings: abort a running goal first, dismiss the
  suggestion popup when idle

### UI architecture (Ink ↔ ratatui mapping)

| TS/Ink (nexus-cli) | Rust (nexus-rs) |
|---|---|
| Ink `<Static>` rendered-once transcript | completed rows printed once into terminal scrollback, dynamic zone re-painted below (relative chain + `Clear(FromCursorDown)`) |
| `useChat` hook state | `chat::ChatEngine` (turn lifecycle, tool loop, context bridge) |
| `App.tsx` slash-command ladder | `app.rs` slash ladder + pickers + inspector |
| Inline doc (`console`) | `ui::welcome` / `ui::messages` / `ui::status_bar` (the shortcut-tips toast is intentionally not wired into the frame) |

---

## Commands

| Command | Action |
|---|---|
| `/new` | Fresh chat session, reset screen |
| `/review [target]` | Review uncommitted changes / commits / branches |
| `/goal <objective>` | Autonomous multi-step goal engine (Esc aborts) |
| `/sessions` | Interactive MongoDB session picker |
| `/model` / `/mode` | Interactive selectors or direct switch with context preserved |
| `/clear`, `Ctrl+L` | Reset transcript & screen |
| `/help` | Full help message |
| `/exit`, `Ctrl+C` | Exit |

---

## Performance contract

The reason for the port is kept and enforced in review:
precompiled regexes (`once_cell::Lazy`), zero-allocation hot paths
(`String::with_capacity` + `push_str`), stream consumption without re-copies,
tool-output ring buffers with the TS caps, cached workspace index behind a
`RwLock`, pure renderers `(input, width, now) -> Vec<Line<'static>>` with
`unicode_width` grapheme measurement.

## Testing

- `cargo test` — 388 unit tests (every ported `*.test.ts` counterpart) + 7
  end-to-end integration tests (offline engine lifecycle, binary smoke test,
  full UI pipeline composition). MongoDB-live tests are `#[ignore]`d by
  default (they need a local MongoDB on `localhost:27017`).
