//! Micro-benchmarks for the paths that run on every turn.
//!
//! `cargo bench` (or `bun run bench`) builds with the release profile. Each
//! measurement is the best of several samples after warm-up, which is stable
//! enough for spotting regressions on a laptop without pulling in a
//! benchmarking framework.
//!
//! Covered:
//! - SSE framing + payload interpretation (per streamed chunk)
//! - Gemini request-body serialization (per model round)
//! - history building (per turn, over the whole conversation)
//! - event→JSON envelope serialization and burst coalescing (per pump batch)
//! - text sanitizers (per tool result / stream part)
//! - the event pump end-to-end: queue push → coalesce → broadcast

use std::hint::black_box;
use std::time::{Duration, Instant};

use nexus_rs::chat::ChatEvent;
use nexus_rs::gemini::client::{SseParser, apply_payload, request_body_bytes};
use nexus_rs::gemini::history::build_gemini_history;
use nexus_rs::gemini::types::{Content, GenerateRequest, GenerateRound};
use nexus_rs::types::{
    GeminiModel, Message, Role, ToolCallEntry, ToolStatus,
};
use nexus_rs::utils::model_text::sanitize_model_text;
use nexus_rs::utils::tool_output::sanitize_tool_bytes;
use nexus_rs::web::conv::event_to_json_string;

const WARMUP: usize = 3;
const SAMPLES: usize = 9;

/// Best-of-N wall time for one closure invocation.
fn measure(mut f: impl FnMut()) -> Duration {
    for _ in 0..WARMUP {
        f();
    }
    let mut best = Duration::MAX;
    for _ in 0..SAMPLES {
        let started = Instant::now();
        f();
        best = best.min(started.elapsed());
    }
    best
}

fn rate(bytes: usize, per_iter: Duration) -> f64 {
    let secs = per_iter.as_secs_f64();
    if secs <= 0.0 {
        return f64::INFINITY;
    }
    bytes as f64 / secs / (1024.0 * 1024.0)
}

fn print_row(name: &str, per_iter: Duration, iters: u64, detail: &str) {
    let per = per_iter.as_secs_f64() / iters as f64;
    let (value, unit) = if per >= 1e-3 {
        (per * 1e3, "ms")
    } else if per >= 1e-6 {
        (per * 1e6, "µs")
    } else {
        (per * 1e9, "ns")
    };
    println!("{name:<34} {value:>10.2} {unit}/op  {detail}");
}

fn main() {
    println!(
        "nexus-rs hot paths — best of {SAMPLES} (release profile)\n\
         {:<34} {:>10}      note",
        "benchmark", "time"
    );
    println!("{}", "-".repeat(96));

    bench_sse_framing();
    bench_payload_interpretation();
    bench_request_body();
    bench_history_build();
    bench_event_envelopes();
    bench_coalesce();
    bench_sanitizers();
    bench_pump_end_to_end();
}

// ─────────────────────────────────────────────
// SSE transport
// ─────────────────────────────────────────────

/// One realistic Gemini SSE chunk: a text part plus usage metadata (~180 B).
fn sse_chunk(index: usize) -> Vec<u8> {
    format!(
        "data: {{\"candidates\":[{{\"content\":{{\"parts\":[{{\"text\":\"token {index} lorem ipsum dolor sit amet\"}}],\"role\":\"model\"}},\"finishReason\":\"STOP\"}}],\"usageMetadata\":{{\"totalTokenCount\":{index}}}}}\n\n"
    )
    .into_bytes()
}

fn bench_sse_framing() {
    let chunks: Vec<Vec<u8>> = (0..64).map(sse_chunk).collect();
    let mut stream = Vec::with_capacity(64 * 256);
    for chunk in &chunks {
        stream.extend_from_slice(chunk);
    }
    let bytes = stream.len() as u64;
    let mut parser = SseParser::default();
    let mut scratch = Vec::new();
    let mut events = 0u64;
    let elapsed = measure(|| {
        let mut seen = 0u64;
        // Feed in 200-byte slices: the parser sees frames split across reads.
        for slice in stream.chunks(200) {
            parser.push(black_box(slice));
            while parser.next_payload(&mut scratch) {
                black_box(&scratch);
                seen += 1;
            }
        }
        events = seen;
    });
    print_row(
        "sse framing (200B reads)",
        elapsed,
        1,
        &format!("{bytes} B -> {events} events, {:.1} MiB/s", rate(bytes as usize, elapsed)),
    );
}

