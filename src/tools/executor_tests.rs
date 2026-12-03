//! Tests for the tool executor — port of `tools/executor.test.ts` plus the
//! `executeTool` permission-gate suite from `permission-service.test.ts`.
//!
//! Deviations from the TS suite (noted for parity review):
//! - TS asserts on `result.timedOut`/`result.aborted` fields; the locked
//!   `ToolResult` carries no such fields, so those assertions check the
//!   matching error strings (`Command timed out and was terminated`,
//!   `Command aborted by user`).
//! - The TS abort-signal test drives `AbortSignal`; here the external cancel
//!   is `CancellationToken` and is tested against `run_process` directly
//!   (`execute_tool` has no signal parameter in the locked signature).
//! - Tests originally rooted in `process.cwd()` (nexus-cli tree walks) use
//!   unique temp fixtures instead, with equivalent assertions.

use super::*;
use crate::types::{PermissionDecision, PermissionRequest};
use async_trait::async_trait;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

// ─── In-test permission gate ───────────────────────────────────────────

const ONCE: u8 = 0;
const ALWAYS: u8 = 1;
const NO: u8 = 2;

#[derive(Debug)]
struct TestGate {
    decision: u8,
    prompted: Arc<AtomicUsize>,
}

#[async_trait]
impl crate::types::PermissionGate for TestGate {
    async fn request(&self, _req: PermissionRequest) -> PermissionDecision {
        self.prompted.fetch_add(1, Ordering::SeqCst);
        match self.decision {
            ALWAYS => PermissionDecision::Always,
            NO => PermissionDecision::No,
            _ => PermissionDecision::Once,
        }
    }
}

/// Fire-and-forget gate for control-tool tests (never consulted — control
/// tools are ungated; the context just requires a non-None prompt).
struct AlwaysGate;

#[async_trait]
impl crate::types::PermissionGate for AlwaysGate {
    async fn request(&self, _req: PermissionRequest) -> PermissionDecision {
        PermissionDecision::Once
    }
}

fn gate_ctx(cwd: &Path, decision: u8) -> (ToolContext, Arc<AtomicUsize>) {
    let prompted = Arc::new(AtomicUsize::new(0));
    let gate = TestGate {
        decision,
        prompted: Arc::clone(&prompted),
    };
    (
        ToolContext {
            cwd: cwd.to_path_buf(),
            prompt: Arc::new(gate),
            // Control-tool tests never surface questions (no gate needed).
            questions: None,
            cancel: None,
        },
        prompted,
    )
}

/// Unique temp dir per test (mirrors the TS `randomUUID()` temp dirs).
fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-rs-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

async fn run_tool(name: &str, args: serde_json::Value) -> ToolResult {
    let (ctx, _) = gate_ctx(Path::new("/tmp"), ONCE);
    execute_tool(
        &ToolCall {
            name: name.into(),
            args,
        },
        &ctx,
    )
    .await
}

// ─── think_again (self-review control tool) ───────────────────────────

/// The control tool acks instantly and never touches the filesystem —
/// even a nonsensical cwd must not matter, and no gate prompt fires.
#[tokio::test]
async fn think_again_acks_without_touching_fs_or_gate() {
    let (ctx, prompted) = gate_ctx(Path::new("/definitely/not/a/real/dir"), ONCE);
    let result = execute_tool(
        &ToolCall {
            name: "think_again".into(),
            args: json!({ "reason": "verify edge cases in the parser" }),
        },
        &ctx,
    )
    .await;
    assert!(result.success, "{:?}", result.error);
    assert!(
        result
            .output
            .as_deref()
            .unwrap_or_default()
            .contains("Rethink round granted")
    );
    assert_eq!(
        prompted.load(Ordering::SeqCst),
        0,
        "control tool is ungated"
    );

    // Args are optional for the static ack (the engine rewrites them anyway).
    let bare = run_tool("think_again", json!({})).await;
    assert!(bare.success);
}

// ─── todo_write (task-list control tool) ──────────────────────────────

/// `todo_write` validates the list shape and returns the canonical ack; the
/// chat engine intercepts settled calls for state, so the executor itself
/// stays filesystem-free and ungated.
#[tokio::test]
async fn todo_write_validates_and_acks_canonically() {
    let (ctx, prompted) = gate_ctx(Path::new("/definitely/not/a/real/dir"), ONCE);
    let result = execute_tool(
        &ToolCall {
            name: "todo_write".into(),
            args: json!({
                "todos": [
                    { "content": "Fix SSE parser", "status": "completed", "activeForm": "Fixing SSE parser" },
                    { "content": "Add regression test", "status": "in_progress" },
                ]
            }),
        },
        &ctx,
    )
    .await;
    assert!(result.success, "{:?}", result.error);
    assert_eq!(
        result.output.as_deref(),
        Some(crate::services::todo::TODO_ACK),
        "the model must see the exact canonical ack"
    );
    assert_eq!(
        prompted.load(Ordering::SeqCst),
        0,
        "control tool is ungated"
    );

    // Shape errors are descriptive tool errors (the model retries).
    let missing = run_tool("todo_write", json!({})).await;
    assert!(!missing.success);
    assert!(
        missing
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("`todos` array")
    );

    let empty = run_tool("todo_write", json!({ "todos": [] })).await;
    assert!(!empty.success);
    assert!(empty.error.as_deref().unwrap_or_default().contains("empty"));

    let no_content = run_tool("todo_write", json!({ "todos": [{ "status": "pending" }] })).await;
    assert!(!no_content.success);
    assert!(
        no_content
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("item 0")
    );
}

// ─── ask_user (structured clarification control tool) ─────────────────

