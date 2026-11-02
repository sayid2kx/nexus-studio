"use client";

// One store, every envelope. Mirrors chat.rs event semantics.

import { create } from "zustand";
import { api } from "./api";
import type {
  Envelope, HistoryItem, MessageItem, PermissionRequestWire,
  QuestionRequestWire, SessionState, ToolCallEntry, WelcomeInfo,
} from "@/types/wire";

export type ConnState = "connecting" | "live" | "reconnecting";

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
  setConn(c: ConnState): void;
  setToast(t: string | null): void;
  setVault(v: boolean): void;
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

  setConn: (conn) => set({ conn }),
  setToast: (toast) => set({ toast }),
  setVault: (vault) => set({ vault }),

  patchSession: (s) =>
    set((st) => ({ session: st.session ? { ...st.session, ...s } : st.session })),

  applyEnvelope: (e) => {
    const st = get();
    const s = st.session;
    switch (e.type) {
      case "busy":
        if (s) set({ session: { ...s, busy: e.busy, ...(e.busy ? {} : { planRunning: false }) } });
        break;
      case "state": {
        const state = stripTag(e as unknown as SessionState & { type: string });
        const sameSession = s?.sessionId === state.sessionId;
        const keepLiveTurn = sameSession && state.busy;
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
        const showRecoverySpinner = state.busy && !st.draft && st.liveTools.length === 0 &&
          !st.permission && !st.question;
        set({
          session: {
            ...state,
            history,
            historyBefore,
            historyHasMore: historyBefore > 0 &&
              (sameSession ? s.historyHasMore && state.historyHasMore : state.historyHasMore),
          },
          welcome,
          // The snapshot intentionally excludes the idless streaming draft.
          // Keep what this browser already rendered across reconnect/resync;
          // the following SSE events continue the turn.
          draft: keepLiveTurn ? st.draft : "",
          thought: keepLiveTurn ? st.thought : "",
          thinking: keepLiveTurn ? st.thinking || showRecoverySpinner : showRecoverySpinner,
          liveTools: keepLiveTurn ? st.liveTools : [],
        });
        break;
      }
      case "sessionReset":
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
          draft: "",
          thought: "",
          thinking: false,
          liveTools: [],
        });
        break;
      case "sessionStarted":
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
      case "historyBatch":
        set({
            session: s ? {
              ...s,
              sessionId: e.sessionId,
              history: historyOnly(e.items),
              historyBefore: e.before,
              historyHasMore: e.hasMore,
            } : s,
            welcome: welcomeOf(e.items) ?? st.welcome,
            draft: "", thought: "", thinking: false, liveTools: [],
        });
        break;
      case "historyCommitted":
        if (e.item.type === "welcome") { set({ welcome: stripTag(e.item) }); break; }
        if (e.item.role !== "assistant") {
          set({ session: s ? { ...s, history: appendHistory(s.history, e.item) } : s });
        } else {
          // Assistant turn finalizes: replace draft, clear live zone.
          const final: MessageItem = { ...stripTag(e.item), isStreaming: false };
          if (st.draft) final.isStreaming = false;
          set({
            session: s ? { ...s, history: appendHistory(s.history, final) } : s,
            draft: "", thought: "", thinking: false, liveTools: [],
          });
        }
        break;
      case "streamDelta":
        set({ draft: (st.draft ?? "") + e.text });
        break;
      case "thoughtDelta":
        set({ thought: (st.thought ?? "") + e.text });
        break;
      case "thinking":
        set({ thinking: e.active, ...(e.active ? { thought: "" } : {}) });
        break;
      case "toolCalls":
        set({ liveTools: e.calls, draft: st.draft });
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

function mergeHistory(current: MessageItem[], incoming: MessageItem[]): MessageItem[] {
  const byId = new Map(current.map((item) => [item.id, item]));
  for (const item of incoming) byId.set(item.id, item);
  return [...byId.values()].sort(
    (a, b) => Date.parse(a.timestamp) - Date.parse(b.timestamp),
  );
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
// Strip the `type` tag the serde enum added.
function stripTag<T extends object>(x: T & { type: string }): T {
  const { type, ...rest } = x;
  void type;
  return rest as T;
}
