//! `nexus-tui` — interactive terminal UI for the Nexus Studio workspace.
//!
//! Thin client of the running `nexus-server` (same session as the web
//! UI): a pure reducer in `nexus_rs::tui::app`, transport in
//! `nexus_rs::tui::net`, screens in `nexus_rs::tui::ui`. Render at most
//! once per 33 ms tick and only when state changed — the client-side
//! equivalent of the server's pump coalescing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use crossterm::event::{DisableMouseCapture, EnableMouseCapture, Event, EventStream};
use futures_util::StreamExt as _;
use nexus_rs::tui::app::{App, Effect, message_body};
use nexus_rs::tui::net::{self, Client, Frame};
use nexus_rs::tui::ui;
use tokio::sync::mpsc;

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    let (token, warning) = net::resolve_token().await;
    let client = Client::new(token)?;
    let _backend = client
        .ensure_backend()
        .await
        .context("starting the workspace backend")?;

    let mut app = App::new(
        nexus_rs::tui::theme::theme_for_env(),
        nexus_rs::tui::theme::glyphs_for_env(),
    );
    if let Some(warning) = warning {
        app.set_notice(warning);
    }
    // Commands for `/` suggestions + palette (fallback list on failure).
    match client.fetch_commands().await {
        Ok(cmds) if !cmds.is_empty() => app.set_commands(cmds),
        _ => app.set_commands(net::fallback_commands()),
    }

    // Chain the panic hook: restore the terminal first, then let the
    // previous hook report, so panics never leave a broken screen.
    let old_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::execute!(std::io::stdout(), DisableMouseCapture);
        ratatui::restore();
        old_hook(info);
    }));

    let mut term = ratatui::init();
    // Mouse-wheel transcript scrolling (`ratatui::init` does not
    // enable capture). Shift-drag still bypasses it in terminals
    // that support text selection that way.
    let _ = crossterm::execute!(std::io::stdout(), EnableMouseCapture);

    let seq = Arc::new(AtomicU64::new(0));
    let (env_tx, mut env_rx) = mpsc::channel::<Frame>(net::SSE_CHANNEL_CAPACITY);
    let (conn_tx, mut conn_rx) = mpsc::channel::<bool>(16);
    net::spawn_sse(client.clone(), seq.clone(), env_tx, conn_tx);

    let mut keys = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(33));

    let result: Result<()> = async {
        // Initial paint before the first tick.
        term.draw(|f| ui::draw(f, &app))?;
        app.take_dirty();
        loop {
            tokio::select! {
                Some(Ok(ev)) = keys.next() => {
                    match ev {
                        Event::Key(key) => {
                            let effects = app.on_key(key);
                            run_effects(&client, &seq, &mut app, effects).await;
                        }
                        Event::Mouse(m) => {
                            app.on_mouse(m);
                            if app.take_dirty() {
                                term.draw(|f| ui::draw(f, &app))?;
                            }
                        }
                        Event::Resize(..) => {
                            // Resize always repaints.
                            term.draw(|f| ui::draw(f, &app))?;
                        }
                        _ => {}
                    }
                }
                Some(frame) = env_rx.recv() => {
                    let effects = app.apply(&frame.env, frame.seq);
                    run_effects(&client, &seq, &mut app, effects).await;
                }
                Some(connected) = conn_rx.recv() => {
                    app.set_connected(connected);
                    if connected {
                        // Fresh stream: the next frame is a state
                        // snapshot; also drop any stale draft leftovers.
                    }
                }
                _ = tick.tick() => {
                    app.spin();
                    if app.take_dirty() {
                        term.draw(|f| ui::draw(f, &app))?;
                    }
                }
            }
            if app.quit {
                break;
            }
        }
        Ok(())
    }
    .await;

    let _ = crossterm::execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

async fn run_effects(client: &Client, seq: &Arc<AtomicU64>, app: &mut App, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::SendMessage {
                content,
                model,
                mode,
            } => {
                let body = message_body(&content, model.as_deref(), mode.as_deref());
                if let Err(err) = client.send_message(&body).await {
                    app.note_send_failed(format!("Send failed: {err}"));
                }
            }
            Effect::Cancel => {
                if let Err(err) = client.cancel().await {
                    app.set_notice(format!("Interrupt failed: {err}"));
                }
            }
            Effect::PermissionReply { id, decision } => {
                if let Err(err) = client.permission_reply(&id, decision).await {
                    app.set_notice(format!("Permission reply failed: {err}"));
                }
            }
            Effect::QuestionAnswer { id, answers } => {
                if let Err(err) = client.question_reply(&id, &answers).await {
                    app.set_notice(format!("Answer failed: {err}"));
                }
            }
            Effect::Resync => {
                let at_fetch = seq.load(Ordering::Relaxed);
                match client.fetch_state().await {
                    Ok(snapshot) => {
                        let fx = app.apply_snapshot(&snapshot, at_fetch);
                        Box::pin(run_effects(client, seq, app, fx)).await;
                    }
                    Err(err) => {
                        app.set_notice(format!("Resync failed: {err}"));
                    }
                }
            }
        }
    }
}
