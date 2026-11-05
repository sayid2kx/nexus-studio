//! File-edit checkpoints — `/undo` for agent-modified files (SOTA feature).
//!
//! Before every gated file mutation (`write_file` / `edit_file`) the chat
//! engine snapshots the target into `~/.nexus-cli/checkpoints/`. `/undo`
//! restores the most recent snapshot for the current session; the state
//! being replaced is snapshotted first, so repeated `/undo` toggles
//! (restore ↔ re-apply) instead of walking blindly forward.
//!
//! Storage layout (all best-effort — a failing checkpoint never fails the
//! tool call, mirroring the resilient-services invariant):
//! - backups: `~/.nexus-cli/checkpoints/files/{session}/{n}_{basename}`
//! - index:   `~/.nexus-cli/checkpoints/{session}.json`
//!   (`[{original, backup, tool, at, existed, bytes}, …]`)

use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Snapshot larger files are skipped (protects disk from huge artifacts).
pub const MAX_SNAPSHOT_BYTES: u64 = 8 * 1024 * 1024;
/// Per-session snapshot ring size (oldest is pruned, its file deleted).
pub const MAX_PER_SESSION: usize = 50;
/// Root directory under the user's home.
pub const ROOT_DIR: &str = ".nexus-cli/checkpoints";

/// One restorable snapshot of a file (or of its absence).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    /// Absolute path of the workspace file being protected.
    pub original: String,
    /// Absolute path of the stored backup copy.
    pub backup: String,
    /// Tool that triggered the snapshot (`write_file`, `edit_file`, `undo`).
    pub tool: String,
    /// When the snapshot was taken.
    pub at: DateTime<Utc>,
    /// False when the file did not exist before the tool ran (restore then
    /// deletes the created file).
    pub existed: bool,
    /// Byte size of the snapshotted content.
    pub bytes: u64,
}

fn checkpoints_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(ROOT_DIR))
}

/// Session ids flow in from MongoDB and are joined into filesystem paths —
/// reject anything that could escape the checkpoints root (`..`, separators,
/// embedded whitespace). A rejected id means no checkpoint, never a write
/// outside ROOT_DIR.
fn safe_component(session: &str) -> Option<&str> {
    let ok = !session.is_empty()
        && session.len() <= 128
        && !session.contains("..")
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then_some(session)
}

fn files_dir(session: &str) -> Option<PathBuf> {
    let session = safe_component(session)?;
    checkpoints_dir().map(|root| root.join("files").join(session))
}

fn index_path(session: &str) -> Option<PathBuf> {
    let session = safe_component(session)?;
    checkpoints_dir().map(|root| root.join(format!("{session}.json")))
}

