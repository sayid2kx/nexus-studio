"use client";

// Assistant prose and complete, copyable macOS-styled source panels.

import { lazy, memo, Suspense, useEffect, useMemo, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import type { AnchorHTMLAttributes, ReactNode } from "react";
import { prepareLatexMath, repairCompactPipeTables } from "@/lib/markdown";
import { segment } from "@/lib/fences";
import { parseLooseJson } from "@/lib/loose-json";
import { getCachedHighlight, highlightCode } from "@/lib/highlighter";
import { useNexus, pushToast } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import {
  getFileExtension,
  isProjectCode,
  normalizeLanguage,
} from "@/lib/codex";
import { BlockShell } from "./BlockShell";

const remarkPlugins = [remarkGfm, remarkMath];

// KaTeX lives only in components/MathBlock.tsx; these lazy boundaries keep it
// out of the entry bundle until a message actually contains math.
const MathInline = lazy(() => import("./MathBlock").then((m) => ({ default: m.MathInline })));
const MathDisplay = lazy(() => import("./MathBlock").then((m) => ({ default: m.MathDisplay })));
const MathBlock = lazy(() => import("./MathBlock").then((m) => ({ default: m.MathBlock })));

// Fence-only renderers (charts, mermaid, finance, KPI, canvas cards, enhanced
// tables) load on first use: each renders only behind a specific fence type
// or <table>, so statically importing them taxed every page load for visual
// kinds most transcripts never contain. Until a chunk arrives the raw code
// (or the plain table) shows — the same fallback the math fences use.
const MermaidDiagram = lazy(() =>
  import("./MermaidDiagram").then((m) => ({ default: m.MermaidDiagram })),
);
const InteractiveChart = lazy(() =>
  import("./InteractiveChart").then((m) => ({ default: m.InteractiveChart })),
);
const FinancialModel = lazy(() =>
  import("./FinancialModel").then((m) => ({ default: m.FinancialModel })),
);
const MetricCards = lazy(() =>
  import("./MetricCards").then((m) => ({ default: m.MetricCards })),
);
const InteractiveTable = lazy(() =>
  import("./InteractiveTable").then((m) => ({ default: m.InteractiveTable })),
);
const CodexCard = lazy(() =>
  import("./CodexCard").then((m) => ({ default: m.CodexCard })),
);

function RawCodeFallback({ code }: { code: string }) {
  return (
    <pre className="m-0 overflow-x-auto font-mono text-[12.5px] text-frost-dim">
      <code>{code}</code>
    </pre>
  );
}

// Stable component mapping for ReactMarkdown reconciliation
const markdownComponents = {
  pre: PreBlock,
  code: CodeSpan,
  table: ({ children }: { children?: ReactNode }) => (
    <Suspense fallback={<div className="overflow-x-auto">{children}</div>}>
      <InteractiveTable>{children}</InteractiveTable>
    </Suspense>
  ),
  a: (p: AnchorHTMLAttributes<HTMLAnchorElement>) => {
    const href = p.href || "";
    const isSafe = /^(https?:|mailto:|#|\/)/i.test(href.trim());
    return <a {...p} href={isSafe ? href : "#blocked-unsafe-link"} target="_blank" rel="noopener noreferrer" />;
  },
};

const REF_DEF_RE = /^\[[^\]]+\]:\s/m;

const MarkdownSegment = memo(function MarkdownSegment({ text }: { text: string }) {
  const prepared = useMemo(
    () => prepareLatexMath(repairCompactPipeTables(text)),
    [text],
  );
  return (
    <ReactMarkdown
      remarkPlugins={remarkPlugins}
      components={markdownComponents}
    >
      {prepared}
    </ReactMarkdown>
  );
});

export const Markdown = memo(function Markdown({ text, large = false }: { text: string; large?: boolean }) {
  const parts = useMemo(() => {
    if (!text) return [];
    if (REF_DEF_RE.test(text)) return [text];
    return segment(text);
  }, [text]);

  return (
    <div className={large ? "nexus-prose nexus-prose-lg" : "nexus-prose"}>
      {parts.map((part, idx) => (
        <MarkdownSegment key={idx} text={part} />
      ))}
    </div>
  );
});

export function StreamingVisualSkeleton({ kind }: { kind: string }) {
  return (
    <BlockShell kind={kind || "visual"} title="Preparing visual…" state="streaming" expandable={false}>
      {null}
    </BlockShell>
  );
}

function PreBlock({ children }: { children?: ReactNode }) {
  const code = extractRawCode(children);
  const language = (extractLang(children) ?? "text").toLowerCase();

  if (language === "mermaid") {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <MermaidDiagram code={code} />
      </Suspense>
    );
  }

  // `$$…$$` / fenced ```math: remark-math emits <pre><code class="language-math">.
  // Rendered as plain display math (the old rehype-katex output).
  if (language === "math") {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <MathDisplay code={code} />
      </Suspense>
    );
  }

  if (language === "latex" || language === "tex" || language === "katex") {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <MathBlock code={code} language={language} />
      </Suspense>
    );
  }

  if (
    language === "chart" ||
    language === "chart:bar" ||
    language === "chart:line" ||
    language === "chart:area" ||
    language === "chart:pie" ||
    language === "chart:donut" ||
    language === "dataviz" ||
    (language === "json" && isChartJson(code))
  ) {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <InteractiveChart code={code} language={language} />
      </Suspense>
    );
  }

  if (
    language === "finance" ||
    language === "financial" ||
    language === "dcf" ||
    language === "scenario" ||
    language === "calculator"
  ) {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <FinancialModel code={code} />
      </Suspense>
    );
  }

  if (language === "kpi" || language === "metric" || language === "metrics") {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <MetricCards code={code} />
      </Suspense>
    );
  }

  if (isHtmlCanvasCode(code, language) || isProjectCode(code, language)) {
    return (
      <Suspense fallback={<RawCodeFallback code={code} />}>
        <CodexCard code={code} language={language} />
      </Suspense>
    );
  }

  return <CodeCard code={code} language={language} />;
}

