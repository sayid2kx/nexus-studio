//! Post-edit auto-verification hooks.
//!
//! Automatically runs formatters, linters, or typecheckers after mutating edits
//! and feeds compiler diagnostics back into the model context immediately.

use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

const MAX_DIAGNOSTIC_CHARS: usize = 4_000;

pub struct VerificationResult {
    pub passed: bool,
    pub command: String,
    pub output: String,
}

/// Find the nearest ancestor directory (up to `workspace`, inclusive) where
/// `predicate` holds.
fn find_project_root(workspace: &Path, modified_file: &Path, predicate: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let abs_file = if modified_file.is_absolute() {
        modified_file.to_path_buf()
    } else {
        workspace.join(modified_file)
    };
    let mut dir = abs_file.parent().map(Path::to_path_buf);
    while let Some(current) = dir {
        if predicate(&current) {
            return Some(current);
        }
        if current == workspace {
            break;
        }
        dir = current.parent().map(Path::to_path_buf);
    }
    if predicate(workspace) {
        Some(workspace.to_path_buf())
    } else {
        None
    }
}

/// Run an automated verification hook after a file modification.
pub async fn run_post_edit_verification(
    workspace: &Path,
    modified_file: &Path,
) -> Option<VerificationResult> {
    let ext = modified_file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // 1. Rust workspace (nearest Cargo.toml)
    if ext == "rs"
        && let Some(rust_root) = find_project_root(workspace, modified_file, |d| d.join("Cargo.toml").exists())
    {
        return run_command_hook(
            &rust_root,
            "cargo",
            &["check", "--message-format=short"],
            "cargo check --message-format=short",
            Duration::from_secs(25),
        )
        .await;
    }

    // 2. TypeScript / JavaScript workspace (nearest package.json + tsconfig.json)
    if matches!(ext.as_str(), "ts" | "tsx" | "js" | "jsx")
        && let Some(ts_root) = find_project_root(workspace, modified_file, |d| {
            d.join("package.json").exists() && d.join("tsconfig.json").exists()
        })
    {
        let has_bun = ts_root.join("bun.lock").exists() || ts_root.join("bun.lockb").exists();
        if has_bun {
            return run_command_hook(
                &ts_root,
                "bunx",
                &["tsc", "--noEmit"],
                "bunx tsc --noEmit",
                Duration::from_secs(15),
            )
            .await;
        }
        return run_command_hook(
            &ts_root,
            "npx",
            &["tsc", "--noEmit"],
            "npx tsc --noEmit",
            Duration::from_secs(15),
        )
        .await;
    }

    // 3. Python workspace (compile-check the specific modified file)
    if ext == "py"
        && let Some(py_root) = find_project_root(workspace, modified_file, |d| {
            d.join("pyproject.toml").exists() || d.join("requirements.txt").exists()
        })
    {
        let abs_file = if modified_file.is_absolute() {
            modified_file.to_path_buf()
        } else {
            workspace.join(modified_file)
        };
        let file_arg = abs_file.to_string_lossy().into_owned();
        let display_cmd = format!("python3 -m py_compile {}", modified_file.display());
        return run_command_hook(
            &py_root,
            "python3",
            &["-m", "py_compile", &file_arg],
            &display_cmd,
            Duration::from_secs(8),
        )
        .await;
    }

    None
}

async fn run_command_hook(
    cwd: &Path,
    prog: &str,
    args: &[&str],
    display_cmd: &str,
    timeout: Duration,
) -> Option<VerificationResult> {
    let child = Command::new(prog)
        .args(args)
        .current_dir(cwd)
        .output();

    let output_res = tokio::time::timeout(timeout, child).await.ok()?;
    let output = output_res.ok()?;

    let passed = output.status.success();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}\n{stderr}").trim().to_string();
    let capped = if combined.chars().count() > MAX_DIAGNOSTIC_CHARS {
        let head: String = combined.chars().take(MAX_DIAGNOSTIC_CHARS).collect();
        format!("{head}\n... [diagnostics truncated]")
    } else {
        combined
    };

    Some(VerificationResult {
        passed,
        command: display_cmd.to_string(),
        output: capped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_project_root_resolves_nested_webui_tsconfig() {
        let cwd = std::env::current_dir().unwrap();
        let nested = cwd.join("webui/components/Composer.tsx");
        let root = find_project_root(&cwd, &nested, |d| {
            d.join("package.json").exists() && d.join("tsconfig.json").exists()
        });
        assert_eq!(root, Some(cwd.join("webui")));
    }

    #[tokio::test]
    async fn python_post_edit_verification_checks_modified_file() {
        let dir = std::env::temp_dir().join(format!("nexus-verify-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("requirements.txt"), "").unwrap();
        let ok_py = dir.join("ok.py");
        std::fs::write(&ok_py, "x = 1 + 2\n").unwrap();
        if let Some(res) = run_post_edit_verification(&dir, &ok_py).await {
            assert!(res.passed, "valid python file should pass: {}", res.output);
            assert!(res.command.contains("py_compile"));
        }

        let bad_py = dir.join("bad.py");
        std::fs::write(&bad_py, "def broken(:\n").unwrap();
        if let Some(res) = run_post_edit_verification(&dir, &bad_py).await {
            assert!(!res.passed, "syntax error python file should fail");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