/// A parked question gate resolves with the user's picks and the executor
/// formats them into the compact answer sheet the model builds on.
#[tokio::test]
async fn ask_user_formats_answer_sheet_from_gate() {
    use crate::types::QuestionGate;
    struct ParkedGate;
    #[async_trait]
    impl QuestionGate for ParkedGate {
        async fn ask(&self, _req: crate::types::QuestionRequest) -> Option<Vec<String>> {
            Some(vec!["Postgres".into(), "".into()])
        }
    }
    let ctx = ToolContext {
        cwd: Path::new("/tmp").to_path_buf(),
        prompt: Arc::new(AlwaysGate),
        questions: Some(Arc::new(ParkedGate)),
        cancel: None,
    };
    let result = execute_tool(
        &ToolCall {
            name: "ask_user".into(),
            args: json!({
                "questions": [
                    {
                        "header": "Database",
                        "question": "Which database should the app use?",
                        "options": [
                            { "label": "SQLite", "description": "zero-config, embedded" },
                            { "label": "Postgres", "description": "production-grade" },
                        ],
                    },
                    {
                        "header": "Deploy",
                        "question": "Where should it deploy?",
                        "options": [
                            { "label": "Fly.io", "description": "containers" },
                            { "label": "Vercel", "description": "edge" },
                        ],
                        "multiSelect": false,
                    },
                ]
            }),
        },
        &ctx,
    )
    .await;
    assert!(result.success, "{:?}", result.error);
    let out = result.output.as_deref().unwrap_or_default();
    // The Deploy answer is empty → skipped, so only 1 of 2 was answered.
    assert!(out.contains("answered 1 of 2"), "{out}");
    assert!(out.contains("- Database: Postgres"), "{out}");
    assert!(out.contains("- Deploy: (skipped)"), "{out}");
    assert!(out.contains("do not re-ask"), "{out}");
}

/// Shape rejections: missing array, >4 questions, <2 options, empty labels —
/// each a descriptive error the model can correct. Headers clip at 12 chars.
#[tokio::test]
async fn ask_user_validates_shapes_and_clips_headers() {
    let ctx = ToolContext {
        cwd: Path::new("/tmp").to_path_buf(),
        prompt: Arc::new(AlwaysGate),
        questions: None,
        cancel: None,
    };

    // No gate at all (headless) → graceful degrade, never a hang.
    let degraded = execute_tool(
        &ToolCall {
            name: "ask_user".into(),
            args: json!({ "questions": [{ "header": "X", "question": "q?", "options": [{ "label": "a" }, { "label": "b" }] }] }),
        },
        &ctx,
    )
    .await;
    assert!(degraded.success);
    assert!(
        degraded
            .output
            .as_deref()
            .unwrap_or_default()
            .contains("State your assumptions explicitly")
    );

    let (ctx, prompted) = gate_ctx(Path::new("/tmp"), ONCE);
    async fn ask(args: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        execute_tool(
            &ToolCall {
                name: "ask_user".into(),
                args,
            },
            ctx,
        )
        .await
    }

    let missing = ask(json!({}), &ctx).await;
    assert!(!missing.success);
    assert!(
        missing
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("`questions` array")
    );

    let empty = ask(json!({ "questions": [] }), &ctx).await;
    assert!(!empty.success);
    assert!(
        empty
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("at least one question")
    );

    // 5 questions exceed the 4-question cap.
    let five: Vec<serde_json::Value> = (0..5)
        .map(|i| json!({ "header": format!("Q{i}"), "question": format!("q{i}?"), "options": [{ "label": "a" }, { "label": "b" }] }))
        .collect();
    let too_many = ask(json!({ "questions": five }), &ctx).await;
    assert!(!too_many.success);
    assert!(
        too_many
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("at most 4")
    );

    // One option is not a choice.
    let one_opt = ask(json!({ "questions": [{ "header": "X", "question": "q?", "options": [{ "label": "only" }] }] }), &ctx).await;
    assert!(!one_opt.success);
    assert!(one_opt.error.as_deref().unwrap_or_default().contains("2-4"));

    // Empty label → itemized error.
    let empty_label = ask(json!({ "questions": [{ "header": "X", "question": "q?", "options": [{ "label": "  " }, { "label": "b" }] }] }), &ctx).await;
    assert!(!empty_label.success);
    assert!(
        empty_label
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("option 0")
    );

    // Header clips to 12 chars (never splits a codepoint).
    struct CaptureGate(Arc<parking_lot::Mutex<Option<crate::types::QuestionRequest>>>);
    #[async_trait]
    impl crate::types::QuestionGate for CaptureGate {
        async fn ask(&self, req: crate::types::QuestionRequest) -> Option<Vec<String>> {
            *self.0.lock() = Some(req);
            Some(vec!["a".into()])
        }
    }
    let captured = Arc::new(parking_lot::Mutex::new(None));
    let cap_ctx = ToolContext {
        cwd: Path::new("/tmp").to_path_buf(),
        prompt: Arc::new(AlwaysGate),
        questions: Some(Arc::new(CaptureGate(captured.clone()))),
        cancel: None,
    };
    let long_header = "This header is way too long for a chip";
    let clipped = execute_tool(
        &ToolCall {
            name: "ask_user".into(),
            args: json!({ "questions": [{ "header": long_header, "question": "q?", "options": [{ "label": "a" }, { "label": "b" }] }] }),
        },
        &cap_ctx,
    )
    .await;
    assert!(clipped.success, "{:?}", clipped.error);
    let req = captured.lock().clone().expect("gate captured the request");
    assert_eq!(req.questions[0].header.chars().count(), 12);
    assert_eq!(prompted.load(Ordering::SeqCst), 0, "ask_user is ungated");
}

// ─── write_file / read_file ────────────────────────────────────────────

#[tokio::test]
async fn write_then_read_creates_and_reads_back() {
    let file = tmp_dir("writeread").join("test.txt");
    let write_res = run_tool(
        "write_file",
        json!({ "path": file, "content": "line 1\nline 2\nline 3" }),
    )
    .await;
    assert!(write_res.success, "{:?}", write_res.error);

    let read_res = run_tool("read_file", json!({ "path": file })).await;
    assert!(read_res.success, "{:?}", read_res.error);
    // read_file emits cat -n style numbered lines for edit anchoring
    assert!(
        read_res
            .output
            .as_deref()
            .unwrap_or("")
            .contains("1\tline 1")
    );
    assert!(
        read_res
            .output
            .as_deref()
            .unwrap_or("")
            .contains("2\tline 2")
    );
    assert!(
        read_res
            .output
            .as_deref()
            .unwrap_or("")
            .contains("3\tline 3")
    );
}

// ─── edit_file (single-line & multi-line) ──────────────────────────────

