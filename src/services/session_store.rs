//! MongoDB session persistence (port of `services/session-store.ts`).
//!
//! Invariant #4 (AGENTS.md): MongoDB is an *enhancement*, never a requirement.
//! Every failure path warns (rate-limited) and continues — persistence being
//! offline can never crash or hang the CLI.
//!
//! Mongo document shape: structs are serialized directly via serde with
//! `#[serde(rename_all = "camelCase")]`, and `chrono::DateTime<Utc>` round-trips
//! as RFC3339 strings — so document field names are camelCase exactly like the
//! TS original (`id`, `title`, `model`, `mode`, `createdAt`, `updatedAt`,
//! `tokenCount`, `messageCount`, `messages[].timestamp`, …).

use crate::types::{GeminiModel, Message, StoredSession, StoredSessionSummary, TaskMode};
use anyhow::Result;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use mongodb::bson::{doc, from_document, to_document, Bson, Document};
use mongodb::options::ClientOptions;
use mongodb::{Client, Collection};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

/// Minimum interval between identical offline warnings so bg saves don't spam.
pub const WARN_INTERVAL_MS: i64 = 30_000;

/// TS connect() defaults (`serverSelectionTimeoutMS` / `connectTimeoutMS`).
const CONNECT_TIMEOUT_MS: u64 = 2_500;
/// Hard outer guard so an unreachable host can never exceed the TS budget.
const PING_GUARD_MS: u64 = 4_000;
/// Connections are closed (client dropped via `shutdown`) so the pooled
/// sockets don't leak across reconnect attempts.
const SHUTDOWN_GRACE_MS: u64 = 2_000;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// MongoDB-backed session store. Every failure path warns (rate-limited) and
/// continues — persistence is an enhancement, not a hard requirement.
pub struct SessionStore {
    uri: String,
    db_name: String,
    /// Lazily connected client; `None`/offline → all ops are no-ops.
    client: tokio::sync::Mutex<Option<Client>>,
    last_warn_at: AtomicI64,
    /// Serializes background saves so a slow save can't overwrite fresher data.
    save_chain: tokio::sync::Mutex<()>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self::with_config(
            &std::env::var("MONGODB_URI").unwrap_or_else(|_| "mongodb://localhost:27017".into()),
            &std::env::var("MONGODB_DB").unwrap_or_else(|_| "nexus_cli".into()),
        )
    }

    pub fn with_config(uri: &str, db_name: &str) -> Self {
        Self {
            uri: uri.to_string(),
            db_name: db_name.to_string(),
            client: tokio::sync::Mutex::new(None),
            last_warn_at: AtomicI64::new(0),
            save_chain: tokio::sync::Mutex::new(()),
        }
    }

    fn warn(&self, message: &str) {
        let now = now_ms();
        let last = self.last_warn_at.load(Ordering::Relaxed);
        if last != 0 && now - last < WARN_INTERVAL_MS {
            return;
        }
        // CAS so concurrent failures don't double-warn across the interval.
        if self
            .last_warn_at
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        eprintln!("[nexus] {message} — continuing without session persistence.");
    }

    /// Initializes the connection with a fast server-selection timeout
    /// (mirror of TS `connect()`, 2.5s) to prevent UI blocking.
    ///
    /// The Rust driver connects lazily, so a real round-trip (`admin ping`)
    /// is forced here to *detect* an unreachable server up front, exactly like
    /// `MongoClient.connect()` would in the TS original.
    async fn open_connection(uri: &str) -> Result<Client> {
        let mut opts = ClientOptions::parse(uri).await?;
        opts.server_selection_timeout = Some(Duration::from_millis(CONNECT_TIMEOUT_MS));
        opts.connect_timeout = Some(Duration::from_millis(CONNECT_TIMEOUT_MS));
        let client = Client::with_options(opts)?;
        let admin = client.database("admin");
        let command = admin.run_command(doc! { "ping": 1 });
        if tokio::time::timeout(Duration::from_millis(PING_GUARD_MS), command)
            .await
            .is_err()
        {
            anyhow::bail!("connection attempt timed out");
        }
        Ok(client)
    }

    /// Idempotent index creation, mirroring the TS connect() path. A failed
    /// index build (e.g. legacy duplicate ids) only degrades the store —
    /// indexes are created on each successful (re)connect; `createIndex` is
    /// idempotent server-side.
    async fn create_indexes(collection: &Collection<Document>) -> Result<()> {
        // createIndex({ id: 1 }, { unique: true })
        collection
            .create_index(
                mongodb::IndexModel::builder()
                    .keys(doc! { "id": 1 })
                    .options(mongodb::options::IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;
        // createIndex({ updatedAt: -1 })
        collection
            .create_index(mongodb::IndexModel::builder().keys(doc! { "updatedAt": -1 }).build())
            .await?;
        Ok(())
    }

    /// Returns the sessions collection, lazily (re)connecting on demand.
    /// `None` → offline; every op must degrade to a sensible empty value.
    async fn ensure_collection(&self) -> Option<Collection<Document>> {
        let mut guard = self.client.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Some(existing.database(&self.db_name).collection("sessions"));
        }
        match SessionStore::open_connection(&self.uri).await {
            Ok(new_client) => {
                let collection = new_client.database(&self.db_name).collection("sessions");
                if let Err(e) = SessionStore::create_indexes(&collection).await {
                    self.warn(&format!("MongoDB index creation failed: {e}"));
                }
                *guard = Some(new_client);
                Some(collection)
            }
            Err(e) => {
                self.warn(&format!("MongoDB not available ({e})."));
                None
            }
        }
    }

    /// Force-close the pooled connection so a transient error triggers a real
    /// reconnect on the next operation (TS closes the client on save failure).
    async fn disconnect(&self) {
        let taken = self.client.lock().await.take();
        if let Some(client) = taken {
            let _ = tokio::time::timeout(Duration::from_millis(SHUTDOWN_GRACE_MS), client.shutdown()).await;
        }
    }

    /// Checks if MongoDB is currently connected and responsive.
    pub async fn is_available(&self) -> bool {
        if self.ensure_collection().await.is_none() {
            return false;
        }
        let client = self.client.lock().await.clone();
        match client {
            Some(c) => tokio::time::timeout(
                Duration::from_millis(PING_GUARD_MS),
                c.database("admin").run_command(doc! { "ping": 1 }),
            )
            .await
            .is_ok_and(|r| r.is_ok()),
            None => false,
        }
    }

    /// Upsert a full session document (id-keyed, timestamps sanitized).
    /// Saves are serialized behind `save_chain`: a completed older snapshot
    /// can never overwrite a newer snapshot that saved faster. `createdAt` is
    /// only written on insert ($setOnInsert) so repeated auto-saves don't
    /// silently move the session's creation time.
    pub async fn save_session(&self, session: &StoredSession) {
        // Chain behind any in-flight save to guarantee write ordering.
        let _chain = self.save_chain.lock().await;
        let Some(collection) = self.ensure_collection().await else {
            return;
        };
        match self.do_save(&collection, session).await {
            Ok(()) => {}
            Err(e) => {
                // TS: `session.title || session.id`
                let label = if session.title.is_empty() {
                    session.id.as_str()
                } else {
                    session.title.as_str()
                };
                self.warn(&format!("Failed to save session \"{label}\": {e}"));
                self.disconnect().await;
            }
        }
    }

    async fn do_save(
        &self,
        collection: &Collection<Document>,
        session: &StoredSession,
    ) -> Result<()> {
        let mut messages = Vec::with_capacity(session.messages.len());
        for m in &session.messages {
            messages.push(Bson::Document(to_document(&SessionStore::sanitize_message(m))?));
        }

        let mut set_doc = Document::new();
        set_doc.insert("id", Bson::String(session.id.clone()));
        set_doc.insert("title", Bson::String(session.title.clone()));
        set_doc.insert("model", Bson::String(session.model.as_str().to_string()));
        set_doc.insert("mode", Bson::String(session.mode.as_str().to_string()));
        set_doc.insert(
            "updatedAt",
            Bson::String(sanitize_date(Some(&session.updated_at), Utc::now()).to_rfc3339()),
        );
        set_doc.insert("tokenCount", Bson::Int64(session.token_count));
        set_doc.insert("messageCount", Bson::Int64(messages.len() as i64));
        set_doc.insert("messages", Bson::Array(messages));

        let created_at =
            Bson::String(sanitize_date(Some(&session.created_at), Utc::now()).to_rfc3339());

        collection
            .update_one(
                doc! { "id": Bson::String(session.id.clone()) },
                doc! {
                    "$set": set_doc,
                    "$setOnInsert": { "createdAt": created_at },
                },
            )
            .upsert(true)
            .await?;
        Ok(())
    }

    /// Load a session by exact id.
    pub async fn load_session(&self, id: &str) -> Result<Option<StoredSession>> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(None);
        };
        match collection.find_one(doc! { "id": Bson::String(id.to_string()) }).await {
            Ok(Some(d)) => Ok(session_from_doc(&d)),
            Ok(None) => Ok(None),
            Err(e) => {
                self.warn(&format!("Failed to load session \"{id}\": {e}"));
                Ok(None)
            }
        }
    }

    /// Most recent sessions sorted by updatedAt desc.
    pub async fn list_sessions(&self, limit: u32) -> Result<Vec<StoredSessionSummary>> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(Vec::new());
        };
        match collection
            .find(doc! {})
            .projection(doc! {
                "id": 1, "title": 1, "model": 1, "mode": 1,
                "createdAt": 1, "updatedAt": 1, "messageCount": 1, "tokenCount": 1,
            })
            .sort(doc! { "updatedAt": -1 })
            .limit(limit as i64)
            .await
        {
            Ok(mut cursor) => {
                let mut out = Vec::new();
                while let Some(next) = cursor.next().await {
                    match next {
                        Ok(d) => out.extend(summary_from_doc(&d)),
                        Err(e) => {
                            // TS `.toArray()` failure surfaces in the whole
                            // catch path → degraded to an empty list.
                            self.warn(&format!("Failed to list sessions: {e}"));
                            return Ok(Vec::new());
                        }
                    }
                }
                Ok(out)
            }
            Err(e) => {
                self.warn(&format!("Failed to list sessions: {e}"));
                Ok(Vec::new())
            }
        }
    }

    /// Deletes a session by ID; returns whether a document was removed.
    pub async fn delete_session(&self, id: &str) -> Result<bool> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(false);
        };
        match collection
            .delete_one(doc! { "id": Bson::String(id.to_string()) })
            .await
        {
            Ok(res) => Ok(res.deleted_count > 0),
            Err(e) => {
                self.warn(&format!("Failed to delete session \"{id}\": {e}"));
                Ok(false)
            }
        }
    }

    /// Wipe every session; returns the number deleted (0 when unavailable).
    pub async fn clear_all_sessions(&self) -> Result<u64> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(0);
        };
        match collection.delete_many(doc! {}).await {
            Ok(res) => Ok(res.deleted_count),
            Err(e) => {
                self.warn(&format!("Failed to clear sessions: {e}"));
                Ok(0)
            }
        }
    }

    /// Closes the connection pool gracefully, awaiting pending saves first.
    pub async fn close(&self) {
        // Wait for any in-flight save so a failed race can't leak a socket.
        let _pending = self.save_chain.lock().await;
        self.disconnect().await;
    }

    /// Shared message sanitizer: coerce dates, clamp array fields (TS
    /// `sanitizeMessage` — only the timestamp is coerced in practice).
    fn sanitize_message(m: &Message) -> Message {
        let mut m = m.clone();
        m.timestamp = sanitize_date(Some(&m.timestamp), Utc::now());
        m
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Smart first-prompt title: first line, cut to 47 chars + "…".
pub fn smart_title_from(content: &str) -> String {
    let first = content.lines().next().unwrap_or("").trim();
    let first = if first.is_empty() { content.trim() } else { first };
    if first.chars().count() > 50 {
        let cut: String = first.chars().take(47).collect();
        return cut + "...";
    }
    first.to_string()
}

pub fn sanitize_date(value: Option<&DateTime<Utc>>, fallback: DateTime<Utc>) -> DateTime<Utc> {
    value.copied().unwrap_or(fallback)
}

/// Raw JSON numbers may arrive as Int32 — coerce both int widths.
fn bson_i64(v: Option<&Bson>) -> Option<i64> {
    match v {
        Some(Bson::Int64(n)) => Some(*n),
        Some(Bson::Int32(n)) => Some(*n as i64),
        _ => None,
    }
}

/// `sanitizeDate(value, fallback)` — strings round-trip RFC3339; BSON dates
/// (from legacy documents) are converted from their epoch millis.
fn bson_to_date(v: Option<&Bson>, fallback: DateTime<Utc>) -> DateTime<Utc> {
    match v {
        Some(Bson::String(s)) => DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(fallback),
        Some(Bson::DateTime(dt)) => {
            DateTime::from_timestamp_millis(dt.timestamp_millis()).unwrap_or(fallback)
        }
        _ => fallback,
    }
}

fn model_from_doc(d: &Document) -> GeminiModel {
    d.get_str("model")
        .ok()
        .and_then(GeminiModel::parse)
        .unwrap_or_default()
}

fn mode_from_doc(d: &Document) -> TaskMode {
    d.get_str("mode").ok().and_then(TaskMode::parse).unwrap_or_default()
}

/// `doc.messages` entries: deserialize via serde (camelCase + RFC3339 dates);
/// missing/invalid timestamps are coerced to now like the TS sanitizer.
fn message_from_doc(mut d: Document) -> Option<Message> {
    let sanitized = |m: Message| {
        let mut m = m;
        m.timestamp = sanitize_date(Some(&m.timestamp), Utc::now());
        m
    };
    if let Ok(m) = from_document::<Message>(d.clone()) {
        return Some(sanitized(m));
    }
    // Missing/invalid timestamps are coerced to now like the TS sanitizer.
    d.insert("timestamp", Bson::String(Utc::now().to_rfc3339()));
    from_document::<Message>(d).ok().map(sanitized)
}

fn epoch_date() -> DateTime<Utc> {
    DateTime::from_timestamp(0, 0).unwrap_or_else(Utc::now)
}

fn messages_from_doc(d: &Document) -> Vec<Message> {
    match d.get_array("messages") {
        Ok(arr) => arr
            .iter()
            .filter_map(|b| match b {
                Bson::Document(md) => message_from_doc(md.clone()),
                _ => None,
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn session_from_doc(d: &Document) -> Option<StoredSession> {
    let id = d.get_str("id").ok()?.to_string();
    let title = d.get_str("title").unwrap_or("Untitled Session").to_string();
    let messages = messages_from_doc(d);
    Some(StoredSession {
        id,
        title,
        model: model_from_doc(d),
        mode: mode_from_doc(d),
        created_at: bson_to_date(d.get("createdAt"), epoch_date()),
        updated_at: bson_to_date(d.get("updatedAt"), Utc::now()),
        token_count: bson_i64(d.get("tokenCount")).unwrap_or(0),
        message_count: {
            // `doc.messageCount || doc.messages?.length || 0`
            bson_i64(d.get("messageCount"))
                .filter(|n| *n != 0)
                .unwrap_or(messages.len() as i64)
        },
        messages,
    })
}

fn summary_from_doc(d: &Document) -> Option<StoredSessionSummary> {
    let id = d.get_str("id").ok()?.to_string();
    Some(StoredSessionSummary {
        id,
        title: d.get_str("title").unwrap_or("Untitled Session").to_string(),
        model: model_from_doc(d),
        mode: mode_from_doc(d),
        created_at: bson_to_date(d.get("createdAt"), epoch_date()),
        updated_at: bson_to_date(d.get("updatedAt"), Utc::now()),
        message_count: bson_i64(d.get("messageCount")).unwrap_or(0),
        token_count: bson_i64(d.get("tokenCount")).unwrap_or(0),
    })
}

/// Picker/summary list type alias (kept from the compiled stub).
pub type Summaries = Vec<StoredSessionSummary>;

// ─────────────────────────────────────────────
// Tests (port of session-store.test.ts)
// ─────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    // ── Pure helpers ─────────────────────────

    #[test]
    fn smart_title_short_line_unchanged() {
        assert_eq!(smart_title_from("Build the thing"), "Build the thing");
    }

    #[test]
    fn smart_title_uses_first_line_only() {
        assert_eq!(
            smart_title_from("First line here\nsecond line"),
            "First line here"
        );
    }

    #[test]
    fn smart_title_truncates_long_titles() {
        let long = "x".repeat(80);
        let title = smart_title_from(&long);
        assert_eq!(title.chars().count(), 50);
        assert!(title.ends_with("..."));
        assert_eq!(&title[..47], "x".repeat(47).as_str());
    }

    #[test]
    fn smart_title_blank_content_is_empty() {
        assert_eq!(smart_title_from("   "), "");
    }

    #[test]
    fn sanitize_date_uses_value_or_fallback() {
        let now = Utc::now();
        assert_eq!(sanitize_date(Some(&now), epoch_date()), now);
        assert_eq!(sanitize_date(None, epoch_date()), epoch_date());
    }

    #[test]
    fn sanitize_message_keeps_valid_timestamps() {
        let mut m = Message::new(crate::types::Role::User, "hello");
        m.timestamp = epoch_date();
        let sanitized = SessionStore::sanitize_message(&m);
        assert_eq!(sanitized.timestamp, epoch_date());
        assert_eq!(sanitized.content, "hello");
    }

    #[test]
    fn session_from_doc_sanitizes_missing_fields() {
        let mut d = Document::new();
        d.insert("id", Bson::String("s-1".into()));
        d.insert("model", Bson::String("gemini-flash-latest".into()));
        d.insert("mode", Bson::String("code".into()));
        d.insert("updatedAt", Bson::String("2026-01-02T00:00:00+00:00".into()));

        let s = session_from_doc(&d).expect("id present");
        assert_eq!(s.id, "s-1");
        assert_eq!(s.title, "Untitled Session");
        assert_eq!(s.model, GeminiModel::FlashLatest);
        assert_eq!(s.mode, TaskMode::Code);
        assert_eq!(s.updated_at.to_rfc3339(), "2026-01-02T00:00:00+00:00");
        assert_eq!(s.created_at, epoch_date());
        assert_eq!(s.token_count, 0);
        assert_eq!(s.message_count, 0);
        assert!(s.messages.is_empty());
    }

    #[test]
    fn session_from_doc_count_falls_back_to_messages_len() {
        let mut mdoc = Document::new();
        mdoc.insert("id", Bson::String("m-1".into()));
        mdoc.insert("role", Bson::String("user".into()));
        mdoc.insert("content", Bson::String("Hello Nexus!".into()));
        mdoc.insert("timestamp", Bson::String("2026-01-02T03:04:05+00:00".into()));
        let mut d = Document::new();
        d.insert("id", Bson::String("s-2".into()));
        d.insert("messages", Bson::Array(vec![Bson::Document(mdoc)]));

        let s = session_from_doc(&d).expect("id present");
        assert_eq!(s.messages.len(), 1);
        assert_eq!(s.message_count, 1);
        assert_eq!(s.messages[0].content, "Hello Nexus!");
    }

    #[test]
    fn bson_to_date_handles_garbage_strings() {
        let fallback = Utc::now();
        assert_eq!(
            bson_to_date(Some(&Bson::String("not-a-date".into())), fallback),
            fallback
        );
        assert_eq!(bson_to_date(None, fallback), fallback);
    }

    // ── Offline resilience (invariant #4) — runs without any server ──

    /// Port 1 on localhost is closed → connect fails fast without a network
    /// hop. Every method must degrade to a safe value instead of throwing.
    #[tokio::test]
    async fn offline_store_degrades_gracefully() {
        let offline = SessionStore::with_config("mongodb://localhost:1", "nexus_offline_x");

        offline
            .save_session(&StoredSession {
                id: "offline-1".into(),
                title: "no db".into(),
                model: GeminiModel::FlashLiteLatest,
                mode: TaskMode::Code,
                created_at: Utc::now(),
                updated_at: Utc::now(),
                token_count: 0,
                message_count: 0,
                messages: Vec::new(),
            })
            .await;
        assert!(offline.load_session("offline-1").await.unwrap().is_none());
        assert!(offline.list_sessions(5).await.unwrap().is_empty());
        assert!(!offline.delete_session("offline-1").await.unwrap());
        assert_eq!(offline.clear_all_sessions().await.unwrap(), 0);
        assert!(!offline.is_available().await);
        offline.close().await;
    }

    // ── Live MongoDB tests — ignored unless a local MongoDB is running ──

    fn live_store() -> SessionStore {
        let uri = std::env::var("MONGODB_URI").unwrap_or_else(|_| "mongodb://localhost:27017".into());
        SessionStore::with_config(&uri, "nexus_cli_test")
    }

    #[tokio::test]
    #[ignore = "integration: requires a local MongoDB server"]
    async fn live_connects_and_reports_availability() {
        let store = live_store();
        assert!(store.is_available().await);
        store.close().await;
    }

    #[tokio::test]
    #[ignore = "integration: requires a local MongoDB server"]
    async fn live_saves_and_loads_a_session() {
        let store = live_store();
        let id = format!("test-session-{}", now_ms());
        let session = StoredSession {
            id: id.clone(),
            title: "Testing MongoDB persistence in Nexus CLI".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            token_count: 450,
            message_count: 2,
            messages: vec![
                Message::new(crate::types::Role::User, "Hello Nexus!"),
                Message::new(crate::types::Role::Assistant, "Hello! How can I help you today?"),
            ],
        };

        store.save_session(&session).await;
        let loaded = store.load_session(&id).await.unwrap().expect("saved session");
        assert_eq!(loaded.id, id);
        assert_eq!(loaded.title, "Testing MongoDB persistence in Nexus CLI");
        assert_eq!(loaded.model, GeminiModel::FlashLiteLatest);
        assert_eq!(loaded.mode, TaskMode::Code);
        assert_eq!(loaded.messages.len(), 2);
        assert_eq!(loaded.messages[0].content, "Hello Nexus!");
        assert!(store.delete_session(&id).await.unwrap());
        store.close().await;
    }

    #[tokio::test]
    #[ignore = "integration: requires a local MongoDB server"]
    async fn live_create_at_is_pinned_on_insert() {
        let store = live_store();
        let id = format!("pin-test-{}", now_ms());
        let first = StoredSession {
            id: id.clone(),
            title: "Pinned createdAt".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            updated_at: Utc::now(),
            token_count: 10,
            message_count: 1,
            messages: vec![Message::new(crate::types::Role::User, "hi")],
        };
        store.save_session(&first).await;

        // Second save pretends createdAt moved forward — the original insert-time
        // value must be preserved ($setOnInsert, not $set).
        store
            .save_session(&StoredSession {
                created_at: DateTime::parse_from_rfc3339("2026-02-02T00:00:00Z")
                    .unwrap()
                    .with_timezone(&Utc),
                ..first.clone()
            })
            .await;

        let reloaded = store.load_session(&id).await.unwrap().expect("reloaded");
        assert_eq!(
            reloaded.created_at.to_rfc3339(),
            "2026-01-01T00:00:00+00:00"
        );
        assert!(store.delete_session(&id).await.unwrap());
        store.close().await;
    }

    #[tokio::test]
    #[ignore = "integration: requires a local MongoDB server"]
    async fn live_lists_and_deletes() {
        let store = live_store();
        let id = format!("test-delete-{}", now_ms());
        store
            .save_session(&StoredSession {
                id: id.clone(),
                title: "To be deleted".into(),
                model: GeminiModel::FlashLiteLatest,
                mode: TaskMode::Code,
                created_at: Utc::now(),
                updated_at: Utc::now(),
                token_count: 10,
                message_count: 1,
                messages: vec![Message::new(crate::types::Role::User, "x")],
            })
            .await;

        let list = store.list_sessions(10).await.unwrap();
        assert!(!list.is_empty(), "list should contain the saved session");
        assert!(list.iter().any(|s| s.id == id));

        assert!(store.delete_session(&id).await.unwrap());
        assert!(store.load_session(&id).await.unwrap().is_none());

        // clear on the dedicated test db is safe to call in teardown.
        store.clear_all_sessions().await.unwrap();
        store.close().await;
    }
}
