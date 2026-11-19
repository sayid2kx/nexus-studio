//! Multi-language source code symbol outline parser.
//!
//! Extracts functions, classes, structs, traits, interfaces, enums, and types
//! across Rust, TypeScript, JavaScript, Python, Go, and Java to help models
//! and users navigate source files without slurping entire contents.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Struct,
    Trait,
    Interface,
    Enum,
    Type,
    Constant,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: SymbolKind,
    pub line: usize,
    pub signature: String,
}

// Pre-compiled regex patterns for efficient symbol extraction without repeated recompilation
static RUST_FN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:const\s+)?fn\s+([a-zA-Z0-9_]+)\s*(<[^>]*>)?\s*\(([^)]*)\)").unwrap());
static RUST_STRUCT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+([a-zA-Z0-9_]+)").unwrap());
static RUST_ENUM: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?enum\s+([a-zA-Z0-9_]+)").unwrap());
static RUST_TRAIT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?trait\s+([a-zA-Z0-9_]+)").unwrap());
static RUST_TYPE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?type\s+([a-zA-Z0-9_]+)").unwrap());

static TS_FN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:export\s+)?(?:async\s+)?function\s+([a-zA-Z0-9_]+)\s*(<[^>]*>)?\s*\(([^)]*)\)").unwrap());
static TS_CLASS: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:export\s+)?(?:abstract\s+)?class\s+([a-zA-Z0-9_]+)").unwrap());
static TS_INTERFACE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:export\s+)?interface\s+([a-zA-Z0-9_]+)").unwrap());
static TS_TYPE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:export\s+)?type\s+([a-zA-Z0-9_]+)\s*=").unwrap());
static TS_CONST_ARROW: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*(?:export\s+)?const\s+([a-zA-Z0-9_]+)\s*=\s*(?:async\s*)?\([^)]*\)\s*=>").unwrap());

static PY_DEF: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^(?:\s*)def\s+([a-zA-Z0-9_]+)\s*\(([^)]*)\)").unwrap());
static PY_CLASS: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^class\s+([a-zA-Z0-9_]+)").unwrap());

static GO_FN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^func\s+(?:\([^)]*\)\s+)?([a-zA-Z0-9_]+)\s*\(([^)]*)\)").unwrap());
static GO_TYPE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^type\s+([a-zA-Z0-9_]+)\s+(struct|interface)").unwrap());

/// Extract symbols from source file text given its extension.
pub fn extract_symbols(content: &str, ext: &str) -> Vec<SymbolInfo> {
    let mut symbols = Vec::new();
    let lines: Vec<&str> = content.lines().collect();

    match ext.to_lowercase().as_str() {
        "rs" => {
            extract_with_pattern(&lines, &RUST_FN, SymbolKind::Function, &mut symbols);
            extract_with_pattern(&lines, &RUST_STRUCT, SymbolKind::Struct, &mut symbols);
            extract_with_pattern(&lines, &RUST_ENUM, SymbolKind::Enum, &mut symbols);
            extract_with_pattern(&lines, &RUST_TRAIT, SymbolKind::Trait, &mut symbols);
            extract_with_pattern(&lines, &RUST_TYPE, SymbolKind::Type, &mut symbols);
        }
        "ts" | "tsx" | "js" | "jsx" => {
            extract_with_pattern(&lines, &TS_FN, SymbolKind::Function, &mut symbols);
            extract_with_pattern(&lines, &TS_CLASS, SymbolKind::Class, &mut symbols);
            extract_with_pattern(&lines, &TS_INTERFACE, SymbolKind::Interface, &mut symbols);
            extract_with_pattern(&lines, &TS_TYPE, SymbolKind::Type, &mut symbols);
            extract_with_pattern(&lines, &TS_CONST_ARROW, SymbolKind::Function, &mut symbols);
        }
        "py" => {
            extract_with_pattern(&lines, &PY_DEF, SymbolKind::Function, &mut symbols);
            extract_with_pattern(&lines, &PY_CLASS, SymbolKind::Class, &mut symbols);
        }
        "go" => {
            extract_with_pattern(&lines, &GO_FN, SymbolKind::Function, &mut symbols);
            extract_with_pattern(&lines, &GO_TYPE, SymbolKind::Type, &mut symbols);
        }
        _ => {
            // General fallback
            extract_with_pattern(&lines, &TS_FN, SymbolKind::Function, &mut symbols);
        }
    }

    symbols.sort_by_key(|s| s.line);
    symbols
}

