import { describe, expect, test, beforeEach } from "bun:test";
import {
  enqueueRenderTelemetry,
  flushRenderTelemetry,
  resetRenderTelemetryQueueForTests,
} from "../lib/telemetry";

describe("render telemetry", () => {
  beforeEach(() => {
    resetRenderTelemetryQueueForTests();
  });

  test("batches queued events and swallows transport failures cleanly", async () => {
    enqueueRenderTelemetry({
      provider: "gemini",
      model: "gemini-flash-lite-latest",
      kind: "chart",
      outcome: "ok",
      ms: 12,
    });
    enqueueRenderTelemetry({
      provider: "gemini",
      model: "gemini-flash-lite-latest",
      kind: "mermaid",
      outcome: "parse",
      ms: 5,
    });

    let sentCount = 0;
    const flushed = await flushRenderTelemetry(async (events) => {
      sentCount = events.length;
      return { ok: true, accepted: events.length };
    });
    expect(flushed).toBe(2);
    expect(sentCount).toBe(2);

    enqueueRenderTelemetry({
      provider: "gemini",
      model: "gemini-flash-lite-latest",
      kind: "kpi",
      outcome: "shape",
      ms: 2,
    });
    const failed = await flushRenderTelemetry(async () => {
      throw new Error("offline");
    });
    expect(failed).toBe(0);
  });
});