function isHtmlCanvasCode(code: string, language: string): boolean {
  const lang = language.toLowerCase();
  const isHtmlLang = lang === "html" || lang === "htm" || lang === "canvas" || lang === "codex";
  if (!code || code.length < 40) return false;
  if (/<!DOCTYPE\s+html/i.test(code)) return true;
  if (/<html[\s>]/i.test(code)) return true;
  if (
    isHtmlLang &&
    (/<(?:head|body|style|script|div|header|section|table|main|article|form|svg|canvas|button)[\s>]/i.test(code) ||
      code.includes("</"))
  ) {
    return true;
  }
  return false;
}

export function isHtmlSnippet(code: string, language?: string): boolean {
  const lang = (language || "").toLowerCase().trim();
  if (lang === "html" || lang === "htm" || lang === "canvas" || lang === "codex" || lang === "svg") {
    return true;
  }
  const trimmed = code.trim();
  if (/^<!DOCTYPE\s+html/i.test(trimmed) || /^<html[\s>]/i.test(trimmed)) {
    return true;
  }
  if (/<(?:html|head|body|div|section|article|main|header|footer|form|table|svg|button|style|script)[\s>]/i.test(code)) {
    return true;
  }
  return false;
}

function isChartJson(code: string): boolean {
  const trimmed = code.trim();
  if (!trimmed.startsWith("{") && !trimmed.startsWith("[")) return false;
  const parsed = parseLooseJson<Record<string, unknown>>(trimmed);
  if (!parsed.ok || !parsed.value || typeof parsed.value !== "object") return false;
  const obj = parsed.value;
  if (typeof obj.type === "string" && ["bar", "line", "area", "pie", "donut"].includes(obj.type)) {
    return true;
  }
  if (Array.isArray(obj.labels) && Array.isArray(obj.series)) return true;
  if (Array.isArray(obj.data) && obj.data.length > 0 && typeof obj.data[0] === "object") return true;
  return false;
}

