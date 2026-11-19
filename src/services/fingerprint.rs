//! Project fingerprinting and stack detection.
//!
//! Detects language, stack, package managers, and exact commands for build,
//! test, lint, format, and dev server execution. Caches results in `.nexus/project.json`.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFingerprint {
    pub stack: String,
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_manager: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lint_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev_command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detected_frameworks: Vec<String>,
}

impl ProjectFingerprint {
    /// Formats the auto-detected stack and commands into an instruction block
    /// for system prompt injection.
    pub fn format_prompt_block(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("\n## Project Tooling & Commands (Auto-Detected)\n");
        out.push_str(&format!("- **Stack**: {}\n", self.stack));
        if let Some(ref pm) = self.package_manager {
            out.push_str(&format!("- **Package Manager**: `{pm}`\n"));
        }
        if let Some(ref cmd) = self.build_command {
            out.push_str(&format!("- **Build**: `{cmd}`\n"));
        }
        if let Some(ref cmd) = self.test_command {
            out.push_str(&format!("- **Test**: `{cmd}`\n"));
        }
        if let Some(ref cmd) = self.lint_command {
            out.push_str(&format!("- **Lint**: `{cmd}`\n"));
        }
        if let Some(ref cmd) = self.format_command {
            out.push_str(&format!("- **Format**: `{cmd}`\n"));
        }
        if let Some(ref cmd) = self.dev_command {
            out.push_str(&format!("- **Dev Server**: `{cmd}`\n"));
        }
        if !self.detected_frameworks.is_empty() {
            out.push_str(&format!(
                "- **Frameworks / Libraries**: {}\n",
                self.detected_frameworks.join(", ")
            ));
        }
        out.push_str(
            "Use these verified commands directly for tests and builds. \
             Do NOT ask the user how to run tests or build the project.\n",
        );
        out
    }
}

