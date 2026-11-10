"use client";

// One store, every envelope. Mirrors chat.rs event semantics.

import { create } from "zustand";
import { api } from "./api";
import { sounds } from "./sound";
import { extractHtmlArtifact, type CodexVersion } from "./codex";
import type {
  Envelope, HistoryItem, MessageItem, PermissionRequestWire,
  QuestionRequestWire, SessionState, ToolCallEntry, WelcomeInfo,
} from "@/types/wire";

export type ConnState = "connecting" | "live" | "reconnecting";

// ─────────────────────────────────────────────
// Stream delta batching
// ─────────────────────────────────────────────
// One envelope per token re-renders the whole markdown draft (parse + syntax
// highlighting) dozens of times a second. Coalesce deltas into one commit per
// short window; every non-delta envelope flushes first, so ordering — and the
// transcript's append-only contract — is preserved.
const FLUSH_MS = 50;
let pendingDraft = "";
let pendingThought = "";
let flushTimer: ReturnType<typeof setTimeout> | null = null;

function flushDeltas(): void {
  if (flushTimer !== null) {
    clearTimeout(flushTimer);
    flushTimer = null;
  }
  if (!pendingDraft && !pendingThought) return;
  const draft = pendingDraft;
  const thought = pendingThought;
  pendingDraft = "";
  pendingThought = "";
  useNexus.setState((st) => {
    const nextDraft = draft ? st.draft + draft : st.draft;
    let codexUpdate = {};
    if (st.pendingCodexAutoOpen || st.codexOpen) {
      const artifact = extractHtmlArtifact(nextDraft);
      if (artifact && artifact.code) {
        codexUpdate = {
          codexOpen: true,
          codexCode: artifact.code,
          codexTitle: artifact.title,
        };
      }
    }
    return {
      draft: nextDraft,
      thought: thought ? st.thought + thought : st.thought,
      ...codexUpdate,
    };
  });
}

function queueDelta(kind: "draft" | "thought", text: string): void {
  if (kind === "draft") pendingDraft += text;
  else pendingThought += text;
  if (flushTimer === null) flushTimer = setTimeout(flushDeltas, FLUSH_MS);
}

/** A server snapshot supersedes anything still buffered locally. */
function discardDeltas(): void {
  pendingDraft = "";
  pendingThought = "";
  if (flushTimer !== null) {
    clearTimeout(flushTimer);
    flushTimer = null;
  }
}

interface NexusState {
  conn: ConnState;
  session: SessionState | null;
  welcome: WelcomeInfo | null;
  /** draft of the streaming assistant turn (idless until committed) */
  draft: string;
  thought: string;
  thinking: boolean;
  liveTools: ToolCallEntry[];
  permission: PermissionRequestWire | null;
  question: QuestionRequestWire | null;
  /** transient UI error (composer POST failures etc.) — auto-cleared */
  toast: string | null;
  /** chats vault (sessions sheet) — opened via /sessions, the rail, or ⌘L */
  vault: boolean;
  exportModalOpen: boolean;
  statsModalOpen: boolean;
  fileExplorerOpen: boolean;
  templatesModalOpen: boolean;
  shortcutsModalOpen: boolean;
  searchBarOpen: boolean;
  scratchpadOpen: boolean;
  /** Codex Canvas dual-pane workspace state */
  codexOpen: boolean;
  codexCode: string;
  codexTitle: string;
  codexLanguage: string;
  codexView: "preview" | "code";
  codexViewport: "desktop" | "tablet" | "mobile";
  codexVersions: CodexVersion[];
  codexVersionIndex: number;
  codexFullscreen: boolean;
  pendingCodexAutoOpen: boolean;
  setConn(c: ConnState): void;
  setToast(t: string | null): void;
  setVault(v: boolean): void;
  setExportModalOpen(open: boolean): void;
  setStatsModalOpen(open: boolean): void;
  setFileExplorerOpen(open: boolean): void;
  setTemplatesModalOpen(open: boolean): void;
  setShortcutsModalOpen(open: boolean): void;
  setSearchBarOpen(open: boolean): void;
  setScratchpadOpen(open: boolean): void;
  setCodexOpen(open: boolean): void;
  setCodexCode(code: string, title?: string, language?: string): void;
  setCodexView(view: "preview" | "code"): void;
  setCodexViewport(vp: "desktop" | "tablet" | "mobile"): void;
  setCodexVersionIndex(index: number): void;
  setCodexFullscreen(fs: boolean): void;
  setPendingCodexAutoOpen(pending: boolean): void;
  closeCodex(): void;
  toggleMessagePin(id: string): void;
  applyEnvelope(e: Envelope): void;
  patchSession(s: Partial<SessionState>): void;
}

