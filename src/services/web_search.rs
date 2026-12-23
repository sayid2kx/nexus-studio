//! Web search tool backend — provider chain: Brave Search API
//! (`BRAVE_API_KEY`), Tavily (`TAVILY_API_KEY`), then a keyless
//! DuckDuckGo HTML fallback. Parsing is pure and unit-tested against
//! recorded fixtures; only the transport touches the network.

use std::time::Duration;

use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

fn search_client() -> Result<reqwest::Client, String> {
    let _ = crate::crypto::tls::ensure_pqc_crypto_provider();
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(5))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36")
        .build()
        .map_err(|e| format!("building search client failed: {e}"))
}

/// Search the web; returns `(provider_label, hits)`.
pub async fn search(
    query: &str,
    max_results: usize,
    cancel: Option<CancellationToken>,
) -> Result<(String, Vec<SearchHit>), String> {
    let client = search_client()?;
    let limit = max_results.clamp(1, 20);

    let send = async {
        if let Ok(key) = std::env::var("BRAVE_API_KEY")
            && !key.trim().is_empty()
        {
            return search_brave(&client, key.trim(), query, limit).await;
        }
        if let Ok(key) = std::env::var("TAVILY_API_KEY")
            && !key.trim().is_empty()
        {
            return search_tavily(&client, key.trim(), query, limit).await;
        }
        search_duckduckgo(&client, query, limit).await
    };

    match cancel {
        Some(token) => tokio::select! {
            biased;
            _ = token.cancelled() => Err("Search aborted by user".to_string()),
            res = send => res,
        },
        None => send.await,
    }
}

async fn search_brave(
    client: &reqwest::Client,
    key: &str,
    query: &str,
    limit: usize,
) -> Result<(String, Vec<SearchHit>), String> {
    let resp = client
        .get("https://api.search.brave.com/res/v1/web/search")
        .query(&[("q", query), ("count", &limit.to_string())])
        .header("X-Subscription-Token", key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Brave search request failed: {e}"))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Brave search response was not JSON (HTTP {status}): {e}"))?;
    Ok(("Brave".to_string(), parse_brave(&body)))
}

async fn search_tavily(
    client: &reqwest::Client,
    key: &str,
    query: &str,
    limit: usize,
) -> Result<(String, Vec<SearchHit>), String> {
    let resp = client
        .post("https://api.tavily.com/search")
        .bearer_auth(key)
        .json(&json!({
            "query": query,
            "max_results": limit,
            "search_depth": "basic",
            "include_answer": false,
        }))
        .send()
        .await
        .map_err(|e| format!("Tavily search request failed: {e}"))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Tavily search response was not JSON (HTTP {status}): {e}"))?;
    Ok(("Tavily".to_string(), parse_tavily(&body)))
}

async fn search_duckduckgo(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<(String, Vec<SearchHit>), String> {
    let resp = client
        .get("https://html.duckduckgo.com/html/")
        .query(&[("q", query)])
        .send()
        .await
        .map_err(|e| format!("DuckDuckGo search request failed: {e}"))?;
    let status = resp.status();
    let html = resp
        .text()
        .await
        .map_err(|e| format!("reading DuckDuckGo response failed (HTTP {status}): {e}"))?;
    let hits = parse_duckduckgo(&html);
    if hits.is_empty() {
        return Err(
            "DuckDuckGo returned no parseable results (it may be rate-limiting this IP). \
             Set BRAVE_API_KEY or TAVILY_API_KEY for a dedicated search provider."
                .to_string(),
        );
    }
    Ok(("DuckDuckGo".to_string(), hits.into_iter().take(limit).collect()))
}

/// Brave payload → hits (`web.results[]`).
pub fn parse_brave(body: &Value) -> Vec<SearchHit> {
    let Some(results) = body
        .get("web")
        .and_then(|w| w.get("results"))
        .and_then(|r| r.as_array())
    else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|r| {
            Some(SearchHit {
                title: clean_text(r.get("title")?.as_str()?),
                url: r.get("url")?.as_str()?.to_string(),
                snippet: clean_text(r.get("description").and_then(|v| v.as_str()).unwrap_or("")),
            })
        })
        .collect()
}

/// Tavily payload → hits (`results[]`, `content` is the snippet).
pub fn parse_tavily(body: &Value) -> Vec<SearchHit> {
    let Some(results) = body.get("results").and_then(|r| r.as_array()) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|r| {
            Some(SearchHit {
                title: clean_text(r.get("title")?.as_str()?),
                url: r.get("url")?.as_str()?.to_string(),
                snippet: clean_text(r.get("content").and_then(|v| v.as_str()).unwrap_or("")),
            })
        })
        .collect()
}

