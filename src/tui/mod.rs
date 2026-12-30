//! Interactive terminal UI (`nexus-tui`) — a thin, pure-reducer client
//! of the running sidecar, sharing the web UI's session.
//!
//! Layout: `app` (pure state/reducer) · `net` (auth + SSE/REST) ·
//! `theme` (night-thread tokens) · `ui` (screens). The event loop lives in
//! `src/bin/nexus-tui.rs` and is the only place I/O happens.

pub mod app;
pub mod net;
pub mod theme;
pub mod ui;