#[tokio::test]
async fn edit_performs_single_line_replacement() {
    let file = tmp_dir("edit").join("test.txt");
    run_tool(
        "write_file",
        json!({ "path": file, "content": "const status = \"pending\";\nconst count = 0;" }),
    )
    .await;

    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "const status = \"pending\";",
            "new_text": "const status = \"completed\";",
        }),
    )
    .await;

    assert!(edit_res.success, "{:?}", edit_res.error);
    assert!(
        edit_res
            .output
            .as_deref()
            .unwrap_or("")
            .contains("replaced 1 occurrence(s)")
    );

    let read_res = run_tool("read_file", json!({ "path": file })).await;
    let out = read_res.output.as_deref().unwrap_or("");
    assert!(out.contains("const status = \"completed\";"));
    assert!(out.contains("const count = 0;"));
}

#[tokio::test]
async fn edit_performs_multi_line_block_replacement() {
    let file = tmp_dir("edit").join("test.txt");
    let initial_code = [
        "function calculateTotal(items) {",
        "  let total = 0;",
        "  for (let i = 0; i < items.length; i++) {",
        "    total += items[i].price;",
        "  }",
        "  return total;",
        "}",
    ]
    .join("\n");

    run_tool(
        "write_file",
        json!({ "path": file, "content": initial_code }),
    )
    .await;

    let old_multi_line = [
        "  for (let i = 0; i < items.length; i++) {",
        "    total += items[i].price;",
        "  }",
    ]
    .join("\n");
    let new_multi_line = "  total = items.reduce((acc, item) => acc + item.price, 0);";

    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": old_multi_line,
            "new_text": new_multi_line,
        }),
    )
    .await;

    assert!(edit_res.success, "{:?}", edit_res.error);
    assert!(
        edit_res
            .output
            .as_deref()
            .unwrap_or("")
            .contains("3 line(s) → 1 line(s)")
    );

    let read_res = run_tool("read_file", json!({ "path": file })).await;
    let out = read_res.output.as_deref().unwrap_or("");
    assert!(out.contains("items.reduce"));
    assert!(!out.contains("for (let i = 0;"));
}

#[tokio::test]
async fn edit_handles_crlf_vs_lf_line_endings() {
    let file = tmp_dir("edit").join("test.txt");
    // Simulate file saved with Windows CRLF endings
    let crlf_content = "line 1\r\nline 2\r\nline 3\r\nline 4";
    run_tool(
        "write_file",
        json!({ "path": file, "content": crlf_content }),
    )
    .await;

    // Model sends standard Unix LF newlines
    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "line 2\nline 3",
            "new_text": "line 2 (modified)\nline 3 (modified)",
        }),
    )
    .await;

    assert!(edit_res.success, "{:?}", edit_res.error);
    assert!(
        edit_res
            .output
            .as_deref()
            .unwrap_or("")
            .contains("line endings normalized")
    );

    let read_res = run_tool("read_file", json!({ "path": file })).await;
    let out = read_res.output.as_deref().unwrap_or("");
    assert!(out.contains("line 2 (modified)"));
    assert!(out.contains("line 3 (modified)"));
}

#[tokio::test]
async fn edit_tolerates_trailing_whitespace_differences() {
    let file = tmp_dir("edit").join("test.txt");
    // File has trailing spaces on lines
    let content_with_spaces = "const a = 1;   \nconst b = 2; \nconst c = 3;";
    run_tool(
        "write_file",
        json!({ "path": file, "content": content_with_spaces }),
    )
    .await;

    // LLM sends clean lines without trailing spaces
    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "const a = 1;\nconst b = 2;",
            "new_text": "const a = 100;\nconst b = 200;",
        }),
    )
    .await;

    assert!(edit_res.success, "{:?}", edit_res.error);

    let read_res = run_tool("read_file", json!({ "path": file })).await;
    let out = read_res.output.as_deref().unwrap_or("");
    assert!(out.contains("const a = 100;"));
    assert!(out.contains("const b = 200;"));
}

#[tokio::test]
async fn edit_returns_informative_error_when_unmatched() {
    let file = tmp_dir("edit").join("test.txt");
    run_tool(
        "write_file",
        json!({ "path": file, "content": "const status = \"pending\";" }),
    )
    .await;

    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "non_existent_text_xyz",
            "new_text": "something_else",
        }),
    )
    .await;

    assert!(!edit_res.success);
    let err = edit_res.error.as_deref().unwrap_or("");
    assert!(err.contains("Could not find the exact text"));
    assert!(err.contains("non_existent_text_xyz"));
}

// ─── search_files (content and filename search) ────────────────────────

#[tokio::test]
async fn search_finds_files_by_content() {
    let dir = tmp_dir("search");
    std::fs::write(dir.join("a.rs"), "fn run_executor_here() {}\n").unwrap();
    std::fs::write(dir.join("b.txt"), "nothing to see\n").unwrap();

    let res = run_tool(
        "search_files",
        json!({
            "pattern": "run_executor_here",
            "path": dir,
            "content_search": true,
        }),
    )
    .await;

    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("a.rs"));
    assert!(out.contains("Found"));
}

#[tokio::test]
async fn search_finds_files_by_filename_pattern() {
    let dir = tmp_dir("search");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/executor.rs"), "// tool runner\n").unwrap();
    std::fs::write(dir.join("other.rs"), "//\n").unwrap();

    let res = run_tool(
        "search_files",
        json!({
            "pattern": "*executor.rs",
            "path": dir,
            "content_search": false,
        }),
    )
    .await;

    assert!(res.success, "{:?}", res.error);
    assert!(res.output.as_deref().unwrap_or("").contains("executor.rs"));
}

#[tokio::test]
async fn search_finds_files_by_fuzzy_substring_name() {
    let dir = tmp_dir("search");
    std::fs::write(dir.join("my_executor.rs"), "//\n").unwrap();
    std::fs::write(dir.join("README.md"), "doc\n").unwrap();

    let res = run_tool(
        "search_files",
        json!({
            "pattern": "executor",
            "path": dir,
        }),
    )
    .await;

    assert!(res.success, "{:?}", res.error);
    assert!(
        res.output
            .as_deref()
            .unwrap_or("")
            .contains("my_executor.rs")
    );
}

// ─── run_command & edge cases ──────────────────────────────────────────

#[tokio::test]
async fn run_command_executes_and_returns_stdout() {
    let res = run_tool("run_command", json!({ "command": "echo hello-nexus" })).await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("hello-nexus"));
    assert!(out.contains("Exit code: 0"));
    assert!(res.error.is_none());
}

