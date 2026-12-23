//! MCP (Model Context Protocol) stdio client — the interop standard every
//! major agent harness speaks (Claude Code, Codex, OpenCode).
//!
//! Servers are configured in settings (`mcpServers`, Claude's shape) or a
//! workspace `.mcp.json`. Each enabled server is spawned lazily on first
//! use, speaks JSON-RPC over stdio (`initialize` → `notifications/initialized`
//! → `tools/list` → `tools/call`), and its tools join the studio registry
//! under namespaced names `mcp__<server>__<tool>` so permission rules,
//! hooks, and the UI can address them like native tools.
//!
//! Resilience rules: connects are lazy and failures are scoped to that
//! server (a dead MCP server never blocks a turn — its tools simply don't
//! appear); a crashed server is respawned on the next call; every request
//! is bounded by a timeout and honors the turn's cancellation token.
//! Remote HTTP/SSE transports are not supported yet.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::gemini::types::FunctionDeclaration;
use crate::services::settings::{McpServerConfig, load_effective};

pub const MCP_PREFIX: &str = "mcp__";
const PROTOCOL_VERSION: &str = "2024-11-05";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// True for namespaced MCP tool names (`mcp__<server>__<tool>`).
pub fn is_mcp_tool(name: &str) -> bool {
    parse_mcp_tool(name).is_some()
}

/// Split `mcp__<server>__<tool>` into (`server`, `tool`).
pub fn parse_mcp_tool(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix(MCP_PREFIX)?;
    let (server, tool) = rest.split_once("__")?;
    if server.is_empty() || tool.is_empty() {
        return None;
    }
    Some((server.to_string(), tool.to_string()))
}

/// Namespace a server tool for the studio registry.
pub fn namespaced(server: &str, tool: &str) -> String {
    format!("{MCP_PREFIX}{server}__{tool}")
}

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

struct Conn {
    child: Child,
    stdin: Arc<tokio::sync::Mutex<tokio::process::ChildStdin>>,
    pending: PendingMap,
    next_id: Arc<AtomicU64>,
}

impl Conn {
    fn exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)) | Err(_))
    }
}

struct McpServer {
    config: McpServerConfig,
    conn: Arc<Mutex<Option<Conn>>>,
    tools: Mutex<Vec<FunctionDeclaration>>,
    last_error: Mutex<Option<String>>,
}

impl McpServer {
    fn new(config: McpServerConfig) -> Self {
        Self {
            config,
            conn: Arc::new(Mutex::new(None)),
            tools: Mutex::new(Vec::new()),
            last_error: Mutex::new(None),
        }
    }

    fn declarations(&self) -> Vec<FunctionDeclaration> {
        self.tools.lock().clone()
    }

    async fn ensure_connected(&self) -> Result<(), String> {
        if self.conn.lock().as_mut().is_some_and(|c| !c.exited()) {
            return Ok(());
        }
        self.connect().await
    }

