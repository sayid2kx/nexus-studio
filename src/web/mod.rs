//! Browser adapter — REST and SSE access to the Rust chat engine.
//!
//! Layout:
//! - `conv` — engine [`crate::chat::ChatEvent`] → JSON envelopes (the wire).
//! - `state` — server state (engine + event bus + turn latch), snapshot &
//!   welcome builders, the event pump.
//! - `routes` — REST mutations + the one SSE stream (`/api/events`).
//!
//! The engine is wrapped, never modified: browser permission/question flows
//! ride the engine's parked-resolver design (`resolve_permission` /
//! `resolve_question`), and the turn latch expresses concurrent submissions
//! as a 409.

pub mod conv;
pub mod handlers_auth;
pub mod handlers_pqc;
pub mod handlers_process;
pub mod handlers_sessions;
pub mod handlers_settings;
pub mod handlers_plan;
pub mod handlers_sse;
pub mod handlers_turn;
pub mod handlers_workspace;
pub mod rate_limit;
pub mod routes;
pub mod slash;
pub mod state;

pub use routes::router;
pub use state::{AppState, DEFAULT_ADDR, spawn_pump};

pub mod prelude {
    pub use super::conv::{event_to_json, goal_to_json, parse_decision};
}