#[tokio::test]
async fn run_command_reports_nonzero_exit_with_stderr() {
    let res = run_tool("run_command", json!({ "command": "echo boom >&2; exit 3" })).await;
    assert!(!res.success);
    assert!(
        res.error
            .as_deref()
            .unwrap_or("")
            .contains("Command exited with code 3")
    );
    assert!(res.output.as_deref().unwrap_or("").contains("boom"));
}

#[tokio::test]
async fn run_command_kills_runaway_commands() {
    let start = std::time::Instant::now();
    let res = run_tool(
        "run_command",
        json!({ "command": "sleep 60", "timeout": 2000 }),
    )
    .await;
    assert!(!res.success);
    assert!(res.error.as_deref().unwrap_or("").contains("timed out"));
    assert!(
        start.elapsed().as_millis() < 10_000,
        "elapsed {:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn run_command_does_not_hang_on_backgrounded_grandchildren() {
    let start = std::time::Instant::now();
    // The backgrounded `sleep 60 &` holds the pipes; the timer must resolve
    // the run instead of awaiting EOF forever.
    let res = run_tool(
        "run_command",
        json!({ "command": "sleep 60 &", "timeout": 2000 }),
    )
    .await;
    assert!(res.error.as_deref().unwrap_or("").contains("timed out"));
    assert!(
        start.elapsed().as_millis() < 10_000,
        "elapsed {:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn run_command_errors_on_missing_cwd() {
    let dir = tmp_dir("cwd");
    let res = run_tool(
        "run_command",
        json!({
            "command": "echo hi",
            "cwd": dir.join("missing-dir-xyz"),
        }),
    )
    .await;
    assert!(!res.success);
    assert!(res.error.is_some());
}

/// TS version drives `AbortSignal` through `executeTool`'s options; here the
/// external cancel path lives on `run_process` (CancellationToken).
#[tokio::test]
async fn external_abort_kills_the_process_group() {
    let token = CancellationToken::new();
    let short = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        short.cancel();
    });
    let opts = ProcessOpts {
        timeout_ms: 30_000,
        cancel: Some(token),
        ..ProcessOpts::default()
    };
    let start = std::time::Instant::now();
    let res = run_process(&["bash", "-c", "sleep 30"], &opts)
        .await
        .unwrap();
    assert!(res.aborted);
    assert!(!res.timed_out);
    assert_eq!(res.exit_code, -1);
    assert!(
        start.elapsed().as_millis() < 10_000,
        "elapsed {:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn run_process_with_timeout_helper_returns_exit_code_and_stdout() {
    let (code, stdout) = run_process_with_timeout("echo hi".into(), PathBuf::new(), 5000)
        .await
        .unwrap();
    assert_eq!(code, 0);
    assert_eq!(stdout.trim_end(), "hi");
}

// ─── write_file validation ─────────────────────────────────────────────

#[tokio::test]
async fn write_file_rejects_missing_content_argument() {
    let dir = tmp_dir("wvalid");
    let file = dir.join("tool-test.txt");
    let res = run_tool("write_file", json!({ "path": file })).await;
    assert!(!res.success);
    assert!(
        res.error
            .as_deref()
            .unwrap_or("")
            .contains("requires a string `content`")
    );
    assert!(!file.exists());
}

// ─── read_file limits ──────────────────────────────────────────────────

#[tokio::test]
async fn read_file_rejects_files_larger_than_512kb() {
    let dir = tmp_dir("rlimits");
    let big = dir.join("big.txt");
    std::fs::write(&big, "x".repeat(520_000)).unwrap();
    let res = run_tool("read_file", json!({ "path": big })).await;
    assert!(!res.success);
    assert!(res.error.as_deref().unwrap_or("").contains("too large"));
}

#[tokio::test]
async fn read_file_rejects_binary_files() {
    let dir = tmp_dir("rlimits");
    let bin = dir.join("blob.bin");
    let mut bytes = vec![0u8; 64];
    bytes[0] = 0x89;
    bytes[1] = 0x50;
    bytes[2] = 0x00; // NUL byte + magic
    std::fs::write(&bin, bytes).unwrap();
    let res = run_tool("read_file", json!({ "path": bin })).await;
    assert!(!res.success);
    assert!(res.error.as_deref().unwrap_or("").contains("binary"));
}

#[tokio::test]
async fn read_file_caps_very_long_text_output() {
    let dir = tmp_dir("rlimits");
    let long = dir.join("long.txt");
    // ~400KB of valid UTF-8 text (under the 512KB size gate)
    std::fs::write(&long, "a".repeat(400_000)).unwrap();
    let res = run_tool("read_file", json!({ "path": long })).await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("file truncated"));
    assert!(out.chars().count() < 100_000);
}

// ─── list_directory ────────────────────────────────────────────────────

#[tokio::test]
async fn list_directory_defaults_to_cwd() {
    // When `path` is omitted, `list_directory` uses `ctx.cwd`.
    let repo_root = std::env::current_dir().unwrap();
    let (ctx, _) = gate_ctx(&repo_root, ONCE);
    let res = execute_tool(
        &ToolCall {
            name: "list_directory".into(),
            args: json!({}),
        },
        &ctx,
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("Directory:"));
    // The project root definitely contains a Cargo.toml
    assert!(out.contains("Cargo.toml"));
}

#[tokio::test]
async fn list_directory_survives_broken_symlinks() {
    let dir = tmp_dir("broken");
    let link = dir.join("dangling");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.join("does-not-exist"), &link).unwrap();
    #[cfg(not(unix))]
    {
        let _ = &link;
        return;
    }
    let res = run_tool("list_directory", json!({ "path": dir })).await;
    assert!(res.success, "{:?}", res.error);
    assert!(
        res.output
            .as_deref()
            .unwrap_or("")
            .contains("[inaccessible]")
    );
}

// ─── read_file ranges ──────────────────────────────────────────────────

