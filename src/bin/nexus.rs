//! `nexus` — CLI client for the Nexus Studio workspace.
//!
//! Talks to the running `nexus-server`, so the terminal and the browser share
//! one session and can be used at the same time by one person.
//!
//! ```bash
//! nexus -p "explain this repo"
//! echo "summarize README.md" | nexus -p -
//! ```

use nexus_rs::cli::{CliAction, HELP_TEXT, parse_cli, run_eval, run_prompt};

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
        CliAction::Eval(opts) => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            let code = runtime.block_on(run_eval(opts))?;
            std::process::exit(code);
        }
    }
}
