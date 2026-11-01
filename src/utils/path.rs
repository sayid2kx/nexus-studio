//! Path display helpers shared by the browser API and server.

use std::path::Path;

/// Abbreviate a path under the current user's home directory with `~`.
pub fn abbreviate_home(path: &Path) -> String {
    let text = path.to_string_lossy();
    match dirs::home_dir() {
        Some(home) if path.starts_with(&home) => {
            let rel = path.strip_prefix(&home).unwrap_or(path);
            let rel_text = rel.to_string_lossy();
            if rel_text.is_empty() {
                "~".into()
            } else {
                format!("~/{rel_text}")
            }
        }
        _ => text.into(),
    }
}