fn bench_payload_interpretation() {
    let payload = sse_chunk(7);
    let payload = payload
        .strip_prefix(b"data: ")
        .and_then(|p| p.strip_suffix(b"\n\n"))
        .unwrap();
    let mut round = GenerateRound::default();
    let mut usage = 0i64;
    let elapsed = measure(|| {
        apply_payload(&mut round, &mut usage, black_box(payload), &mut |chunk| {
            if let nexus_rs::gemini::client::StreamChunk::Text(text) = chunk {
                black_box(text);
            }
        })
        .expect("fixture parses");
    });
    print_row(
        "sse payload -> round",
        elapsed,
        1,
        &format!("{} B payload, {} B text", payload.len(), round.text.len()),
    );
}

fn bench_request_body() {
    let mut contents = Vec::with_capacity(201);
    for i in 0..200 {
        if i % 2 == 0 {
            contents.push(Content::user_text(format!("question {i}: {}", "lorem ipsum ".repeat(12))));
        } else {
            contents.push(Content::model_text(format!("answer {i}: {}", "dolor sit amet ".repeat(20))));
        }
    }
    let req = GenerateRequest {
        model: GeminiModel::FlashLiteLatest,
        system_instruction: "You are Nexus. ".repeat(200),
        tools: Vec::new(),
        temperature: Some(0.7),
        top_p: Some(0.95),
        max_output_tokens: Some(8192),
        thinking: None,
    };
    let elapsed = measure(|| {
        black_box(request_body_bytes(black_box(&req), black_box(&contents)).expect("serializes"));
    });
    let bytes = request_body_bytes(&req, &contents).map(|b| b.len()).unwrap_or(0);
    print_row(
        "gemini request body",
        elapsed,
        1,
        &format!("{bytes} B, 200 turns, {:.1} MiB/s", rate(bytes, elapsed)),
    );
}

// ─────────────────────────────────────────────
// History
// ─────────────────────────────────────────────

fn tool_entry(i: usize) -> ToolCallEntry {
    ToolCallEntry {
        id: format!("call-{i}"),
        name: if i.is_multiple_of(2) { "read_file" } else { "run_command" }.into(),
        args: serde_json::json!({ "path": format!("src/module_{i}.rs") }),
        status: ToolStatus::Done,
        output: Some("fn main() {\n    println!(\"hello\");\n}\n".repeat(20)),
        error: None,
        duration_ms: Some(12),
        started_at: None,
    }
}

fn conversation(turns: usize) -> Vec<Message> {
    let mut messages = Vec::with_capacity(turns * 2);
    for i in 0..turns {
        let mut user = Message::new(Role::User, format!("turn {i}: explain {}", "the code ".repeat(30)));
        if i % 3 == 1 {
            user.tool_calls = (0..4).map(tool_entry).collect();
        }
        messages.push(user);
        let mut model = Message::new(Role::Assistant, format!("answer {i}: {}", "detail ".repeat(80)));
        if i % 3 == 1 {
            model.tool_calls = (0..4).map(tool_entry).collect();
        }
        messages.push(model);
    }
    messages
}

fn bench_history_build() {
    let messages = conversation(100); // 200 messages, ~200 KB of text
    let bytes: usize = messages
        .iter()
        .map(|m| m.content.len() + m.tool_calls.iter().map(|t| t.output.as_deref().unwrap_or("").len()).sum::<usize>())
        .sum();
    let elapsed = measure(|| {
        black_box(build_gemini_history(black_box(&messages)));
    });
    print_row(
        "build gemini history",
        elapsed,
        1,
        &format!("200 msgs / {:.0} KiB -> {:.1} MiB/s", bytes as f64 / 1024.0, rate(bytes, elapsed)),
    );
    // The pre-optimization turn path deep-cloned the whole transcript and
    // THEN built from the clone; the borrowed build above skips the clone.
    // This row prices the clone so the saving stays visible as history grows.
    let clone_elapsed = measure(|| {
        let cloned = black_box(&messages).clone();
        black_box(build_gemini_history(black_box(&cloned)));
    });
    print_row(
        "clone+build history (old path)",
        clone_elapsed,
        1,
        &format!("200 msgs / {:.0} KiB incl. deep clone", bytes as f64 / 1024.0),
    );
}

// ─────────────────────────────────────────────────────
// Browser transport: envelopes + burst coalescing + pump
// ─────────────────────────────────────────────────────

