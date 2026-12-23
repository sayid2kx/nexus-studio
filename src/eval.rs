//! Golden-suite eval harness for the studio (`nexus eval`).
//!
//! A suite is a JSON file: a name plus cases, each a prompt with
//! deterministic expectations — `must_contain` / `must_not_contain` substrings,
//! an optional `must_match` regex, an optional `max_latency_ms` budget, and
//! optional per-case `model` / `mode` overrides. Scoring is pure and offline
//! (see [`score_case`]); the CLI runner in `cli.rs` drives live turns through
//! the shared backend and feeds the answers here. No LLM judge, no API key
//! needed to validate a suite file or to score recorded responses in tests.
//!
//! ```json
//! {
//!   "name": "smoke",
//!   "cases": [
//!     { "name": "capital", "prompt": "What is the capital of France?",
//!       "must_contain": ["Paris"] }
//!   ]
//! }
//! ```

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// One golden case: a prompt plus its deterministic expectations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalCase {
    /// Human-readable id shown in reports.
    pub name: String,
    /// Prompt sent to the workspace.
    pub prompt: String,
    /// Substrings the answer must contain (case-insensitive unless
    /// `case_sensitive`).
    #[serde(default)]
    pub must_contain: Vec<String>,
    /// Substrings the answer must NOT contain.
    #[serde(default)]
    pub must_not_contain: Vec<String>,
    /// Regex the answer must match.
    #[serde(default)]
    pub must_match: Option<String>,
    /// Match substrings case-sensitively (default: insensitive).
    #[serde(default)]
    pub case_sensitive: bool,
    /// Latency budget in milliseconds; exceeding it fails the case.
    #[serde(default)]
    pub max_latency_ms: Option<u64>,
    /// Per-case model override (`flash-lite`, `hydrogen`, …).
    #[serde(default)]
    pub model: Option<String>,
    /// Per-case task-mode override (`code`, `architect`, …).
    #[serde(default)]
    pub mode: Option<String>,
}

/// A named set of golden cases.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalSuite {
    #[serde(default)]
    pub name: String,
    pub cases: Vec<EvalCase>,
}

impl EvalSuite {
    /// Parse a suite from JSON text.
    pub fn from_json(text: &str) -> Result<Self> {
        let suite: EvalSuite = serde_json::from_str(text).context("parsing eval suite JSON")?;
        if suite.cases.is_empty() {
            anyhow::bail!("eval suite has no cases");
        }
        for case in &suite.cases {
            if case.name.trim().is_empty() || case.prompt.trim().is_empty() {
                anyhow::bail!("every eval case needs a non-empty `name` and `prompt`");
            }
            if let Some(pat) = &case.must_match {
                regex::Regex::new(pat).with_context(|| {
                    format!("eval case {:?} has an invalid mustMatch regex", case.name)
                })?;
            }
        }
        Ok(suite)
    }

    /// Load a suite from a JSON file path.
    pub fn load_file(path: &str) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading eval suite at {path}"))?;
        Self::from_json(&text)
    }
}

/// Scored outcome for one case.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseResult {
    pub name: String,
    pub passed: bool,
    /// Human-readable reasons the case failed (empty when passed).
    pub failures: Vec<String>,
    pub latency_ms: u64,
    pub response_chars: usize,
}

/// Whole-suite report (serialized verbatim to the `--json` report file).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalReport {
    pub suite: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pass_rate: f64,
    pub total_latency_ms: u64,
    pub cases: Vec<CaseResult>,
}

/// Score one recorded response against a case's expectations.
pub fn score_case(case: &EvalCase, response: &str, latency_ms: u64) -> CaseResult {
    let mut failures: Vec<String> = Vec::new();
    let haystack = if case.case_sensitive {
        response.to_string()
    } else {
        response.to_lowercase()
    };
    let needle = |s: &str| {
        if case.case_sensitive {
            s.to_string()
        } else {
            s.to_lowercase()
        }
    };
    for expected in &case.must_contain {
        if !haystack.contains(&needle(expected)) {
            failures.push(format!("missing required text: {expected:?}"));
        }
    }
    for forbidden in &case.must_not_contain {
        if haystack.contains(&needle(forbidden)) {
            failures.push(format!("contains forbidden text: {forbidden:?}"));
        }
    }
    if let Some(pat) = &case.must_match {
        match regex::Regex::new(pat) {
            Ok(re) => {
                if !re.is_match(response) {
                    failures.push(format!("response does not match /{pat}/"));
                }
            }
            Err(err) => failures.push(format!("invalid mustMatch regex /{pat}/: {err}")),
        }
    }
    if response.trim().is_empty() {
        failures.push("empty response".to_string());
    }
    if let Some(budget) = case.max_latency_ms
        && latency_ms > budget
    {
        failures.push(format!(
            "latency {latency_ms}ms exceeds budget {budget}ms"
        ));
    }
    CaseResult {
        name: case.name.clone(),
        passed: failures.is_empty(),
        failures,
        latency_ms,
        response_chars: response.chars().count(),
    }
}

/// Aggregate case results into a suite report.
pub fn summarize(suite_name: &str, results: Vec<CaseResult>) -> EvalReport {
    let passed = results.iter().filter(|r| r.passed).count();
    let total = results.len();
    let total_latency_ms = results.iter().map(|r| r.latency_ms).sum();
    EvalReport {
        suite: suite_name.to_string(),
        total,
        passed,
        failed: total - passed,
        pass_rate: if total == 0 {
            0.0
        } else {
            passed as f64 / total as f64
        },
        total_latency_ms,
        cases: results,
    }
}

