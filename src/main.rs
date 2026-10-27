//! `nexus` binary entry point (port of `src/cli.tsx` + SOTA CLI surface).
//!
//! Routes the command line:
//! - no args → interactive TUI (`app::run_app`)
//! - `-p/--prompt [text|-]` → headless single turn (`headless::run_headless`)
//! - `--help` / `--version` → self-explanatory

use nexus_rs::headless::{parse_cli, CliAction};

fn main() -> anyhow::Result<()> {
    // Load .env from the working directory (release & dev parity with Bun).
    let _ = dotenvy::dotenv();

    match parse_cli(&std::env::args().skip(1).collect::<Vec<_>>()) {
        CliAction::Help => {
            print!("{}", nexus_rs::headless::HELP_TEXT);
            Ok(())
        }
        CliAction::Version => {
            println!("nexus {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliAction::Headless(inline) => {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            rt.block_on(run_headless(inline))
        }
        CliAction::Interactive => {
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
    }
}

/// Headless run: prompt from the inline value or all of stdin.
async fn run_headless(inline: Option<String>) -> anyhow::Result<()> {
    use std::io::Read;
    use std::sync::Arc;

    let prompt = match inline {
        Some(text) if !text.trim().is_empty() => text,
        _ => {
            // Read the full prompt from stdin (piped/redirected).
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            buf.trim().to_string()
        }
    };
    if prompt.is_empty() {
        eprintln!("nexus: no prompt given (use `-p \"text\"` or pipe stdin)");
        std::process::exit(2);
    }

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = Arc::new(nexus_rs::chat::ChatEngine::new(tx));
    let code = nexus_rs::headless::run_headless(engine, rx, prompt).await?;
    std::process::exit(code);
}