export const useNexus = create<NexusState>((set, get) => ({
  conn: "connecting",
  session: null,
  welcome: null,
  draft: "",
  thought: "",
  thinking: false,
  liveTools: [],
  permission: null,
  question: null,
  toast: null,
  vault: false,
  exportModalOpen: false,
  statsModalOpen: false,
  fileExplorerOpen: false,
  templatesModalOpen: false,
  shortcutsModalOpen: false,
  searchBarOpen: false,
  scratchpadOpen: false,
  codexOpen: false,
  codexCode: "",
  codexTitle: "Interactive Web Canvas",
  codexLanguage: "html",
  codexView: "preview",
  codexViewport: "desktop",
  codexVersions: [],
  codexVersionIndex: 0,
  codexFullscreen: false,
  pendingCodexAutoOpen: false,

  setConn: (conn) => set({ conn }),
  setToast: (toast) => set({ toast }),
  setVault: (vault) => set({ vault }),
  setExportModalOpen: (exportModalOpen) => set({ exportModalOpen }),
  setStatsModalOpen: (statsModalOpen) => set({ statsModalOpen }),
  setFileExplorerOpen: (fileExplorerOpen) => set({ fileExplorerOpen }),
  setTemplatesModalOpen: (templatesModalOpen) => set({ templatesModalOpen }),
  setShortcutsModalOpen: (shortcutsModalOpen) => set({ shortcutsModalOpen }),
  setSearchBarOpen: (searchBarOpen) => set({ searchBarOpen }),
  setScratchpadOpen: (scratchpadOpen) => set({ scratchpadOpen }),
  setCodexOpen: (codexOpen) => set({ codexOpen }),
  setCodexCode: (code, title, language = "html") =>
    set((st) => {
      const cleanTitle = title || st.codexTitle || "Interactive Web Canvas";
      const versions = [...st.codexVersions];
      const isNew = versions.length === 0 || versions[versions.length - 1].code !== code;
      let nextVersions = versions;
      let nextIndex = st.codexVersionIndex;
      if (isNew && code.trim()) {
        const newVer: CodexVersion = {
          id: `v${versions.length + 1}-${Date.now()}`,
          version: versions.length + 1,
          title: cleanTitle,
          code,
          timestamp: Date.now(),
        };
        nextVersions = [...versions, newVer];
        nextIndex = nextVersions.length - 1;
      }
      return {
        codexCode: code,
        codexTitle: cleanTitle,
        codexLanguage: language,
        codexVersions: nextVersions,
        codexVersionIndex: nextIndex,
      };
    }),
  setCodexView: (codexView) => set({ codexView }),
  setCodexViewport: (codexViewport) => set({ codexViewport }),
  setCodexVersionIndex: (index) =>
    set((st) => {
      const v = st.codexVersions[index];
      return {
        codexVersionIndex: index,
        codexCode: v ? v.code : st.codexCode,
        codexTitle: v ? v.title : st.codexTitle,
      };
    }),
  setCodexFullscreen: (codexFullscreen) => set({ codexFullscreen }),
  setPendingCodexAutoOpen: (pendingCodexAutoOpen) => set({ pendingCodexAutoOpen }),
  closeCodex: () => set({ codexOpen: false, codexFullscreen: false }),
  toggleMessagePin: (id) =>
    set((st) => {
      if (!st.session) return st;
      const history = st.session.history.map((m) =>
        m.id === id ? { ...m, isPinned: !m.isPinned } : m
      );
      return { session: { ...st.session, history } };
    }),

  patchSession: (s) =>
    set((st) => ({ session: st.session ? { ...st.session, ...s } : st.session })),

  applyEnvelope: (e) => {
    // Deltas are buffered; anything else is a barrier and must see them
    // applied first (a commit clears the draft, a reset replaces it, …).
    const delta = e.type === "streamDelta" || e.type === "thoughtDelta";
    if (!delta) flushDeltas();
    const st = get();
    const s = st.session;
    switch (e.type) {
      case "busy":
        if (s) set({ session: { ...s, busy: e.busy, ...(e.busy ? {} : { planRunning: false }) } });
        break;
      case "state": {
        const state = stripTag(e as unknown as SessionState & { type: string });
        const sameSession = s?.sessionId === state.sessionId;
        const history = sameSession ? mergeHistory(s.history, state.history) : state.history;
        const historyBefore = sameSession
          ? Math.min(s.historyBefore, state.historyBefore)
          : state.historyBefore;
        // Empty session → hero. The bare snapshot carries no welcome item
        // (the server only embeds one in historyBatch/sessionStarted), and
        // resyncs after /new or a reconnect used to wipe the hero
        // mid-flight — so synthesize it from the snapshot fields and keep
        // any richer welcome the server already sent.
        const empty = history.length === 0;
        const welcome = empty
          ? (sameSession ? st.welcome : null) ?? synthesizeWelcome(state)
          : null;
        // The snapshot carries the in-flight turn (`liveDraft`/`liveThought`/
        // `liveTools`) because SSE has no replay. Prefer it when this tab has
        // not been watching the turn (fresh tab, reload); otherwise keep the
        // local copy, which is strictly further along and cannot rewind.
        const watched = sameSession && (st.draft.length > 0 || st.liveTools.length > 0);
        const draft = state.busy ? (watched ? st.draft : state.liveDraft ?? "") : "";
        const thought = state.busy ? (watched ? st.thought : state.liveThought ?? "") : "";
        const liveTools = state.busy ? (watched ? st.liveTools : state.liveTools ?? []) : [];
        const awaitingUser = !!(st.permission || st.question);
        const restoredArt = !st.codexCode ? findLatestCodexInHistory(history) : null;
        const codexRestore = restoredArt ? {
          codexCode: restoredArt.code,
          codexTitle: restoredArt.title,
          codexVersions: [{
            id: `v1-${Date.now()}`,
            version: 1,
            title: restoredArt.title,
            code: restoredArt.code,
            timestamp: Date.now(),
          }],
          codexVersionIndex: 0,
        } : {};
        set({
          session: {
            ...state,
            history,
            historyBefore,
            historyHasMore: historyBefore > 0 &&
              (sameSession ? s.historyHasMore && state.historyHasMore : state.historyHasMore),
          },
          welcome,
          draft,
          thought,
          thinking: state.busy && !draft && !awaitingUser,
          liveTools,
          // The snapshot is authoritative for prompts parked server-side:
          // re-attach them for fresh tabs, clear them once resolved.
          permission: state.pendingPermission ?? null,
          question: state.pendingQuestion ?? null,
          ...codexRestore,
        });
        discardDeltas();
        break;
      }
      case "sessionReset":
        discardDeltas();
        set({
          session: s ? {
            ...s,
            history: [],
            historyBefore: 0,
            historyHasMore: false,
            todos: [],
            pendingPlan: undefined,
            goal: null,
          } : null,
          welcome: null,
          draft: "",
          thought: "",
          thinking: false,
          liveTools: [],
          codexOpen: false,
          codexCode: "",
          codexTitle: "Interactive Web Canvas",
          codexVersions: [],
          codexVersionIndex: 0,
          codexFullscreen: false,
          pendingCodexAutoOpen: false,
        });
        break;
      case "sessionStarted":
        discardDeltas();
        // Fresh/loaded session: the interactive surface resets here — but
        // the transcript does NOT. The server's load flow publishes
        // reset → historyBatch → started, so clearing at `started` would
        // erase the restored transcript right after it lands; `/new` flows
        // clear via the preceding `sessionReset`. Only the welcome chip
        // (and plan) ride on this envelope.
        set({
          session: s ? { ...s, todos: [], pendingPlan: undefined, goal: null } : s,
          welcome: e.welcome,
          draft: "",
          thought: "",
          thinking: false,
          liveTools: [],
        });
        break;
      case "historyBatch": {
        discardDeltas();
        const batchHistory = historyOnly(e.items);
        const restoredArt = !st.codexCode ? findLatestCodexInHistory(batchHistory) : null;
        const codexRestore = restoredArt ? {
          codexCode: restoredArt.code,
          codexTitle: restoredArt.title,
          codexVersions: [{
            id: `v1-${Date.now()}`,
            version: 1,
            title: restoredArt.title,
            code: restoredArt.code,
            timestamp: Date.now(),
          }],
          codexVersionIndex: 0,
        } : {};
        set({
            session: s ? {
              ...s,
              sessionId: e.sessionId,
              history: batchHistory,
              historyBefore: e.before,
              historyHasMore: e.hasMore,
            } : s,
            welcome: welcomeOf(e.items) ?? st.welcome,
            draft: "", thought: "", thinking: false, liveTools: [],
            ...codexRestore,
        });
        break;
      }
      case "historyCommitted": {
        discardDeltas();
        if (e.item.type === "welcome") { set({ welcome: stripTag(e.item) }); break; }
        if (e.item.role !== "assistant") {
          set({ session: s ? { ...s, history: appendHistory(s.history, e.item) } : s });
        } else {
          // Assistant turn finalizes: replace draft, clear live zone.
          const final: MessageItem = { ...stripTag(e.item), isStreaming: false };
          if (st.draft) final.isStreaming = false;

          // Check for Codex Canvas HTML artifact
          const artifact = extractHtmlArtifact(final.content);
          let codexUpdates = {};
          if (artifact && artifact.code) {
            const versions = [...st.codexVersions];
            const isNew = versions.length === 0 || versions[versions.length - 1].code !== artifact.code;
            let nextVersions = versions;
            let nextIndex = st.codexVersionIndex;
            if (isNew) {
              const newVer: CodexVersion = {
                id: `v${versions.length + 1}-${Date.now()}`,
                version: versions.length + 1,
                title: artifact.title,
                code: artifact.code,
                timestamp: Date.now(),
              };
              nextVersions = [...versions, newVer];
              nextIndex = nextVersions.length - 1;
            }
            codexUpdates = {
              codexOpen: st.pendingCodexAutoOpen || st.codexOpen ? true : st.codexOpen,
              codexCode: artifact.code,
              codexTitle: artifact.title,
              codexVersions: nextVersions,
              codexVersionIndex: nextIndex,
              pendingCodexAutoOpen: false,
            };
          }

          set({
            session: s ? { ...s, history: appendHistory(s.history, final) } : s,
            draft: "", thought: "", thinking: false, liveTools: [],
            ...codexUpdates,
          });
        }
        break;
      }
      case "streamDelta":
        queueDelta("draft", e.text);
        break;
      case "thoughtDelta":
        queueDelta("thought", e.text);
        break;
      case "thinking":
        set({ thinking: e.active, ...(e.active ? { thought: "" } : {}) });
        break;
      case "toolCalls":
        set({ liveTools: e.calls });
        break;
      case "tokens":
        if (s) set({ session: { ...s, tokensUsed: e.used } });
        break;
      case "permission":
        set({ permission: e });
        break;
      case "question":
        set({ question: e.request });
        break;
      case "todos":
        if (s) set({ session: { ...s, todos: e.todos } });
        break;
      case "planReady":
        if (s) set({ session: { ...s, pendingPlan: { objective: e.objective, planText: e.planText } } });
        break;
      case "goal":
        if (s) set({ session: { ...s, goal: e.state } });
        break;
      case "turnFinished":
      case "passthroughDone":
        set({ thinking: false });
        sounds.playTurnComplete();
        break;
      case "lagged": {
        // Frames were dropped — resync costs one GET (fire-and-forget).
        void resyncState().catch(() => undefined);
        break;
      }
      default:
        break;
    }
  },
}));

