use futures_util::StreamExt as _;
use futures_util::stream;
use axum::response::sse::Sse;
use futures_util::Stream;
use std::convert::Infallible;
use tokio::sync::broadcast;
use super::state::{self, AppState};
use axum::extract::State;
use serde_json::json;
use std::sync::Arc;

// ─────────────────────────────────────────────
// SSE — the one live stream
// ─────────────────────────────────────────────

/// Subscribe to the fan-out bus; prepend one `state` snapshot so a fresh
/// connection renders immediately without a second round-trip.
pub(crate) async fn get_events(
    State(st): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>> {
    // Subscribe before the asynchronous snapshot work. Any events produced
    // during that work stay buffered and replay after the state frame, so a
    // reconnect cannot miss an active turn's stream deltas.
    let rx = st.bus.subscribe();
    let mut boot = state::build_state(&st).await;
    boot["type"] = json!("state");
    let initial = Ok(axum::response::sse::Event::default().data(boot.to_string()));

    let tail = stream::unfold(rx, move |mut rx| async move {
        match rx.recv().await {
            Ok(payload) => Some((Ok(axum::response::sse::Event::default().data(payload)), rx)),
            Err(broadcast::error::RecvError::Lagged(n)) => {
                // Subscriber fell behind — nudge a resync, keep going.
                let warning = axum::response::sse::Event::default()
                    .data(json!({ "type": "lagged", "missed": n }).to_string());
                Some((Ok(warning), rx))
            }
            Err(broadcast::error::RecvError::Closed) => None,
        }
    });

    let chained = stream::iter([initial]).chain(tail);
    sse_response(chained)
}

pub(crate) fn sse_response(
    s: impl Stream<Item = Result<axum::response::sse::Event, Infallible>> + Send + 'static,
) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>> {
    Sse::new(s).keep_alive(axum::response::sse::KeepAlive::default())
}

