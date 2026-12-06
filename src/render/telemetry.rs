//! Aggregate-only render-outcome telemetry (zero message content or PII).

use std::collections::BTreeMap;

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

const MAX_BUCKETS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderOutcome {
    Ok,
    Parse,
    Shape,
    Runtime,
}

impl RenderOutcome {
    pub fn from_validator_code(code: &str) -> Self {
        match code {
            "ok" => Self::Ok,
            "parse" | "empty" => Self::Parse,
            "shape" | "too_many_points" | "length_mismatch" => Self::Shape,
            _ => Self::Runtime,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderTelemetryEvent {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_model")]
    pub model: String,
    pub kind: String,
    pub outcome: RenderOutcome,
    #[serde(default)]
    pub ms: u64,
}

fn default_provider() -> String {
    "gemini".to_string()
}

fn default_model() -> String {
    "unknown".to_string()
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderCounters {
    pub ok: u64,
    pub parse: u64,
    pub shape: u64,
    pub runtime: u64,
    pub total_ms: u64,
}

impl RenderCounters {
    pub fn total(&self) -> u64 {
        self.ok + self.parse + self.shape + self.runtime
    }

    pub fn failure_rate(&self) -> f64 {
        let total = self.total();
        if total == 0 {
            0.0
        } else {
            (total - self.ok) as f64 / total as f64
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderTelemetrySummaryRow {
    pub provider: String,
    pub model: String,
    pub kind: String,
    pub ok: u64,
    pub parse: u64,
    pub shape: u64,
    pub runtime: u64,
    pub total: u64,
    pub failure_rate: f64,
    pub avg_ms: f64,
}

type BucketKey = (String, String, String);

static TELEMETRY_BUCKETS: Lazy<Mutex<BTreeMap<BucketKey, RenderCounters>>> =
    Lazy::new(|| Mutex::new(BTreeMap::new()));

fn sanitize_label(s: &str, fallback: &str) -> String {
    let clean: String = s
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .take(64)
        .collect();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean
    }
}

pub fn record_render_event(ev: &RenderTelemetryEvent) {
    let key = (
        sanitize_label(&ev.provider, "gemini"),
        sanitize_label(&ev.model, "unknown"),
        sanitize_label(&ev.kind, "unknown"),
    );

    let mut map = TELEMETRY_BUCKETS.lock();
    if !map.contains_key(&key) && map.len() >= MAX_BUCKETS {
        return;
    }
    let entry = map.entry(key).or_default();
    match ev.outcome {
        RenderOutcome::Ok => entry.ok += 1,
        RenderOutcome::Parse => entry.parse += 1,
        RenderOutcome::Shape => entry.shape += 1,
        RenderOutcome::Runtime => entry.runtime += 1,
    }
    entry.total_ms = entry.total_ms.saturating_add(ev.ms.min(60_000));
}

pub fn telemetry_snapshot() -> Vec<RenderTelemetrySummaryRow> {
    let map = TELEMETRY_BUCKETS.lock();
    map.iter()
        .map(|((provider, model, kind), c)| {
            let total = c.total();
            RenderTelemetrySummaryRow {
                provider: provider.clone(),
                model: model.clone(),
                kind: kind.clone(),
                ok: c.ok,
                parse: c.parse,
                shape: c.shape,
                runtime: c.runtime,
                total,
                failure_rate: c.failure_rate(),
                avg_ms: if total > 0 {
                    c.total_ms as f64 / total as f64
                } else {
                    0.0
                },
            }
        })
        .collect()
}

#[cfg(test)]
pub fn reset_telemetry_for_tests() {
    TELEMETRY_BUCKETS.lock().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_aggregate_counts_and_failure_rate_without_content() {
        reset_telemetry_for_tests();
        record_render_event(&RenderTelemetryEvent {
            provider: "gemini".into(),
            model: "gemini-flash-lite-latest".into(),
            kind: "chart".into(),
            outcome: RenderOutcome::Ok,
            ms: 12,
        });
        record_render_event(&RenderTelemetryEvent {
            provider: "gemini".into(),
            model: "gemini-flash-lite-latest".into(),
            kind: "chart".into(),
            outcome: RenderOutcome::Parse,
            ms: 4,
        });

        let snap = telemetry_snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].ok, 1);
        assert_eq!(snap[0].parse, 1);
        assert_eq!(snap[0].total, 2);
        assert!((snap[0].failure_rate - 0.5).abs() < 1e-6);
        assert!((snap[0].avg_ms - 8.0).abs() < 1e-6);
    }
}