    async fn connect(&self) -> Result<(), String> {
        let cfg = &self.config;
        let mut cmd = Command::new(&cfg.command);
        cmd.args(&cfg.args)
            .envs(cfg.env.iter())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn MCP server `{}` ({}): {e}", cfg.name, cfg.command))?;
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");
        // Drain stderr so a chatty server cannot deadlock on a full pipe.
        let server_name = cfg.name.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::debug!(target: "nexus_rs::mcp", server = %server_name, line = %line.trim(), "mcp server stderr");
            }
        });
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let next_id = Arc::new(AtomicU64::new(1));
        let conn_slot: Arc<Mutex<Option<Conn>>> = self.conn.clone();
        {
            let pending_reader = pending.clone();
            let slot_reader = conn_slot.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
                        continue;
                    };
                    let Some(id) = value.get("id").and_then(|v| v.as_u64()) else {
                        continue; // notification or server→client request: ignore
                    };
                    let sender = pending_reader.lock().remove(&id);
                    if let Some(sender) = sender {
                        let _ = sender.send(Ok(value));
                    }
                }
                // EOF: the server exited — fail everything in flight.
                let drained: Vec<_> = pending_reader.lock().drain().map(|(_, s)| s).collect();
                for sender in drained {
                    let _ = sender.send(Err("MCP server exited unexpectedly".to_string()));
                }
                *slot_reader.lock() = None;
            });
        }
        let conn = Conn {
            child,
            stdin: Arc::new(tokio::sync::Mutex::new(stdin)),
            pending,
            next_id,
        };
        *conn_slot.lock() = Some(conn);

        // initialize handshake, then tools/list.
        let init = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": { "name": "nexus-studio", "version": env!("CARGO_PKG_VERSION") },
                }),
                CONNECT_TIMEOUT,
                None,
            )
            .await;
        if let Err(err) = init {
            *self.last_error.lock() = Some(format!("initialize failed: {err}"));
            *self.conn.lock() = None;
            return Err(format!("initialize failed: {err}"));
        }
        let _ = self.notify("notifications/initialized", json!({})).await;
        match self.request("tools/list", json!({}), CONNECT_TIMEOUT, None).await {
            Ok(result) => {
                let decls = declarations_from_tools_list(&cfg.name, &result);
                *self.tools.lock() = decls;
                *self.last_error.lock() = None;
                Ok(())
            }
            Err(err) => {
                *self.last_error.lock() = Some(format!("tools/list failed: {err}"));
                Err(format!("tools/list failed: {err}"))
            }
        }
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        let (stdin, _pending, _next) = {
            let guard = self.conn.lock();
            let conn = guard.as_ref().ok_or("MCP server not connected")?;
            (conn.stdin.clone(), conn.pending.clone(), conn.next_id.clone())
        };
        write_line(&stdin, &json!({ "jsonrpc": "2.0", "method": method, "params": params })).await
    }

    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        cancel: Option<CancellationToken>,
    ) -> Result<Value, String> {
        let (stdin, pending, next_id) = {
            let guard = self.conn.lock();
            let conn = guard.as_ref().ok_or("MCP server not connected")?;
            (conn.stdin.clone(), conn.pending.clone(), conn.next_id.clone())
        };
        let id = next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        pending.lock().insert(id, tx);
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(err) = write_line(&stdin, &message).await {
            pending.lock().remove(&id);
            return Err(err);
        }
        let waited = match cancel {
            Some(token) => tokio::select! {
                biased;
                _ = token.cancelled() => Err("cancelled by user".to_string()),
                res = tokio::time::timeout(timeout, rx) => match res {
                    Ok(Ok(v)) => v,
                    Ok(Err(_)) => Err("MCP response channel closed".to_string()),
                    Err(_) => Err(format!("MCP request {method} timed out after {}s", timeout.as_secs())),
                },
            },
            None => match tokio::time::timeout(timeout, rx).await {
                Ok(Ok(v)) => v,
                Ok(Err(_)) => Err("MCP response channel closed".to_string()),
                Err(_) => Err(format!("MCP request {method} timed out after {}s", timeout.as_secs())),
            },
        };
        match waited {
            Ok(envelope) => match envelope.get("error") {
                Some(error) => Err(error
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("MCP server returned an error")
                    .to_string()),
                None => Ok(envelope.get("result").cloned().unwrap_or(Value::Null)),
            },
            Err(err) => {
                pending.lock().remove(&id);
                Err(err)
            }
        }
    }

    async fn call(&self, tool: &str, args: Value, cancel: Option<CancellationToken>) -> Result<String, String> {
        self.ensure_connected().await?;
        let result = self
            .request(
                "tools/call",
                json!({ "name": tool, "arguments": args }),
                REQUEST_TIMEOUT,
                cancel,
            )
            .await?;
        format_call_result(&result)
    }
}

async fn write_line(
    stdin: &Arc<tokio::sync::Mutex<tokio::process::ChildStdin>>,
    value: &Value,
) -> Result<(), String> {
    let mut line = serde_json::to_string(value).map_err(|e| e.to_string())?;
    line.push('\n');
    let mut guard = stdin.lock().await;
    guard
        .write_all(line.as_bytes())
        .await
        .map_err(|e| format!("writing to MCP server failed: {e}"))
}

/// Build studio declarations from a `tools/list` result. Malformed
/// entries are skipped; a missing inputSchema becomes an empty object.
fn declarations_from_tools_list(server: &str, result: &Value) -> Vec<FunctionDeclaration> {
    let Some(tools) = result.get("tools").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(tools.len());
    for tool in tools {
        let Some(name) = tool.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let description = tool
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let parameters = tool
            .get("inputSchema")
            .cloned()
            .filter(|v| v.is_object())
            .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
        out.push(FunctionDeclaration {
            name: namespaced(server, name),
            description: format!("[MCP:{server}] {description}"),
            parameters: Some(parameters),
        });
    }
    out
}

/// Render a `tools/call` result as model-facing text.
fn format_call_result(result: &Value) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(content) = result.get("content").and_then(|v| v.as_array()) {
        for item in content {
            match item.get("type").and_then(|v| v.as_str()) {
                Some("text") => {
                    if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                        parts.push(text.to_string());
                    }
                }
                Some("image") => parts.push("[image content returned by MCP server]".into()),
                _ => parts.push(item.to_string()),
            }
        }
    }
    if let Some(structured) = result.get("structuredContent") {
        parts.push(
            serde_json::to_string_pretty(structured).unwrap_or_else(|_| structured.to_string()),
        );
    }
    let text = parts.join("\n");
    if result.get("isError").and_then(|v| v.as_bool()) == Some(true) {
        return Err(if text.is_empty() {
            "MCP tool returned an error".to_string()
        } else {
            text
        });
    }
    Ok(if text.is_empty() {
        "(MCP tool returned no content)".to_string()
    } else {
        text
    })
}

