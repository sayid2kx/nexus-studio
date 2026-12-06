//! MongoDB session persistence (port of `services/session-store.ts`).
//!
//! Invariant #4 (AGENTS.md): MongoDB is an *enhancement*, never a requirement.
//! Every failure path degrades quietly — persistence being offline can never
//! crash or hang the workspace.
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
use mongodb::bson::{Bson, Document, doc, from_document, to_document};
use mongodb::options::ClientOptions;
use mongodb::{Client, Collection};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// TS connect() defaults (`serverSelectionTimeoutMS` / `connectTimeoutMS`).
const CONNECT_TIMEOUT_MS: u64 = 2_500;
/// Hard outer guard so an unreachable host can never exceed the TS budget.
const PING_GUARD_MS: u64 = 4_000;
/// A failed connect suppresses further attempts for this long. Persistence is
/// an enhancement: a dev machine without MongoDB must not pay the 2.5s
/// server-selection timeout on every browser boot and session-list refresh.
/// An explicit post-error reconnect (`disconnect`) clears the backoff.
const CONNECT_RETRY_BACKOFF: Duration = Duration::from_secs(15);
/// Connections are closed (client dropped via `shutdown`) so the pooled
/// sockets don't leak across reconnect attempts.
const SHUTDOWN_GRACE_MS: u64 = 2_000;

#[cfg(test)]
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// MongoDB-backed session store. Every failure path continues quietly —
/// persistence is an enhancement, not a hard requirement.
pub struct SessionStore {
    uri: String,
    db_name: String,
    /// Lazily connected client; `None`/offline → all ops are no-ops.
    client: tokio::sync::Mutex<Option<Client>>,
    /// Serializes background saves so a slow save can't overwrite fresher data.
    save_chain: tokio::sync::Mutex<()>,
    /// Per-session count of messages already persisted server-side
    /// (`saved_counts[id] == n` ⇒ the doc holds `messages[0..n]`). Engine
    /// history is append-or-truncate (commits, compaction), so saves send
    /// only the new tail via `$push` instead of re-serializing every
    /// message on each turn. Keyed by session id — new sessions are cold
    /// by construction; any doubt (write error, missing doc) drops the
    /// entry and the next save self-heals with a full rewrite.
    saved_counts: parking_lot::Mutex<HashMap<String, u64>>,
    /// When the last connect attempt failed, no further attempt is made until
    /// this instant. Without it every boot/reconnect/session-list refresh pays
    /// the full server-selection timeout while MongoDB is simply not running.
    connect_backoff_until: parking_lot::Mutex<Option<std::time::Instant>>,
}

/// What a save must transmit for one session, given the count already
/// persisted server-side (`cached`) and the in-memory history length.
/// Pure — unit-tested without a Mongo connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SavePlan {
    /// Serialize & overwrite the whole message array (cold entry, or the
    /// history shrank below the cached count — e.g. after compaction).
    Full,
    /// Only meta fields change; the server array already matches.
    MetaOnly,
    /// Append `messages[from..]` via `$push` `$each`.
    PushFrom(usize),
}

