//! Nexus CLI (Rust port) — library root.
//!
//! Module layout mirrors `nexus-cli/src`:
//! `config` (models, modes, commands) · `gemini` (REST client, history) ·
//! `services` (sessions, permissions, git review, goal engine) ·
//! `tools` (definitions, executor) · `utils` (markdown, syntax, attachments …) ·
//! `ui` (ratatui transcript + dynamic zone renderers).

pub mod app;
pub mod chat;
pub mod config;
pub mod gemini;
pub mod headless;
pub mod services;
pub mod tools;
pub mod types;
pub mod ui;
pub mod utils;
pub mod web;
