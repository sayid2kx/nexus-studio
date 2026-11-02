//! `nexus-server` — the web entry point: boots the engine, wires the event
//! pump, serves REST + SSE on `NEXUS_WEB_ADDR` (default `127.0.0.1:7421`).
//!
//! ```bash
//! cargo run --bin nexus-server
//! NEXUS_WEB_ADDR=127.0.0.1:7421 nexus-server
//! ```

use nexus_rs::chat::{CHAT_EVENT_CAPACITY, ChatEngine, bounded_chat_event_channel};
use nexus_rs::web::state::BUS_CAPACITY;
use nexus_rs::web::{self, AppState};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

fn main() {
    // Load local configuration before starting the backend.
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
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let (tx, rx, overflow) = bounded_chat_event_channel(CHAT_EVENT_CAPACITY);
    let engine = Arc::new(ChatEngine::new(tx));
    let (bus, _) = broadcast::channel::<String>(BUS_CAPACITY);
    web::spawn_pump(rx, overflow, bus.clone());

    let state = AppState::new(engine, bus, cwd.clone());

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, web::router(state)).await?;
    Ok(())
}