static DDG_LINK_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)<a[^>]*class="[^"]*result__a[^"]*"[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#)
        .expect("DDG_LINK_RE")
});
static DDG_SNIPPET_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)class="[^"]*result__snippet[^"]*"[^>]*>(.*?)</a>"#)
        .expect("DDG_SNIPPET_RE")
});
static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]*>").expect("TAG_RE"));

/// DuckDuckGo HTML results page → hits. Result links are redirect URLs
/// (`//duckduckgo.com/l/?uddg=<encoded>`); the `uddg` target is decoded.
pub fn parse_duckduckgo(html: &str) -> Vec<SearchHit> {
    let snippets: Vec<String> = DDG_SNIPPET_RE
        .captures_iter(html)
        .map(|c| clean_text(&c[1]))
        .collect();
    let mut hits = Vec::new();
    for (idx, cap) in DDG_LINK_RE.captures_iter(html).enumerate() {
        let url = decode_ddg_href(&cap[1]);
        hits.push(SearchHit {
            title: clean_text(&cap[2]),
            url,
            snippet: snippets.get(idx).cloned().unwrap_or_default(),
        });
    }
    hits
}

fn decode_ddg_href(href: &str) -> String {
    let href = href.trim();
    if let Some(pos) = href.find("uddg=") {
        let encoded = &href[pos + 5..];
        let encoded = encoded.split('&').next().unwrap_or(encoded);
        return percent_decode(encoded);
    }
    if let Some(stripped) = href.strip_prefix("//") {
        format!("https://{stripped}")
    } else {
        href.to_string()
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Strip residual tags, decode the few entities DDG emits, collapse
/// whitespace.
pub fn clean_text(raw: &str) -> String {
    let stripped = TAG_RE.replace_all(raw, " ");
    let decoded = stripped
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#039;", "'")
        .replace("&nbsp;", " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Render hits for the model.
pub fn format_results(provider: &str, query: &str, hits: &[SearchHit]) -> String {
    if hits.is_empty() {
        return format!("web_search ({provider}): no results for {query:?}.");
    }
    let mut out = format!("web_search results for {query:?} (via {provider}):\n");
    for (i, hit) in hits.iter().enumerate() {
        out.push_str(&format!("\n{}. {}\n   {}\n", i + 1, hit.title, hit.url));
        if !hit.snippet.is_empty() {
            out.push_str(&format!("   {}\n", hit.snippet));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_brave_results() {
        let body = json!({
            "web": { "results": [
                { "title": "Rust <b>borrow</b> checker", "url": "https://doc.rust-lang.org", "description": "Ownership &amp; borrowing rules" },
                { "title": "Missing URL" }
            ] }
        });
        let hits = parse_brave(&body);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://doc.rust-lang.org");
        assert!(hits[0].title.contains("borrow checker"), "{}", hits[0].title);
    }

    #[test]
    fn parses_tavily_results() {
        let body = json!({
            "results": [
                { "title": "Example", "url": "https://example.com/a", "content": "Snippet text here" }
            ]
        });
        let hits = parse_tavily(&body);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].snippet, "Snippet text here");
        assert!(parse_tavily(&json!({})).is_empty());
    }

    #[test]
    fn parses_duckduckgo_html_with_redirect_decode() {
        let html = r#"
        <div class="result">
          <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.rust-lang.org%2Flearn&amp;rut=abc">Rust <b>language</b> home</a>
          <a class="result__snippet" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.rust-lang.org%2Flearn">Rust empowers everyone to build reliable software.</a>
        </div>
        <div class="result">
          <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fdoc.rust-lang.org%2Fstd&amp;rut=xyz">std docs &amp; more</a>
          <a class="result__snippet" href="x">The standard library.</a>
        </div>"#;
        let hits = parse_duckduckgo(html);
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].url, "https://www.rust-lang.org/learn");
        assert_eq!(hits[0].title, "Rust language home");
        assert!(hits[0].snippet.contains("reliable software"), "{:?}", hits[0].snippet);
        assert_eq!(hits[1].url, "https://doc.rust-lang.org/std");
        assert!(hits[1].title.contains("docs & more"), "{}", hits[1].title);
    }

    #[test]
    fn formats_results_numbered() {
        let hits = vec![SearchHit {
            title: "T".into(),
            url: "https://x.test".into(),
            snippet: "S".into(),
        }];
        let out = format_results("Brave", "rust", &hits);
        assert!(out.contains("1. T"), "{out}");
        assert!(out.contains("https://x.test"), "{out}");
        assert!(format_results("Brave", "q", &[]).contains("no results"));
    }
}
