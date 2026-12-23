//! Nexus Rust backend — library root.
//!
//! Module layout mirrors `nexus-cli/src`:
//! `config` (models, modes, commands) · `gemini` (REST client, history) ·
//! `services` (sessions, permissions, git review, goal engine) ·
//! `tools` (definitions, executor) · `utils` (markdown, syntax, attachments …) ·
//! `web` (REST + SSE browser interface).

pub mod chat;
pub mod cli;
pub mod config;
pub mod crypto;
pub mod eval;
pub mod gemini;
pub mod logging;
pub mod providers;
pub mod render;
pub mod services;
pub mod tools;
pub mod tui;
pub mod types;
pub mod utils;
pub mod web;