struct AgenticFixture {
    base: PathBuf,
}
impl AgenticFixture {
    fn new() -> Self {
        let base = tmp_dir("agentic");
        std::fs::create_dir_all(base.join("src/lib")).unwrap();
        std::fs::write(
            base.join("src/app.ts"),
            [
                "export function main() {",
                "  return \"alpha\";",
                "}",
                "export const beta = 2;",
                "export const gamma = 3;",
                "export const delta = 4;",
            ]
            .join("\n"),
        )
        .unwrap();
        std::fs::write(
            base.join("src/lib/util.ts"),
            "export const helper = () => \"alpha\";\n",
        )
        .unwrap();
        std::fs::write(
            base.join("README.md"),
            "# alpha docs\nbeta mentioned too.\n",
        )
        .unwrap();
        Self { base }
    }
}

#[tokio::test]
async fn read_file_offset_and_limit_ranges() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "read_file",
        json!({
            "path": f.base.join("src/app.ts"),
            "offset": 3,
            "limit": 2,
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("3\t}"));
    assert!(out.contains("4\texport const beta = 2;"));
    assert!(!out.contains("export function main"));
    assert!(out.contains("showing 3–4 of 6"));
}

#[tokio::test]
async fn read_file_offset_alone_reads_to_eof() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "read_file",
        json!({
            "path": f.base.join("src/app.ts"),
            "offset": 5,
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("5\texport const gamma = 3;"));
    assert!(out.contains("6\texport const delta = 4;"));
    assert!(!out.contains("export const beta"));
}

// ─── edit_file uniqueness enforcement ──────────────────────────────────

async fn write_dup(base: &Path) -> PathBuf {
    let file = base.join("dup-target.txt");
    std::fs::write(&file, "reset();\nload();\nreset();\nflush();\nreset();\n").unwrap();
    file
}

#[tokio::test]
async fn edit_refuses_ambiguous_edits() {
    let f = AgenticFixture::new();
    let dup = write_dup(&f.base).await;
    let res = run_tool(
        "edit_file",
        json!({
            "path": dup, "old_text": "reset();", "new_text": "purge();",
        }),
    )
    .await;
    assert!(!res.success);
    let err = res.error.as_deref().unwrap_or("");
    assert!(err.contains("3 times"));
    assert!(err.contains("replace_all"));
    // nothing was modified
    let read = run_tool("read_file", json!({ "path": dup })).await;
    assert!(read.output.as_deref().unwrap_or("").contains("reset();"));
}

#[tokio::test]
async fn edit_replace_all_replaces_every_occurrence() {
    let f = AgenticFixture::new();
    let dup = write_dup(&f.base).await;
    let res = run_tool(
        "edit_file",
        json!({
            "path": dup, "old_text": "reset();", "new_text": "purge();", "replace_all": true,
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    assert!(
        res.output
            .as_deref()
            .unwrap_or("")
            .contains("replaced 3 occurrence(s)")
    );
    let read = run_tool("read_file", json!({ "path": dup })).await;
    let out = read.output.as_deref().unwrap_or("");
    assert!(!out.contains("reset();"));
    assert!(out.contains("purge();"));
}

// ── Tier 3: trailing-whitespace-tolerant replace_all (back-to-front splice
// replaces every ORIGINAL anchor exactly once) ─────────────────────────────

#[tokio::test]
async fn edit_replace_all_trailing_ws_multi_anchor() {
    let f = AgenticFixture::new();
    let file = f.base.join("ws-multi.txt");
    // Three anchors, each with a different trailing-whitespace flavour —
    // the clean pattern matches nothing exactly, forcing tier 3.
    let content = "const a = 1;  \nmid();\nconst a = 1;\t\nmid();\nconst a = 1; \nmid();\n";
    std::fs::write(&file, content).unwrap();

    let res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "const a = 1;\nmid();",
            "new_text": "const b = 2;\nmid2();",
            "replace_all": true,
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(
        out.contains("replaced 3 occurrence(s) (replace_all, 3 occurrence(s))"),
        "{out}"
    );
    assert!(out.contains("with trailing whitespace tolerance"), "{out}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "const b = 2;\nmid2();\nconst b = 2;\nmid2();\nconst b = 2;\nmid2();\n",
    );
}

#[tokio::test]
async fn edit_replace_all_single_stripped_anchor() {
    let f = AgenticFixture::new();
    let file = f.base.join("ws-one.txt");
    std::fs::write(&file, "before\nconst a = 1;\t\nmid();\nafter\n").unwrap();

    let res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "const a = 1;\nmid();",
            "new_text": "const b = 2;\nmid2();",
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("replaced 1 occurrence(s)"), "{out}");
    assert!(out.contains("with trailing whitespace tolerance"), "{out}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "before\nconst b = 2;\nmid2();\nafter\n",
    );
}

#[tokio::test]
async fn edit_replace_all_anchor_sharing_is_replaced_exactly_once() {
    // Corner (fixed, documented over the TS sequential re-scan): the
    // replacement re-creates the stripped `old_text`, so the sequential
    // scan used to re-consume the freshly inserted pattern and skip the
    // SECOND original anchor (leaving its trailing whitespace + stray
    // blank line). Back-to-front original-anchored splices replace each
    // anchor exactly once.
    let f = AgenticFixture::new();
    let file = f.base.join("ws-recreate.txt");
    std::fs::write(&file, "a \nb\na\t\nb\n").unwrap();

    let res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "a\nb",
            "new_text": "a\nb\n",
            "replace_all": true,
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(
        out.contains("replaced 2 occurrence(s) (replace_all, 2 occurrence(s))"),
        "{out}"
    );
    // Each original anchor replaced exactly once (anchor 1's replacement
    // ["a","b",""] then anchor 2's); the sequential re-scan used to
    // re-consume the re-created first pattern and leave `a\t\nb` raw.
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "a\nb\n\na\nb\n\n");
}

#[tokio::test]
async fn edit_unique_edits_unaffected_by_gate() {
    let f = AgenticFixture::new();
    let dup = write_dup(&f.base).await;
    let res = run_tool(
        "edit_file",
        json!({
            "path": dup,
            "old_text": "load();\nreset();",
            "new_text": "load();\nreload();",
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    assert!(
        res.output
            .as_deref()
            .unwrap_or("")
            .contains("replaced 1 occurrence(s)")
    );
}

// ─── grep tool ─────────────────────────────────────────────────────────

#[tokio::test]
async fn grep_files_with_matches_default() {
    let f = AgenticFixture::new();
    let res = run_tool("grep", json!({ "pattern": "alpha", "path": f.base })).await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("src/app.ts"));
    assert!(out.contains("src/lib/util.ts"));
}

#[tokio::test]
async fn grep_content_mode_numbered_lines() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "grep",
        json!({
            "pattern": "beta", "path": f.base, "output_mode": "content",
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("README.md:2:"));
    assert!(out.contains("export const beta = 2;"));
}

#[tokio::test]
async fn grep_count_mode_per_file_counts() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "grep",
        json!({
            "pattern": "alpha", "path": f.base, "output_mode": "count",
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("src/app.ts: 1"));
    assert!(out.contains("src/lib/util.ts: 1"));
}

#[tokio::test]
async fn grep_honors_ignore_case() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "grep",
        json!({
            "pattern": "ALPHA", "path": f.base, "ignore_case": true,
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    assert!(res.output.as_deref().unwrap_or("").contains("src/app.ts"));
}

#[tokio::test]
async fn grep_case_sensitive_default_misses_uppercase() {
    let f = AgenticFixture::new();
    let res = run_tool("grep", json!({ "pattern": "ALPHA", "path": f.base })).await;
    assert!(res.success, "{:?}", res.error);
    assert!(res.output.as_deref().unwrap_or("").contains("No matches"));
}

#[tokio::test]
async fn grep_honors_glob_filter() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "grep",
        json!({
            "pattern": "alpha", "path": f.base, "glob": "*.ts",
        }),
    )
    .await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("src/app.ts"));
    assert!(!out.contains("README.md"));
}

// ─── glob tool ─────────────────────────────────────────────────────────

#[tokio::test]
async fn glob_matches_nested_patterns() {
    let f = AgenticFixture::new();
    let res = run_tool("glob", json!({ "pattern": "src/**/*.ts", "path": f.base })).await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.as_deref().unwrap_or("");
    assert!(out.contains("src/app.ts"));
    assert!(out.contains("src/lib/util.ts"));
}

#[tokio::test]
async fn glob_empty_success_for_non_matching_pattern() {
    let f = AgenticFixture::new();
    let res = run_tool("glob", json!({ "pattern": "**/*.rs", "path": f.base })).await;
    assert!(res.success, "{:?}", res.error);
    assert!(
        res.output
            .as_deref()
            .unwrap_or("")
            .contains("No files matching")
    );
}

#[tokio::test]
async fn glob_errors_on_nonexistent_base_directory() {
    let f = AgenticFixture::new();
    let res = run_tool(
        "glob",
        json!({ "pattern": "**/*", "path": f.base.join("gone") }),
    )
    .await;
    assert!(!res.success);
    assert!(res.error.as_deref().unwrap_or("").contains("not found"));
}

// ─── executeTool permission gate (port from permission-service.test.ts) ──

#[tokio::test]
async fn gate_write_file_runs_when_user_allows() {
    let dir = tmp_dir("gate");
    let file = dir.join("out.md");
    let (ctx, prompted) = gate_ctx(&dir, ONCE);
    let result = execute_tool(
        &ToolCall {
            name: "write_file".into(),
            args: json!({ "path": file, "content": "hello" }),
        },
        &ctx,
    )
    .await;
    assert!(result.success, "{:?}", result.error);
    assert_eq!(prompted.load(Ordering::SeqCst), 1);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap_or_default()
            .contains("hello")
    );
}

