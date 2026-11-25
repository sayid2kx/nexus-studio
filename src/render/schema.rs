//! Typed schemas, tolerant JSON normalization, JSON Schema generators, and
//! per-fence validators for visual renderables.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::registry::find_by_fence;

pub const MAX_POINTS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartType {
    Bar,
    Hbar,
    Stacked,
    Line,
    Area,
    Scatter,
    Combo,
    Pie,
    Donut,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSeriesSpec {
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(alias = "data")]
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSpec {
    #[serde(default)]
    pub version: Option<u8>,
    #[serde(rename = "type", default)]
    pub chart_type: Option<ChartType>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub x_axis: Option<String>,
    #[serde(default)]
    pub y_axis: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub series: Option<Vec<ChartSeriesSpec>>,
    #[serde(default)]
    pub data: Option<Vec<serde_json::Map<String, Value>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KpiItemSpec {
    pub label: String,
    pub value: Value,
    #[serde(default)]
    pub change: Option<String>,
    #[serde(default)]
    pub positive: Option<bool>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub sparkline: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KpiSpec {
    Array(Vec<KpiItemSpec>),
    Wrapped { metrics: Vec<KpiItemSpec> },
    Map(BTreeMap<String, Value>),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceSpec {
    #[serde(default)]
    pub revenue: Option<f64>,
    #[serde(default)]
    pub growth: Option<f64>,
    #[serde(default)]
    pub margin: Option<f64>,
    #[serde(default)]
    pub discount: Option<f64>,
    #[serde(default)]
    pub terminal: Option<f64>,
}

/// Strip `//` and `/* */` comments, convert single-quoted strings to double-quoted
/// strings, quote simple unquoted keys, and drop trailing commas before `}` / `]`.
pub fn normalize_loose_json(raw: &str) -> String {
    let trimmed = raw.trim();
    if serde_json::from_str::<Value>(trimmed).is_ok() {
        return trimmed.to_string();
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let n = chars.len();
    let mut no_comments = String::with_capacity(trimmed.len());
    let mut i = 0;
    let mut in_quote: Option<char> = None;

    while i < n {
        let ch = chars[i];
        if let Some(q) = in_quote {
            if ch == '\\' && i + 1 < n {
                if q == '\'' && chars[i + 1] == '\'' {
                    no_comments.push('\'');
                } else {
                    no_comments.push(ch);
                    no_comments.push(chars[i + 1]);
                }
                i += 2;
                continue;
            }
            if ch == q {
                no_comments.push('"');
                in_quote = None;
            } else if ch == '"' && q == '\'' {
                no_comments.push_str("\\\"");
            } else {
                no_comments.push(ch);
            }
            i += 1;
            continue;
        }

        if ch == '\'' || ch == '"' {
            in_quote = Some(ch);
            no_comments.push('"');
            i += 1;
            continue;
        }

        if ch == '/' && i + 1 < n && chars[i + 1] == '/' {
            i += 2;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        if ch == '/' && i + 1 < n && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < n && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(n);
            continue;
        }

        no_comments.push(ch);
        i += 1;
    }

    // Quote unquoted object keys (`{ foo: 1, bar_2: "x" }`) outside string literals
    // and strip trailing commas before `}` or `]`.
    let nc: Vec<char> = no_comments.chars().collect();
    let m = nc.len();
    let mut quoted = String::with_capacity(m + 16);
    let mut j = 0;
    let mut inside_str = false;

    while j < m {
        let ch = nc[j];
        if inside_str {
            quoted.push(ch);
            if ch == '\\' && j + 1 < m {
                quoted.push(nc[j + 1]);
                j += 2;
                continue;
            }
            if ch == '"' {
                inside_str = false;
            }
            j += 1;
            continue;
        }

        if ch == '"' {
            inside_str = true;
            quoted.push(ch);
            j += 1;
            continue;
        }

        if ch == ',' {
            let mut k = j + 1;
            while k < m && nc[k].is_whitespace() {
                k += 1;
            }
            if k < m && (nc[k] == '}' || nc[k] == ']') {
                j += 1;
                continue;
            }
            quoted.push(ch);
            j += 1;
            continue;
        }

        // Check for unquoted key right after `{` or `,` (ignoring whitespace)
        let prev_non_ws = quoted.chars().rev().find(|c| !c.is_whitespace());
        if matches!(prev_non_ws, Some('{') | Some(',')) && (ch.is_ascii_alphabetic() || ch == '_' || ch == '$') {
            let start = j;
            let mut k = j;
            while k < m && (nc[k].is_ascii_alphanumeric() || nc[k] == '_' || nc[k] == '$') {
                k += 1;
            }
            let mut after = k;
            while after < m && nc[after].is_whitespace() {
                after += 1;
            }
            if after < m && nc[after] == ':' {
                quoted.push('"');
                for c in &nc[start..k] {
                    quoted.push(*c);
                }
                quoted.push('"');
                j = k;
                continue;
            }
        }

        quoted.push(ch);
        j += 1;
    }

    quoted
}

pub fn parse_loose_value(raw: &str) -> Result<Value, &'static str> {
    if let Ok(v) = serde_json::from_str::<Value>(raw.trim()) {
        return Ok(v);
    }
    let normalized = normalize_loose_json(raw);
    serde_json::from_str::<Value>(&normalized).map_err(|_| "parse")
}

pub fn validate_chart(body: &str) -> Result<(), &'static str> {
    let v = parse_loose_value(body)?;
    let spec: ChartSpec = serde_json::from_value(v).map_err(|_| "shape")?;

    if let (Some(labels), Some(series)) = (&spec.labels, &spec.series) {
        if labels.is_empty() || series.is_empty() {
            return Err("shape");
        }
        if labels.len() > MAX_POINTS {
            return Err("too_many_points");
        }
        if series.iter().any(|s| s.values.len() != labels.len()) {
            return Err("length_mismatch");
        }
        return Ok(());
    }

    if let Some(data) = &spec.data {
        if data.is_empty() {
            return Err("shape");
        }
        if data.len() > MAX_POINTS {
            return Err("too_many_points");
        }
        if data[0].len() < 2 {
            return Err("shape");
        }
        return Ok(());
    }

    Err("shape")
}

pub fn validate_kpi(body: &str) -> Result<(), &'static str> {
    let v = parse_loose_value(body)?;
    let spec: KpiSpec = serde_json::from_value(v).map_err(|_| "shape")?;
    match spec {
        KpiSpec::Array(items) => {
            if items.is_empty() {
                Err("shape")
            } else {
                Ok(())
            }
        }
        KpiSpec::Wrapped { metrics } => {
            if metrics.is_empty() {
                Err("shape")
            } else {
                Ok(())
            }
        }
        KpiSpec::Map(map) => {
            if map.is_empty() {
                Err("shape")
            } else {
                Ok(())
            }
        }
    }
}

pub fn validate_finance(body: &str) -> Result<(), &'static str> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let v = parse_loose_value(trimmed)?;
    let _: FinanceSpec = serde_json::from_value(v).map_err(|_| "shape")?;
    Ok(())
}

/// JSON Schema for the `render_chart` tool declaration (B4 / B5).
pub fn chart_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "version": { "type": "integer", "description": "Schema version (1)" },
            "type": {
                "type": "string",
                "enum": ["bar", "hbar", "stacked", "line", "area", "scatter", "combo", "pie", "donut"],
                "description": "Primary chart visualization type"
            },
            "title": { "type": "string", "description": "Chart headline" },
            "subtitle": { "type": "string", "description": "Optional subtitle or unit context" },
            "xAxis": { "type": "string", "description": "X axis label" },
            "yAxis": { "type": "string", "description": "Y axis label and unit" },
            "labels": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Category labels along the X axis"
            },
            "series": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "values": {
                            "type": "array",
                            "items": { "type": "number" }
                        }
                    },
                    "required": ["name", "values"]
                },
                "description": "Numeric data series matching labels.length"
            }
        },
        "required": ["type", "title", "labels", "series"]
    })
}

