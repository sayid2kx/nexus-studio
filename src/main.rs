//! `nexus` binary entry point (port of `src/cli.tsx`).

fn main() -> anyhow::Result<()> {
    // Load .env from the working directory (release & dev parity with Bun).
    let _ = dotenvy::dotenv();

    // rust-lld/opt: keep panics readable in a terminal app.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        use std::path::PathBuf;
        use std::sync::Arc;

        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let engine = Arc::new(nexus_rs::chat::ChatEngine::new(tx));
        nexus_rs::app::run_app(engine, cwd, rx).await
    })
}