#[tokio::test]
async fn gate_write_file_is_denied_without_touching_path() {
    let dir = tmp_dir("gate");
    let file = dir.join("nope.md");
    let (ctx, _) = gate_ctx(&dir, NO);
    let result = execute_tool(
        &ToolCall {
            name: "write_file".into(),
            args: json!({ "path": file, "content": "nope" }),
        },
        &ctx,
    )
    .await;
    assert!(!result.success);
    assert!(
        result
            .error
            .as_deref()
            .unwrap_or("")
            .contains("Permission denied")
    );
    assert!(!file.exists());
}

#[tokio::test]
async fn gated_destructive_run_command_can_be_denied() {
    let (ctx, _prompted) = gate_ctx(Path::new("/tmp"), NO);
    let result = execute_tool(
        &ToolCall {
            name: "run_command".into(),
            args: json!({ "command": "rm -rf /tmp/xx" }),
        },
        &ctx,
    )
    .await;
    assert!(!result.success);
    assert!(
        result
            .error
            .as_deref()
            .unwrap_or("")
            .contains("Permission denied")
    );
}

#[tokio::test]
async fn gate_existing_always_grant_skips_prompt() {
    let dir = tmp_dir("gate");
    let file = dir.join("always.md");
    let target = file.to_string_lossy().into_owned();
    PERMISSIONS.grant_always("write_file", &target);
    // A gate that would deny everything — success proves the prompt was skipped.
    let (ctx, prompted) = gate_ctx(&dir, NO);
    let result = execute_tool(
        &ToolCall {
            name: "write_file".into(),
            args: json!({ "path": file, "content": "ok" }),
        },
        &ctx,
    )
    .await;
    let ok = result.success;
    let times_prompted = prompted.load(Ordering::SeqCst);
    // Clean up the persisted grant so the shared grants file stays tidy.
    PERMISSIONS.revoke_grant("write_file", &target);
    assert!(
        ok,
        "Always grant should skip the prompt: {:?}",
        result.error
    );
    assert_eq!(times_prompted, 0);
}

#[tokio::test]
async fn gate_harmless_run_command_never_prompts() {
    let (ctx, prompted) = gate_ctx(Path::new("/tmp"), NO);
    let result = execute_tool(
        &ToolCall {
            name: "run_command".into(),
            args: json!({ "command": "echo gate-ok" }),
        },
        &ctx,
    )
    .await;
    assert_eq!(prompted.load(Ordering::SeqCst), 0);
    assert!(result.success, "{:?}", result.error);
    assert!(result.output.as_deref().unwrap_or("").contains("gate-ok"));
}

