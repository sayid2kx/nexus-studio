import { describe, expect, test } from "bun:test";
import {
  DEFAULT_PANEL_WIDTHS,
  clampLeftPanelWidth,
  mergeHistory,
  useNexus,
} from "../lib/store";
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

describe("left side panel, per-panel width memory, and file preview state", () => {
  test("remembers distinct widths per panel within 240px..40vw bounds", () => {
    useNexus.setState({
      panelWidths: { ...DEFAULT_PANEL_WIDTHS },
      panelWidthsHydrated: true,
      sidePanelTab: null,
      codexOpen: false,
    });

    expect(DEFAULT_PANEL_WIDTHS.security).toBeGreaterThan(DEFAULT_PANEL_WIDTHS.sessions);
    expect(DEFAULT_PANEL_WIDTHS.sessions).toBeGreaterThanOrEqual(300);
    expect(DEFAULT_PANEL_WIDTHS.security).toBeLessThanOrEqual(360);

    // Clamps below 240 and above 40% of viewport
    expect(clampLeftPanelWidth(120, 1440)).toBe(240);
    expect(clampLeftPanelWidth(900, 1440)).toBe(576);

    const st = useNexus.getState();
    st.openSidePanel("security");
    expect(useNexus.getState().sidePanelWidth).toBe(DEFAULT_PANEL_WIDTHS.security);
    st.setSidePanelWidth(440);
    expect(useNexus.getState().sidePanelWidth).toBe(440);

    st.openSidePanel("sessions");
    expect(useNexus.getState().sidePanelWidth).toBe(DEFAULT_PANEL_WIDTHS.sessions);
    st.setSidePanelWidth(260);
    expect(useNexus.getState().sidePanelWidth).toBe(260);

    // Switching back restores Security's remembered width
    st.openSidePanel("security");
    expect(useNexus.getState().sidePanelWidth).toBe(440);
    st.closeSidePanel();
  });

  test("entering Canvas mode clears any docked left panel and keeps file explorer modal decoupled", () => {
    useNexus.setState({
      session: {
        sessionId: "s-canvas",
        sessionTitle: "Canvas",
        cwd: "/tmp",
        model: "gemini-4-hydrogen",
        modelName: "Gemini 4 Hydrogen",
        mode: "code",
        modeName: "Coding",
        tokensUsed: 0,
        contextWindow: 1000000,
        busy: false,
        planRunning: false,
        autoMode: false,
        hasApiKey: true,
        todos: [],
        history: [],
        historyBefore: 0,
        historyHasMore: false,
        sessions: [],
      },
      sidePanelTab: null,
      fileExplorerOpen: false,
      codexOpen: false,
    });

    const st = useNexus.getState();
    st.openSidePanel("files");
    expect(useNexus.getState().sidePanelTab).toBe("files");
    expect(useNexus.getState().fileExplorerOpen).toBe(false);

    st.setCodexOpen(true);
    expect(useNexus.getState().codexOpen).toBe(true);
    expect(useNexus.getState().sidePanelTab).toBeNull();

    // Opening a temporary overlay in Canvas mode does not close Canvas
    st.openSidePanel("security");
    expect(useNexus.getState().sidePanelTab).toBe("security");
    expect(useNexus.getState().codexOpen).toBe(true);

    st.closeSidePanel();
    expect(useNexus.getState().sidePanelTab).toBeNull();
    expect(useNexus.getState().codexOpen).toBe(true);
  });

  test("manages main-area file preview state independently", () => {
    const st = useNexus.getState();
    st.openFilePreview("/ws/src/main.rs", 2048, true);
    expect(useNexus.getState().previewFilePath).toBe("/ws/src/main.rs");
    expect(useNexus.getState().previewFileSize).toBe(2048);
    expect(useNexus.getState().previewFromFilesPanel).toBe(true);

    st.closeFilePreview();
    expect(useNexus.getState().previewFilePath).toBeNull();
    expect(useNexus.getState().previewFileSize).toBeNull();
    expect(useNexus.getState().previewFromFilesPanel).toBe(false);
  });
});

describe("edit-and-branch composer prefill", () => {
  test("requestComposerPrefill stores text with a monotonically increasing nonce", () => {
    const st = useNexus.getState();
    st.requestComposerPrefill("first prompt");
    const first = useNexus.getState().composerPrefill;
    expect(first?.text).toBe("first prompt");

    st.requestComposerPrefill("second prompt");
    const second = useNexus.getState().composerPrefill;
    expect(second?.text).toBe("second prompt");
    expect(second!.nonce).toBeGreaterThan(first!.nonce);
  });
});
