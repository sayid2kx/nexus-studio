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
    let requested = std::env::var("NEXUS_WEB_ADDR").unwrap_or_else(|_| web::DEFAULT_ADDR.to_string());
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let resolved: Vec<std::net::SocketAddr> = tokio::net::lookup_host(&requested)
        .await
        .map_err(|err| anyhow::anyhow!("NEXUS_WEB_ADDR={requested}: {err}"))?
        .collect();
    let Some(&bind) = resolved.first() else {
        anyhow::bail!("NEXUS_WEB_ADDR={requested} resolved to no addresses");
    };
    // The API is unauthenticated by design: it reads/writes files, runs
    // commands and spends the user's Gemini key with the server process's
    // privileges. Loopback is the only safe default.
    if !resolved.iter().all(|addr| addr.ip().is_loopback())
        && std::env::var("NEXUS_ALLOW_REMOTE").as_deref() != Ok("1")
    {
        anyhow::bail!(
            "refusing to bind {bind}: nexus-server has no authentication and can execute \
             tools with your privileges. Keep it on loopback, or set NEXUS_ALLOW_REMOTE=1 \
             deliberately (only behind a trusted proxy)."
        );
    }

    let (tx, queue) = bounded_chat_event_channel(CHAT_EVENT_CAPACITY);
    let engine = Arc::new(ChatEngine::new(tx));
    let (bus, _) = broadcast::channel::<Arc<str>>(BUS_CAPACITY);
    web::spawn_pump(queue, bus.clone());

    let state = AppState::new(engine, bus, cwd.clone());

    let listener = tokio::net::TcpListener::bind(bind).await?;
    println!(
        "nexus-server listening on http://{} (workspace: {})",
        listener.local_addr()?,
        cwd.display()
    );
    axum::serve(listener, web::router(state)).await?;
    Ok(())
}
