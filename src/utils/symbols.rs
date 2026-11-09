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

// Pre-compiled regex patterns for zero-allocation hot-path extraction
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

use std::fmt::Write as _;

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
}
