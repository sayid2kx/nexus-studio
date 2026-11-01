//! Web adapter — the browser client for the same engine the TUI drove.
//!
//! Layout:
//! - `conv` — engine [`crate::chat::ChatEvent`] → JSON envelopes (the wire).
//! - `state` — server state (engine + event bus + turn latch), snapshot &
//!   welcome builders, the event pump.
//! - `routes` — REST mutations + the one SSE stream (`/api/events`).
//!
//! The engine is wrapped, never modified: permission/question modals ride
//! the engine's own parked-resolver design (`resolve_permission` /
//! `resolve_question`), sessions share the TUI's MongoDB store, and the
//! turn latch expresses "input disabled" as a 409.

pub mod conv;
pub mod routes;
pub mod slash;
pub mod state;

pub use routes::router;
pub use state::{spawn_pump, AppState, DEFAULT_ADDR};

pub mod prelude {
    pub use super::conv::{event_to_json, goal_to_json, parse_decision};
}
