//! Backend integration suite (offline — no API key / network required).

use nexus_rs::chat::{ChatEngine, SendMessageOptions};
use nexus_rs::config::gemini::get_api_key;
use nexus_rs::types::{
    GeminiModel, Message, Role, StoredSession, TaskMode, ToolCallEntry, ToolStatus,
};

async fn drain_until_turn_finished(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<nexus_rs::chat::ChatEvent>,
) -> Vec<nexus_rs::chat::ChatEvent> {
    let mut seen = Vec::new();
    while let Some(event) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .unwrap_or(None)
    {
        let done = matches!(event, nexus_rs::chat::ChatEvent::TurnFinished);
        seen.push(event);
        if done {
            break;
        }
    }
    seen
}

#[tokio::test]
async fn offline_turn_commits_user_and_key_hint() {
    if get_api_key().is_some() {
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx));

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

#[tokio::test]
async fn session_reset_round_trip() {
    if get_api_key().is_some() {
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx));
    let original_id = engine.session_id_snapshot();
    engine
        .send_message(
            "Fix the flaky login test in auth.rs".into(),
            SendMessageOptions::default(),
        )
        .await;
    let _ = drain_until_turn_finished(&mut rx).await;
    assert_eq!(engine.session_id_snapshot(), original_id);
    assert_eq!(engine.session_title(), "New Session");

    engine.start_new_session();
    assert!(engine.snapshot_history().is_empty());
    assert_eq!(engine.session_title(), "New Session");
    assert_ne!(engine.session_id_snapshot(), original_id);
    assert_eq!(engine.token_count(), 0);
}

#[tokio::test]
async fn load_stored_session_restores_backend_state() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx));
    let stored = StoredSession {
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
    let items = engine.load_stored_session(&stored);
    assert!(matches!(
        items.first(),
        Some(nexus_rs::types::HistoryItem::Welcome(_))
    ));
    assert_eq!(items.len(), 3);
    assert_eq!(engine.session_id_snapshot(), "stored-1");
    assert_eq!(engine.token_count(), 4210);
    assert_eq!(*engine.model.read(), GeminiModel::FlashLatest);
    assert_eq!(*engine.mode.read(), TaskMode::Debug);
}

#[tokio::test]
async fn model_and_mode_switches_preserve_history() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = std::sync::Arc::new(ChatEngine::new(tx));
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

#[test]
fn tool_call_summaries_keep_model_history_contract() {
    let mut done = ToolCallEntry::call("read_file", serde_json::json!({"path": "x.md"}));
    done.status = ToolStatus::Done;
    done.output = Some("file body".into());
    let mut failed = ToolCallEntry::call("run_command", serde_json::json!({"cmd": "x"}));
    failed.status = ToolStatus::Error;
    failed.error = Some("boom".into());

    let text = nexus_rs::chat::tool_call_summaries(&[done, failed]);
    assert!(text.contains("[Executed read_file: file body]"));
    assert!(text.contains("[Executed run_command: boom]"));

    let mut big = ToolCallEntry::call("read_file", serde_json::json!({"path": "y"}));
    big.status = ToolStatus::Done;
    big.output = Some("q".repeat(3000));
    let text = nexus_rs::chat::tool_call_summaries(&[big]);
    assert!(text.matches('q').count() <= 2000);
    assert!(text.contains("... [output truncated]"));
}
