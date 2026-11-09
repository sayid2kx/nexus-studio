/**
 * Lazy Shiki highlighting.
 *
 * Nothing from shiki enters the initial bundle — the core, the JavaScript
 * regex engine, the two themes and each grammar are imported on demand the
 * first time a code block actually renders, then cached for the session.
 * The JavaScript engine (with `forgiving` falloffs) avoids shipping the
 * Oniguruma wasm; grammars that use unsupported patterns degrade to partial
 * highlighting instead of failing. Output uses `defaultColor: "light-dark()"`
 * so a single pass serves both themes and the site's `color-scheme` switch
 * flips every highlighted block with zero re-highlighting.
 */

import type { HighlighterCore } from "shiki/core";

type LoadedModule = { default: unknown };

/** lang key → module to load, and the grammar name to register/highlight with. */
const LANG_LOADERS: Record<string, { name: string; load: () => Promise<LoadedModule> }> = {
  bash: { name: "bash", load: () => import("@shikijs/langs/bash") },
  c: { name: "c", load: () => import("@shikijs/langs/c") },
  cpp: { name: "cpp", load: () => import("@shikijs/langs/cpp") },
  css: { name: "css", load: () => import("@shikijs/langs/css") },
  diff: { name: "diff", load: () => import("@shikijs/langs/diff") },
  dockerfile: { name: "dockerfile", load: () => import("@shikijs/langs/dockerfile") },
  go: { name: "go", load: () => import("@shikijs/langs/go") },
  graphql: { name: "graphql", load: () => import("@shikijs/langs/graphql") },
  h: { name: "c", load: () => import("@shikijs/langs/c") },
  html: { name: "html", load: () => import("@shikijs/langs/html") },
  java: { name: "java", load: () => import("@shikijs/langs/java") },
  javascript: { name: "javascript", load: () => import("@shikijs/langs/javascript") },
  jsx: { name: "jsx", load: () => import("@shikijs/langs/jsx") },
  json: { name: "json", load: () => import("@shikijs/langs/json") },
  kt: { name: "kotlin", load: () => import("@shikijs/langs/kt") },
  markdown: { name: "markdown", load: () => import("@shikijs/langs/markdown") },
  php: { name: "php", load: () => import("@shikijs/langs/php") },
  python: { name: "python", load: () => import("@shikijs/langs/python") },
  ruby: { name: "ruby", load: () => import("@shikijs/langs/ruby") },
  rust: { name: "rust", load: () => import("@shikijs/langs/rust") },
  scss: { name: "scss", load: () => import("@shikijs/langs/scss") },
  sql: { name: "sql", load: () => import("@shikijs/langs/sql") },
  swift: { name: "swift", load: () => import("@shikijs/langs/swift") },
  toml: { name: "toml", load: () => import("@shikijs/langs/toml") },
  typescript: { name: "typescript", load: () => import("@shikijs/langs/typescript") },
  tsx: { name: "tsx", load: () => import("@shikijs/langs/tsx") },
  yaml: { name: "yaml", load: () => import("@shikijs/langs/yaml") },
};

let highlighterPromise: Promise<HighlighterCore> | null = null;
const registeredLangs = new Set<string>();
const loadingLangs = new Map<string, Promise<void>>();
const HTML_CACHE_LIMIT = 200;
const htmlCache = new Map<string, string>();

function cacheKey(lang: string, code: string): string {
  return `${lang}:${code}`;
}

/** Check if the code is already highlighted in cache (synchronous hit). */
export function getCachedHighlight(code: string, lang: string): string | null {
  const key = cacheKey(lang.toLowerCase(), code);
  const cached = htmlCache.get(key);
  if (cached) {
    htmlCache.delete(key);
    htmlCache.set(key, cached);
    return cached;
  }
  return null;
}

function getHighlighter(): Promise<HighlighterCore> {
  highlighterPromise ??= Promise.all([
    import("shiki/core"),
    import("shiki/engine/javascript"),
  ]).then(([core, engine]) =>
    core.createHighlighterCore({
      engine: engine.createJavaScriptRegexEngine({ forgiving: true }),
      themes: [import("@shikijs/themes/github-light"), import("@shikijs/themes/vesper")],
      langs: [],
    }),
  );
  return highlighterPromise;
}

async function ensureLanguage(
  highlighter: HighlighterCore,
  key: string,
): Promise<void> {
  if (registeredLangs.has(key)) return;
  // Grammar registration is shared per language — concurrent CodeCards
  // asking for the same language reuse one import and one loadLanguage call.
  const pending = loadingLangs.get(key);
  if (pending) return pending;
  const task = (async () => {
    const entry = LANG_LOADERS[key];
    const grammar = await entry.load();
    await highlighter.loadLanguage(grammar.default as never);
    registeredLangs.add(key);
  })().finally(() => loadingLangs.delete(key));
  loadingLangs.set(key, task);
  return task;
}

/** Highlight `code` as `lang`; `null` for plain-text languages. */
export async function highlightCode(code: string, lang: string): Promise<string | null> {
  const key = lang.toLowerCase();
  const loader = LANG_LOADERS[key];
  if (!loader) return null;

  const cKey = cacheKey(key, code);
  const cached = htmlCache.get(cKey);
  if (cached) {
    htmlCache.delete(cKey);
    htmlCache.set(cKey, cached);
    return cached;
  }

  try {
    const highlighter = await getHighlighter();
    await ensureLanguage(highlighter, key);
    const html = highlighter.codeToHtml(code, {
      lang: loader.name,
      themes: { light: "github-light", dark: "vesper" },
      defaultColor: "light-dark()",
    });

    if (htmlCache.size >= HTML_CACHE_LIMIT) {
      const oldest = htmlCache.keys().next().value;
      if (oldest !== undefined) htmlCache.delete(oldest);
    }
    htmlCache.set(cKey, html);

    return html;
  } catch {
    // A grammar that fails to load or compile degrades to the plain <pre>
    // rendering rather than breaking the transcript.
    return null;
  }
}
