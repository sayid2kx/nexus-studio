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

let draftIdFallback = 0;

const msg = (partial: Partial<MessageItem> & { content: string }): MessageItem => ({
  id: `local-${++draftIdFallback}`,
  role: "assistant",
  timestamp: new Date().toISOString(),
  isStreaming: false,
  toolCalls: [],
  attachments: [],
  ...partial,
});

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
      case "state": {
        const { type: _t, ...state } = e as unknown as SessionState & { type: string };
        // Empty session → hero. The bare snapshot carries no welcome item
        // (the server only embeds one in historyBatch/sessionStarted), and
        // resyncs after /new or a reconnect used to wipe the hero
        // mid-flight — so synthesize it from the snapshot fields and keep
        // any richer welcome the server already sent.
        const empty = state.history.length === 0;
        const welcome = empty
          ? st.welcome ?? synthesizeWelcome(state)
          : null;
        set({ session: state, welcome, draft: "", thought: "", thinking: false, liveTools: [] });
        break;
      }
      case "sessionReset":
        set({ session: s ? { ...s, history: [], todos: [] } : null, draft: "", thought: "", thinking: false, liveTools: [] });
        break;
      case "sessionStarted":
        // Fresh/loaded session: the interactive surface resets here — but
        // the transcript does NOT. The server's load flow publishes
        // reset → historyBatch → started, so clearing at `started` would
        // erase the restored transcript right after it lands; `/new` flows
        // clear via the preceding `sessionReset`. Only the welcome chip
        // (and plan) ride on this envelope.
        set({
          session: s ? { ...s, todos: [], pendingPlan: undefined } : s,
          welcome: e.welcome,
          draft: "",
          thought: "",
          thinking: false,
          liveTools: [],
        });
        break;
      case "historyBatch":
        set({
            session: s ? { ...s, history: historyOnly(e.items) } : s,
            welcome: welcomeOf(e.items) ?? st.welcome,
            draft: "", thought: "", thinking: false, liveTools: [],
        });
        break;
      case "historyCommitted":
        if (e.item.type === "welcome") { set({ welcome: stripTag(e.item) }); break; }
        if (e.item.role !== "assistant") {
          set({ session: s ? { ...s, history: [...s.history, e.item] } : s });
        } else {
          // Assistant turn finalizes: replace draft, clear live zone.
          const final: MessageItem = { ...stripTag(e.item), isStreaming: false };
          if (st.draft) final.isStreaming = false;
          set({
            session: s ? { ...s, history: [...s.history, final] } : s,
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
  const { type: _drop, ...rest } = x;
  return rest as T;
}