/// Serializes index mutations across concurrent tool calls.
static INDEX_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn read_index(session: &str) -> Vec<Checkpoint> {
    let Some(path) = index_path(session) else {
        return Vec::new();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_index(session: &str, entries: &[Checkpoint]) {
    let Some(path) = index_path(session) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(entries) {
        let _ = std::fs::write(path, json);
    }
}

/// Snapshot `original` before a mutating tool runs. Returns `None` when the
/// file does not exist (nothing to restore), is too large, or any IO step
/// failed — callers proceed regardless.
pub fn snapshot_file(original: &Path, tool: &str, session: &str) -> Option<Checkpoint> {
    let _guard = INDEX_LOCK.lock();
    // symlink_metadata: never snapshot through a link — a symlink that
    // gets re-pointed between snapshot and restore would otherwise be
    // backed up from (and then clobber) an unrelated file.
    let meta = std::fs::symlink_metadata(original).ok()?;
    if !meta.is_file() || meta.len() > MAX_SNAPSHOT_BYTES {
        return None;
    }
    let content = std::fs::read(original).ok()?;
    let dir = files_dir(session)?;
    std::fs::create_dir_all(&dir).ok()?;

    let mut index = read_index(session);
    // Collision-proof backup name: a frozen index counter would overwrite
    // older backups once the ring prune caps the list at MAX_PER_SESSION.
    let millis = Utc::now().timestamp_millis().max(0) as u64;
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let basename = original
        .file_name()
        .map(|b| b.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let backup = dir.join(format!("{millis}_{uid}_{basename}"));
    std::fs::write(&backup, &content).ok()?;

    let cp = Checkpoint {
        original: original.to_string_lossy().into_owned(),
        backup: backup.to_string_lossy().into_owned(),
        tool: tool.to_string(),
        at: Utc::now(),
        existed: true,
        bytes: meta.len(),
    };
    index.push(cp.clone());

    // Ring prune: drop the oldest beyond the cap and delete its backup file.
    while index.len() > MAX_PER_SESSION {
        let oldest = index.remove(0);
        let _ = std::fs::remove_file(&oldest.backup);
    }
    write_index(session, &index);
    Some(cp)
}

/// Newest-first view of a session's checkpoints (for `/undo list`).
pub fn list(session: &str) -> Vec<Checkpoint> {
    let mut index = read_index(session);
    index.reverse();
    index
}

/// Remove and return the most recent checkpoint (the `/undo` pop).
pub fn pop_latest(session: &str) -> Option<Checkpoint> {
    let _guard = INDEX_LOCK.lock();
    let mut index = read_index(session);
    let cp = index.pop()?;
    write_index(session, &index);
    Some(cp)
}

/// Restore a snapshot. The state being replaced is snapshotted first (as a
/// `undo`-tool checkpoint), so repeated `/undo` toggles. Returns a short
/// human summary of what happened.
pub fn restore(cp: &Checkpoint, session: &str) -> Result<String, String> {
    let original = PathBuf::from(&cp.original);
    if cp.existed {
        let content = std::fs::read(&cp.backup).map_err(|e| format!("snapshot unreadable: {e}"))?;
        // Refuse to restore through a symlink: a re-pointed link would
        // otherwise have its live target overwritten with old bytes.
        if let Ok(m) = std::fs::symlink_metadata(&original)
            && m.file_type().is_symlink()
        {
            return Err(format!(
                "{} is a symlink — refusing to restore through it",
                original.display()
            ));
        }
        // Snapshot the current state before overwriting (redo-ability).
        if let Some(_guard) = std::fs::symlink_metadata(&original).ok().filter(|m| m.is_file()) {
            let _ = snapshot_file(&original, "undo", session);
        }
        if let Some(parent) = original.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
        }
        // Atomic write: temp file in the same directory + rename, so a
        // crash mid-restore never leaves a torn target.
        let tmp = original.with_extension(format!("nexus-restore-{}", uuid::Uuid::new_v4().simple()));
        std::fs::write(&tmp, content).map_err(|e| format!("{e}"))?;
        std::fs::rename(&tmp, &original).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{e}")
        })?;
    } else {
        // The file was created by the tool — undo removes it (after
        // snapshotting its current content so it can be re-applied).
        if std::fs::metadata(&original)
            .map(|m| m.is_file())
            .unwrap_or(false)
        {
            let _ = snapshot_file(&original, "undo", session);
        }
        match std::fs::remove_file(&original) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{e}")),
        }
    }
    Ok(summary_for(cp))
}

fn summary_for(cp: &Checkpoint) -> String {
    let target = &cp.original;
    if cp.existed {
        format!(
            "↩️ Restored `{target}` from the {} snapshot ({}). The overwritten state was snapshotted — run `/undo` again to re-apply.",
            cp.tool,
            cp.at.with_timezone(&chrono::Local).format("%H:%M:%S"),
        )
    } else {
        format!(
            "↩️ Removed `{target}` (it did not exist before the {} snapshot). Run `/undo` again to re-create it.",
            cp.tool,
        )
    }
}

