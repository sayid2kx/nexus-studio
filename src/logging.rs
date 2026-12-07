//! Minimal structured logging for the server, built on the `tracing`
//! facade that is already in the dependency tree (via `mongodb`).
//!
//! There is no `tracing-subscriber` dependency: this module implements the
//! one thing the backend needs - a thread-safe JSON-lines writer to stderr -
//! as a tiny [`Subscriber`]. Events emitted by our own code *and* by
//! dependencies that use `tracing` (e.g. the MongoDB driver) share one
//! output format.
//!
//! Configuration (environment):
//! - `NEXUS_LOG` - maximum level: `error|warn|info|debug|trace|off`
//!   (default `info`).
//! - `NEXUS_LOG_FORMAT` - `json` (default) or `pretty` for human eyes.
//!
//! ```text
//! {"ts":"2026-12-07T10:00:00.123Z","level":"INFO","target":"nexus_rs::web","msg":"request","fields":{"method":"GET","path":"/api/state","status":"200","ms":"1"}}
//! ```

use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::field::{Field, Visit};
use tracing::level_filters::LevelFilter;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Output shape for one log line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFormat {
    Json,
    Pretty,
}

/// Parse `NEXUS_LOG` into a [`LevelFilter`]; unknown values fall back to
/// `info` so a typo never silences the server.
pub fn level_filter_from(raw: Option<&str>) -> LevelFilter {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("off" | "none") => LevelFilter::OFF,
        Some("error") => LevelFilter::ERROR,
        Some("warn" | "warning") => LevelFilter::WARN,
        Some("debug") => LevelFilter::DEBUG,
        Some("trace") => LevelFilter::TRACE,
        _ => LevelFilter::INFO,
    }
}

/// Parse `NEXUS_LOG_FORMAT`; anything but `pretty` means JSON.
pub fn format_from(raw: Option<&str>) -> LogFormat {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("pretty") => LogFormat::Pretty,
        _ => LogFormat::Json,
    }
}

/// Escape one string for embedding in a JSON document.
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

/// Render one event as a single JSON object (no trailing newline).
pub fn render_json(
    ts: &str,
    level: &str,
    target: &str,
    message: &str,
    fields: &[(&str, String)],
) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(128 + message.len());
    let _ = write!(
        out,
        "{{\"ts\":\"{}\",\"level\":\"{}\",\"target\":\"{}\",\"msg\":\"{}\"",
        json_escape(ts),
        json_escape(level),
        json_escape(target),
        json_escape(message)
    );
    if !fields.is_empty() {
        out.push_str(",\"fields\":{");
        for (i, (key, value)) in fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "\"{}\":\"{}\"", json_escape(key), json_escape(value));
        }
        out.push('}');
    }
    out.push('}');
    out
}

/// Render one event for a terminal reader (no trailing newline).
pub fn render_pretty(
    ts: &str,
    level: &str,
    target: &str,
    message: &str,
    fields: &[(&str, String)],
) -> String {
    use std::fmt::Write as _;
    // RFC3339 `YYYY-MM-DDTHH:MM:SS.mmmZ` -> `HH:MM:SS.mmm`; keep the full
    // timestamp if the input is not in that shape.
    let time = ts.get(11..23).unwrap_or(ts);
    let mut out = format!("{time} {level:<5} {target}: {message}");
    for (key, value) in fields {
        let _ = write!(out, " {key}={value}");
    }
    out
}

/// Collects an event's `message` plus every other field as `(name, value)`.
#[derive(Default)]
struct CollectFields {
    message: Option<String>,
    fields: Vec<(&'static str, String)>,
}

impl Visit for CollectFields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(value.to_owned());
        } else {
            self.fields.push((field.name(), value.to_owned()));
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let rendered = format!("{value:?}");
        if field.name() == "message" {
            self.message = Some(rendered);
        } else {
            self.fields.push((field.name(), rendered));
        }
    }
}

/// JSON-lines (or pretty) subscriber writing to stderr.
struct NexusSubscriber {
    max_level: LevelFilter,
    format: LogFormat,
    next_span: AtomicU64,
}

