export type LooseJsonResult<T> =
  | { ok: true; value: T }
  | { ok: false; error: string };

/**
 * Normalize common JSON5-style LLM quirks outside string literals:
 * - line (`//`) and block (`/* ... *\/`) comments
 * - single-quoted strings/keys (`'foo'`)
 * - unquoted object keys (`{ labels: [...] }`)
 * - trailing commas before `}` or `]`
 */
export function normalizeLooseJson(raw: string): string {
  let trimmed = raw.trim();
  const fenceMatch = trimmed.match(/^```[\w:-]*\n([\s\S]*?)\n```$/);
  if (fenceMatch) {
    trimmed = fenceMatch[1].trim();
  }

  const len = trimmed.length;
  let noComments = "";
  let i = 0;
  let quote: "'" | '"' | null = null;

  while (i < len) {
    const ch = trimmed[i];
    if (quote !== null) {
      if (ch === "\\" && i + 1 < len) {
        if (quote === "'" && trimmed[i + 1] === "'") {
          noComments += "'";
        } else {
          noComments += ch + trimmed[i + 1];
        }
        i += 2;
        continue;
      }
      if (ch === quote) {
        noComments += '"';
        quote = null;
      } else if (ch === '"' && quote === "'") {
        noComments += '\\"';
      } else {
        noComments += ch;
      }
      i += 1;
      continue;
    }

    if (ch === "'" || ch === '"') {
      quote = ch;
      noComments += '"';
      i += 1;
      continue;
    }

    if (ch === "/" && i + 1 < len && trimmed[i + 1] === "/") {
      i += 2;
      while (i < len && trimmed[i] !== "\n") i += 1;
      continue;
    }

    if (ch === "/" && i + 1 < len && trimmed[i + 1] === "*") {
      i += 2;
      while (i + 1 < len && !(trimmed[i] === "*" && trimmed[i + 1] === "/")) i += 1;
      i = Math.min(len, i + 2);
      continue;
    }

    noComments += ch;
    i += 1;
  }

  const m = noComments.length;
  let out = "";
  let j = 0;
  let insideStr = false;

  while (j < m) {
    const ch = noComments[j];
    if (insideStr) {
      out += ch;
      if (ch === "\\" && j + 1 < m) {
        out += noComments[j + 1];
        j += 2;
        continue;
      }
      if (ch === '"') insideStr = false;
      j += 1;
      continue;
    }

    if (ch === '"') {
      insideStr = true;
      out += ch;
      j += 1;
      continue;
    }

    if (ch === ",") {
      let k = j + 1;
      while (k < m && /\s/.test(noComments[k])) k += 1;
      if (k < m && (noComments[k] === "}" || noComments[k] === "]")) {
        j += 1;
        continue;
      }
      out += ch;
      j += 1;
      continue;
    }

    const prevMatch = out.match(/(\S)\s*$/);
    const prev = prevMatch ? prevMatch[1] : "";
    if ((prev === "{" || prev === ",") && /[A-Za-z_$]/.test(ch)) {
      let k = j;
      while (k < m && /[A-Za-z0-9_$]/.test(noComments[k])) k += 1;
      let after = k;
      while (after < m && /\s/.test(noComments[after])) after += 1;
      if (after < m && noComments[after] === ":") {
        out += `"${noComments.slice(j, k)}"`;
        j = k;
        continue;
      }
    }

    out += ch;
    j += 1;
  }

  return out;
}

/**
 * Two-step tolerant JSON parser: strict `JSON.parse` first, then normalized
 * JSON5-tolerant fallback. Only fails after both attempts reject.
 */
export function parseLooseJson<T = unknown>(raw: string): LooseJsonResult<T> {
  const clean = raw.trim();
  if (!clean) {
    return { ok: false, error: "Empty JSON payload." };
  }

  try {
    return { ok: true, value: JSON.parse(clean) as T };
  } catch (strictErr) {
    try {
      const normalized = normalizeLooseJson(clean);
      return { ok: true, value: JSON.parse(normalized) as T };
    } catch {
      return {
        ok: false,
        error: strictErr instanceof Error ? strictErr.message : "Invalid JSON syntax.",
      };
    }
  }
}
