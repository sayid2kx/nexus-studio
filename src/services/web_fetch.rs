//! Safe HTTP retrieval and web documentation fetcher.
//!
//! Provides timeout-capped, size-bounded HTTP GET fetching with automatic
//! HTML tag stripping and text normalization for researching APIs, libraries,
//! and online references.

use std::time::Duration;

const MAX_BYTES: usize = 2 * 1024 * 1024; // 2 MB
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = "Nexus/1.0.0 (AI Workspace Assistant; +https://github.com)";

pub struct FetchResult {
    pub url: String,
    pub status: u16,
    pub content_type: String,
    pub content: String,
}

/// Fetch a remote URL and return clean, readable content.
pub async fn fetch_url(url: &str) -> Result<FetchResult, String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("URL must start with http:// or https://".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let resp = client
        .get(trimmed)
        .send()
        .await
        .map_err(|e| format!("Network request failed: {e}"))?;

    let status = resp.status().as_u16();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/plain")
        .to_string();

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading response body: {e}"))?;

    if bytes.len() > MAX_BYTES {
        return Err(format!("Response too large ({} bytes exceeds 2 MB cap)", bytes.len()));
    }

    let raw_text = String::from_utf8_lossy(&bytes).to_string();

    let content = if content_type.contains("text/html") {
        clean_html(&raw_text)
    } else {
        raw_text
    };

    Ok(FetchResult {
        url: trimmed.to_string(),
        status,
        content_type,
        content,
    })
}

/// Strip boilerplate HTML tags (scripts, styles, tags) and format readable text.
pub fn clean_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    let mut in_script = false;
    let mut in_style = false;
    let mut current_tag = String::new();

    let chars: Vec<char> = html.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];

        if ch == '<' {
            in_tag = true;
            current_tag.clear();
            i += 1;
            while i < chars.len() && chars[i] != '>' && !chars[i].is_whitespace() {
                current_tag.push(chars[i]);
                i += 1;
            }
            let lower_tag = current_tag.to_lowercase();
            if lower_tag == "script" {
                in_script = true;
            } else if lower_tag == "/script" {
                in_script = false;
            } else if lower_tag == "style" {
                in_style = true;
            } else if lower_tag == "/style" {
                in_style = false;
            } else if lower_tag == "p" || lower_tag == "div" || lower_tag == "br" || lower_tag.starts_with('h') {
                out.push('\n');
            }
            while i < chars.len() && chars[i] != '>' {
                i += 1;
            }
            if i < chars.len() && chars[i] == '>' {
                in_tag = false;
                i += 1;
            }
            continue;
        }

        if !in_tag && !in_script && !in_style {
            out.push(ch);
        }
        i += 1;
    }

    // Collapse multiple consecutive newlines and spaces
    let mut cleaned = String::with_capacity(out.len());
    let mut last_was_space = false;
    let mut newline_count = 0;

    for line in out.lines() {
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() {
            newline_count += 1;
            if newline_count <= 2 {
                cleaned.push('\n');
            }
        } else {
            newline_count = 0;
            for ch in trimmed_line.chars() {
                if ch.is_whitespace() {
                    if !last_was_space {
                        cleaned.push(' ');
                        last_was_space = true;
                    }
                } else {
                    cleaned.push(ch);
                    last_was_space = false;
                }
            }
            cleaned.push('\n');
        }
    }

    cleaned.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_html_markup() {
        let sample = r#"
            <html>
            <head><style>body { color: red; }</style></head>
            <body>
                <h1>Documentation Title</h1>
                <script>console.log("secret");</script>
                <p>First paragraph with <b>bold</b> text.</p>
                <p>Second paragraph.</p>
            </body>
            </html>
        "#;

        let cleaned = clean_html(sample);
        assert!(cleaned.contains("Documentation Title"));
        assert!(cleaned.contains("First paragraph with bold text."));
        assert!(cleaned.contains("Second paragraph."));
        assert!(!cleaned.contains("color: red"));
        assert!(!cleaned.contains("secret"));
    }
}