fn bench_event_envelopes() {
    let delta = ChatEvent::StreamDelta("streamed token ".repeat(8));
    let calls = ChatEvent::ToolCallsUpdated(std::sync::Arc::new(
        (0..8).map(tool_entry).collect::<Vec<_>>(),
    ));
    let commit = ChatEvent::HistoryCommitted(Box::new(nexus_rs::types::HistoryItem::Message(
        Message::new(Role::Assistant, "answer ".repeat(2_000)),
    )));
    for (label, event) in [
        ("envelope: stream delta", &delta),
        ("envelope: tool snapshot (8)", &calls),
        ("envelope: committed msg (12K)", &commit),
    ] {
        let elapsed = measure(|| {
            black_box(event_to_json_string(black_box(event)));
        });
        let bytes = event_to_json_string(event).len();
        print_row(label, elapsed, 1, &format!("{bytes} B"));
    }
}

/// A pump batch: 200 deltas interleaved with snapshot updates.
fn coalesce_batch() -> Vec<ChatEvent> {
    let mut batch = Vec::with_capacity(256);
    for i in 0..200 {
        batch.push(ChatEvent::StreamDelta(format!("tok{i} ")));
        if i % 40 == 0 {
            batch.push(ChatEvent::TokensUpdated(i as i64));
        }
    }
    batch
}

fn bench_coalesce() {
    // `coalesce` consumes its input, so each sample gets a freshly built
    // batch; construction stays outside the timed section.
    let mut best = Duration::MAX;
    let mut out_len = 0usize;
    for _ in 0..SAMPLES {
        let batch = coalesce_batch();
        let started = Instant::now();
        let out = nexus_rs::web::state::coalesce(black_box(batch));
        best = best.min(started.elapsed());
        out_len = out.len();
    }
    print_row(
        "coalesce pump batch",
        best,
        1,
        &format!("{} events -> {out_len} frames", coalesce_batch().len()),
    );
}

fn bench_sanitizers() {
    let clean = "fn main() {\n    println!(\"hello world\");\n}\n".repeat(64);
    let noisy = "\x1b[31mwarning\x1b[0m: \x1b[1munused\x1b[0m\r\n".repeat(128);
    let elapsed = measure(|| {
        black_box(sanitize_tool_bytes(black_box(&clean)));
    });
    print_row(
        "sanitize tool output (clean)",
        elapsed,
        1,
        &format!("{:.0} KiB", clean.len() as f64 / 1024.0),
    );
    let elapsed = measure(|| {
        black_box(sanitize_tool_bytes(black_box(&noisy)));
    });
    print_row(
        "sanitize tool output (ansi)",
        elapsed,
        1,
        &format!("{:.0} KiB", noisy.len() as f64 / 1024.0),
    );

    let prose = "Here is why the borrow ends: `let x = y.borrow();` scopes to the block.\n\n".repeat(32);
    let elapsed = measure(|| {
        black_box(sanitize_model_text(black_box(&prose)));
    });
    print_row(
        "sanitize model text",
        elapsed,
        1,
        &format!("{:.0} KiB", prose.len() as f64 / 1024.0),
    );
}

/// End-to-end pump throughput: push 2 000 deltas through the ordered queue,
/// coalesce them in the pump, and receive the resulting SSE frames.
fn bench_pump_end_to_end() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("bench runtime");
    runtime.block_on(async {
        let (events, queue) = nexus_rs::chat::bounded_chat_event_channel(4_096);
        let (bus, mut subscriber) = tokio::sync::broadcast::channel::<std::sync::Arc<str>>(1_024);
        nexus_rs::web::state::spawn_pump(queue, bus);

        const EVENTS: usize = 2_000;
        tokio::time::sleep(Duration::from_millis(20)).await; // let the pump park
        let payload = "token ".repeat(4);
        let started = Instant::now();
        for _ in 0..EVENTS {
            events
                .send(ChatEvent::StreamDelta(payload.clone()))
                .expect("queue accepts under capacity");
        }
        events.send(ChatEvent::TurnFinished).expect("sentinel accepted");
        let mut frames = 0usize;
        loop {
            let frame = subscriber.recv().await.expect("pump alive");
            frames += 1;
            if frame.contains("\"turnFinished\"") {
                break;
            }
        }
        let elapsed = started.elapsed();
        print_row(
            "pump: queue -> SSE frames",
            elapsed,
            EVENTS as u64,
            &format!(
                "{EVENTS} deltas -> {frames} frames ({:.1} MiB/s of text)",
                rate(EVENTS * payload.len(), elapsed)
            ),
        );
    });
}
