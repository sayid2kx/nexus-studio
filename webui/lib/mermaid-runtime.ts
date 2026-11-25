import type { Theme } from "./useTheme";

export interface MermaidLike {
  initialize(config: Record<string, unknown>): void;
  render(id: string, text: string): Promise<{ svg: string }>;
}

const MAX_CACHE = 50;
const cache = new Map<string, string>();
let chain: Promise<unknown> = Promise.resolve();
let initTheme: Theme | null = null;
let seq = 0;

/** Token map preserved verbatim from MermaidDiagram.tsx. */
export function themeVars(theme: Theme): Record<string, string> {
  const isDark = theme === "dark";
  return {
    fontFamily: "var(--font-sans, -apple-system, BlinkMacSystemFont, sans-serif)",
    primaryColor: isDark ? "#5EC6EC" : "#006E9A",
    primaryTextColor: isDark ? "#E6E8EA" : "#121517",
    primaryBorderColor: isDark ? "#5EC6EC" : "#006E9A",
    lineColor: isDark ? "#474D56" : "#CCD1D7",
    secondaryColor: isDark ? "#EBBC63" : "#915C08",
    tertiaryColor: isDark ? "#70C392" : "#167E44",
    background: isDark ? "#121517" : "#F5F7F8",
    mainBkg: isDark ? "#1A1D20" : "#FFFFFF",
    nodeBorder: isDark ? "#282C30" : "#E2E5E8",
    clusterBkg: isDark ? "#121517" : "#F5F7F8",
    clusterBorder: isDark ? "#282C30" : "#E2E5E8",
    edgeLabelBackground: isDark ? "#1A1D20" : "#FFFFFF",
  };
}

async function defaultLoader(): Promise<MermaidLike> {
  const m = await import("mermaid");
  return m.default as unknown as MermaidLike;
}

/**
 * Serialized Mermaid render queue with per-theme initialization and an LRU(50) SVG cache.
 * Cleans up Mermaid's temporary `d<id>` DOM nodes in `finally`.
 */
export function renderMermaid(
  code: string,
  theme: Theme,
  loader: () => Promise<MermaidLike> = defaultLoader,
): Promise<string> {
  const key = `${theme}:${code}`;
  const hit = cache.get(key);
  if (hit !== undefined) {
    cache.delete(key);
    cache.set(key, hit);
    return Promise.resolve(hit);
  }

  const job = chain.then(async () => {
    // Re-check cache after waiting in queue in case an identical job just finished.
    const queuedHit = cache.get(key);
    if (queuedHit !== undefined) {
      cache.delete(key);
      cache.set(key, queuedHit);
      return queuedHit;
    }

    const mermaid = await loader();
    if (initTheme !== theme) {
      mermaid.initialize({
        startOnLoad: false,
        securityLevel: "strict",
        theme: theme === "dark" ? "dark" : "default",
        themeVariables: themeVars(theme),
      });
      initTheme = theme;
    }

    const id = `mmd-${++seq}`;
    try {
      const { svg } = await mermaid.render(id, code);
      cache.set(key, svg);
      if (cache.size > MAX_CACHE) {
        const oldest = cache.keys().next().value;
        if (oldest !== undefined) cache.delete(oldest);
      }
      return svg;
    } finally {
      if (typeof document !== "undefined") {
        document.getElementById(`d${id}`)?.remove();
      }
    }
  });

  // One failure must never poison subsequent queued renders.
  chain = job.catch(() => undefined);
  return job;
}

/** Test-only helper to clear cached SVGs and reset initialized theme state. */
export function resetMermaidRuntimeForTests(): void {
  cache.clear();
  initTheme = null;
  seq = 0;
  chain = Promise.resolve();
}