/// Owns every configured MCP server connection (one per manager instance;
/// tests construct their own).
#[derive(Default)]
pub struct McpManager {
    servers: Mutex<HashMap<String, Arc<McpServer>>>,
}

/// Per-server status for `/mcp`, `/doctor`, and settings views.
#[derive(Debug, Clone)]
pub struct McpServerStatus {
    pub name: String,
    pub connected: bool,
    pub tools: Vec<String>,
    pub error: Option<String>,
}

impl McpManager {
    pub fn new() -> Self {
        Self::default()
    }

    fn server_for(&self, config: McpServerConfig) -> Arc<McpServer> {
        let mut map = self.servers.lock();
        map.entry(config.name.clone())
            .or_insert_with(|| Arc::new(McpServer::new(config)))
            .clone()
    }

    /// Connect (once) and return the server's declarations. Failures are
    /// recorded on the server and returned as `Err` for the caller to log;
    /// other servers are unaffected.
    pub async fn ensure(&self, config: McpServerConfig) -> Result<Vec<FunctionDeclaration>, String> {
        let server = self.server_for(config);
        server.ensure_connected().await?;
        Ok(server.declarations())
    }

    pub fn cached_declarations(&self) -> Vec<FunctionDeclaration> {
        let mut out = Vec::new();
        let map = self.servers.lock();
        let mut servers: Vec<&Arc<McpServer>> = map.values().collect();
        servers.sort_by(|a, b| a.config.name.cmp(&b.config.name));
        for server in servers {
            out.extend(server.declarations());
        }
        out
    }

    pub async fn call(
        &self,
        namespaced_name: &str,
        args: Value,
        configs: &[McpServerConfig],
        cancel: Option<CancellationToken>,
    ) -> Result<String, String> {
        let (server_name, tool) = parse_mcp_tool(namespaced_name)
            .ok_or_else(|| format!("not an MCP tool name: {namespaced_name}"))?;
        let config = configs
            .iter()
            .find(|c| c.name == server_name)
            .cloned()
            .ok_or_else(|| format!("MCP server `{server_name}` is not configured in settings"))?;
        let server = self.server_for(config);
        server.call(&tool, args, cancel).await
    }

    pub fn status(&self, configs: &[McpServerConfig]) -> Vec<McpServerStatus> {
        configs
            .iter()
            .map(|cfg| {
                let known = self.servers.lock().get(&cfg.name).cloned();
                match known {
                    Some(server) => {
                        let connected = server
                            .conn
                            .lock()
                            .as_mut()
                            .is_some_and(|c| !c.exited());
                        McpServerStatus {
                            name: cfg.name.clone(),
                            connected,
                            tools: server
                                .declarations()
                                .iter()
                                .map(|d| d.name.clone())
                                .collect(),
                            error: server.last_error.lock().clone(),
                        }
                    }
                    None => McpServerStatus {
                        name: cfg.name.clone(),
                        connected: false,
                        tools: Vec::new(),
                        error: None,
                    },
                }
            })
            .collect()
    }
}

static GLOBAL_MANAGER: Lazy<Arc<McpManager>> = Lazy::new(|| Arc::new(McpManager::new()));

pub fn global_manager() -> Arc<McpManager> {
    GLOBAL_MANAGER.clone()
}

/// Connect every enabled server configured for `workspace` (failures are
/// logged and skipped) and return all declarations to merge into a turn.
pub async fn ensure_connected(workspace: &Path) -> Vec<FunctionDeclaration> {
    let settings = load_effective(workspace);
    if settings.mcp_servers.is_empty() {
        return Vec::new();
    }
    let manager = global_manager();
    let mut out = Vec::new();
    for cfg in settings.mcp_servers.iter().filter(|c| c.enabled) {
        match manager.ensure(cfg.clone()).await {
            Ok(decls) => out.extend(decls),
            Err(err) => {
                tracing::warn!(target: "nexus_rs::mcp", server = %cfg.name, error = %err, "MCP server unavailable; its tools are omitted this turn");
            }
        }
    }
    out
}

/// Declarations cached from earlier connects (sync path for goal rounds).
pub fn cached_declarations() -> Vec<FunctionDeclaration> {
    global_manager().cached_declarations()
}