fn extract_with_pattern(
    lines: &[&str],
    regex: &Regex,
    kind: SymbolKind,
    out: &mut Vec<SymbolInfo>,
) {
    for (i, line) in lines.iter().enumerate() {
        if let Some(caps) = regex.captures(line) {
            if let Some(name_match) = caps.get(1) {
                out.push(SymbolInfo {
                    name: name_match.as_str().to_string(),
                    kind: kind.clone(),
                    line: i + 1,
                    signature: line.trim().to_string(),
                });
            }
        }
    }
}

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;
use walkdir::WalkDir;

/// Detailed blast-radius impact analysis for modified symbols.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlastRadiusReport {
    pub target_file: String,
    pub symbols_analyzed: Vec<String>,
    pub total_callers: usize,
    pub affected_files: Vec<String>,
    pub details: Vec<BlastCallerMatch>,
}

impl BlastRadiusReport {
    pub fn summary_line(&self) -> String {
        if self.total_callers == 0 {
            "⚡ Blast radius: Isolated (0 external callers detected)".to_string()
        } else {
            let files_summary = if self.affected_files.len() <= 2 {
                self.affected_files.join(", ")
            } else {
                format!(
                    "{}, and {} more",
                    self.affected_files[..2].join(", "),
                    self.affected_files.len() - 2
                )
            };
            format!(
                "⚡ Blast radius: {} callers across {} files ({})",
                self.total_callers,
                self.affected_files.len(),
                files_summary
            )
        }
    }

