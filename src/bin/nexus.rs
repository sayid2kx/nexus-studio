//! `nexus` — CLI client for the Nexus Studio workspace.
//!
//! Talks to the running `nexus-server`, so the terminal and the browser share
//! one session and can be used at the same time by one person. Bare `nexus`
//! in a terminal opens the interactive `nexus-tui`; with a prompt it is the
//! one-shot/piped CLI.
//!
//! ```bash
//! nexus                        # interactive TUI (same session as the web UI)
//! nexus -p "explain this repo"
//! echo "summarize README.md" | nexus -p -
//! ```

use nexus_rs::cli::{CliAction, HELP_TEXT, find_tui_executable, parse_cli, run_eval, run_prompt};

fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    nexus_rs::logging::init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdin_is_tty = std::io::IsTerminal::is_terminal(&std::io::stdin());
    match parse_cli(&args, stdin_is_tty) {
        CliAction::Help => {
            print!("{HELP_TEXT}");
            Ok(())
        }
        CliAction::Version => {
            println!("nexus {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliAction::Prompt(opts) => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            let code = runtime.block_on(run_prompt(opts))?;
            std::process::exit(code);
        }
        CliAction::Tui => launch_tui(),
        CliAction::Eval(opts) => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            let code = runtime.block_on(run_eval(opts))?;
            std::process::exit(code);
        }
    }
}

/// Bare `nexus` on a terminal: replace this process with `nexus-tui` when
/// one can be found, so signals and exit codes are the TUI's own. Without
/// one, fall back to the pre-TUI behavior (help) plus build instructions.
fn launch_tui() -> anyhow::Result<()> {
    let Some(tui) = find_tui_executable() else {
        eprintln!(
            "nexus: no `nexus-tui` found next to `nexus`, on PATH, or in \
             ./target/{{debug,release}}.\n\
             Build it with `cargo build --bin nexus-tui`, or install all \
             three binaries so bare `nexus` works from any terminal:\n\
             \n  cargo install --path . --force\n"
        );
        print!("{HELP_TEXT}");
        return Ok(());
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let err = std::process::Command::new(&tui).exec();
        anyhow::bail!("launching {}: {err}", tui.display());
    }
    #[cfg(not(unix))]
    {
        let status = std::process::Command::new(&tui).status()?;
        std::process::exit(status.code().unwrap_or(1));
    }
}
