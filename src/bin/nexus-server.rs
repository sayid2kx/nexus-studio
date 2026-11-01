//! `nexus-server` — the web entry point: boots the engine, wires the event
//! pump, serves REST + SSE on `NEXUS_WEB_ADDR` (default `127.0.0.1:7421`).
//!
//! ```bash
//! cargo run --bin nexus-server
//! NEXUS_WEB_TOKEN=opensesame NEXUS_WEB_ADDR=0.0.0.0:7421 nexus-server
//! ```

use nexus_rs::chat::ChatEngine;
use nexus_rs::web::state::BUS_CAPACITY;
use nexus_rs::web::{self, AppState};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};

fn main() {
    // `.env` parity with the CLI entry (GEMINI_API_KEY / MONGODB_URI).
    let _ = dotenvy::dotenv();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    if let Err(err) = runtime.block_on(run()) {
        eprintln!("nexus-server: {err:#}");
        std::process::exit(1);
    }
}

async fn run() -> anyhow::Result<()> {
    let addr = std::env::var("NEXUS_WEB_ADDR").unwrap_or_else(|_| web::DEFAULT_ADDR.to_string());
    let token = std::env::var("NEXUS_WEB_TOKEN").ok().filter(|t| !t.is_empty());
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let (tx, rx) = mpsc::unbounded_channel();
    let engine = Arc::new(ChatEngine::new(tx));
    let (bus, _) = broadcast::channel::<String>(BUS_CAPACITY);
    web::spawn_pump(rx, bus.clone(), engine.clone());

    let state = AppState::new(engine, bus, cwd.clone(), token);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    let socket = listener.local_addr()?;

    println!("◆ nexus web — serving on http://{socket}");
    println!("  workspace  {}", nexus_rs::app::abbreviate_home(&cwd));
    println!(
        "  auth       {}",
        match std::env::var("NEXUS_WEB_TOKEN").ok().filter(|t| !t.is_empty()) {
            Some(_) => "bearer token required (NEXUS_WEB_TOKEN)",
            None => "open (localhost bind — set NEXUS_WEB_TOKEN to protect)",
        }
    );
    println!("  api        GET /api/state · GET /api/events (SSE) · GET /api/sessions");
    println!("             POST /api/message · /api/cancel · /api/permission · /api/question");
    println!("             POST /api/plan · /api/model · /api/mode · /api/title");
    println!("             POST /api/session/new|load|rename · DELETE /api/session/{{id}}");

    axum::serve(listener, web::router(state)).await?;
    Ok(())
}