/// Detect project stack and commands by inspecting files in the workspace.
pub async fn detect_project(workspace: &Path) -> ProjectFingerprint {
    // 1. Rust project
    if workspace.join("Cargo.toml").exists() {
        let mut frameworks = Vec::new();
        if let Ok(content) = tokio::fs::read_to_string(workspace.join("Cargo.toml")).await {
            for framework in &["tokio", "axum", "actix-web", "serde", "sqlx", "diesel"] {
                if content.contains(framework) {
                    frameworks.push(framework.to_string());
                }
            }
        }
        return ProjectFingerprint {
            stack: "Rust (Cargo)".into(),
            language: "rust".into(),
            package_manager: Some("cargo".into()),
            build_command: Some("cargo build".into()),
            test_command: Some("cargo test".into()),
            lint_command: Some("cargo clippy".into()),
            format_command: Some("cargo fmt --check".into()),
            dev_command: Some("cargo run".into()),
            detected_frameworks: frameworks,
        };
    }

    // 2. Node / TypeScript / JavaScript project
    if workspace.join("package.json").exists() {
        let pm = if workspace.join("bun.lockb").exists() || workspace.join("bun.lock").exists() {
            "bun"
        } else if workspace.join("pnpm-lock.yaml").exists() {
            "pnpm"
        } else if workspace.join("yarn.lock").exists() {
            "yarn"
        } else {
            "npm"
        };

        let mut frameworks = Vec::new();
        let mut build_cmd = Some(format!("{pm} run build"));
        let mut test_cmd = Some(if pm == "bun" { "bun test".into() } else { format!("{pm} test") });
        let mut lint_cmd = Some(format!("{pm} run lint"));
        let mut dev_cmd = Some(if pm == "bun" { "bun dev".into() } else { format!("{pm} run dev") });

        if let Ok(content) = tokio::fs::read_to_string(workspace.join("package.json")).await {
            if let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Some(scripts) = pkg.get("scripts").and_then(|s| s.as_object()) {
                    if !scripts.contains_key("build") {
                        build_cmd = None;
                    }
                    if !scripts.contains_key("test") && pm != "bun" {
                        test_cmd = None;
                    }
                    if !scripts.contains_key("lint") {
                        lint_cmd = None;
                    }
                    if !scripts.contains_key("dev") {
                        dev_cmd = None;
                    }
                }

                let check_deps = |key: &str, frameworks: &mut Vec<String>| {
                    if let Some(deps) = pkg.get(key).and_then(|d| d.as_object()) {
                        for name in &["next", "react", "vue", "svelte", "express", "tailwindcss", "typescript"] {
                            if deps.contains_key(*name) && !frameworks.iter().any(|f| f == name) {
                                frameworks.push(name.to_string());
                            }
                        }
                    }
                };
                check_deps("dependencies", &mut frameworks);
                check_deps("devDependencies", &mut frameworks);
            }
        }

        let is_ts = workspace.join("tsconfig.json").exists();
        let stack = if frameworks.iter().any(|f| f == "next") {
            if is_ts { "Next.js (TypeScript)" } else { "Next.js (JavaScript)" }
        } else if is_ts {
            "TypeScript (Node)"
        } else {
            "JavaScript (Node)"
        };

        return ProjectFingerprint {
            stack: stack.into(),
            language: if is_ts { "typescript" } else { "javascript" }.into(),
            package_manager: Some(pm.into()),
            build_command: build_cmd,
            test_command: test_cmd,
            lint_command: lint_cmd,
            format_command: Some(format!("{pm} run format")),
            dev_command: dev_cmd,
            detected_frameworks: frameworks,
        };
    }

    // 3. Python project
    if workspace.join("pyproject.toml").exists() || workspace.join("requirements.txt").exists() {
        return ProjectFingerprint {
            stack: "Python".into(),
            language: "python".into(),
            package_manager: Some(if workspace.join("poetry.lock").exists() {
                "poetry".into()
            } else if workspace.join("uv.lock").exists() {
                "uv".into()
            } else {
                "pip".into()
            }),
            build_command: None,
            test_command: Some("pytest".into()),
            lint_command: Some("ruff check".into()),
            format_command: Some("black --check .".into()),
            dev_command: Some("python3 main.py".into()),
            detected_frameworks: Vec::new(),
        };
    }

    // 4. Go project
    if workspace.join("go.mod").exists() {
        return ProjectFingerprint {
            stack: "Go".into(),
            language: "go".into(),
            package_manager: Some("go".into()),
            build_command: Some("go build ./...".into()),
            test_command: Some("go test ./...".into()),
            lint_command: Some("go vet ./...".into()),
            format_command: Some("gofmt -l .".into()),
            dev_command: Some("go run .".into()),
            detected_frameworks: Vec::new(),
        };
    }

    // Default unknown
    ProjectFingerprint {
        stack: "Generic Workspace".into(),
        language: "unknown".into(),
        package_manager: None,
        build_command: None,
        test_command: None,
        lint_command: None,
        format_command: None,
        dev_command: None,
        detected_frameworks: Vec::new(),
    }
}

/// Load cached fingerprint from `.nexus/project.json`, or detect and save.
pub async fn load_or_detect(workspace: &Path) -> ProjectFingerprint {
    let nexus_dir = workspace.join(".nexus");
    let cache_file = nexus_dir.join("project.json");

    if let Ok(content) = tokio::fs::read_to_string(&cache_file).await {
        if let Ok(fingerprint) = serde_json::from_str::<ProjectFingerprint>(&content) {
            return fingerprint;
        }
    }

    let detected = detect_project(workspace).await;
    let _ = tokio::fs::create_dir_all(&nexus_dir).await;
    if let Ok(json_str) = serde_json::to_string_pretty(&detected) {
        let _ = tokio::fs::write(&cache_file, json_str).await;
    }

    detected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn detects_current_rust_workspace() {
        let cwd = std::env::current_dir().unwrap();
        let fp = detect_project(&cwd).await;
        assert_eq!(fp.language, "rust");
        assert_eq!(fp.package_manager.as_deref(), Some("cargo"));
        assert_eq!(fp.build_command.as_deref(), Some("cargo build"));
        assert_eq!(fp.test_command.as_deref(), Some("cargo test"));
        assert!(fp.detected_frameworks.contains(&"tokio".to_string()));

        let block = fp.format_prompt_block();
        assert!(block.contains("Project Tooling & Commands (Auto-Detected)"));
        assert!(block.contains("cargo test"));
    }
}