#[tokio::test]
async fn unknown_tool_names_fail_fast() {
    let (ctx, prompted) = gate_ctx(Path::new("/tmp"), ONCE);
    let result = execute_tool(
        &ToolCall {
            name: "no_such_tool".into(),
            args: json!({}),
        },
        &ctx,
    )
    .await;
    assert!(!result.success);
    assert_eq!(result.error.as_deref(), Some("Unknown tool: no_such_tool"));
    assert_eq!(prompted.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn edit_tolerates_flexible_indentation() {
    let file = tmp_dir("edit-indent").join("code.rs");
    let initial = "fn main() {\n    let x = 1;\n    let y = 2;\n    println!(\"{}\", x + y);\n}\n";
    run_tool("write_file", json!({ "path": file, "content": initial })).await;

    // Model provides 2 spaces of indentation instead of 4 spaces
    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "let x = 1;\nlet y = 2;",
            "new_text": "let x = 10;\nlet y = 20;",
        }),
    )
    .await;

    assert!(edit_res.success, "{:?}", edit_res.error);
    let read_res = run_tool("read_file", json!({ "path": file })).await;
    let content = read_res.output.unwrap_or_default();
    assert!(content.contains("let x = 10;"));
    assert!(content.contains("let y = 20;"));
}

#[tokio::test]
async fn edit_diagnostic_shows_similar_lines() {
    let file = tmp_dir("edit-diag").join("sample.ts");
    let initial = "function calculateTotal(items: Item[]) {\n  let sum = 0;\n  for (const item of items) {\n    sum += item.price;\n  }\n  return sum;\n}\n";
    run_tool("write_file", json!({ "path": file, "content": initial })).await;

    // Model gets a line slightly wrong (e.g. wrong parameter name)
    let edit_res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "function calculateTotal(elements: Item[]) {\n  let sum = 0;\n",
            "new_text": "function calculateTotal(elements: Item[]) {\n  let sum = 10;\n",
        }),
    )
    .await;

    assert!(!edit_res.success);
    let err = edit_res.error.unwrap_or_default();
    assert!(err.contains("Could not find the exact text"));
    assert!(err.contains("Similar lines found at lines") || err.contains("calculateTotal"));
}

#[tokio::test]
async fn run_command_preserves_head_and_tail_on_truncation() {
    // Produce 120KB of lines
    let cmd = "python3 -c 'print(\"START_MARKER\"); [print(f\"line_{i}\") for i in range(3000)]; print(\"END_FAILURE_SUMMARY\")'";
    let res = run_tool("run_command", json!({ "command": cmd })).await;
    assert!(res.success, "{:?}", res.error);
    let out = res.output.unwrap_or_default();
    assert!(out.contains("START_MARKER"));
    assert!(out.contains("END_FAILURE_SUMMARY"));
}

#[test]
fn resolve_path_in_expands_tilde_and_joins_cwd() {
    let cwd = Path::new("/tmp/workspace-a");
    assert_eq!(resolve_path_in(cwd, "src/lib.rs"), cwd.join("src/lib.rs"));
    let home = dirs::home_dir().expect("home dir available");
    assert_eq!(resolve_path_in(cwd, "~"), home);
    assert_eq!(resolve_path_in(cwd, "~/proj/file.rs"), home.join("proj/file.rs"));
}

#[tokio::test]
async fn edit_file_rejects_identical_old_and_new_text() {
    let file = tmp_dir("edit-noop").join("noop.rs");
    run_tool("write_file", json!({ "path": file, "content": "fn a() {}\n" })).await;
    let res = run_tool(
        "edit_file",
        json!({
            "path": file,
            "old_text": "fn a() {}",
            "new_text": "fn a() {}",
        }),
    )
    .await;
    assert!(!res.success);
    assert!(
        res.error
            .as_deref()
            .unwrap_or("")
            .contains("identical")
    );
}

#[tokio::test]
async fn data_visualize_validates_schemas_and_returns_interactive_fences() {
    // Valid chart without embedded `type`/`title` in data JSON gets enriched & validated.
    let valid = run_tool(
        "data_visualize",
        json!({
            "chart_type": "bar",
            "title": "Latency",
            "data": r#"{"labels":["P50","P95"],"series":[{"name":"ms","values":[12,48]}]}"#,
        }),
    )
    .await;
    assert!(valid.success, "{:?}", valid.error);
    let out = valid.output.as_deref().unwrap_or("");
    assert!(out.contains("Include the fenced block below verbatim"));
    assert!(out.contains("```chart"));
    assert!(out.contains("\"type\": \"bar\""));

    // Invalid series length returns actionable self-healing error.
    let bad_chart = run_tool(
        "data_visualize",
        json!({
            "chart_type": "line",
            "title": "Mismatch",
            "data": r#"{"labels":["A","B"],"series":[{"name":"S","values":[1]}]}"#,
        }),
    )
    .await;
    assert!(!bad_chart.success);
    assert!(
        bad_chart
            .error
            .as_deref()
            .unwrap_or("")
            .contains("length_mismatch")
    );

    // Invalid mermaid header rejected cleanly.
    let bad_mermaid = run_tool(
        "data_visualize",
        json!({
            "chart_type": "mermaid",
            "title": "Flow",
            "data": "not a valid mermaid diagram",
        }),
    )
    .await;
    assert!(!bad_mermaid.success);
    assert!(
        bad_mermaid
            .error
            .as_deref()
            .unwrap_or("")
            .contains("Mermaid")
    );
}

#[tokio::test]
async fn manage_process_starts_logs_lists_and_stops_cleanly() {
    let dir = tmp_dir("proc-mgr");
    let (ctx, prompted) = gate_ctx(&dir, ONCE);

    // `start` is permission-gated (once)
    let started = execute_tool(
        &ToolCall {
            name: "manage_process".into(),
            args: json!({ "action": "start", "command": "echo managed_ok; sleep 5" }),
        },
        &ctx,
    )
    .await;
    assert!(started.success, "{:?}", started.error);
    assert_eq!(prompted.load(Ordering::SeqCst), 1);
    let out = started.output.unwrap_or_default();
    let id = out
        .split("id=")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .expect("process id printed")
        .to_string();

    // `logs` and `list` do not re-trigger the permission gate
    let logs = execute_tool(
        &ToolCall {
            name: "manage_process".into(),
            args: json!({ "action": "logs", "id": id, "tail": 10 }),
        },
        &ctx,
    )
    .await;
    assert!(logs.success, "{:?}", logs.error);
    assert!(logs.output.as_deref().unwrap_or("").contains("managed_ok"));

    let list = execute_tool(
        &ToolCall {
            name: "manage_process".into(),
            args: json!({ "action": "list" }),
        },
        &ctx,
    )
    .await;
    assert!(list.success, "{:?}", list.error);
    assert!(list.output.as_deref().unwrap_or("").contains(&id));

    let stopped = execute_tool(
        &ToolCall {
            name: "manage_process".into(),
            args: json!({ "action": "stop", "id": id }),
        },
        &ctx,
    )
    .await;
    assert!(stopped.success, "{:?}", stopped.error);
    assert_eq!(prompted.load(Ordering::SeqCst), 1, "only start is gated");
}

