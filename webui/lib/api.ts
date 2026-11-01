// REST client — thin wrapper over the axum endpoints (routes.rs).
// Token: ?token= reads once at boot, persisted to localStorage + cookie so
// EventSource (which cannot set headers) keeps working.

"use client";

import type { StoredSessionSummary } from "@/types/wire";

const BASE =
  process.env.NEXT_PUBLIC_NEXUS_API ?? "http://127.0.0.1:7421";

/** Base URL of the Rust core (rest + SSE). */
export { BASE as API_BASE };

export function getToken(): string {
  if (typeof window === "undefined") return "";
  const fromUrl = new URLSearchParams(window.location.search).get("token");
  return fromUrl ?? window.localStorage.getItem("nexus_token") ?? "";
}

export function persistToken(t: string) {
  if (typeof window === "undefined") return;
  window.localStorage.setItem("nexus_token", t);
  // Cookie for same-origin; harmless cross-origin.
  document.cookie = `nexus_token=${encodeURIComponent(t)}; max-age=31536000; path=/`;
}

/** Footgun guard: ?token= in the URL would leak via logs — strip it. */
export function bootstrapTokenFromUrl() {
  if (typeof window === "undefined") return;
  const fromUrl = new URLSearchParams(window.location.search).get("token");
  if (fromUrl) {
    persistToken(fromUrl);
    window.history.replaceState(null, "", window.location.pathname);
  }
}

async function request<T = unknown>(
  path: string,
  init: RequestInit = {},
): Promise<T> {
  const res = await fetch(`${BASE}${path}`, {
    ...init,
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${getToken()}`,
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
  decide: (decision: "once" | "always" | "no") =>
    request("/api/permission", { method: "POST", body: JSON.stringify({ decision }) }),
  answer: (answers: string[]) =>
    request("/api/question", { method: "POST", body: JSON.stringify({ answers }) }),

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
};

export function eventSourceUrl(): string {
  return `${BASE}/api/events?token=${encodeURIComponent(getToken())}`;
}