/// Run a suite through a synchronous runner (used by tests and embedders;
/// the `nexus eval` CLI drives its async runner against the same scorer).
/// A runner error fails that case with a single recorded reason instead of
/// aborting the suite.
pub fn run_suite<F>(suite: &EvalSuite, mut runner: F) -> EvalReport
where
    F: FnMut(&EvalCase) -> Result<(String, u64)>,
{
    let mut results = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        let result = match runner(case) {
            Ok((response, latency_ms)) => score_case(case, &response, latency_ms),
            Err(err) => CaseResult {
                name: case.name.clone(),
                passed: false,
                failures: vec![format!("runner error: {err}")],
                latency_ms: 0,
                response_chars: 0,
            },
        };
        results.push(result);
    }
    let name = if suite.name.is_empty() {
        "unnamed".to_string()
    } else {
        suite.name.clone()
    };
    summarize(&name, results)
}

/// One-line-per-case human report for the terminal.
pub fn format_report(report: &EvalReport) -> String {
    let mut out = String::with_capacity(512);
    out.push_str(&format!(
        "eval suite {:?}: {}/{} passed ({:.0}%) in {}ms\n",
        report.suite,
        report.passed,
        report.total,
        report.pass_rate * 100.0,
        report.total_latency_ms
    ));
    for case in &report.cases {
        if case.passed {
            out.push_str(&format!(
                "  PASS {} ({}ms, {} chars)\n",
                case.name, case.latency_ms, case.response_chars
            ));
        } else {
            out.push_str(&format!("  FAIL {} ({}ms)\n", case.name, case.latency_ms));
            for failure in &case.failures {
                out.push_str(&format!("       - {failure}\n"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(json: &str) -> EvalCase {
        serde_json::from_str(json).expect("case json")
    }

    #[test]
    fn scores_must_contain_insensitive_by_default() {
        let c = case(r#"{ "name": "cap", "prompt": "Capital of France?",
                        "mustContain": ["Paris"] }"#);
        let r = score_case(&c, "The capital is paris.", 120);
        assert!(r.passed, "{r:?}");
        assert_eq!(r.response_chars, 21);
        let miss = score_case(&c, "London.", 120);
        assert!(!miss.passed);
        assert!(miss.failures[0].contains("missing required text"));
    }

    #[test]
    fn case_sensitive_mode_and_forbidden_text() {
        let c = case(r#"{ "name": "x", "prompt": "p", "caseSensitive": true,
                        "mustContain": ["Paris"], "mustNotContain": ["Error"] }"#);
        assert!(score_case(&c, "Paris", 1).passed);
        assert!(!score_case(&c, "paris", 1).passed, "lowercase must fail when sensitive");
        let bad = score_case(&c, "Paris? Error: boom", 1);
        assert!(!bad.passed);
        assert!(bad.failures.iter().any(|f| f.contains("forbidden")));
    }

    #[test]
    fn regex_and_latency_budget_and_empty_response() {
        let c = case(r#"{ "name": "n", "prompt": "p", "mustMatch": "^2\\s*$",
                        "maxLatencyMs": 500 }"#);
        assert!(score_case(&c, "2", 499).passed);
        assert!(!score_case(&c, "2", 501).passed, "over budget must fail");
        assert!(!score_case(&c, "three", 10).passed, "regex must fail");
        let empty = score_case(&c, "  ", 10);
        assert!(!empty.passed);
        assert!(empty.failures.iter().any(|f| f.contains("empty response")));
    }

    #[test]
    fn suite_validation_rejects_empty_and_bad_regex() {
        assert!(EvalSuite::from_json(r#"{ "name": "s", "cases": [] }"#).is_err());
        assert!(EvalSuite::from_json(
            r#"{ "cases": [{ "name": "a", "prompt": "p", "mustMatch": "(" }] }"#
        )
        .is_err());
        assert!(EvalSuite::from_json(
            r#"{ "cases": [{ "name": "", "prompt": "p" }] }"#
        )
        .is_err());
        let ok = EvalSuite::from_json(
            r#"{ "name": "s", "cases": [{ "name": "a", "prompt": "p" }] }"#,
        )
        .unwrap();
        assert_eq!(ok.cases.len(), 1);
    }

    #[test]
    fn run_suite_with_fake_runner_aggregates_and_survives_errors() {
        let suite = EvalSuite::from_json(
            r#"{ "name": "fake", "cases": [
                { "name": "ok", "prompt": "p1", "mustContain": ["yes"] },
                { "name": "boom", "prompt": "p2" },
                { "name": "miss", "prompt": "p3", "mustContain": ["nope"] }
            ] }"#,
        )
        .unwrap();
        let report = run_suite(&suite, |case| match case.name.as_str() {
            "ok" => Ok(("yes it is".into(), 42)),
            "boom" => anyhow::bail!("backend down"),
            _ => Ok(("nothing here".into(), 7)),
        });
        assert_eq!(report.total, 3);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 2);
        assert!((report.pass_rate - (1.0 / 3.0)).abs() < 1e-9);
        assert_eq!(report.total_latency_ms, 49);
        assert!(report.cases[1].failures[0].contains("runner error"));
        let text = format_report(&report);
        assert!(text.contains("PASS ok"), "{text}");
        assert!(text.contains("FAIL boom"), "{text}");
        // Report round-trips as JSON (the --json report file contract).
        let json = serde_json::to_string(&report).unwrap();
        assert!(json.contains("\"passRate\""), "{json}");
    }
}
