import { describe, expect, test } from "bun:test";
import { mergeHistory, useNexus } from "../lib/store";
import type { MessageItem, SessionState } from "../types/wire";

function message(id: string, timestamp: string, content = id): MessageItem {
  return {
    id,
    role: "assistant",
    content,
    timestamp,
    isStreaming: false,
    toolCalls: [],
    attachments: [],
  };
}

describe("mergeHistory", () => {
  test("merges and sorts by timestamp without mutating inputs", () => {
    const current = [message("b", "2026-01-02T00:00:00Z")];
    const incoming = [message("a", "2026-01-01T00:00:00Z"), message("c", "2026-01-03T00:00:00Z")];
    const merged = mergeHistory(current, incoming);
    expect(merged.map((m) => m.id)).toEqual(["a", "b", "c"]);
    expect(current.map((m) => m.id)).toEqual(["b"]);
  });

  test("incoming wins on id collision (server is authoritative)", () => {
    const current = [message("a", "2026-01-01T00:00:00Z", "old")];
    const incoming = [message("a", "2026-01-01T00:00:00Z", "new")];
    const merged = mergeHistory(current, incoming);
    expect(merged).toHaveLength(1);
    expect(merged[0]?.content).toBe("new");
  });

  test("preserves ids when timestamps are equal (stable enough, no crash)", () => {
    const merged = mergeHistory(
      [message("x", "2026-01-01T00:00:00Z")],
      [message("y", "2026-01-01T00:00:00Z")],
    );
    expect(merged.map((m) => m.id).sort()).toEqual(["x", "y"]);
  });
});

describe("stop and cancellation state", () => {
  test("ignores incoming stream deltas while stopping and resets on busy=false", async () => {
    const baseSession: SessionState = {
      sessionId: "s1",
      sessionTitle: "Test session",
      cwd: "/tmp/test",
      model: "gemini-4-hydrogen",
      modelName: "Gemini 4 Hydrogen",
      mode: "code",
      modeName: "Coding",
      tokensUsed: 0,
      contextWindow: 1000000,
      busy: true,
      planRunning: false,
      autoMode: false,
      hasApiKey: true,
      todos: [],
      history: [],
      historyBefore: 0,
      historyHasMore: false,
      sessions: [],
    };
    useNexus.setState({
      session: baseSession,
      draft: "partial ",
      thought: "thinking ",
      thinking: true,
      stopping: true,
      pendingCodexAutoOpen: true,
    });

    // Closing Codex clears pendingCodexAutoOpen so deltas don't snap it back open
    useNexus.getState().setCodexOpen(false);
    expect(useNexus.getState().pendingCodexAutoOpen).toBe(false);

    // Deltas arriving after Stop clicked must not accumulate
    useNexus.getState().applyEnvelope({ type: "streamDelta", text: "more text" });
    useNexus.getState().applyEnvelope({ type: "thoughtDelta", text: "more thought" });
    useNexus.getState().applyEnvelope({ type: "thinking", active: true });
    await Bun.sleep(70);
    expect(useNexus.getState().draft).toBe("partial ");
    expect(useNexus.getState().thought).toBe("thinking ");
    expect(useNexus.getState().thinking).toBe(false);

    // Server finishing resets stopping + busy
    useNexus.getState().applyEnvelope({ type: "busy", busy: false });
    expect(useNexus.getState().stopping).toBe(false);
    expect(useNexus.getState().session?.busy).toBe(false);
  });

  test("clears live draft, thought, and tools on system error and turnFinished", () => {
    useNexus.setState({
      session: {
        sessionId: "s2",
        sessionTitle: "Error cleanup",
        cwd: "/tmp/test",
        model: "gemini-4-hydrogen",
        modelName: "Gemini 4 Hydrogen",
        mode: "code",
        modeName: "Coding",
        tokensUsed: 0,
        contextWindow: 1000000,
        busy: true,
        planRunning: false,
        autoMode: false,
        hasApiKey: true,
        todos: [],
        history: [],
        historyBefore: 0,
        historyHasMore: false,
        sessions: [],
      },
      draft: "partial text",
      thought: "thinking",
      thinking: true,
      liveTools: [
        {
          id: "t1",
          name: "read_file",
          args: { path: "a.rs" },
          status: "done",
        },
      ],
    });

    useNexus.getState().applyEnvelope({
      type: "historyCommitted",
      item: {
        type: "message",
        id: "err-1",
        role: "system",
        content: "**Error:** HTTP 503 — high demand",
        timestamp: "2026-11-26T00:00:00Z",
        isStreaming: false,
        toolCalls: [],
        attachments: [],
      },
    });
    expect(useNexus.getState().draft).toBe("");
    expect(useNexus.getState().thought).toBe("");
    expect(useNexus.getState().thinking).toBe(false);
    expect(useNexus.getState().liveTools).toEqual([]);

    // Also clears if turnFinished arrives directly after partial deltas
    useNexus.setState({ draft: "stray", thought: "stray", thinking: true });
    useNexus.getState().applyEnvelope({ type: "turnFinished" });
    expect(useNexus.getState().draft).toBe("");
    expect(useNexus.getState().thought).toBe("");
    expect(useNexus.getState().thinking).toBe(false);
  });
});