/** Shared highlighted source view for markdown fences and generated files with Apple window styling. */
export const CodeCard = memo(function CodeCard({
  code,
  language,
  title,
}: {
  code: string;
  language: string;
  title?: string;
}) {
  const safeLanguage = language.toLowerCase();
  const [highlighted, setHighlighted] = useState<{
    code: string;
    language: string;
    html: string;
  } | null>(() => {
    const cached = getCachedHighlight(code, safeLanguage);
    return cached ? { code, language: safeLanguage, html: cached } : null;
  });
  const [copied, setCopied] = useState(false);
  const lineCount = countLines(code);

  useEffect(() => {
    let alive = true;
    const cached = getCachedHighlight(code, safeLanguage);
    if (cached) {
      queueMicrotask(() => {
        if (alive) {
          setHighlighted({ code, language: safeLanguage, html: cached });
        }
      });
      return () => {
        alive = false;
      };
    }
    const timer = window.setTimeout(() => {
      void highlightCode(code, safeLanguage).then((out) => {
        if (alive && out !== null) {
          setHighlighted({ code, language: safeLanguage, html: out });
        }
      });
    }, 120);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [code, safeLanguage]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // The source remains selectable when clipboard access is unavailable.
    }
  };

  const html =
    highlighted?.code === code && highlighted.language === safeLanguage
      ? highlighted.html
      : null;

  return (
    <CodeShell language={safeLanguage} title={title} lineCount={lineCount} onCopy={copy} copied={copied} code={code}>
      {html ? (
        <div
          className="[&_pre]:!m-0 [&_pre]:!bg-transparent [&_pre]:!p-0 [&_code]:font-mono [&_code]:text-[12.5px] [&_code]:leading-[1.65]"
          dangerouslySetInnerHTML={{ __html: html }}
        />
      ) : (
        <pre className="m-0 whitespace-pre font-mono text-[12.5px] leading-[1.65] text-frost-dim">
          <code>{code}</code>
        </pre>
      )}
    </CodeShell>
  );
});