const fn save_plan(cached: Option<u64>, current_len: usize) -> SavePlan {
    match cached {
        None => SavePlan::Full,
        Some(n) => {
            let n = n as usize;
            if current_len < n {
                SavePlan::Full // compaction/shrink: full careful rewrite
            } else if current_len == n {
                SavePlan::MetaOnly
            } else {
                SavePlan::PushFrom(n)
            }
        }
    }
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
            save_chain: tokio::sync::Mutex::new(()),
            saved_counts: parking_lot::Mutex::new(HashMap::new()),
            connect_backoff_until: parking_lot::Mutex::new(None),
        }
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
        match tokio::time::timeout(Duration::from_millis(PING_GUARD_MS), command).await {
            Ok(Ok(_)) => Ok(client),
            // The ping itself failed (server selection exhausted): returning
            // the dead client here used to poison the cache, so every later
            // op paid another selection timeout before degrading.
            Ok(Err(err)) => Err(err.into()),
            Err(_) => anyhow::bail!("connection attempt timed out"),
        }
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
                    .options(
                        mongodb::options::IndexOptions::builder()
                            .unique(true)
                            .build(),
                    )
                    .build(),
            )
            .await?;
        // createIndex({ updatedAt: -1 })
        collection
            .create_index(
                mongodb::IndexModel::builder()
                    .keys(doc! { "updatedAt": -1 })
                    .build(),
            )
            .await?;
        Ok(())
    }

    /// Returns the sessions collection, lazily (re)connecting on demand.
    /// `None` → offline; every op must degrade to a sensible empty value.
    async fn ensure_collection(&self) -> Option<Collection<Document>> {
        self.ensure_named_collection("sessions").await
    }

    /// Returns the named collection, lazily (re)connecting on demand.
    async fn ensure_named_collection(&self, name: &str) -> Option<Collection<Document>> {
        if self.in_backoff() {
            return None;
        }
        let mut guard = self.client.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Some(existing.database(&self.db_name).collection(name));
        }
        match SessionStore::open_connection(&self.uri).await {
            Ok(new_client) => {
                let collection = new_client.database(&self.db_name).collection(name);
                if name == "sessions" {
                    let _ = SessionStore::create_indexes(&collection).await;
                }
                *guard = Some(new_client);
                *self.connect_backoff_until.lock() = None;
                Some(collection)
            }
            Err(_) => {
                *self.connect_backoff_until.lock() = Some(Instant::now() + CONNECT_RETRY_BACKOFF);
                None
            }
        }
    }

    /// Returns the users collection, lazily connecting on demand.
    pub async fn ensure_users_collection(&self) -> Option<Collection<Document>> {
        self.ensure_named_collection("users").await
    }

    /// Returns the user_tokens collection, lazily connecting on demand.
    pub async fn ensure_tokens_collection(&self) -> Option<Collection<Document>> {
        self.ensure_named_collection("user_tokens").await
    }

    /// Ensures users collection authentication schema is initialized using
    /// salted PBKDF2-HMAC-SHA256 password hashing (never storing plaintext passwords).
    pub async fn seed_admin_user(&self) -> Result<()> {
        let Some(users) = self.ensure_users_collection().await else {
            return Ok(());
        };
        let filter = doc! { "username": "admin" };
        // Preserve already-hashed custom credentials; upgrade plaintext or insert fresh hashed default.
        if let Ok(Some(existing)) = users.find_one(filter.clone()).await
            && let Ok(pw) = existing.get_str("password")
            && pw.starts_with("pbkdf2$sha256$")
        {
            return Ok(());
        }
        let default_pw = std::env::var("NEXUS_ADMIN_PASSWORD")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "sjs12345".to_string());
        let password_hash = crate::crypto::pqc::hash_password_pbkdf2(&default_pw)
            .map_err(|e| anyhow::anyhow!(e))?;
        let update = doc! {
            "$set": {
                "username": "admin",
                "password": password_hash,
                "role": "admin",
                "hashScheme": "pbkdf2-hmac-sha256",
                "updatedAt": mongodb::bson::DateTime::now(),
            },
            "$setOnInsert": {
                "createdAt": mongodb::bson::DateTime::now(),
            }
        };
        let options = mongodb::options::UpdateOptions::builder().upsert(true).build();
        let _ = users.update_one(filter, update).with_options(options).await?;
        Ok(())
    }

    /// Verifies username and password against the `users` collection in MongoDB
    /// using constant-time PBKDF2 verification (with legacy migration fallback).
    pub async fn verify_user(&self, username: &str, password: &str) -> bool {
        let trimmed_user = username.trim();
        let default_pw = std::env::var("NEXUS_ADMIN_PASSWORD")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "sjs12345".to_string());
        let Some(users) = self.ensure_users_collection().await else {
            // Offline fallback verification (constant-time)
            return trimmed_user == "admin"
                && crate::crypto::pqc::constant_time_str_eq(password, &default_pw);
        };

        let filter = doc! { "username": trimmed_user };
        match users.find_one(filter).await {
            Ok(Some(user_doc)) => {
                if let Ok(stored_pw) = user_doc.get_str("password") {
                    if stored_pw.starts_with("pbkdf2$sha256$") {
                        crate::crypto::pqc::verify_password_pbkdf2(password, stored_pw)
                    } else {
                        crate::crypto::pqc::constant_time_str_eq(stored_pw, password)
                    }
                } else {
                    false
                }
            }
            Ok(None) => {
                if trimmed_user == "admin"
                    && crate::crypto::pqc::constant_time_str_eq(password, &default_pw)
                {
                    let _ = self.seed_admin_user().await;
                    true
                } else {
                    false
                }
            }
            Err(_) => {
                trimmed_user == "admin"
                    && crate::crypto::pqc::constant_time_str_eq(password, &default_pw)
            }
        }
    }

    /// Persists a SHA3-256 hash of an issued session token in MongoDB `user_tokens`.
    pub async fn save_session_token(&self, token: &str, username: &str) {
        let Some(tokens) = self.ensure_tokens_collection().await else {
            return;
        };
        let token_hash = crate::crypto::pqc::sha3_256_hex(token.as_bytes());
        let doc = doc! {
            "tokenHash": token_hash,
            "username": username,
            "hashAlg": "SHA3-256",
            "createdAt": mongodb::bson::DateTime::now(),
        };
        let _ = tokens.insert_one(doc).await;
    }

    /// Checks if a session token (hashed via SHA3-256 or legacy raw) exists in MongoDB `user_tokens`.
    pub async fn is_session_token_valid_in_db(&self, token: &str) -> bool {
        let Some(tokens) = self.ensure_tokens_collection().await else {
            return false;
        };
        let token_hash = crate::crypto::pqc::sha3_256_hex(token.as_bytes());
        let filter = doc! {
            "$or": [
                { "tokenHash": token_hash },
                { "token": token }
            ]
        };
        matches!(tokens.find_one(filter).await, Ok(Some(_)))
    }

    /// Revokes an issued session token in MongoDB `user_tokens`.
    pub async fn revoke_session_token(&self, token: &str) {
        let Some(tokens) = self.ensure_tokens_collection().await else {
            return;
        };
        let token_hash = crate::crypto::pqc::sha3_256_hex(token.as_bytes());
        let filter = doc! {
            "$or": [
                { "tokenHash": token_hash },
                { "token": token }
            ]
        };
        let _ = tokens.delete_one(filter).await;
    }

    /// True while a recent connect failure suppresses retries.
    fn in_backoff(&self) -> bool {
        self.connect_backoff_until
            .lock()
            .is_some_and(|until| Instant::now() < until)
    }

    /// Force-close the pooled connection so a transient error triggers a real
    /// reconnect on the next operation (TS closes the client on save failure).
    async fn disconnect(&self) {
        // An explicit reconnect (post-error) must not wait out the backoff.
        *self.connect_backoff_until.lock() = None;
        let taken = self.client.lock().await.take();
        if let Some(client) = taken {
            let _ =
                tokio::time::timeout(Duration::from_millis(SHUTDOWN_GRACE_MS), client.shutdown())
                    .await;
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
        let plan = save_plan(
            self.saved_counts.lock().get(&session.id).copied(),
            session.messages.len(),
        );
        let outcome = match plan {
            SavePlan::Full => self.do_save(&collection, session).await,
            SavePlan::MetaOnly => match self.do_save_meta(&collection, session).await {
                Ok(true) => Ok(()),
                // Doc drifted away (clear_all …): full rewrite re-creates it.
                Ok(false) => self.do_save(&collection, session).await,
                Err(e) => Err(e),
            },
            SavePlan::PushFrom(from) => match self.do_save_push(&collection, session, from).await {
                Ok(true) => Ok(()),
                Ok(false) => self.do_save(&collection, session).await,
                Err(e) => Err(e),
            },
        };
        match outcome {
            Ok(()) => {
                self.saved_counts
                    .lock()
                    .insert(session.id.clone(), session.messages.len() as u64);
            }
            Err(_) => {
                self.saved_counts.lock().remove(&session.id);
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
            messages.push(Bson::Document(to_document(
                &SessionStore::sanitize_message(m),
            )?));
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

    /// Meta-only maintenance: `$set` title/model/tokens/updatedAt WITHOUT
    /// touching `messages` (the server array already matches the cached
    /// count). Returns whether an existing doc was matched — `false` means
    /// the caller must fall back to a full save.
    async fn do_save_meta(
        &self,
        collection: &Collection<Document>,
        session: &StoredSession,
    ) -> Result<bool> {
        let res = collection
            .update_one(
                doc! { "id": Bson::String(session.id.clone()) },
                doc! {
                    "$set": {
                        "id": Bson::String(session.id.clone()),
                        "title": Bson::String(session.title.clone()),
                        "model": Bson::String(session.model.as_str().to_string()),
                        "mode": Bson::String(session.mode.as_str().to_string()),
                        "updatedAt": Bson::String(
                            sanitize_date(Some(&session.updated_at), Utc::now()).to_rfc3339(),
                        ),
                        "tokenCount": Bson::Int64(session.token_count),
                        "messageCount": Bson::Int64(session.messages.len() as i64),
                    }
                },
            )
            .await?;
        Ok(res.matched_count > 0)
    }

    /// Tail-append save: only the messages newer than the persisted cut are
    /// serialized and `$push`ed (`$each`), while `$set` keeps the meta
    /// fields fresh. With `upsert(true)`, a missing doc is INSERTED with
    /// just the tail (`matched_count == 0`) — a partial history the
    /// caller repairs by falling back to a full save immediately.
    async fn do_save_push(
        &self,
        collection: &Collection<Document>,
        session: &StoredSession,
        from: usize,
    ) -> Result<bool> {
        let mut appended = Vec::with_capacity(session.messages.len() - from);
        for m in &session.messages[from..] {
            appended.push(Bson::Document(to_document(
                &SessionStore::sanitize_message(m),
            )?));
        }
        let res = collection
            .update_one(
                doc! { "id": Bson::String(session.id.clone()) },
                doc! {
                    "$set": {
                        "title": Bson::String(session.title.clone()),
                        "model": Bson::String(session.model.as_str().to_string()),
                        "mode": Bson::String(session.mode.as_str().to_string()),
                        "updatedAt": Bson::String(
                            sanitize_date(Some(&session.updated_at), Utc::now()).to_rfc3339(),
                        ),
                        "tokenCount": Bson::Int64(session.token_count),
                        "messageCount": Bson::Int64(session.messages.len() as i64),
                    },
                    "$setOnInsert": {
                        "id": Bson::String(session.id.clone()),
                        "createdAt": Bson::String(
                            sanitize_date(Some(&session.created_at), Utc::now()).to_rfc3339(),
                        ),
                    },
                    "$push": {
                        "messages": { "$each": appended }
                    }
                },
            )
            .upsert(true)
            .await?;
        Ok(res.matched_count > 0)
    }

    /// Load a session by exact id.
    pub async fn load_session(&self, id: &str) -> Result<Option<StoredSession>> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(None);
        };
        match collection
            .find_one(doc! { "id": Bson::String(id.to_string()) })
            .await
        {
            Ok(Some(d)) => Ok(session_from_doc(&d)),
            Ok(None) => Ok(None),
            Err(_) => Ok(None),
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
                        Err(_) => {
                            // TS `.toArray()` failure surfaces in the whole
                            // catch path → degraded to an empty list.
                            return Ok(Vec::new());
                        }
                    }
                }
                Ok(out)
            }
            Err(_) => Ok(Vec::new()),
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
            Err(_) => Ok(false),
        }
    }

    /// Renames a session by ID; `Ok(false)` covers offline / not found /
    /// write errors (like [`SessionStore::delete_session`]). The update
    /// bumps `updatedAt` so the renamed session sorts to the top of
    /// `/sessions`.
    pub async fn rename_session(&self, id: &str, title: &str) -> Result<bool> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(false);
        };
        match collection
            .update_one(
                doc! { "id": Bson::String(id.to_string()) },
                doc! {
                    "$set": {
                        "title": Bson::String(title.to_string()),
                        // Same string convention as `do_save` (RFC3339).
                        "updatedAt": Bson::String(Utc::now().to_rfc3339()),
                    }
                },
            )
            .await
        {
            // Matched-but-identical-title counts as a successful rename.
            Ok(res) => Ok(res.matched_count > 0),
            Err(_) => Ok(false),
        }
    }

    /// Wipe every session; returns the number deleted (0 when unavailable).
    pub async fn clear_all_sessions(&self) -> Result<u64> {
        let Some(collection) = self.ensure_collection().await else {
            return Ok(0);
        };
        match collection.delete_many(doc! {}).await {
            Ok(res) => Ok(res.deleted_count),
            Err(_) => Ok(0),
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

/// Smart first-prompt title: strips internal studio routing wrappers and cuts
/// the first meaningful line to 47 chars + "…".
pub fn smart_title_from(content: &str) -> String {
    let stripped = content
        .trim_start()
        .strip_prefix("[Router:")
        .and_then(|rest| rest.find(']').map(|idx| rest[idx + 1..].trim_start()))
        .or_else(|| {
            content
                .trim_start()
                .lines()
                .find(|line| line.trim_start().starts_with("User instruction:"))
                .and_then(|line| line.split_once("User instruction:").map(|(_, s)| s.trim()))
        })
        .unwrap_or(content);
    let first = stripped
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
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
const fn bson_i64(v: Option<&Bson>) -> Option<i64> {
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
    d.get_str("mode")
        .ok()
        .and_then(TaskMode::parse)
        .unwrap_or_default()
}

/// `doc.messages` entries: deserialize via serde (camelCase + RFC3339 dates);
/// missing/invalid timestamps are coerced to now like the TS sanitizer.
fn message_from_doc(mut d: Document) -> Option<Message> {
    let sanitized = |m: Message| {
        let mut m = m;
        m.timestamp = sanitize_date(Some(&m.timestamp), Utc::now());
        m
    };
    // Legacy writers (early CLI/web saves) could store explicit `null`s for
    // defaultable fields (e.g. `toolCalls: null`). serde `#[serde(default)]`
    // only fires on ABSENT keys — a null still fails the whole message and
    // historical sessions lost their assistant turns. Drop null keys first
    // so the defaults can do their job. (Never panic the CLI.)
    strip_null_fields(&mut d);
    if let Ok(m) = from_document::<Message>(d.clone()) {
        return Some(sanitized(m));
    }
    // Missing/invalid timestamps are coerced to now like the TS sanitizer.
    d.insert("timestamp", Bson::String(Utc::now().to_rfc3339()));
    from_document::<Message>(d).ok().map(sanitized)
}

/// Remove every key whose value is `Bson::Null`, so `#[serde(default)]`
/// defaults apply where legacy docs wrote explicit nulls (top level only —
/// nested documents keep their shape for the strict decode to judge).
fn strip_null_fields(d: &mut Document) {
    let nulls: Vec<String> = d
        .iter()
        .filter(|(_, v)| matches!(v, Bson::Null))
        .map(|(k, _)| k.clone())
        .collect();
    for k in nulls {
        d.remove(&k);
    }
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
    use crate::types::Role;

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
    fn smart_title_strips_router_and_codex_directives() {
        assert_eq!(
            smart_title_from("[Router: Deep Reasoning]\nDesign an SSE queue"),
            "Design an SSE queue"
        );
        assert_eq!(
            smart_title_from("[Router: Fast Response]\nping"),
            "ping"
        );
        assert_eq!(
            smart_title_from("[Codex Workspace Directive: Following up on App (html, v1)]\nUser instruction: Add dark toggle\n\nCRITICAL..."),
            "Add dark toggle"
        );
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
        d.insert("model", Bson::String("gemini-4-hydrogen".into()));
        d.insert("mode", Bson::String("code".into()));
        d.insert(
            "updatedAt",
            Bson::String("2026-01-02T00:00:00+00:00".into()),
        );

        let s = session_from_doc(&d).expect("id present");
        assert_eq!(s.id, "s-1");
        assert_eq!(s.title, "Untitled Session");
        assert_eq!(s.model, GeminiModel::Hydrogen4);
        assert_eq!(s.mode, TaskMode::Code);
        assert_eq!(s.updated_at.to_rfc3339(), "2026-01-02T00:00:00+00:00");
        assert_eq!(s.created_at, epoch_date());
        assert_eq!(s.token_count, 0);
        assert_eq!(s.message_count, 0);
        assert!(s.messages.is_empty());

        // Legacy sessions referencing removed model aliases safely fall back to default.
        let mut legacy = Document::new();
        legacy.insert("id", Bson::String("s-legacy".into()));
        legacy.insert("model", Bson::String("gemini-flash-latest".into()));
        let legacy_s = session_from_doc(&legacy).expect("id present");
        assert_eq!(legacy_s.model, GeminiModel::FlashLiteLatest);
    }

    #[test]
    fn legacy_null_tool_calls_do_not_drop_the_message() {
        // Early CLI/web writers could persist `toolCalls: null` (and other
        // explicit nulls) — serde #[serde(default)] only fires on ABSENT
        // keys, so the whole assistant turn used to vanish on load. Null
        // keys are now stripped before the strict decode.
        let mut md = Document::new();
        md.insert("id", Bson::String("m-1".into()));
        md.insert("role", Bson::String("assistant".into()));
        md.insert("content", Bson::String("answer text".into()));
        md.insert("toolCalls", Bson::Null);
        md.insert("attachments", Bson::Null);
        md.insert(
            "timestamp",
            Bson::String("2026-01-02T00:00:00+00:00".into()),
        );
        let m = message_from_doc(md).expect("null toolCalls must not kill the message");
        assert!(matches!(m.role, Role::Assistant));
        assert_eq!(m.content, "answer text");
        assert!(m.tool_calls.is_empty());
        assert!(m.attachments.is_empty());
    }

    #[test]
    fn session_from_doc_count_falls_back_to_messages_len() {
        let mut mdoc = Document::new();
        mdoc.insert("id", Bson::String("m-1".into()));
        mdoc.insert("role", Bson::String("user".into()));
        mdoc.insert("content", Bson::String("Hello Nexus!".into()));
        mdoc.insert(
            "timestamp",
            Bson::String("2026-01-02T03:04:05+00:00".into()),
        );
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

    // ── Incremental saves ($push tail) — pure planner logic ──────────

    #[test]
    fn save_plan_full_when_cold_or_shrinking() {
        assert_eq!(save_plan(None, 0), SavePlan::Full);
        assert_eq!(save_plan(None, 5_000), SavePlan::Full);
        // Compaction dropped history below the persisted cut → full rewrite.
        assert_eq!(save_plan(Some(20), 3), SavePlan::Full);
        assert_eq!(save_plan(Some(1), 0), SavePlan::Full);
    }

    #[test]
    fn save_plan_meta_only_when_nothing_new() {
        assert_eq!(save_plan(Some(12), 12), SavePlan::MetaOnly);
        assert_eq!(save_plan(Some(0), 0), SavePlan::MetaOnly);
    }

    #[test]
    fn save_plan_push_sends_only_the_tail() {
        assert_eq!(save_plan(Some(10), 12), SavePlan::PushFrom(10));
        assert_eq!(save_plan(Some(0), 4), SavePlan::PushFrom(0));
        assert_eq!(save_plan(Some(999), 1_000), SavePlan::PushFrom(999));
    }

    // ── Offline resilience (invariant #4) — runs without any server ──

    /// Port 1 on localhost is closed → connect fails fast without a network
    /// hop. Every method must degrade to a safe value instead of throwing.
    #[tokio::test]
    async fn failed_connect_backs_off_instead_of_retrying_every_call() {
        let store = SessionStore::with_config("mongodb://127.0.0.1:1", "nexus_offline_backoff");
        // First call attempts a real connect (and fails fast on port 1).
        assert!(store.list_sessions(5).await.unwrap().is_empty());
        assert!(store.in_backoff(), "failure arms the backoff");
        // Subsequent calls are no-ops: immediate, no second timeout.
        let started = std::time::Instant::now();
        assert!(store.list_sessions(5).await.unwrap().is_empty());
        store.save_session(&StoredSession {
            id: "backoff-1".into(),
            title: "no db".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            token_count: 0,
            message_count: 0,
            messages: Vec::new(),
        }).await; // no-op under backoff; must not hang
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "backoff kept the calls cheap: {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn offline_user_verification_checks_credentials() {
        let store = SessionStore::with_config("mongodb://localhost:1", "nexus_offline_test");
        assert!(store.verify_user("admin", "sjs12345").await);
        assert!(!store.verify_user("admin", "wrong_password").await);
        assert!(!store.verify_user("other", "sjs12345").await);
    }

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

    // ── Live MongoDB tests — runs against local MongoDB or skips gracefully when offline ──

    fn live_store() -> SessionStore {
        let uri =
            std::env::var("MONGODB_URI").unwrap_or_else(|_| "mongodb://localhost:27017".into());
        let db = format!("nexus_cli_test_{}", uuid::Uuid::new_v4().simple());
        SessionStore::with_config(&uri, &db)
    }

    #[tokio::test]
    async fn live_connects_and_reports_availability() {
        let store = live_store();
        if !store.is_available().await {
            store.close().await;
            return;
        }
        assert!(store.is_available().await);
        let _ = store.clear_all_sessions().await;
        store.close().await;
    }

    #[tokio::test]
    async fn live_saves_and_loads_a_session() {
        let store = live_store();
        if !store.is_available().await {
            store.close().await;
            return;
        }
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
                Message::new(
                    crate::types::Role::Assistant,
                    "Hello! How can I help you today?",
                ),
            ],
        };

        store.save_session(&session).await;
        let loaded = store
            .load_session(&id)
            .await
            .unwrap()
            .expect("saved session");
        assert_eq!(loaded.id, id);
        assert_eq!(loaded.title, "Testing MongoDB persistence in Nexus CLI");
        assert_eq!(loaded.model, GeminiModel::FlashLiteLatest);
        assert_eq!(loaded.mode, TaskMode::Code);
        assert_eq!(loaded.messages.len(), 2);
        assert_eq!(loaded.messages[0].content, "Hello Nexus!");
        assert!(store.delete_session(&id).await.unwrap());
        let _ = store.clear_all_sessions().await;
        store.close().await;
    }

    #[tokio::test]
    async fn live_create_at_is_pinned_on_insert() {
        let store = live_store();
        if !store.is_available().await {
            store.close().await;
            return;
        }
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
        let _ = store.clear_all_sessions().await;
        store.close().await;
    }

    #[tokio::test]
    async fn live_lists_and_deletes() {
        let store = live_store();
        if !store.is_available().await {
            store.close().await;
            return;
        }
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

    /// Incremental `$push` round-trip: full save → tail append → shrink
    /// (compaction) → reload; the final doc must equal the final in-memory
    /// state, and the per-id bookkeeping must advance/clear accordingly.
    #[tokio::test]
    async fn live_incremental_push_matches_full_semantics() {
        let store = live_store();
        if !store.is_available().await {
            store.close().await;
            return;
        }
        let id = format!("test-push-{}", now_ms());
        let mut session = StoredSession {
            id: id.clone(),
            title: "Incremental persistence".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            token_count: 30,
            message_count: 2,
            messages: vec![
                Message::new(crate::types::Role::User, "one"),
                Message::new(crate::types::Role::Assistant, "two"),
            ],
        };
        store.save_session(&session).await;
        assert_eq!(store.saved_counts.lock().get(&id).copied(), Some(2));

        // Turn continues: two new messages land via $push $each.
        session
            .messages
            .push(Message::new(crate::types::Role::User, "three"));
        session
            .messages
            .push(Message::new(crate::types::Role::Assistant, "four"));
        store.save_session(&session).await;
        assert_eq!(store.saved_counts.lock().get(&id).copied(), Some(4));

        // Meta-only save (equal count) keeps the doc coherent.
        session.token_count = 99;
        store.save_session(&session).await;
        assert_eq!(store.saved_counts.lock().get(&id).copied(), Some(4));

        // Compaction shrinks below the persisted cut → full rewrite.
        session.messages.truncate(1);
        session.token_count = 5;
        store.save_session(&session).await;
        assert_eq!(store.saved_counts.lock().get(&id).copied(), Some(1));

        let reloaded = store.load_session(&id).await.unwrap().expect("reloaded");
        assert_eq!(reloaded.messages.len(), 1);
        assert_eq!(reloaded.messages[0].content, "one");
        assert_eq!(reloaded.token_count, 5);

        assert!(store.delete_session(&id).await.unwrap());
        store.saved_counts.lock().clear();
        let _ = store.clear_all_sessions().await;
        store.close().await;
    }
}