/** GET /api/state → apply as a `state` envelope (REST returns a bare snapshot). */
export async function resyncState(): Promise<void> {
  const snap = (await api.state()) as unknown as SessionState;
  useNexus.getState().applyEnvelope({ type: "state", ...snap } as Envelope);
}

const historyLoads = new Set<string>();

/** Fetch and prepend one older transcript page for the still-active session. */
export async function loadOlderHistory(sessionId: string, before: number): Promise<number> {
  const key = `${sessionId}:${before}`;
  if (historyLoads.has(key)) return 0;
  historyLoads.add(key);
  try {
    const page = await api.history(sessionId, before);
    let added = 0;
    useNexus.setState((state) => {
      const current = state.session;
      if (!current || current.sessionId !== page.sessionId || current.historyBefore !== before) {
        return state;
      }
      const known = new Set(current.history.map((item) => item.id));
      const earlier = page.items.filter((item) => !known.has(item.id));
      added = earlier.length;
      return {
        session: {
          ...current,
          history: [...earlier, ...current.history],
          historyBefore: page.before,
          historyHasMore: page.hasMore,
        },
      };
    });
    return added;
  } finally {
    historyLoads.delete(key);
  }
}
export function pushToast(t: string) {
  useNexus.getState().setToast(t);
  window.setTimeout(() => {
    const cur = useNexus.getState();
    if (cur.toast === t) cur.setToast(null);
  }, 4200);
}

