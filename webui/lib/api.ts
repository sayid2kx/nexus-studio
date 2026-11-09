// REST client — thin wrapper over the axum endpoints (routes.rs).

"use client";

import type { HistoryPage, StoredSessionSummary } from "@/types/wire";

const BASE =
  process.env.NEXT_PUBLIC_NEXUS_API ?? "http://127.0.0.1:7421";

/** Base URL of the Rust core (rest + SSE). */
export { BASE as API_BASE };

async function request<T = unknown>(
  path: string,
  init: RequestInit = {},
): Promise<T> {
  const res = await fetch(`${BASE}${path}`, {
    ...init,
    headers: {
      "Content-Type": "application/json",
      ...init.headers,
    },
  });
  const body = (await res.json().catch(() => ({}))) as {
    ok?: boolean;
    error?: string;
  };
  if (!res.ok) {
    throw new Error(body.error ?? `${path} → HTTP ${res.status}`);
  }
  return body as T & { ok?: boolean; error?: string };
}

export const api = {
  state: () => request<Record<string, unknown>>("/api/state"),
  health: () => request<{ ok: boolean }>("/api/health"),
  history: (sessionId: string, before: number, limit = 100) => {
    const query = new URLSearchParams({ sessionId, before: String(before), limit: String(limit) });
    return request<HistoryPage>(`/api/history?${query}`);
  },

  sessions: () => request<{ sessions: StoredSessionSummary[] }>("/api/sessions?limit=30"),

  newSession: () => request<{ sessionId: string }>("/api/session/new", { method: "POST" }),
  loadSession: (id: string) =>
    request("/api/session/load", { method: "POST", body: JSON.stringify({ id }) }),
  renameSession: (id: string, title: string) =>
    request("/api/session/rename", {
      method: "POST",
      body: JSON.stringify({ id, title }),
    }),
  deleteSession: (id: string) =>
    request(`/api/session/${id}`, { method: "DELETE" }),

  message: (content: string, opts: { model?: string; mode?: string; planObjective?: string } = {}) =>
    request("/api/message", {
      method: "POST",
      body: JSON.stringify({ content, ...opts }),
    }),

  cancel: () => request("/api/cancel", { method: "POST" }),
  decide: (decision: "once" | "always" | "no", id?: string) =>
    request("/api/permission", { method: "POST", body: JSON.stringify({ decision, ...(id ? { id } : {}) }) }),
  answer: (answers: string[], id?: string) =>
    request("/api/question", { method: "POST", body: JSON.stringify({ answers, ...(id ? { id } : {}) }) }),

  plan: (action: "execute" | "discard", focus?: string) =>
    request("/api/plan", {
      method: "POST",
      body: JSON.stringify({ action, ...(focus ? { focus } : {}) }),
    }),

  setModel: (model: string) =>
    request("/api/model", { method: "POST", body: JSON.stringify({ model }) }),
  setMode: (mode: string) =>
    request("/api/mode", { method: "POST", body: JSON.stringify({ mode }) }),
  setTitle: (title: string) =>
    request("/api/title", { method: "POST", body: JSON.stringify({ title }) }),

  symbols: (q?: string) =>
    request<{ symbols: import("@/types/wire").SymbolItem[] }>(`/api/symbols?q=${encodeURIComponent(q || "")}`),
  blast: (file: string, symbol?: string) =>
    request<{ ok: boolean; summary: string; markdown: string }>(`/api/blast?file=${encodeURIComponent(file)}${symbol ? `&symbol=${encodeURIComponent(symbol)}` : ""}`),
  undo: () =>
    request<{ ok: boolean; message: string; file?: string }>("/api/undo", { method: "POST" }),
  pinMessage: (id: string, pinned: boolean) =>
    request<{ ok: boolean; id: string; pinned: boolean }>("/api/message/pin", { method: "POST", body: JSON.stringify({ id, pinned }) }),
};

export function eventSourceUrl(): string {
  return `${BASE}/api/events`;
}
