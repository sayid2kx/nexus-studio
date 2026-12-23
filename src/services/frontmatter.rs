//! Minimal `---` frontmatter parsing shared by skills
//! (`SKILL.md`), custom agents, and custom commands — the file formats
//! Claude Code / Codex / OpenCode all converge on.
//!
//! Supported subset (deliberately forgiving, never panics):
//! - `key: value` lines (value may be quoted; quotes are stripped)
//! - inline lists: `key: [a, b]` or `key: a, b`
//! - block lists: `key:` followed by `  - item` lines
//!
//! Keys are matched case-insensitively by [`fm_get`].

/// Split `text` into (frontmatter pairs, body). Without a leading `---`
/// block the pairs are empty and the body is the whole text.
pub fn parse_frontmatter(text: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) else {
        return (Vec::new(), text);
    };
    let Some(end) = find_fence_end(rest) else {
        return (Vec::new(), text);
    };
    let (head, body) = rest.split_at(end);
    let body = body
        .strip_prefix("---\n")
        .or_else(|| body.strip_prefix("---\r\n"))
        .unwrap_or(body);
    (parse_pairs(head), body)
}

fn find_fence_end(rest: &str) -> Option<usize> {
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

fn parse_pairs(head: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for line in head.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            if let Some(last) = pairs.last_mut() {
                if !last.1.is_empty() {
                    last.1.push(',');
                }
                last.1.push_str(item.trim());
            }
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            pairs.push((key.trim().to_string(), value.to_string()));
        }
    }
    pairs
}

/// Case-insensitive lookup.
pub fn fm_get<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

/// Parse a list-valued key (`[a, b]`, `a, b`, or block-list accumulated
/// commas) into trimmed items.
pub fn fm_list(pairs: &[(String, String)], key: &str) -> Vec<String> {
    let Some(raw) = fm_get(pairs, key) else {
        return Vec::new();
    };
    let inner = raw.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scalars_lists_and_body() {
        let text = "---\nname: review\ndescription: \"Review code\"\ntools: [read_file, grep]\ntags:\n  - quality\n  - rust\n---\nBody here.\n";
        let (pairs, body) = parse_frontmatter(text);
        assert_eq!(fm_get(&pairs, "NAME"), Some("review"));
        assert_eq!(fm_get(&pairs, "description"), Some("Review code"));
        assert_eq!(fm_list(&pairs, "tools"), vec!["read_file", "grep"]);
        assert_eq!(fm_list(&pairs, "tags"), vec!["quality", "rust"]);
        assert_eq!(body, "Body here.\n");
    }

    #[test]
    fn missing_frontmatter_returns_whole_text() {
        let (pairs, body) = parse_frontmatter("# Heading\n\ntext");
        assert!(pairs.is_empty());
        assert!(body.starts_with("# Heading"));
    }

    #[test]
    fn unterminated_frontmatter_is_treated_as_body() {
        let text = "---\nname: x\nno fence here";
        let (pairs, body) = parse_frontmatter(text);
        assert!(pairs.is_empty());
        assert_eq!(body, text);
    }
}