/// Best-effort wipe of one session's checkpoints (e.g. `/new` hygiene is
/// intentionally NOT wired — checkpoints must survive the session they
/// belong to so `/sessions load` + `/undo` still work).
pub fn delete_all(session: &str) {
    let _guard = INDEX_LOCK.lock();
    let index = read_index(session);
    for cp in index {
        let _ = std::fs::remove_file(&cp.backup);
    }
    if let Some(p) = index_path(session) {
        let _ = std::fs::remove_file(p);
    }
}

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmpdir(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("nexus-ckpt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    /// HOME override for the duration of one test, serialized against every
    /// other `HOME`-dependent test in the process (see `test_support`).
    fn with_home<F: FnOnce()>(home: &Path, f: F) {
        crate::services::test_support::with_home(home, f)
    }

    #[test]
    fn snapshot_restore_roundtrip() {
        let home = tmpdir("home");
        let work = tmpdir("work");
        let file = work.join("src/lib.rs");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "fn main() {}").unwrap();

        with_home(&home, || {
            let cp = snapshot_file(&file, "edit_file", "sess-1").expect("snapshot taken");
            assert!(cp.existed);
            assert_eq!(cp.bytes, 12);
            assert!(Path::new(&cp.backup).is_file());

            // Agent mutates the file.
            fs::write(&file, "fn main() { println!(\"changed\"); }").unwrap();
            let msg = restore(&cp, "sess-1").expect("restore works");
            assert_eq!(fs::read_to_string(&file).unwrap(), "fn main() {}");
            assert!(msg.contains("Restored"));

            // The overwritten state was re-snapshotted → /undo toggles.
            let next = pop_latest("sess-1").expect("redo snapshot exists");
            assert_eq!(next.tool, "undo");
            restore(&next, "sess-1").unwrap();
            assert!(fs::read_to_string(&file).unwrap().contains("changed"));
        });
        let _ = fs::remove_dir_all(home);
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn created_file_undo_deletes_it() {
        let home = tmpdir("home2");
        let work = tmpdir("work2");
        let file = work.join("new.txt");
        with_home(&home, || {
            // No snapshot for a non-existent file.
            assert!(snapshot_file(&file, "write_file", "sess-2").is_none());
            // Agent creates the file…
            fs::write(&file, "created").unwrap();
            // …the undo marker is stored by the engine path below.
            let cp = Checkpoint {
                original: file.to_string_lossy().into_owned(),
                backup: String::new(),
                tool: "write_file".into(),
                at: Utc::now(),
                existed: false,
                bytes: 0,
            };
            let msg = restore(&cp, "sess-2").expect("delete-restore works");
            assert!(!file.exists());
            assert!(msg.contains("Removed"));
            // The pre-delete state was snapshotted for re-application.
            let redo = pop_latest("sess-2").expect("undo snapshot");
            restore(&redo, "sess-2").unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), "created");
        });
        let _ = fs::remove_dir_all(home);
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn ring_prune_keeps_newest_fifty() {
        let home = tmpdir("home3");
        let work = tmpdir("work3");
        let file = work.join("f.txt");
        with_home(&home, || {
            for i in 0..60 {
                fs::write(&file, format!("v{i}")).unwrap();
                snapshot_file(&file, "edit_file", "sess-3").unwrap();
            }
            let listed = list("sess-3");
            assert_eq!(listed.len(), MAX_PER_SESSION);
            // Newest first — and its backup actually exists on disk (the
            // collision-proof naming must not overwrite older backups).
            assert!(Path::new(&listed[0].backup).is_file());
            // Oldest backups were pruned out of the index…
            assert!(listed.iter().all(|cp| Path::new(&cp.backup).is_file()));
            assert_eq!(listed.len(), 50);
        });
        let _ = fs::remove_dir_all(home);
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn oversized_files_are_skipped() {
        let home = tmpdir("home4");
        let work = tmpdir("work4");
        let file = work.join("big.bin");
        with_home(&home, || {
            fs::write(&file, vec![0u8; (MAX_SNAPSHOT_BYTES + 1) as usize]).unwrap();
            assert!(snapshot_file(&file, "edit_file", "sess-4").is_none());
            assert!(list("sess-4").is_empty());
        });
        let _ = fs::remove_dir_all(home);
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn pop_latest_is_fifo_and_persists() {
        let home = tmpdir("home5");
        let work = tmpdir("work5");
        let a = work.join("a.txt");
        let b = work.join("b.txt");
        fs::write(&a, "A").unwrap();
        fs::write(&b, "B").unwrap();
        with_home(&home, || {
            snapshot_file(&a, "edit_file", "sess-5").unwrap();
            snapshot_file(&b, "write_file", "sess-5").unwrap();
            let first = pop_latest("sess-5").unwrap();
            assert_eq!(first.original, b.to_string_lossy());
            let second = pop_latest("sess-5").unwrap();
            assert_eq!(second.original, a.to_string_lossy());
            assert!(pop_latest("sess-5").is_none());
            // Index emptied on disk.
            assert!(list("sess-5").is_empty());
        });
        let _ = fs::remove_dir_all(home);
        let _ = fs::remove_dir_all(work);
    }
}
