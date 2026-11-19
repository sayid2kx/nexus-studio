//! Managed Background Process Runner.
//!
//! Spawns long-running dev servers, watchers, and tasks in detached process
//! groups, captures streaming output into ring buffers, and provides lifecycle controls.

use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

pub const MAX_LOG_BUFFER_LINES: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProcessStatus {
    Running,
    Exited(i32),
    Killed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub id: String,
    pub command: String,
    pub pid: u32,
    pub started_at: DateTime<Utc>,
    pub status: ProcessStatus,
}

struct ProcessEntry {
    info: ProcessInfo,
    logs: Arc<RwLock<VecDeque<String>>>,
    pgid: i32,
}

pub struct BackgroundProcessManager {
    processes: RwLock<HashMap<String, ProcessEntry>>,
}

impl Default for BackgroundProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundProcessManager {
    pub fn new() -> Self {
        Self {
            processes: RwLock::new(HashMap::new()),
        }
    }

    /// Spawn a command in a detached process group.
    pub async fn spawn(&self, command_str: &str, cwd: &Path) -> Result<ProcessInfo, String> {
        let mut cmd = tokio::process::Command::new("bash");
        cmd.arg("-c")
            .arg(command_str)
            .current_dir(cwd)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn process: {e}"))?;
        let pid = child.id().unwrap_or(0);
        let pgid = pid as i32;

        let id = uuid::Uuid::new_v4().to_string();
        let logs = Arc::new(RwLock::new(VecDeque::with_capacity(MAX_LOG_BUFFER_LINES)));

        let info = ProcessInfo {
            id: id.clone(),
            command: command_str.to_string(),
            pid,
            started_at: Utc::now(),
            status: ProcessStatus::Running,
        };

        // Stream stdout into ring buffer
        if let Some(stdout) = child.stdout.take() {
            let logs_clone = Arc::clone(&logs);
            tokio::spawn(async move {
                let mut reader = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let mut buf = logs_clone.write();
                    if buf.len() >= MAX_LOG_BUFFER_LINES {
                        buf.pop_front();
                    }
                    buf.push_back(line);
                }
            });
        }

        // Stream stderr into ring buffer
        if let Some(stderr) = child.stderr.take() {
            let logs_clone = Arc::clone(&logs);
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let mut buf = logs_clone.write();
                    if buf.len() >= MAX_LOG_BUFFER_LINES {
                        buf.pop_front();
                    }
                    buf.push_back(format!("[stderr] {line}"));
                }
            });
        }

        self.processes.write().insert(
            id.clone(),
            ProcessEntry {
                info: info.clone(),
                logs,
                pgid,
            },
        );

        // Wait for child in background to update status
        let id_for_wait = id.clone();
        tokio::spawn(async move {
            let status = child.wait().await;
            let code = status.map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
            let mgr = &PROCESS_MANAGER;
            if let Some(entry) = mgr.processes.write().get_mut(&id_for_wait) {
                if entry.info.status == ProcessStatus::Running {
                    entry.info.status = ProcessStatus::Exited(code);
                }
            }
        });

        Ok(info)
    }

    /// Retrieve tail logs for a background process.
    pub fn get_logs(&self, id: &str, tail: Option<usize>) -> Option<Vec<String>> {
        let guard = self.processes.read();
        let entry = guard.get(id)?;
        let logs_guard = entry.logs.read();
        let limit = tail.unwrap_or(100).min(logs_guard.len());
        let skip = logs_guard.len().saturating_sub(limit);
        Some(logs_guard.iter().skip(skip).cloned().collect())
    }

    /// Terminate a background process group.
    pub async fn stop(&self, id: &str) -> Result<(), String> {
        let pgid = {
            let mut guard = self.processes.write();
            let entry = guard.get_mut(id).ok_or_else(|| format!("Process '{id}' not found"))?;
            entry.info.status = ProcessStatus::Killed;
            entry.pgid
        };

        #[cfg(unix)]
        if pgid > 0 {
            let _ = tokio::process::Command::new("kill")
                .args(["-TERM", "--", &format!("-{pgid}")])
                .output()
                .await;

            tokio::time::sleep(std::time::Duration::from_millis(200)).await;

            let _ = tokio::process::Command::new("kill")
                .args(["-KILL", "--", &format!("-{pgid}")])
                .output()
                .await;
        }

        Ok(())
    }

    /// List all tracked processes.
    pub fn list(&self) -> Vec<ProcessInfo> {
        self.processes
            .read()
            .values()
            .map(|e| e.info.clone())
            .collect()
    }
}

pub static PROCESS_MANAGER: Lazy<BackgroundProcessManager> =
    Lazy::new(BackgroundProcessManager::new);

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn spawns_and_captures_logs_and_stops() {
        let mgr = BackgroundProcessManager::new();
        let cwd = std::env::current_dir().unwrap();

        let info = mgr
            .spawn("echo 'hello from bg'; sleep 5", &cwd)
            .await
            .expect("spawn succeeded");

        assert_eq!(info.status, ProcessStatus::Running);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

        let logs = mgr.get_logs(&info.id, Some(10)).expect("logs found");
        assert!(logs.iter().any(|l| l.contains("hello from bg")));

        mgr.stop(&info.id).await.expect("stop succeeded");
        let list = mgr.list();
        let stopped = list.iter().find(|p| p.id == info.id).unwrap();
        assert_eq!(stopped.status, ProcessStatus::Killed);
    }
}