#[tokio::test]
async fn run_code_executes_python_cpp_and_javascript_in_isolated_sandbox() {
    let dir = tmp_dir("run-code-sandbox");
    let (ctx, prompted) = gate_ctx(&dir, ONCE);

    // 1. Python: exact unit conversion 77.4 ft -> meters (ungated)
    let py = execute_tool(
        &ToolCall {
            name: "run_code".into(),
            args: json!({
                "language": "python",
                "code": "feet = 77.4\nmeters = feet * 0.3048\nprint(f'{meters:.5f} m')\n",
            }),
        },
        &ctx,
    )
    .await;
    assert!(py.success, "{:?}", py.error);
    assert_eq!(prompted.load(Ordering::SeqCst), 0, "run_code must be ungated");
    let py_out = py.output.as_deref().unwrap_or("");
    assert!(py_out.contains("23.59152 m"), "{py_out}");

    // 2. C++: compile + run with stdin
    let cpp = execute_tool(
        &ToolCall {
            name: "run_code".into(),
            args: json!({
                "language": "cpp",
                "code": "#include <iostream>\n#include <iomanip>\nint main(){ double ft; if(std::cin>>ft) std::cout<<std::fixed<<std::setprecision(5)<<(ft*0.3048)<<\" m\\n\"; return 0; }\n",
                "stdin": "77.4\n",
            }),
        },
        &ctx,
    )
    .await;
    assert!(cpp.success, "{:?} | {:?}", cpp.error, cpp.output);
    let cpp_out = cpp.output.as_deref().unwrap_or("");
    assert!(cpp_out.contains("23.59152 m"), "{cpp_out}");

    // 3. C++ compile failure returns compiler diagnostics cleanly
    let cpp_bad = execute_tool(
        &ToolCall {
            name: "run_code".into(),
            args: json!({
                "language": "c++",
                "code": "int main() { return missing_symbol; }",
            }),
        },
        &ctx,
    )
    .await;
    assert!(!cpp_bad.success);
    assert!(
        cpp_bad.error.as_deref().unwrap_or("").contains("compilation failed"),
        "{:?}",
        cpp_bad.error
    );
    assert!(
        cpp_bad.output.as_deref().unwrap_or("").contains("missing_symbol"),
        "{:?}",
        cpp_bad.output
    );

    // 4. JavaScript execution (prefers Bun when installed; falls back to Node)
    let js = execute_tool(
        &ToolCall {
            name: "run_code".into(),
            args: json!({
                "language": "javascript",
                "code": "const res = (77.4 * 0.3048).toFixed(5);\nconsole.log(`${res} m`);\n",
            }),
        },
        &ctx,
    )
    .await;
    assert!(js.success, "{:?} | {:?}", js.error, js.output);
    let js_out = js.output.as_deref().unwrap_or("");
    assert!(js_out.contains("23.59152 m"), "{js_out}");
    let runtimes = crate::tools::executor::detect_code_runtimes();
    if runtimes.bun.is_some() {
        assert!(js_out.contains("Language: javascript (bun)"), "{js_out}");
    }

    // 4b. CommonJS + stdin works on preferred JS runtime (Bun or Node)
    let js_stdin = execute_tool(
        &ToolCall {
            name: "run_code".into(),
            args: json!({
                "language": "js",
                "code": "const fs = require('fs');\nconst v = Number(fs.readFileSync(0, 'utf8').trim());\nconsole.log((v * 0.3048).toFixed(5));\n",
                "stdin": "77.4\n",
            }),
        },
        &ctx,
    )
    .await;
    assert!(js_stdin.success, "{:?} | {:?}", js_stdin.error, js_stdin.output);
    assert!(js_stdin.output.as_deref().unwrap_or("").contains("23.59152"));

    // 5. Validation rejects unsupported language / empty code
    let bad_lang = execute_tool(
        &ToolCall {
            name: "run_code".into(),
            args: json!({ "language": "cobol", "code": "DISPLAY 'HI'." }),
        },
        &ctx,
    )
    .await;
    assert!(!bad_lang.success);
    assert!(bad_lang.error.unwrap_or_default().contains("Unsupported run_code language"));

    // Workspace directory remains completely clean (temp sandbox used and cleaned up)
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[tokio::test]
async fn run_code_enforces_timeout_on_infinite_loops() {
    let res = run_tool(
        "run_code",
        json!({
            "language": "python",
            "code": "while True:\n    pass\n",
            "timeout_ms": 1000,
        }),
    )
    .await;
    assert!(!res.success);
    assert!(
        res.error.as_deref().unwrap_or("").contains("timed out"),
        "{:?}",
        res.error
    );
}

#[test]
fn detect_code_runtimes_prefers_bun_over_node() {
    use crate::tools::executor::CodeRuntimeStatus;
    use std::path::PathBuf;

    let both = CodeRuntimeStatus {
        python: Some(PathBuf::from("/usr/bin/python3")),
        cpp: Some(PathBuf::from("/usr/bin/g++")),
        bun: Some(PathBuf::from("/home/user/.bun/bin/bun")),
        node: Some(PathBuf::from("/usr/bin/node")),
    };
    assert_eq!(both.preferred_js(), Some(Path::new("/home/user/.bun/bin/bun")));

    let node_only = CodeRuntimeStatus {
        python: None,
        cpp: None,
        bun: None,
        node: Some(PathBuf::from("/usr/bin/node")),
    };
    assert_eq!(node_only.preferred_js(), Some(Path::new("/usr/bin/node")));

    let local = crate::tools::executor::detect_code_runtimes();
    assert!(local.python.is_some(), "python3 expected on machine");
    assert!(local.cpp.is_some(), "g++ expected on machine");
    assert!(local.preferred_js().is_some(), "bun or node expected on machine");
}
