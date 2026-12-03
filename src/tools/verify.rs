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
            let bunx = crate::tools::executor::resolve_runtime_binary(&["bunx"])
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "bunx".to_string());
            return run_command_hook(
                &ts_root,
                &bunx,
                &["tsc", "--noEmit"],
                "bunx tsc --noEmit",
                Duration::from_secs(15),
            )
            .await;
        }
        let npx = crate::tools::executor::resolve_runtime_binary(&["npx"])
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "npx".to_string());
        return run_command_hook(
            &ts_root,
            &npx,
            &["tsc", "--noEmit"],
            "npx tsc --noEmit",
            Duration::from_secs(15),
        )
        .await;
    }

    // 3. Python file (compile-check the specific modified file even without pyproject.toml)
    if ext == "py" {
        let abs_file = if modified_file.is_absolute() {
            modified_file.to_path_buf()
        } else {
            workspace.join(modified_file)
        };
        if let Some(py_bin) = crate::tools::executor::resolve_runtime_binary(&["python3", "python"]) {
            let py_root = find_project_root(workspace, modified_file, |d| {
                d.join("pyproject.toml").exists()
                    || d.join("requirements.txt").exists()
                    || d.join("setup.py").exists()
            })
            .or_else(|| abs_file.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| workspace.to_path_buf());
            let py_str = py_bin.to_string_lossy().into_owned();
            let file_arg = abs_file.to_string_lossy().into_owned();
            let display_cmd = format!("python3 -m py_compile {}", modified_file.display());
            return run_command_hook(
                &py_root,
                &py_str,
                &["-m", "py_compile", &file_arg],
                &display_cmd,
                Duration::from_secs(8),
            )
            .await;
        }
    }

    // 4. Shell script syntax check (`bash -n`)
    if matches!(ext.as_str(), "sh" | "bash") {
        let abs_file = if modified_file.is_absolute() {
            modified_file.to_path_buf()
        } else {
            workspace.join(modified_file)
        };
        if let Some(bash_bin) = crate::tools::executor::resolve_runtime_binary(&["bash"]) {
            let bash_str = bash_bin.to_string_lossy().into_owned();
            let file_arg = abs_file.to_string_lossy().into_owned();
            let display_cmd = format!("bash -n {}", modified_file.display());
            return run_command_hook(
                workspace,
                &bash_str,
                &["-n", &file_arg],
                &display_cmd,
                Duration::from_secs(5),
            )
            .await;
        }
    }

    // 5. JSON syntax validation (fast in-process check)
    if ext == "json" {
        let abs_file = if modified_file.is_absolute() {
            modified_file.to_path_buf()
        } else {
            workspace.join(modified_file)
        };
        if let Ok(raw) = tokio::fs::read_to_string(&abs_file).await {
            let display_cmd = format!("json validate {}", modified_file.display());
            return match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(_) => Some(VerificationResult {
                    passed: true,
                    command: display_cmd,
                    output: String::new(),
                }),
                Err(e) => Some(VerificationResult {
                    passed: false,
                    command: display_cmd,
                    output: format!("Invalid JSON: {e}"),
                }),
            };
        }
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
        // Works even without pyproject.toml or requirements.txt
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

        let ok_json = dir.join("config.json");
        std::fs::write(&ok_json, "{\"ok\": true}\n").unwrap();
        let json_ok = run_post_edit_verification(&dir, &ok_json)
            .await
            .expect("json verified");
        assert!(json_ok.passed);

        let bad_json = dir.join("broken.json");
        std::fs::write(&bad_json, "{\"ok\": }").unwrap();
        let json_bad = run_post_edit_verification(&dir, &bad_json)
            .await
            .expect("broken json verified");
        assert!(!json_bad.passed);
        assert!(json_bad.output.contains("Invalid JSON"));

        let bad_sh = dir.join("broken.sh");
        std::fs::write(&bad_sh, "if true; then\n  echo hi\n").unwrap();
        if let Some(sh_bad) = run_post_edit_verification(&dir, &bad_sh).await {
            assert!(!sh_bad.passed, "unclosed bash block should fail bash -n");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