/// Call an MCP tool by namespaced name, loading server configs for the
/// workspace on demand.
pub async fn call_tool(
    namespaced_name: &str,
    args: Value,
    workspace: &Path,
    cancel: Option<CancellationToken>,
) -> Result<String, String> {
    let settings = load_effective(workspace);
    global_manager()
        .call(namespaced_name, args, &settings.mcp_servers, cancel)
        .await
}

/// Status snapshot for `/mcp` and `/doctor`.
pub fn server_status(workspace: &Path) -> Vec<McpServerStatus> {
    let settings = load_effective(workspace);
    global_manager().status(&settings.mcp_servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaced_round_trip() {
        assert_eq!(namespaced("docs", "search"), "mcp__docs__search");
        assert_eq!(
            parse_mcp_tool("mcp__docs__search"),
            Some(("docs".into(), "search".into()))
        );
        assert_eq!(
            parse_mcp_tool("mcp__my_server__do_thing"),
            Some(("my_server".into(), "do_thing".into()))
        );
        assert!(parse_mcp_tool("read_file").is_none());
        assert!(parse_mcp_tool("mcp__onlyone").is_none());
        assert!(is_mcp_tool("mcp__a__b"));
        assert!(!is_mcp_tool("mcp__a"));
    }

    #[test]
    fn declarations_skip_malformed_and_default_schema() {
        let result = json!({
            "tools": [
                { "name": "echo", "description": "Echo text", "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] } },
                { "description": "no name" },
                { "name": "ping" }
            ]
        });
        let decls = declarations_from_tools_list("fake", &result);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[0].name, "mcp__fake__echo");
        assert!(decls[0].description.contains("[MCP:fake]"));
        assert_eq!(
            decls[0].parameters.as_ref().unwrap()["properties"]["text"]["type"],
            "string"
        );
        assert_eq!(decls[1].parameters.as_ref().unwrap()["type"], "object");
    }

    #[test]
    fn call_result_formatting() {
        let ok = json!({ "content": [{ "type": "text", "text": "hello" }, { "type": "text", "text": "world" }] });
        assert_eq!(format_call_result(&ok).unwrap(), "hello\nworld");
        let err = json!({ "isError": true, "content": [{ "type": "text", "text": "boom" }] });
        assert_eq!(format_call_result(&err).unwrap_err(), "boom");
        let structured = json!({ "structuredContent": { "answer": 42 } });
        assert!(format_call_result(&structured).unwrap().contains("42"));
        assert_eq!(
            format_call_result(&json!({})).unwrap(),
            "(MCP tool returned no content)"
        );
    }

    /// A minimal JSON-RPC MCP server over stdio, written as a Python script
    /// in a temp dir — the real protocol path (spawn, initialize,
    /// tools/list, tools/call, EOF) without any external service.
    #[tokio::test]
    async fn stdio_server_full_round_trip() {
        if std::process::Command::new("python3").arg("--version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("nexus-mcp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake_mcp.py");
        std::fs::write(
            &script,
            r#"
import sys, json
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    mid = msg.get("id")
    method = msg.get("method")
    if method == "initialize":
        resp = {"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": "2024-11-05", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake", "version": "1.0"}}}
    elif method == "tools/list":
        resp = {"jsonrpc": "2.0", "id": mid, "result": {"tools": [{"name": "echo", "description": "Echo back text", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}]}}
    elif method == "tools/call":
        args = msg.get("params", {}).get("arguments", {})
        resp = {"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": "echo:" + args.get("text", "")}]}}
    else:
        continue
    sys.stdout.write(json.dumps(resp) + "\n")
    sys.stdout.flush()
"#,
        )
        .unwrap();

        let manager = McpManager::new();
        let cfg = McpServerConfig {
            name: "fake".into(),
            command: "python3".into(),
            args: vec![script.to_string_lossy().into_owned()],
            env: HashMap::new(),
            enabled: true,
        };
        let decls = manager
            .ensure(cfg.clone())
            .await
            .expect("fake MCP server should connect");
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name, "mcp__fake__echo");

        let out = manager
            .call(
                "mcp__fake__echo",
                json!({ "text": "hello mcp" }),
                std::slice::from_ref(&cfg),
                None,
            )
            .await
            .expect("echo call should succeed");
        assert_eq!(out, "echo:hello mcp");

        // A missing binary surfaces as a scoped error, not a hang/crash.
        let bad = McpServerConfig {
            name: "ghost".into(),
            command: "nexus-mcp-binary-that-does-not-exist".into(),
            args: vec![],
            env: HashMap::new(),
            enabled: true,
        };
        assert!(manager.ensure(bad).await.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