function historyOnly(items: HistoryItem[]): MessageItem[] {
  return items.filter((i): i is ({ type: "message" } & MessageItem) => i.type === "message").map(stripTag);
}

export function mergeHistory(current: MessageItem[], incoming: MessageItem[]): MessageItem[] {
  // Parse timestamps once per item, not once per comparison — Date.parse in
  // the comparator turns the merge into O(n log n) parsings.
  const byId = new Map<string, { item: MessageItem; at: number }>();
  for (const item of current) byId.set(item.id, { item, at: Date.parse(item.timestamp) || 0 });
  for (const item of incoming) byId.set(item.id, { item, at: Date.parse(item.timestamp) || 0 });
  return [...byId.values()]
    .sort((a, b) => a.at - b.at)
    .map(({ item }) => item);
}

function appendHistory(current: MessageItem[], item: MessageItem): MessageItem[] {
  const index = current.findIndex((existing) => existing.id === item.id);
  if (index < 0) return [...current, item];
  const next = current.slice();
  next[index] = item;
  return next;
}

/** WelcomeInfo rebuilt from the bare state snapshot (all fields the hero shows). */
function synthesizeWelcome(s: SessionState): WelcomeInfo {
  return {
    model: s.modelName || s.model,
    modelId: s.model,
    hasApiKey: s.hasApiKey,
    mode: s.modeName || s.mode,
    modeIcon: "⚡",
    cwd: s.cwd,
    gitBranch: s.gitBranch,
    contextFile: s.contextFile,
  };
}
function welcomeOf(items: HistoryItem[]): WelcomeInfo | null {
  const w = items.find((i) => i.type === "welcome");
  return w ? stripTag(w as { type: "welcome" } & WelcomeInfo) : null;
}
function findLatestCodexInHistory(history: MessageItem[]): { code: string; title: string } | null {
  for (let i = history.length - 1; i >= 0; i -= 1) {
    if (history[i].role === "assistant") {
      const art = extractHtmlArtifact(history[i].content);
      if (art && art.code) return art;
    }
  }
  return null;
}

// Strip the `type` tag the serde enum added.
function stripTag<T extends object>(x: T & { type: string }): T {
  const { type, ...rest } = x;
  void type;
  return rest as T;
}