/// JSON Schema for the `render_kpi` tool declaration (B4 / B5).
pub fn kpi_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "metrics": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "label": { "type": "string" },
                        "value": { "type": "string" },
                        "change": { "type": "string" },
                        "positive": { "type": "boolean" },
                        "subtitle": { "type": "string" },
                        "sparkline": {
                            "type": "array",
                            "items": { "type": "number" }
                        }
                    },
                    "required": ["label", "value"]
                }
            }
        },
        "required": ["metrics"]
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FenceValidationOutcome {
    pub kind: &'static str,
    pub outcome: &'static str,
}

/// Extract closed fenced code blocks `(lang, body)` from Markdown.
pub fn extract_fences(markdown: &str) -> Vec<(String, String)> {
    let text = markdown.replace("\r\n", "\n");
    let mut out = Vec::new();
    let mut active: Option<(char, usize, String, String)> = None;

    for line in text.split('\n') {
        if let Some((ch, len, ref lang, ref mut body)) = active {
            let t = line.trim();
            if t.len() >= len && t.chars().all(|c| c == ch) {
                out.push((lang.clone(), body.trim_end_matches('\n').to_string()));
                active = None;
            } else {
                body.push_str(line);
                body.push('\n');
            }
            continue;
        }

        let trimmed_start = line.trim_start();
        let indent = line.len() - trimmed_start.len();
        if indent > 3 {
            continue;
        }
        let fence_char = if trimmed_start.starts_with('`') {
            '`'
        } else if trimmed_start.starts_with('~') {
            '~'
        } else {
            continue;
        };
        let fence_len = trimmed_start.chars().take_while(|&c| c == fence_char).count();
        if fence_len < 3 {
            continue;
        }
        let rest = trimmed_start[fence_len..].trim_start();
        if fence_char == '`' && rest.contains('`') {
            continue;
        }
        let lang = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        active = Some((fence_char, fence_len, lang, String::new()));
    }

    out
}

