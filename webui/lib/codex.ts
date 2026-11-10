/**
 * Codex Canvas utilities: extraction, title parsing, prompt detection, and preview sandboxing.
 */

export interface CodexArtifact {
  code: string;
  title: string;
  isComplete: boolean;
}

export interface CodexVersion {
  id: string;
  version: number;
  title: string;
  code: string;
  timestamp: number;
}

/** Check if user prompt is requesting an HTML page / Codex Canvas view. */
export function isHtmlPrompt(prompt: string): boolean {
  if (!prompt || typeof prompt !== "string") return false;
  const q = prompt.toLowerCase().trim();

  const patterns = [
    /generate\s+(?:an?|the)?\s*html\s+page/i,
    /html\s+page\s+from/i,
    /show\s+(?:the\s+)?information\s+(?:in\s+a\s+proper\s*way|properway)?\s*in\s+(?:an?|the)?\s*html\s+page/i,
    /to\s+show\s+information\s+(?:in\s+a\s+proper\s*way|properway)?\s*from\s+this\s+chat\s+in\s+an?\s*html\s+page/i,
    /(?:in|into|as)\s+an?\s+html\s+page/i,
    /create\s+(?:an?|the)?\s*(?:interactive\s+)?(?:html|web)\s+page/i,
    /build\s+(?:an?|the)?\s*(?:interactive\s+)?(?:html|web)\s+page/i,
    /make\s+(?:an?|the)?\s*(?:interactive\s+)?(?:html|web)\s+page/i,
    /(?:design|create|build)\s+(?:a\s+)?website/i,
    /interactive\s+dashboard\s+(?:in|using)\s+html/i,
    /\b(?:codex|canvas|artifact)\b/i,
    /render\s+(?:this\s+)?(?:as|in)\s+html/i,
    /visualize\s+(?:this\s+)?(?:in|as)\s+html/i,
  ];

  return patterns.some((p) => p.test(q));
}

/**
 * Extract HTML artifact (code and descriptive title) from text or markdown.
 * Handles both complete and currently streaming code blocks.
 */
export function extractHtmlArtifact(text: string): CodexArtifact | null {
  if (!text || typeof text !== "string") return null;

  // 1. Check for fenced html code block: ```html ... ```
  const fencedRegex = /```(?:html|htm|canvas|codex)\s*([\s\S]*?)(?:```|$)/i;
  const fencedMatch = text.match(fencedRegex);

  let rawHtml = "";
  let isComplete = false;

  if (fencedMatch && fencedMatch[1]) {
    rawHtml = fencedMatch[1].trim();
    isComplete = text.includes("```" + (fencedMatch[0].startsWith("```html") ? "html" : "") ) && text.slice(fencedMatch.index! + 3).includes("```");
  } else {
    // 2. Check for raw <!DOCTYPE html> ... </html> or <html> ... </html>
    const rawDocRegex = /(<!DOCTYPE\s+html[\s\S]*?(?:<\/html>|$)|<html[\s\S]*?(?:<\/html>|$))/i;
    const rawMatch = text.match(rawDocRegex);
    if (rawMatch && rawMatch[1]) {
      rawHtml = rawMatch[1].trim();
      isComplete = /<\/html>/i.test(rawHtml);
    }
  }

  // Must look like an HTML document with minimal structure
  if (!rawHtml) return null;
  const hasHtmlTag = /<html/i.test(rawHtml) || /<!DOCTYPE/i.test(rawHtml) || /<body/i.test(rawHtml) || /<div|<header|<section|<main/i.test(rawHtml);
  if (!hasHtmlTag) return null;

  // Minimum size threshold to be a genuine webpage canvas
  if (rawHtml.length < 50) return null;

  // Extract title
  const title = extractTitle(rawHtml);

  return {
    code: rawHtml,
    title,
    isComplete,
  };
}

/** Extract title from HTML content (<title>, <h1>, or fallback). */
export function extractTitle(html: string): string {
  // Try <title>...</title>
  const titleMatch = html.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
  if (titleMatch && titleMatch[1]) {
    const clean = titleMatch[1].replace(/<[^>]+>/g, "").trim();
    if (clean) return clean;
  }

  // Try <h1>...</h1>
  const h1Match = html.match(/<h1[^>]*>([\s\S]*?)<\/h1>/i);
  if (h1Match && h1Match[1]) {
    const clean = h1Match[1].replace(/<[^>]+>/g, "").trim();
    if (clean && clean.length <= 60) return clean;
  }

  // Try main header or badge
  const badgeMatch = html.match(/class=["'][^"']*(?:badge|header-title|logo-text)[^"']*["'][^>]*>([\s\S]*?)<\//i);
  if (badgeMatch && badgeMatch[1]) {
    const clean = badgeMatch[1].replace(/<[^>]+>/g, "").trim();
    if (clean && clean.length <= 40) return clean;
  }

  return "Interactive Web Canvas";
}

/**
 * Format HTML code to be previewed in a sandboxed iframe.
 * Injects error catcher and message bridge safely.
 */
export function buildSandboxHtml(rawHtml: string, currentTheme: "dark" | "light" = "dark"): string {
  let doc = rawHtml.trim();

  // If missing DOCTYPE, wrap in complete HTML skeleton
  if (!/<!DOCTYPE/i.test(doc) && !/<html/i.test(doc)) {
    doc = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Interactive Preview</title>
  <style>
    body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; padding: 20px; }
  </style>
</head>
<body>
  ${doc}
</body>
</html>`;
  }

  // Inject a runtime error monitor before </head> or at start of <body>
  const monitorScript = `
<script>
(function() {
  window.addEventListener('error', function(e) {
    try {
      window.parent.postMessage({
        type: 'nexus-codex-error',
        message: e.message || 'JavaScript runtime error',
        filename: e.filename || '',
        lineno: e.lineno || 0,
        colno: e.colno || 0
      }, '*');
    } catch (_) {}
  });
  window.addEventListener('unhandledrejection', function(e) {
    try {
      window.parent.postMessage({
        type: 'nexus-codex-error',
        message: e.reason ? (e.reason.message || String(e.reason)) : 'Unhandled Promise Rejection',
        lineno: 0
      }, '*');
    } catch (_) {}
  });
})();
</script>
`;

  if (/<\/head>/i.test(doc)) {
    return doc.replace(/<\/head>/i, `${monitorScript}\n</head>`);
  }
  if (/<body/i.test(doc)) {
    return doc.replace(/<body[^>]*>/i, (m) => `${m}\n${monitorScript}`);
  }
  return monitorScript + "\n" + doc;
}
