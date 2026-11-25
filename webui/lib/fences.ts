export interface Fence {
  lang: string;
  open: boolean;
  indent: number;
  start: number;
  end: number;
  body: string;
}

/**
 * Single frontend source of truth for visual fence languages that require
 * complete syntax/JSON before rendering (held back during live streaming).
 */
export const VISUAL_LANGS: Set<string> = new Set([
  "mermaid",
  "chart",
  "chart:bar",
  "chart:line",
  "chart:area",
  "chart:pie",
  "chart:donut",
  "dataviz",
  "finance",
  "financial",
  "dcf",
  "scenario",
  "calculator",
  "kpi",
  "metric",
  "metrics",
  "math",
  "latex",
  "tex",
  "katex",
]);

/** Sync visual holdback fences from GET /api/render/config at startup. */
export function syncVisualLangs(fences: string[]): void {
  if (!Array.isArray(fences) || fences.length === 0) return;
  VISUAL_LANGS.clear();
  for (const f of fences) {
    if (typeof f === "string" && f.trim()) {
      VISUAL_LANGS.add(f.trim().toLowerCase());
    }
  }
}

const OPEN_RE = /^( {0,3})(`{3,}|~{3,})[ \t]*([^\s`]*)(.*)$/;

/** Normalize `\r\n` to `\n` and scan CommonMark-style fenced code blocks. */
export function scanFences(rawText: string): Fence[] {
  const text = rawText.replace(/\r\n/g, "\n");
  const out: Fence[] = [];
  let pos = 0;
  let cur: {
    ch: string;
    len: number;
    lang: string;
    indent: number;
    start: number;
    bodyStart: number;
  } | null = null;

  for (const line of text.split("\n")) {
    if (!cur) {
      const m = OPEN_RE.exec(line);
      // A backtick fence's info string may not contain backticks.
      if (m && !(m[2][0] === "`" && m[4].includes("`"))) {
        cur = {
          ch: m[2][0],
          len: m[2].length,
          lang: m[3].toLowerCase(),
          indent: m[1].length,
          start: pos,
          bodyStart: pos + line.length + 1,
        };
      }
    } else {
      const t = line.trim();
      if (t.length >= cur.len && t === cur.ch.repeat(t.length)) {
        out.push({
          lang: cur.lang,
          open: false,
          indent: cur.indent,
          start: cur.start,
          end: pos + line.length,
          body: text.slice(cur.bodyStart, Math.max(cur.bodyStart, pos - 1)),
        });
        cur = null;
      }
    }
    pos += line.length + 1;
  }

  if (cur) {
    out.push({
      lang: cur.lang,
      open: true,
      indent: cur.indent,
      start: cur.start,
      end: text.length,
      body: text.slice(cur.bodyStart),
    });
  }

  return out;
}

export interface StreamingSplit {
  stable: string;
  pending: { lang: string; body: string } | null;
}

/**
 * Hold back a trailing unclosed fence if it is (or is becoming) a visual block.
 * Ordinary code fences keep streaming live.
 */
export function splitStreaming(
  rawText: string,
  visual: ReadonlySet<string> = VISUAL_LANGS,
): StreamingSplit {
  const text = rawText.replace(/\r\n/g, "\n");
  const last = scanFences(text).at(-1);
  if (!last?.open) {
    return { stable: text, pending: null };
  }
  const becoming =
    last.body === "" &&
    last.lang !== "" &&
    [...visual].some((v) => v.startsWith(last.lang));
  if (visual.has(last.lang) || becoming) {
    return {
      stable: text.slice(0, last.start),
      pending: { lang: last.lang, body: last.body },
    };
  }
  return { stable: text, pending: null };
}

/**
 * Split only at top-level (indent 0) fence boundaries so lists/paragraphs are
 * never cut across segments. Completed fence segments can then be memoized.
 */
export function segment(rawText: string): string[] {
  const text = rawText.replace(/\r\n/g, "\n");
  const parts: string[] = [];
  let cursor = 0;
  for (const f of scanFences(text).filter((fence) => fence.indent === 0)) {
    if (f.start > cursor) {
      parts.push(text.slice(cursor, f.start));
    }
    parts.push(text.slice(f.start, f.end));
    cursor = f.end;
  }
  if (cursor < text.length) {
    parts.push(text.slice(cursor));
  }
  return parts;
}
