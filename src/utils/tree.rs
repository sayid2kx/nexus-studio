//! Intelligent workspace directory tree generator.
//!
//! Produces formatted ASCII trees and structured JSON hierarchies with depth
//! limits, standard development ignore-lists, and human-readable file sizes.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_IGNORE: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    "__pycache__",
    ".venv",
    ".cargo",
    "vendor",
    ".DS_Store",
    ".turbo",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TreeNode>,
}

pub struct TreeOptions {
    pub max_depth: usize,
    pub include_hidden: bool,
    pub max_entries_per_dir: usize,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            max_depth: 3,
            include_hidden: false,
            max_entries_per_dir: 100,
        }
    }
}

/// Generate a structured [`TreeNode`] hierarchy starting at `root`.
pub fn build_tree(root: &Path, opts: &TreeOptions) -> std::io::Result<TreeNode> {
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let name = root_canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "root".to_string());

    let mut node = TreeNode {
        name,
        path: root_canon.to_string_lossy().to_string(),
        is_dir: true,
        size: None,
        children: Vec::new(),
    };

    populate_children(&mut node, &root_canon, 1, opts)?;
    Ok(node)
}

fn should_ignore(name: &str, is_hidden_allowed: bool) -> bool {
    if DEFAULT_IGNORE.contains(&name) {
        return true;
    }
    if !is_hidden_allowed && name.starts_with('.') && name != "." && name != ".." {
        return true;
    }
    false
}

fn populate_children(
    node: &mut TreeNode,
    current_path: &Path,
    current_depth: usize,
    opts: &TreeOptions,
) -> std::io::Result<()> {
    if current_depth > opts.max_depth {
        return Ok(());
    }

    let Ok(entries) = fs::read_dir(current_path) else {
        return Ok(());
    };

    let mut items: Vec<(PathBuf, String, bool, u64)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();

        if should_ignore(&file_name, opts.include_hidden) {
            continue;
        }

        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let size = if is_dir {
            0
        } else {
            entry.metadata().map(|m| m.len()).unwrap_or(0)
        };

        items.push((path, file_name, is_dir, size));
    }

    // Sort directories first, then alphabetical by name
    items.sort_by(|a, b| match (a.2, b.2) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
    });

    let items_len = items.len();
    for (path, name, is_dir, size) in items.into_iter().take(opts.max_entries_per_dir) {
        let mut child = TreeNode {
            name,
            path: path.to_string_lossy().to_string(),
            is_dir,
            size: if is_dir { None } else { Some(size) },
            children: Vec::new(),
        };

        if is_dir {
            populate_children(&mut child, &path, current_depth + 1, opts)?;
        }

        node.children.push(child);
    }

    if items_len > opts.max_entries_per_dir {
        node.children.push(TreeNode {
            name: format!("… and {} more entries", items_len - opts.max_entries_per_dir),
            path: String::new(),
            is_dir: false,
            size: None,
            children: Vec::new(),
        });
    }

    Ok(())
}

/// Render a [`TreeNode`] as an ASCII hierarchy string with branch glyphs.
pub fn render_ascii_tree(node: &TreeNode) -> String {
    let mut out = String::with_capacity(1024);
    out.push_str(&node.name);
    if node.is_dir {
        out.push('/');
    }
    out.push('\n');
    render_ascii_children(&node.children, "", &mut out);
    out
}

fn render_ascii_children(children: &[TreeNode], prefix: &str, out: &mut String) {
    let count = children.len();
    for (i, child) in children.iter().enumerate() {
        let is_last = i + 1 == count;
        let connector = if is_last { "└── " } else { "├── " };
        out.push_str(prefix);
        out.push_str(connector);
        out.push_str(&child.name);
        if child.is_dir {
            out.push('/');
        } else if let Some(sz) = child.size {
            out.push_str(&format!(" ({})", format_size(sz)));
        }
        out.push('\n');

        if !child.children.is_empty() {
            let next_prefix = format!("{}{}", prefix, if is_last { "    " } else { "│   " });
            render_ascii_children(&child.children, &next_prefix, out);
        }
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    #[test]
    fn tree_renders_ascii_hierarchy() {
        let base = std::env::temp_dir().join(format!("nexus_tree_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(base.join("src/utils")).unwrap();
        fs::create_dir_all(base.join("node_modules/foo")).unwrap();

        let mut f1 = File::create(base.join("src/main.rs")).unwrap();
        writeln!(f1, "fn main() {{}}").unwrap();

        let mut f2 = File::create(base.join("README.md")).unwrap();
        writeln!(f2, "# Hello World").unwrap();

        let tree = build_tree(&base, &TreeOptions::default()).unwrap();
        let ascii = render_ascii_tree(&tree);

        assert!(ascii.contains("src/"));
        assert!(ascii.contains("main.rs"));
        assert!(ascii.contains("README.md"));
        // Ignored directories must not show
        assert!(!ascii.contains("node_modules"));

        let _ = fs::remove_dir_all(base);
    }
}