    pub fn markdown_report(&self) -> String {
        let mut out = String::with_capacity(256 + self.details.len() * 80);
        let _ = writeln!(
            out,
            "### ⚡ AST Blast Radius: `{}`\n",
            self.target_file
        );
        let _ = writeln!(out, "**Summary:** {}\n", self.summary_line());
        if !self.symbols_analyzed.is_empty() {
            let _ = writeln!(
                out,
                "**Symbols checked:** {}\n",
                self.symbols_analyzed
                    .iter()
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if !self.details.is_empty() {
            out.push_str("| Symbol | Caller File | Line | Context |\n");
            out.push_str("| :--- | :--- | :--- | :--- |\n");
            for d in &self.details {
                let _ = writeln!(
                    out,
                    "| `{}` | `{}` | L{} | `{}` |",
                    d.symbol,
                    d.file,
                    d.line,
                    d.context.replace('|', "\\|")
                );
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlastCallerMatch {
    pub symbol: String,
    pub file: String,
    pub line: usize,
    pub context: String,
}

/// Calculate the semantic blast radius (dependent callers) of symbols in `target_file`.
pub fn calculate_blast_radius(
    workspace_root: &Path,
    target_file: &Path,
    explicit_symbols: Option<&[&str]>,
) -> BlastRadiusReport {
    let rel_target = target_file
        .strip_prefix(workspace_root)
        .unwrap_or(target_file)
        .to_string_lossy()
        .to_string();

    let full_target = if target_file.is_absolute() {
        target_file.to_path_buf()
    } else {
        workspace_root.join(target_file)
    };

    let symbols_to_check: Vec<String> = match explicit_symbols {
        Some(syms) if !syms.is_empty() => syms.iter().map(|s| s.to_string()).collect(),
        _ => {
            if let Ok(content) = std::fs::read_to_string(&full_target) {
                let ext = full_target
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("");
                let syms = extract_symbols(&content, ext);
                syms.into_iter()
                    .map(|s| s.name)
                    .filter(|name| name.len() >= 3)
                    .collect()
            } else {
                Vec::new()
            }
        }
    };

    if symbols_to_check.is_empty() {
        return BlastRadiusReport {
            target_file: rel_target,
            symbols_analyzed: Vec::new(),
            total_callers: 0,
            affected_files: Vec::new(),
            details: Vec::new(),
        };
    }

    let mut affected_files_set = HashSet::new();
    let mut details = Vec::new();
    let mut total_callers = 0;

    let target_canon = full_target.canonicalize().ok();

    for entry in WalkDir::new(workspace_root)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_dir() {
                !matches!(
                    name.as_ref(),
                    ".git"
                        | "target"
                        | "node_modules"
                        | "dist"
                        | ".next"
                        | "build"
                        | "venv"
                        | ".venv"
                )
            } else {
                true
            }
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }

        let p = entry.path();
        if let Some(ref tc) = target_canon {
            if p.canonicalize().ok().as_ref() == Some(tc) {
                continue;
            }
        }

        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(
            ext.to_lowercase().as_str(),
            "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "cpp" | "h"
        ) {
            continue;
        }

        let Ok(meta) = entry.metadata() else { continue };
        if meta.len() > 512 * 1024 {
            // Skip files larger than 512 KB
            continue;
        }

        let Ok(content) = std::fs::read_to_string(p) else {
            continue;
        };

        let rel_path = p
            .strip_prefix(workspace_root)
            .unwrap_or(p)
            .to_string_lossy()
            .to_string();

        for sym in &symbols_to_check {
            // Quick substring search before splitting lines
            if !content.contains(sym.as_str()) {
                continue;
            }

            for (line_idx, line) in content.lines().enumerate() {
                if line.contains(sym.as_str()) {
                    total_callers += 1;
                    affected_files_set.insert(rel_path.clone());
                    if details.len() < 30 {
                        details.push(BlastCallerMatch {
                            symbol: sym.clone(),
                            file: rel_path.clone(),
                            line: line_idx + 1,
                            context: line.trim().chars().take(80).collect(),
                        });
                    }
                }
            }
        }
    }

    let mut affected_files: Vec<String> = affected_files_set.into_iter().collect();
    affected_files.sort();

    BlastRadiusReport {
        target_file: rel_target,
        symbols_analyzed: symbols_to_check,
        total_callers,
        affected_files,
        details,
    }
}

/// Format a list of [`SymbolInfo`] into a compact readable markdown table.
pub fn format_symbols_markdown(file_name: &str, symbols: &[SymbolInfo]) -> String {
    if symbols.is_empty() {
        return format!("No top-level symbols detected in `{file_name}`.");
    }
    let mut out = String::with_capacity(symbols.len() * 80 + 128);
    let _ = writeln!(out, "### 🔣 Symbols in `{file_name}` ({})\n", symbols.len());
    out.push_str("| Line | Kind | Symbol Name | Signature |\n");
    out.push_str("| :--- | :--- | :--- | :--- |\n");
    for s in symbols {
        let kind_str = match s.kind {
            SymbolKind::Function | SymbolKind::Method => "fn",
            SymbolKind::Struct => "struct",
            SymbolKind::Class => "class",
            SymbolKind::Interface => "interface",
            SymbolKind::Trait => "trait",
            SymbolKind::Enum => "enum",
            SymbolKind::Type => "type",
            SymbolKind::Constant => "const",
        };
        let _ = write!(out, "| L{} | `{kind_str}` | **{}** | `", s.line, s.name);
        for c in s.signature.chars() {
            if c == '|' {
                out.push_str("\\|");
            } else {
                out.push(c);
            }
        }
        out.push_str("` |\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_rust_symbols() {
        let code = r#"
pub struct User {
    id: u64,
}

pub enum Status {
    Active,
    Inactive,
}

pub async fn fetch_user(id: u64) -> Option<User> {
    None
}
"#;
        let syms = extract_symbols(code, "rs");
        assert_eq!(syms.len(), 3);
        assert_eq!(syms[0].name, "User");
        assert_eq!(syms[0].kind, SymbolKind::Struct);
        assert_eq!(syms[1].name, "Status");
        assert_eq!(syms[1].kind, SymbolKind::Enum);
        assert_eq!(syms[2].name, "fetch_user");
        assert_eq!(syms[2].kind, SymbolKind::Function);
    }

    #[test]
    fn extracts_typescript_symbols() {
        let code = r#"
export interface Props {
    title: string;
}

export function Header(props: Props) {
    return null;
}

export const Footer = () => {
    return null;
};
"#;
        let syms = extract_symbols(code, "tsx");
        assert_eq!(syms.len(), 3);
        assert_eq!(syms[0].name, "Props");
        assert_eq!(syms[0].kind, SymbolKind::Interface);
        assert_eq!(syms[1].name, "Header");
        assert_eq!(syms[1].kind, SymbolKind::Function);
        assert_eq!(syms[2].name, "Footer");
    }

    #[test]
    fn test_blast_radius_calculation() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let target = root.join("src/utils/symbols.rs");
        let report = calculate_blast_radius(root, &target, Some(&["extract_symbols"]));
        assert!(!report.symbols_analyzed.is_empty());
        assert!(report.total_callers > 0);
        assert!(!report.affected_files.is_empty());
        let summary = report.summary_line();
        assert!(summary.contains("Blast radius"));
    }
}