function CodeShell({
  language,
  title,
  lineCount,
  onCopy,
  copied,
  code,
  children,
}: {
  language: string;
  title?: string;
  lineCount: number;
  onCopy: () => void;
  copied: boolean;
  code: string;
  children: ReactNode;
}) {
  const [wrap, setWrap] = useState(false);
  const canvasEnabled = useNexus((s) => isBuildMode(s.session?.mode ?? "code"));
  const normLang = normalizeLanguage(language || "");
  const isHtml = normLang === "html" || isHtmlSnippet(code, language);

  const downloadSnippet = () => {
    const ext = getFileExtension(language || "text");
    const blob = new Blob([code], { type: isHtml ? "text/html;charset=utf-8" : "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `snippet${ext}`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  return (
    <div className="group relative my-3 overflow-hidden rounded-xl border border-line bg-surface-1 shadow-raised">
      {/* Code block header: language · line count · wrap toggle · copy */}
      <div className="flex h-8 items-center justify-between border-b border-line bg-surface-2 px-3 text-xs">
        <span className="flex min-w-0 items-center gap-2">
          <span className="font-mono text-2xs text-fg-muted font-medium" title={title}>
            {language || "code"}
          </span>
          <span className="hidden font-mono text-[10px] tabular-nums text-fg-subtle sm:inline">
            {lineCount} {lineCount === 1 ? "line" : "lines"}
          </span>
        </span>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setWrap((v) => !v)}
            aria-pressed={wrap}
            aria-label={wrap ? "Turn off line wrap" : "Wrap long lines"}
            title={wrap ? "Wrap on" : "Wrap off"}
            className={`flex min-h-[24px] pointer-coarse:min-h-[32px] items-center px-1.5 py-0.5 rounded text-2xs transition ${
              wrap ? "bg-live-soft text-live font-medium" : "text-fg-subtle hover:text-fg hover:bg-surface-3"
            }`}
          >
            wrap
          </button>
          {canvasEnabled && (code.length > 50 || isHtml) && (
            <button
              type="button"
              onClick={() => {
                useNexus.getState().setCodexCode(code, title || `${language || "Code"} Module`, isHtml ? "html" : (language || "text"), isHtml);
                if (isHtml) useNexus.getState().setCodexView("preview");
                useNexus.getState().openSidePanel("canvas");
                pushToast(isHtml ? "Opened Canvas preview" : "Opened in Codex");
              }}
              className="flex min-h-[24px] pointer-coarse:min-h-[32px] items-center px-1.5 py-0.5 rounded text-2xs text-fg-subtle hover:text-fg hover:bg-surface-3 transition"
            >
              {isHtml ? "preview" : "open canvas"}
            </button>
          )}

          <button
            type="button"
            aria-label={copied ? "Code copied" : "Copy code"}
            onClick={() => void onCopy()}
            className="flex min-h-[24px] pointer-coarse:min-h-[32px] items-center gap-1 px-1.5 py-0.5 rounded text-2xs text-fg-subtle hover:text-fg hover:bg-surface-3 transition"
          >
            {copied ? (
              <>
                <span className="text-ok font-bold">✓</span>
                <span className="text-ok">copied</span>
              </>
            ) : (
              <span>copy</span>
            )}
          </button>
        </div>
      </div>
      <div className={`max-h-[62vh] overflow-auto px-4 py-3 ${wrap ? "[&_pre]:!whitespace-pre-wrap [&_code]:!whitespace-pre-wrap" : ""}`}>
        {children}
      </div>
    </div>
  );
}

/** Inline code: `$…$` math is routed to the lazy KaTeX renderer, everything
 * else is a plain code span. */
function CodeSpan({ className, children }: { className?: string; children?: ReactNode }) {
  if (className?.split(" ").includes("math-inline")) {
    const code = extractRawCode(children);
    return (
      <Suspense fallback={<code>{code}</code>}>
        <MathInline code={code} />
      </Suspense>
    );
  }
  return <code className={className}>{children}</code>;
}

function countLines(code: string): number {
  if (code.length === 0) return 1;
  let lines = 1;
  for (let i = 0; i < code.length; i += 1) {
    if (code.charCodeAt(i) === 10) lines += 1;
  }
  return code.endsWith("\n") ? lines - 1 : lines;
}

function extractRawCode(node: ReactNode): string {
  if (typeof node === "string") return node;
  if (Array.isArray(node)) return node.map(extractRawCode).join("");
  const el = node as { props?: { children?: ReactNode } } | null;
  if (el && typeof el === "object" && el.props?.children !== undefined) {
    return extractRawCode(el.props.children);
  }
  return "";
}

function extractLang(node: ReactNode): string | null {
  const cls = (Array.isArray(node) ? node[0] : node) as {
    props?: { className?: string };
  } | null;
  const match = cls?.props?.className?.match(/language-([\w-]+)/);
  return match ? match[1].toLowerCase() : null;
}

export function languageFromPath(path: string): string {
  const extension = path.split(".").pop()?.toLowerCase() ?? "";
  return EXTENSIONS[extension] ?? "text";
}

const EXTENSIONS: Record<string, string> = {
  bash: "bash", c: "c", cjs: "javascript", cpp: "cpp", css: "css", diff: "diff",
  dockerfile: "dockerfile", go: "go", graphql: "graphql", h: "c", hpp: "cpp",
  html: "html", java: "java", js: "javascript", json: "json", jsx: "jsx", kt: "kt",
  md: "markdown", mjs: "javascript", mts: "typescript", php: "php", py: "python",
  rb: "ruby", rs: "rust", scss: "scss", sh: "bash", sql: "sql", swift: "swift",
  toml: "toml", ts: "typescript", tsx: "tsx", txt: "text", yaml: "yaml", yml: "yaml",
};
