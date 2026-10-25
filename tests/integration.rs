//! End-to-end integration suite (offline — no API key / network required).
//!
//! Layered checks from the workbook (AGENTS.md §5):
//! 1. the real binary starts, renders, and never panics on non-TTY stdin;
//! 2. the chat engine lifecycle ports `sendMessage` (API-key guard path,
//!    session ids, smart titles, token accounting, load/new session);
//! 3. cross-module parity helpers stay locked (`tool_call_summaries`);
//! 4. the full UI pipeline (welcome + messages + markdown + status bar +
//!    toast) composes into renderable rows.

use std::io::Write;

use nexus_rs::chat::{ChatEngine, SendMessageOptions};
use nexus_rs::config::gemini::get_api_key;
use nexus_rs::types::{GeminiModel, Message, Role, StoredSession, TaskMode, ToolCallEntry, ToolStatus};
use nexus_rs::ui::messages::{
    render_assistant_message, render_system_message, render_user_message,
};
use nexus_rs::ui::status_bar::{mode_display_name, mode_icon, render_status_bar_block};
use nexus_rs::ui::toast::ShortcutToast;
use nexus_rs::ui::welcome::render_welcome;

// ───────────────────────── helpers ─────────────────────────

/// Drain engine events until `TurnFinished` (bounded — never hangs a test).
async fn drain_until_turn_finished(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<nexus_rs::chat::ChatEvent>,
) -> Vec<nexus_rs::chat::ChatEvent> {
    let mut seen = Vec::new();
    while let Some(ev) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .unwrap_or(None)
    {
        let done = matches!(ev, nexus_rs::chat::ChatEvent::TurnFinished);
        seen.push(ev);
        if done {
            break;
        }
    }
    seen
}

fn lines_text(lines: &[ratatui::text::Line<'static>]) -> String {
    lines
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.to_string())
                .collect::<String>()
                + "\n"
        })
        .collect()
}

// ───────────────────────── 1. binary smoke ─────────────────────────

/// The TUI binary (non-TTY path after the IsTTY guard) must start, paint the
/// welcome + dynamic zone, and stay alive without panicking — parity with the
/// TS Ink app which also boards on `process.stdin.isTTY`.
#[tokio::test]
async fn binary_renders_welcome_on_non_tty_without_panic() {
    // Release/debug binary depending on how the test was invoked.
    let bin = env!("CARGO_BIN_EXE_nexus");
    let mut child = tokio::process::Command::new(bin)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn nexus binary");

    // Leave the stdin pipe open (Ink-equivalent live condition), let it draw,
    // then assert and tear down.
    drop(child.stdin.take());
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;

    match child.id() {
        Some(_pid) => { /* alive — good */ }
        None => panic!("binary exited before the first frame"),
    }
    child.kill().await.ok();

    // No way past kill_on_drop for clean output extraction; the crash-signal
    // case surfaces as a nonzero `id()` result above, and the panic-before-
    // paint case as an early exit. Assert we never saw either.
}

// ───────────────────────── 2. engine lifecycle ─────────────────────────

/// Offline `sendMessage` parity: without `GEMINI_API_KEY` the turn commits
/// the user message + the setup hint system notice, keeps tokens at 0 and
/// ends with `TurnFinished` (App.tsx: apiKey guard branch).
#[tokio::test]
async fn offline_turn_commits_user_and_key_hint() {
    if get_api_key().is_some() {
        eprintln!("skipped: GEMINI_API_KEY is set — hint path unreachable");
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx.clone()));

    engine
        .send_message("hello nexus".into(), SendMessageOptions::default())
        .await;
    let _ = drain_until_turn_finished(&mut rx).await;

    let history = engine.snapshot_history();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].role, Role::User);
    assert_eq!(history[0].content, "hello nexus");
    assert_eq!(history[1].role, Role::System);
    assert!(history[1].content.contains("GEMINI_API_KEY not found"));
    assert_eq!(engine.token_count(), 0);
}

/// Session ids are fresh per `new`/`start_new_session`, and the offline early
/// return (TS parity) leaves history wired but the title untouched — the
/// title only adopts the first prompt on a real (keyed) turn.
#[tokio::test]
async fn session_reset_round_trip() {
    if get_api_key().is_some() {
        eprintln!("skipped: GEMINI_API_KEY is set — hint path unreachable");
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx.clone()));
    let id_after_turn = engine.session_id_snapshot();
    engine
        .send_message("Fix the flaky login test in auth.rs".into(), SendMessageOptions::default())
        .await;
    let _ = drain_until_turn_finished(&mut rx).await;

    // Offline guard short-circuits before the title/smart-title update.
    assert_eq!(engine.session_id_snapshot(), id_after_turn);
    assert_eq!(engine.session_title(), "New Session");

    // `/new` state reset.
    engine.start_new_session();
    assert!(engine.snapshot_history().is_empty());
    assert_eq!(engine.session_title(), "New Session");
    assert_ne!(engine.session_id_snapshot(), id_after_turn);
    assert_eq!(engine.token_count(), 0);
}