/// Validate every registry-recognized visual fence in a committed message.
pub fn validate_message(markdown: &str) -> Vec<FenceValidationOutcome> {
    let mut results = Vec::new();
    for (lang, body) in extract_fences(markdown) {
        if let Some(kind) = find_by_fence(&lang) {
            let outcome = match (kind.validate)(&body) {
                Ok(()) => "ok",
                Err(code) => code,
            };
            results.push(FenceValidationOutcome {
                kind: kind.id,
                outcome,
            });
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_chart_error_codes() {
        assert!(validate_chart(r#"{"type":"bar","labels":["A","B"],"series":[{"name":"S","values":[1,2]}]}"#).is_ok());
        assert_eq!(validate_chart("not json"), Err("parse"));
        assert_eq!(validate_chart(r#"{"hello":"world"}"#), Err("shape"));
        assert_eq!(
            validate_chart(r#"{"labels":["A","B"],"series":[{"name":"S","values":[1]}]}"#),
            Err("length_mismatch")
        );

        let too_many_labels: Vec<String> = (0..=MAX_POINTS).map(|i| format!("P{i}")).collect();
        let too_many_vals: Vec<f64> = (0..=MAX_POINTS).map(|i| i as f64).collect();
        let payload = serde_json::json!({
            "labels": too_many_labels,
            "series": [{"name": "S", "values": too_many_vals}]
        })
        .to_string();
        assert_eq!(validate_chart(&payload), Err("too_many_points"));
    }

    #[test]
    fn tolerant_json_parses_comments_trailing_commas_and_single_quotes() {
        let loose = r#"{
            // comment
            type: 'line',
            labels: ['Q1', 'Q2',],
            series: [{ name: 'Rev', data: [10, 20,], },], /* inline */
        }"#;
        assert!(validate_chart(loose).is_ok());
    }

    #[test]
    fn validate_message_extracts_and_checks_fences() {
        let md = "Intro\n```chart\n{\"labels\":[\"A\"],\"series\":[{\"name\":\"S\",\"values\":[1]}]}\n```\n\n```mermaid\nflowchart TD\nA-->B\n```";
        let outcomes = validate_message(md);
        assert_eq!(
            outcomes,
            vec![
                FenceValidationOutcome { kind: "chart", outcome: "ok" },
                FenceValidationOutcome { kind: "mermaid", outcome: "ok" },
            ]
        );
    }
}
