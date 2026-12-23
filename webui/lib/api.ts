// REST client — thin wrapper over the axum endpoints (routes.rs).

"use client";

import type {
  ComputeAnalyzeWire,
  EphemeralDsaKeypairWire,
  EphemeralHybridKeypairWire,
  EphemeralKemKeypairWire,
  ExportSessionResultWire,
  HistoryPage,
  HybridEnvelopeWire,
  KemEncapsulationWire,
  PqcHashResultWire,
  PqcKeyMetadataWire,
  PqcKeystoreSnapshotWire,
  PqcStatusWire,
  SealedSecretSummaryWire,
  SessionStatsWire,
  SignedEnvelopeWire,
  StoredSessionSummary,
  TreeNodeWire,
} from "@/types/wire";
import { useNexus } from "@/lib/store";

const BASE =
  process.env.NEXT_PUBLIC_NEXUS_API ?? "http://127.0.0.1:7421";

/** Base URL of the Rust core (rest + SSE). */
export { BASE as API_BASE };

let bootstrapPromise: Promise<string | null> | null = null;

/** Ensure the auth token is loaded, auto-detecting from the local host if needed. */
export async function ensureAuthToken(): Promise<string | null> {
  const current = getAuthToken();
  if (current) return current;

  if (typeof window !== "undefined") {
    if (!bootstrapPromise) {
      bootstrapPromise = fetch("/api/auth-token")
        .then((r) => r.json())
        .then((data) => {
          if (data?.ok && data?.token) {
            setAuthToken(data.token);
            return data.token as string;
          }
          return null;
        })
        .catch(() => null);
    }
    return await bootstrapPromise;
  }
  return null;
}

/** Retrieve the active auth token from URL query, localStorage, or environment. */
export function getAuthToken(): string | null {
  if (typeof window === "undefined") {
    return process.env.NEXT_PUBLIC_NEXUS_TOKEN || null;
  }
  try {
    const params = new URLSearchParams(window.location.search);
    const qToken = params.get("token") || params.get("auth");
    if (qToken) {
      localStorage.setItem("nexus_auth_token", qToken);
      return qToken;
    }
  } catch {}

  try {
    const stored = localStorage.getItem("nexus_auth_token");
    if (stored) return stored;
  } catch {}

  return process.env.NEXT_PUBLIC_NEXUS_TOKEN || null;
}

export function setAuthToken(token: string) {
  if (typeof window !== "undefined") {
    localStorage.setItem("nexus_auth_token", token);
  }
}

export function removeAuthToken() {
  if (typeof window !== "undefined") {
    localStorage.removeItem("nexus_auth_token");
  }
}

async function request<T = unknown>(
  path: string,
  init: RequestInit = {},
): Promise<T> {
  let token = getAuthToken();
  if (!token && typeof window !== "undefined") {
    token = await ensureAuthToken();
  }

  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    ...(init.headers as Record<string, string>),
  };
  if (token) {
    headers["Authorization"] = `Bearer ${token}`;
  }

  const res = await fetch(`${BASE}${path}`, {
    ...init,
    headers,
  });

  if (res.status === 401) {
    if (typeof window !== "undefined") {
      useNexus.getState().setAuthRequired(true);
      window.dispatchEvent(new CustomEvent("nexus-auth-required"));
    }
  }

  const body = (await res.json().catch(() => ({}))) as {
    ok?: boolean;
    error?: string;
  };
  if (!res.ok) {
    throw new Error(body.error ?? `${path} → HTTP ${res.status}`);
  }
  return body as T & { ok?: boolean; error?: string };
}

/** Effective studio settings (`GET /api/settings`): layered permission
 * mode, hooks counts, MCP server status, and discovered
 * skills/agents/custom commands. MCP env values are never included. */
