//! Post-edit auto-verification hooks.
//!
//! Automatically runs formatters, linters, or typecheckers after mutating edits
//! and feeds compiler diagnostics back into the model context immediately.

use std::path::Path;
use std::time::Duration;
use tokio::process::Command;

pub struct VerificationResult {
    pub passed: bool,
    pub command: String,
    pub output: String,
}

/// Run an automated verification hook after a file modification.
pub async fn run_post_edit_verification(workspace: &Path, modified_file: &Path) -> Option<VerificationResult> {
    // 1. Check for Rust workspace
    if workspace.join("Cargo.toml").exists() {
        let ext = modified_file.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext == "rs" {
            return run_command_hook(workspace, "cargo check --message-format=short").await;
        }
    }

    // 2. Check for TypeScript / JavaScript workspace
    if workspace.join("package.json").exists() {
        let ext = modified_file.extension().and_then(|e| e.to_str()).unwrap_or("");
        if matches!(ext, "ts" | "tsx" | "js" | "jsx") {
            // Check for tsconfig
            if workspace.join("tsconfig.json").exists() {
                // If bun is available, use bun x tsc --noEmit, or npx tsc --noEmit
                return run_command_hook(workspace, "npx tsc --noEmit").await;
            }
        }
    }

    // 3. Check for Python workspace
    if workspace.join("pyproject.toml").exists() || workspace.join("requirements.txt").exists() {
        let ext = modified_file.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext == "py" {
            return run_command_hook(workspace, "python3 -m py_compile").await;
        }
    }

    None
}

async fn run_command_hook(cwd: &Path, cmd_str: &str) -> Option<VerificationResult> {
    let mut parts = cmd_str.split_whitespace();
    let prog = parts.next()?;
    let args: Vec<&str> = parts.collect();

    let child = Command::new(prog)
        .args(&args)
        .current_dir(cwd)
        .output();

    let output_res = tokio::time::timeout(Duration::from_secs(10), child).await.ok()?;
    let output = output_res.ok()?;

    let passed = output.status.success();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}\n{stderr}").trim().to_string();

    Some(VerificationResult {
        passed,
        command: cmd_str.to_string(),
        output: combined,
    })
}
