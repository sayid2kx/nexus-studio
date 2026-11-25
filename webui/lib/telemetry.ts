"use client";

import type { RenderOutcome, RenderTelemetryEvent } from "@/types/render";
import { api } from "./api";
import { useNexus } from "./store";

const MAX_QUEUE = 50;
let queue: RenderTelemetryEvent[] = [];
let scheduled = false;

function scheduleFlush() {
  if (scheduled || typeof window === "undefined") return;
  scheduled = true;
  const run = () => {
    scheduled = false;
    void flushRenderTelemetry();
  };
  if (typeof window.requestIdleCallback === "function") {
    window.requestIdleCallback(run, { timeout: 2500 });
  } else {
    window.setTimeout(run, 1500);
  }
}

export function enqueueRenderTelemetry(event: RenderTelemetryEvent): void {
  if (queue.length >= MAX_QUEUE) {
    queue = queue.slice(1);
  }
  queue.push(event);
  scheduleFlush();
}

export async function flushRenderTelemetry(
  sender: (events: RenderTelemetryEvent[]) => Promise<unknown> = (events) =>
    api.renderTelemetry(events),
): Promise<number> {
  if (queue.length === 0) return 0;
  const batch = queue.splice(0, MAX_QUEUE);
  try {
    await sender(batch);
    return batch.length;
  } catch {
    // Telemetry is strictly best-effort and must never surface errors to users.
    return 0;
  }
}

export function reportRenderOutcome(kind: string, outcome: RenderOutcome, ms = 0): void {
  const model = useNexus.getState().session?.model || "unknown";
  enqueueRenderTelemetry({
    provider: "gemini",
    model,
    kind,
    outcome,
    ms: Math.max(0, Math.round(ms)),
  });
}

export function resetRenderTelemetryQueueForTests(): void {
  queue = [];
  scheduled = false;
}