export interface StudioSettings {
  ok?: boolean;
  permissionMode?: string;
  formatOnEdit?: boolean;
  toolPermissions?: unknown[];
  hooks?: Record<string, number>;
  mcpServers?: Array<{
    name: string;
    command: string;
    args: string[];
    enabled: boolean;
    envKeys: string[];
    connected: boolean;
    tools: string[];
    error: string | null;
  }>;
  skills?: string[];
  agents?: string[];
  customCommands?: string[];
}

export const api = {
  login: async (username: string, password: string) => {
    const res = await fetch(`${BASE}/api/auth/login`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username, password }),
    });
    const body = (await res.json().catch(() => ({}))) as {
      ok?: boolean;
      token?: string;
      error?: string;
      user?: { username: string; role: string };
    };
    if (!res.ok || !body.ok || !body.token) {
      throw new Error(body.error ?? "Invalid username or password");
    }
    setAuthToken(body.token);
    return body;
  },

  logout: async () => {
    const token = getAuthToken();
    try {
      if (token) {
        await fetch(`${BASE}/api/auth/logout`, {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            Authorization: `Bearer ${token}`,
          },
        });
      }
    } catch {}
    removeAuthToken();
    if (typeof window !== "undefined") {
      useNexus.getState().setAuthRequired(true);
    }
  },

  authStatus: () =>
    request<{ ok: boolean; authenticated: boolean; user?: { username: string; role: string } }>("/api/auth/status"),

  state: () => request<Record<string, unknown>>("/api/state"),
  health: () => request<{ ok: boolean }>("/api/health"),
  commands: () =>
    request<{
      ok: boolean;
      commands: Array<{
        id: string;
        icon: string;
        syntax: string;
        description: string;
        showInPicker?: boolean;
      }>;
    }>("/api/commands"),
  renderConfig: () =>
    request<{
      ok: boolean;
      visualFences: string[];
      libraries?: Array<{
        name: string;
        category: string;
        host?: string;
        tag: string;
        description: string;
      }>;
    }>("/api/render/config"),
  renderTelemetry: (events: Array<{ provider: string; model: string; kind: string; outcome: string; ms: number }>) =>
    request<{ ok: boolean; accepted: number }>("/api/telemetry/render", {
      method: "POST",
      body: JSON.stringify({ events }),
    }),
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
  batchDeleteSessions: (ids: string[]) =>
    request<{ deleted: number; ok: boolean }>("/api/sessions/batch-delete", {
      method: "POST",
      body: JSON.stringify({ ids }),
    }),
  clearAllSessions: () =>
    request<{ deleted: number; ok: boolean }>("/api/sessions/clear", {
      method: "POST",
    }),

  message: (content: string, opts: { model?: string; mode?: string; planObjective?: string; turnContext?: string } = {}) =>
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
  undo: (file?: string) =>
    request<{ ok: boolean; message: string; file?: string }>("/api/undo", {
      method: "POST",
      body: JSON.stringify(file ? { file } : {}),
    }),
  pinMessage: (id: string, pinned: boolean) =>
    request<{ ok: boolean; id: string; pinned: boolean }>("/api/message/pin", { method: "POST", body: JSON.stringify({ id, pinned }) }),

  branch: (messageId: string) =>
    request<{ ok: boolean; prompt: string }>("/api/session/branch", { method: "POST", body: JSON.stringify({ messageId }) }),

  settings: () => request<StudioSettings>("/api/settings"),
  updateSettings: (patch: { permissionMode?: string; formatOnEdit?: boolean }) =>
    request<{ ok: boolean }>("/api/settings", { method: "POST", body: JSON.stringify(patch) }),

  gitStatus: () =>
    request<{
      ok: boolean;
      status: {
        isRepo: boolean;
        branch: string;
        hasChanges: boolean;
        files: Array<{ path: string; status: string; staged: boolean; additions: number; deletions: number }>;
        statSummary: string;
        totalAdditions: number;
        totalDeletions: number;
      };
    }>("/api/git/status"),

  gitDiff: (path?: string) =>
    request<{
      ok: boolean;
      isRepo: boolean;
      branch: string;
      hasChanges: boolean;
      statSummary: string;
      diff: string;
      filesChanged: string[];
    }>(`/api/git/diff${path ? `?path=${encodeURIComponent(path)}` : ""}`),

  gitCommit: (message?: string) =>
    request<{
      ok: boolean;
      result: {
        commitSha: string;
        branch: string;
        message: string;
        filesCount: number;
        statSummary: string;
      };
    }>("/api/git/commit", {
      method: "POST",
      body: JSON.stringify({ message }),
    }),

  gitDiscard: (path?: string) =>
    request<{ ok: boolean; message: string }>("/api/git/discard", {
      method: "POST",
      body: JSON.stringify({ path }),
    }),

  checkpoints: () =>
    request<{
      ok: boolean;
      checkpoints: Array<{
        original: string;
        backup: string;
        tool: string;
        at: string;
        existed: boolean;
        bytes: number;
      }>;
    }>("/api/checkpoints"),

  search: (q: string, content = false, limit = 50) =>
    request<{
      ok: boolean;
      query: string;
      matches: Array<{ file: string; line?: number; text?: string }>;
    }>(`/api/search?q=${encodeURIComponent(q)}&content=${content}&limit=${limit}`),

  computeAnalyze: (text: string) =>
    request<ComputeAnalyzeWire>("/api/compute/analyze", { method: "POST", body: JSON.stringify({ text }) }),

  computeComplexity: (code: string) =>
    request<{
      ok: boolean;
      report: { total_lines: number; code_lines: number; comment_lines: number; blank_lines: number; branch_count: number; estimated_cyclomatic: number; maintainability_score: number };
    }>("/api/compute/complexity", { method: "POST", body: JSON.stringify({ code }) }),

  computeDiff: (a: string, b: string) =>
    request<{ ok: boolean; distance: number; similarity: number }>("/api/compute/diff", {
      method: "POST",
      body: JSON.stringify({ a, b }),
    }),

  computeCsv2Md: (csv: string) =>
    request<{ ok: boolean; markdown: string }>("/api/compute/csv2md", {
      method: "POST",
      body: JSON.stringify({ csv }),
    }),

  computeBase64: (data: string, mode: "encode" | "decode" = "encode") =>
    request<{ ok: boolean; encoded?: string; text?: string; bytes?: number }>("/api/compute/base64", {
      method: "POST",
      body: JSON.stringify({ data, mode }),
    }),

  processList: () =>
    request<{ ok: boolean; processes: import("@/types/wire").ProcessInfoWire[] }>("/api/process/list"),

  processLogs: (id: string, tail = 100) =>
    request<{ ok: boolean; id: string; lines: string[] }>(
      `/api/process/logs?id=${encodeURIComponent(id)}&tail=${tail}`,
    ),

  processStop: (id: string) =>
    request<{ ok: boolean; id: string }>("/api/process/stop", {
      method: "POST",
      body: JSON.stringify({ id }),
    }),

  exportSession: (format: "md" | "html" | "json", sign = false) =>
    request<ExportSessionResultWire>(
      `/api/export?format=${encodeURIComponent(format)}&sign=${sign ? "true" : "false"}`,
    ),

  tree: (maxDepth = 4, path?: string) =>
    request<{ ok: boolean; tree: TreeNodeWire; ascii: string }>(
      `/api/tree?maxDepth=${maxDepth}${path ? `&path=${encodeURIComponent(path)}` : ""}`,
    ),

  fileRead: (path: string, limit = 300, offset = 1) =>
    request<{ ok: boolean; path: string; content: string; totalLines: number; error?: string }>(
      `/api/file/read?path=${encodeURIComponent(path)}&limit=${limit}&offset=${offset}`,
    ),

  stats: () => request<SessionStatsWire>("/api/stats"),

  // ── Post-Quantum Cryptography (FIPS 203 / FIPS 204 / X25519+ML-KEM-768) ──

  pqcStatus: () => request<PqcStatusWire>("/api/pqc/status"),

  pqcHash: (text: string, algorithm?: "SHA3-256" | "SHA3-512" | "SHA-256") =>
    request<PqcHashResultWire>("/api/pqc/hash", {
      method: "POST",
      body: JSON.stringify({ text, algorithm }),
    }),

  pqcGenerateKey: (body: {
    algorithm: string;
    label?: string;
    setActive?: boolean;
    ephemeral?: boolean;
  }) =>
    request<{
      ok: boolean;
      ephemeral: boolean;
      key?: PqcKeyMetadataWire;
      hybrid?: EphemeralHybridKeypairWire;
      kem?: EphemeralKemKeypairWire;
      dsa?: EphemeralDsaKeypairWire;
    }>("/api/pqc/keys/generate", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcRotateKeys: () =>
    request<{ ok: boolean; keystore: PqcKeystoreSnapshotWire }>("/api/pqc/keys/rotate", {
      method: "POST",
    }),

  pqcKemEncapsulate: (encapsulationKey: string, algorithm = "ML-KEM-768") =>
    request<{ ok: boolean; result: KemEncapsulationWire }>("/api/pqc/kem/encapsulate", {
      method: "POST",
      body: JSON.stringify({ encapsulationKey, algorithm }),
    }),

  pqcKemDecapsulate: (body: {
    ciphertext: string;
    keyId?: string;
    seed?: string;
    algorithm?: string;
  }) =>
    request<{ ok: boolean; algorithm: string; sharedSecretB64: string }>("/api/pqc/kem/decapsulate", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcHybridEncrypt: (body: {
    plaintext: string;
    publicBundle?: string;
    keyId?: string;
    aad?: string;
  }) =>
    request<{ ok: boolean; envelope: HybridEnvelopeWire }>("/api/pqc/hybrid/encrypt", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcHybridDecrypt: (body: {
    envelope: HybridEnvelopeWire | string;
    x25519SecretB64?: string;
    mlkem768SeedB64?: string;
  }) =>
    request<{
      ok: boolean;
      plaintext: string;
      recipientFingerprint: string;
      aad?: string;
    }>("/api/pqc/hybrid/decrypt", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcDsaSign: (body: { message: string; context?: string; keyId?: string }) =>
    request<{ ok: boolean; envelope: SignedEnvelopeWire }>("/api/pqc/dsa/sign", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcDsaVerify: (body: {
    message: string;
    envelope?: SignedEnvelopeWire | string;
    algorithm?: string;
    verifyingKey?: string;
    signature?: string;
    context?: string;
  }) =>
    request<{
      ok: boolean;
      valid: boolean;
      algorithm: string;
      keyFingerprint?: string;
      context?: string;
      messageSha3_256?: string;
    }>("/api/pqc/dsa/verify", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcVaultSeal: (body: { name: string; value: string; note?: string }) =>
    request<{ ok: boolean; secret: SealedSecretSummaryWire }>("/api/pqc/vault/seal", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  pqcVaultUnseal: (target: string) =>
    request<{ ok: boolean; secret: SealedSecretSummaryWire; value: string }>(
      "/api/pqc/vault/unseal",
      {
        method: "POST",
        body: JSON.stringify({ target }),
      },
    ),

  pqcVaultDelete: (id: string) =>
    request<{ ok: boolean; deleted: boolean }>(`/api/pqc/vault/${encodeURIComponent(id)}`, {
      method: "DELETE",
    }),
};

export function eventSourceUrl(): string {
  const token = getAuthToken();
  if (token) {
    return `${BASE}/api/events?token=${encodeURIComponent(token)}`;
  }
  return `${BASE}/api/events`;
}
