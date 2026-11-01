// Live stream — one EventSource over the bus, with resilient reconnect.
//
// Reconnection contract (mirrors routes.rs): every mutation is a small
// idempotent POST and the first SSE frame is a full state snapshot, so a
// drop means: reopen SSE, re-GET /api/state, repaint. Stream text is
// intentionally NOT re-requested.
//
// Lifecycle rule (the 2026-11-01 "no response ever" bug): the stream is
// OWNED by this module once opened. React effects must NOT close it on
// re-render — only an explicit `closeNexusStream` (real unmount) or a
// superseded connection inside `connect()` may close a source.

"use client";

import { bootstrapTokenFromUrl, eventSourceUrl, getToken } from "./api";
import { useNexus, resyncState } from "./store";
import type { Envelope } from "@/types/wire";

export { resyncState };

let source: EventSource | null = null;
let retry = 0;
let wantOpen = false;

function handle(envelope: Envelope) {
  try {
    useNexus.getState().applyEnvelope(envelope);
  } catch (err) {
    console.error("[nexus] envelope handling failed", envelope, err);
  }
}

export function openNexusStream() {
  if (typeof window === "undefined") return;
  const wasOpen = wantOpen && source !== null;
  wantOpen = true;
  if (wasOpen) return;

  const connect = () => {
    if (!wantOpen) return;
    source?.close();
    source = new EventSource(eventSourceUrl());

    source.onopen = () => {
      retry = 0;
      useNexus.getState().setConn("live");
    };

    source.onmessage = (ev) => {
      try {
        handle(JSON.parse(ev.data) as Envelope);
      } catch (err) {
        console.error("[nexus] bad frame", err);
      }
    };

    source.onerror = () => {
      source?.close();
      source = null;
      if (!wantOpen) return;
      useNexus.getState().setConn("reconnecting");
      const wait = Math.min(4000, 500 * 2 ** retry++);
      setTimeout(() => {
        if (!wantOpen) return;
        // Resync first so nothing from the gap is silently lost — the bare
        // snapshot is wrapped as a `state` envelope by resyncState.
        resyncState()
          .catch(() => undefined)
          .finally(connect);
      }, wait);
    };
  };

  connect();
}

export function closeNexusStream() {
  wantOpen = false;
  source?.close();
  source = null;
}

// Token acquisition: URL ?token= (one time) → localStorage → gate prompt.
export function bootToken(): boolean {
  bootstrapTokenFromUrl();
  return getToken() !== "";
}