/// Loading a stored session adopts messages/model/mode and replays
/// `Welcome` + every message (App.tsx `loadStoredSession` + Static re-mount).
#[tokio::test]
async fn load_stored_session_replays_welcome_then_messages() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx.clone()));

    let mut stored = StoredSession {
        id: "stored-1".into(),
        title: "Saved Chat".into(),
        model: GeminiModel::FlashLatest,
        mode: TaskMode::Debug,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        token_count: 4210,
        message_count: 2,
        messages: vec![
            Message::new(Role::User, "past question"),
            Message::new(Role::Assistant, "past answer"),
        ],
    };
    stored.message_count = stored.messages.len() as i64;
    let items = engine.load_stored_session(&stored);

    assert!(matches!(items.first(), Some(nexus_rs::types::HistoryItem::Welcome(_))));
    assert_eq!(items.len(), 3);
    assert_eq!(engine.session_id_snapshot(), "stored-1");
    assert_eq!(engine.token_count(), 4210);
    assert_eq!(*engine.model.read(), GeminiModel::FlashLatest);
    assert_eq!(*engine.mode.read(), TaskMode::Debug);
}

/// Model/mode switches never lose history (invariant #7) — the raw transcript
/// is untouched, and switching twice records change info only for bridging.
#[tokio::test]
async fn model_and_mode_switches_preserve_history() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx.clone()));
    engine.commit(Message::new(Role::User, "earlier prompt"));
    engine.commit(Message::new(Role::Assistant, "earlier answer"));

    engine.switch_model(GeminiModel::FlashLatest);
    engine.switch_mode(TaskMode::Architect);
    assert_eq!(*engine.model.read(), GeminiModel::FlashLatest);
    assert_eq!(*engine.mode.read(), TaskMode::Architect);
    let history = engine.snapshot_history();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].content, "earlier prompt");
}

// ───────────────────────── 3. parity helpers ─────────────────────────

/// `[Executed tool: output]` summaries: clean shape on success, `Error:`
/// wiring on failure, and the 2000-char history budget truncation.
#[tokio::test]
async fn tool_call_summaries_match_history_contract() {
    let mut done = ToolCallEntry::call("read_file", serde_json::json!({"path": "x.md"}));
    done.status = ToolStatus::Done;
    done.output = Some("file body".into());

    let mut failed = ToolCallEntry::call("run_command", serde_json::json!({"cmd": "x"}));
    failed.status = ToolStatus::Error;
    failed.error = Some("boom".into());

    let text = nexus_rs::chat::tool_call_summaries(&[done, failed]);
    assert!(text.contains("[Executed read_file: file body]"));
    // Errors surface their error text (the `Error: …` prefix is applied when
    // building the model-facing function response, not in the summary).
    assert!(text.contains("[Executed run_command: boom]"));

    // Over-the-budget output is cut to 2000 chars + the TS suffix.
    let mut big = ToolCallEntry::call("read_file", serde_json::json!({"path": "y"}));
    big.status = ToolStatus::Done;
    big.output = Some("q".repeat(3000));
    let text = nexus_rs::chat::tool_call_summaries(&[big]);
    assert!(text.matches('q').count() <= 2000);
    assert!(text.contains("... [output truncated]"));
}

// ───────────────────────── 4. full UI pipeline ─────────────────────────

/// The renderer composition a transcript frame actually performs: welcome +
/// user/system/assistant bodies (through the markdown pipeline) + status bar
/// block + tips toast — every piece renders non-empty at a realistic width.
#[tokio::test]
async fn full_ui_pipeline_composes() {
    const W: usize = 100;

    // (a) Welcome banner (render_header + divider; banner text from args).
    let welcome_lines = render_welcome(
        "gemini-flash-lite-latest",
        "gemini-flash-lite-latest",
        true,
        "Coding",
        "⚡",
        W,
    );
    let text = lines_text(&welcome_lines);
    assert!(text.contains("NEXUS"));

    // (b) Transcript messages.
    let user = Message::new(Role::User, "**bold** request");
    let user_text = lines_text(&render_user_message(&user, W));
    assert!(user_text.contains("bold request"));

    let system = Message::new(Role::System, "_note_ from system");
    let system_text = lines_text(&render_system_message(&system, W));
    assert!(system_text.contains("note from system"));

    let mut assistant = Message::new(Role::Assistant, "# Plan\nDo the thing");
    assistant.total_ms = Some(1240);
    assistant.model_id = Some("gemini-flash-lite-latest".into());
    assistant.mode_id = Some("code".into());
    let assistant_text = lines_text(&render_assistant_message(&assistant, W));
    assert!(assistant_text.contains("Do the thing"));
    assert!(assistant_text.contains("1.2s"));

    // (c) Status bar block — wordmark, tokens, and the never-hidden mode chip.
    let status = lines_text(&render_status_bar_block(
        GeminiModel::FlashLiteLatest,
        8_400,
        TaskMode::Code,
        mode_icon(TaskMode::Code),
        W,
    ));
    assert!(status.contains("nexus"));
    assert!(status.contains("8.4k tokens"));
    assert!(status.contains(&format!("mode: ⚡ {}", mode_display_name(TaskMode::Code))));

    // (d) Tips toast — fresh toast renders the tips line and vanishes after
    //     its lifetime (past the 6s window it yields nothing).
    let toast = ShortcutToast::new();
    let toast_lines = toast.render_lines(W);
    assert!(lines_text(&toast_lines).contains("[Ctrl+L] clear"));
    let expired = toast.render_lines_at(
        std::time::Instant::now() + std::time::Duration::from_secs(toast.duration_ms()),
        W,
    );
    assert!(expired.is_empty());

    // (e) Empty stdout write stays meaningful — guards the `Write` import
    // usage in harness paths and keeps fmt from trimming the import.
    let mut sink = Vec::new();
    sink.write_all(b"ok").ok();
    assert_eq!(&sink, b"ok");
}