impl Subscriber for NexusSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        LevelFilter::from_level(*metadata.level()) <= self.max_level
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(self.next_span.fetch_add(1, Ordering::Relaxed))
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        use std::io::Write as _;

        let meta = event.metadata();
        let mut visitor = CollectFields::default();
        event.record(&mut visitor);

        let level = meta.level().to_string();
        let message = visitor.message.as_deref().unwrap_or("");
        let line = match self.format {
            LogFormat::Json => {
                let ts = chrono::Utc::now()
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
                render_json(&ts, &level, meta.target(), message, &visitor.fields)
            }
            LogFormat::Pretty => {
                let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
                render_pretty(&ts, &level, meta.target(), message, &visitor.fields)
            }
        };
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// Install the global subscriber and the panic hook exactly once.
///
/// Safe to call from the server binary only: global state is process-wide,
/// so tests never call it (they exercise the pure render helpers instead).
pub fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let max_level = level_filter_from(std::env::var("NEXUS_LOG").ok().as_deref());
        let format = format_from(std::env::var("NEXUS_LOG_FORMAT").ok().as_deref());
        let subscriber = NexusSubscriber {
            max_level,
            format,
            next_span: AtomicU64::new(1),
        };
        // Another subscriber may already be installed (embedders); keep theirs.
        let _ = tracing::subscriber::set_global_default(subscriber);
        install_panic_hook();
    });
}

/// Report panics as structured error events (then defer to the default hook,
/// which prints the standard message and backtrace hint to stderr).
///
/// With `panic = "abort"` removed from the release profile, a panic only
/// unwinds the task that hit it - this hook makes sure it is never silent.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic payload>".to_owned());
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown>".to_owned());
        let thread = std::thread::current()
            .name()
            .unwrap_or("<unnamed>")
            .to_owned();
        tracing::error!(
            target: "nexus",
            panic = %payload,
            location = %location,
            thread = %thread,
            "panic caught; unwinding the task, server keeps running"
        );
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_parsing_is_case_insensitive_with_info_default() {
        assert_eq!(level_filter_from(Some("DEBUG")), LevelFilter::DEBUG);
        assert_eq!(level_filter_from(Some(" warn ")), LevelFilter::WARN);
        assert_eq!(level_filter_from(Some("off")), LevelFilter::OFF);
        assert_eq!(level_filter_from(Some("nonsense")), LevelFilter::INFO);
        assert_eq!(level_filter_from(None), LevelFilter::INFO);
    }

    #[test]
    fn format_parsing_defaults_to_json() {
        assert_eq!(format_from(Some("pretty")), LogFormat::Pretty);
        assert_eq!(format_from(Some("PRETTY")), LogFormat::Pretty);
        assert_eq!(format_from(Some("json")), LogFormat::Json);
        assert_eq!(format_from(None), LogFormat::Json);
    }

    #[test]
    fn json_escape_covers_quotes_newlines_and_controls() {
        assert_eq!(json_escape("plain"), "plain");
        assert_eq!(json_escape("a\"b"), "a\\\"b");
        assert_eq!(json_escape("a\\b"), "a\\\\b");
        assert_eq!(json_escape("line\nnext\ttab"), "line\\nnext\\ttab");
        assert_eq!(json_escape("\u{1}"), "\\u0001");
    }

    #[test]
    fn render_json_is_one_valid_object_with_escaped_fields() {
        let line = render_json(
            "2026-12-07T10:00:00.123Z",
            "INFO",
            "nexus_rs::web",
            "request \"ok\"",
            &[("path", "/api/state".to_owned()), ("status", "200".to_owned())],
        );
        assert!(line.starts_with('{') && line.ends_with('}'));
        assert!(!line.contains('\n'));
        // Must round-trip as JSON with the expected structure.
        let parsed: serde_json::Value = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(parsed["level"], "INFO");
        assert_eq!(parsed["msg"], "request \"ok\"");
        assert_eq!(parsed["fields"]["path"], "/api/state");
        assert_eq!(parsed["fields"]["status"], "200");
    }

    #[test]
    fn render_json_omits_fields_object_when_empty() {
        let line = render_json("t", "WARN", "target", "hello", &[]);
        assert!(!line.contains("fields"));
        let parsed: serde_json::Value = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(parsed["msg"], "hello");
    }

    #[test]
    fn render_pretty_compacts_the_timestamp_and_appends_fields() {
        let line = render_pretty(
            "2026-12-07T10:11:12.345Z",
            "ERROR",
            "nexus",
            "boom",
            &[("panic", "index out of bounds".to_owned())],
        );
        assert_eq!(line, "10:11:12.345 ERROR nexus: boom panic=index out of bounds");
    }
}
