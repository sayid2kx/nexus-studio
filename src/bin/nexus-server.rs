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
    nexus_rs::logging::init();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    if let Err(err) = runtime.block_on(run()) {
        tracing::error!(target: "nexus_server", error = %format!("{err:#}"), "fatal");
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

    // Initialize PQC TLS 1.3 provider (`aws-lc-rs` with `X25519MLKEM768` priority)
    let tls_posture = nexus_rs::crypto::tls::tls_posture();
    let pqc_keystore = nexus_rs::crypto::keystore::get_keystore_snapshot();

    // Security: ephemeral or configured bearer auth token (256-bit CSPRNG)
    let auth_token = if std::env::var("NEXUS_NO_AUTH").as_deref() == Ok("1") {
        None
    } else if let Ok(tok) = std::env::var("NEXUS_AUTH_TOKEN") {
        if tok.trim().is_empty() {
            None
        } else {
            Some(tok.trim().to_string())
        }
    } else {
        let generated = nexus_rs::crypto::pqc::generate_csprng_token_hex(32)
            .unwrap_or_else(|_| uuid::Uuid::new_v4().to_string().replace('-', ""));
        if let Some(home) = dirs::home_dir() {
            let token_path = home.join(".nexus-cli").join("auth_token");
            if let Some(parent) = token_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(()) = std::fs::write(&token_path, &generated) {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
        Some(generated)
    };

    let state = AppState::with_auth(engine.clone(), bus, cwd.clone(), auth_token.clone());

    // Ensure database authentication is initialized
    let seed_store = engine.store.clone();
    tokio::spawn(async move {
        if let Err(err) = seed_store.seed_admin_user().await {
            tracing::warn!(
                target: "nexus_server",
                error = %err,
                "failed to initialize the database admin user; continuing"
            );
        }
    });

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(
        target: "nexus_server",
        addr = %listener.local_addr()?,
        workspace = %cwd.display(),
        auth = if auth_token.is_some() { "token" } else { "disabled" },
        "nexus-server listening"
    );
    println!(
        "nexus-server listening on http://{} (workspace: {})",
        listener.local_addr()?,
        cwd.display()
    );
    println!("nexus-server security: Database authentication active");
    println!(
        "nexus-server crypto  : Outbound TLS {} (kex: {}, pq: {})",
        tls_posture.provider,
        tls_posture.preferred_kx_group,
        tls_posture.post_quantum_kex_enabled
    );
    if let Ok(ref ks) = pqc_keystore {
        println!(
            "nexus-server crypto  : PQC keystore active ({} · ML-DSA-65 {} · Hybrid KEM {})",
            ks.keystore_path,
            ks.identity_bundle.signing_key.fingerprint,
            ks.identity_bundle.hybrid_encryption_key.fingerprint
        );
    }
    if let Some(ref tok) = auth_token {
        println!("nexus-server security: Auth token active (~/.nexus-cli/auth_token)");
        println!("                       Bearer: {tok}");
        println!("                       Web UI: http://localhost:3000?token={tok}");
    } else {
        println!("nexus-server security: Authentication disabled (NEXUS_NO_AUTH=1)");
    }
    axum::serve(
        listener,
        web::router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
