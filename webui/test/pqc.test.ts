import { afterEach, describe, expect, test } from "bun:test";
import { API_BASE, api } from "../lib/api";
import { useNexus } from "../lib/store";

const originalFetch = globalThis.fetch;
const originalToken = process.env.NEXT_PUBLIC_NEXUS_TOKEN;

afterEach(() => {
  globalThis.fetch = originalFetch;
  if (originalToken === undefined) {
    delete process.env.NEXT_PUBLIC_NEXUS_TOKEN;
  } else {
    process.env.NEXT_PUBLIC_NEXUS_TOKEN = originalToken;
  }
  useNexus.getState().closeSidePanel();
});

describe("Security Studio store state", () => {
  test("opens and closes the security side panel cleanly", () => {
    const store = useNexus.getState();
    store.openSidePanel("security");
    expect(useNexus.getState().sidePanelTab).toBe("security");
    expect(useNexus.getState().codexOpen).toBe(false);
    expect(useNexus.getState().vault).toBe(false);

    useNexus.getState().closeSidePanel();
    expect(useNexus.getState().sidePanelTab).toBeNull();
  });
});

describe("PQC & workspace API client wrappers", () => {
  test("calls authenticated /api/pqc/* and signed /api/export routes against API_BASE", async () => {
    process.env.NEXT_PUBLIC_NEXUS_TOKEN = "test-pqc-token";
    const calls: Array<{ url: string; method: string; auth?: string; body?: string }> = [];

    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const headers = (init?.headers ?? {}) as Record<string, string>;
      calls.push({
        url,
        method: init?.method ?? "GET",
        auth: headers["Authorization"],
        body: typeof init?.body === "string" ? init.body : undefined,
      });
      return new Response(
        JSON.stringify({
          ok: true,
          format: "md",
          title: "Signed Session",
          content: "# Signed",
          sha3_256: "abc123",
          signature: null,
        }),
        { status: 200, headers: { "Content-Type": "application/json" } },
      );
    }) as typeof fetch;

    await api.pqcStatus();
    await api.pqcHash("quantum", "SHA3-256");
    await api.pqcHybridEncrypt({ plaintext: "hello", aad: "ctx" });
    await api.pqcDsaSign({ message: "release" });
    await api.pqcVaultSeal({ name: "API_SECRET", value: "s3cr3t" });
    const exported = await api.exportSession("md", true);
    await api.tree(4);
    await api.fileRead("Cargo.toml", 50);
    await api.stats();

    expect(exported.sha3_256).toBe("abc123");
    expect(calls.map((c) => c.url)).toEqual([
      `${API_BASE}/api/pqc/status`,
      `${API_BASE}/api/pqc/hash`,
      `${API_BASE}/api/pqc/hybrid/encrypt`,
      `${API_BASE}/api/pqc/dsa/sign`,
      `${API_BASE}/api/pqc/vault/seal`,
      `${API_BASE}/api/export?format=md&sign=true`,
      `${API_BASE}/api/tree?maxDepth=4`,
      `${API_BASE}/api/file/read?path=Cargo.toml&limit=50&offset=1`,
      `${API_BASE}/api/stats`,
    ]);
    for (const c of calls) {
      expect(c.auth).toBe("Bearer test-pqc-token");
    }
  });
});
