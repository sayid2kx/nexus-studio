"use client";

// Assistant prose and complete, copyable macOS-styled source panels.

import { memo, useEffect, useMemo, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import katex from "katex";
import type { AnchorHTMLAttributes, ReactNode } from "react";
import type { PluggableList } from "unified";
import { prepareLatexMath, repairCompactPipeTables } from "@/lib/markdown";
import { segment } from "@/lib/fences";
import { getCachedHighlight, highlightCode } from "@/lib/highlighter";
import { useNexus, pushToast } from "@/lib/store";
import {
  getFileExtension,
  isProjectCode,
  normalizeLanguage,
} from "@/lib/codex";
import { Skeleton } from "@/components/ui/skeleton";
import { MermaidDiagram } from "./MermaidDiagram";
import { InteractiveChart } from "./InteractiveChart";
import { InteractiveTable } from "./InteractiveTable";
import { FinancialModel } from "./FinancialModel";
import { MetricCards } from "./MetricCards";
import { CodexCard } from "./CodexCard";

const remarkPlugins = [remarkGfm, remarkMath];
const rehypePlugins: PluggableList = [
  [
    rehypeKatex,
    {
      throwOnError: false,
      strict: false,
    },
  ],
];

// Stable component mapping for ReactMarkdown reconciliation
const markdownComponents = {
  pre: PreBlock,
  table: ({ children }: { children?: ReactNode }) => (
    <InteractiveTable>{children}</InteractiveTable>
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
      rehypePlugins={rehypePlugins}
      components={markdownComponents}
    >
      {prepared}
    </ReactMarkdown>
  );
});

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  const parts = useMemo(() => {
    if (!text) return [];
    if (REF_DEF_RE.test(text)) return [text];
    return segment(text);
  }, [text]);

  return (
    <div className="nexus-prose">
      {parts.map((part, idx) => (
        <MarkdownSegment key={idx} text={part} />
      ))}
    </div>
  );
});

export function StreamingVisualSkeleton({ kind }: { kind: string }) {
  const label = kind.startsWith("chart") || kind === "dataviz"
    ? "Preparing chart…"
    : kind === "mermaid"
      ? "Building diagram…"
      : kind === "kpi" || kind.startsWith("metric")
        ? "Formatting metrics…"
        : kind === "finance" || kind === "financial" || kind === "dcf" || kind === "scenario" || kind === "calculator"
          ? "Building financial model…"
          : "Rendering formula…";

  return (
    <div
      className="my-3 overflow-hidden rounded-xl border border-line bg-surface-1 shadow-sm"
      role="status"
      aria-live="polite"
      aria-label={label}
    >
      <div className="flex h-10 items-center justify-between border-b border-line bg-surface-2 px-4">
        <div className="flex items-center gap-2">
          <span className="h-2 w-2 rounded-full bg-live anim-live-pulse" />
          <span className="font-mono text-[11px] uppercase tracking-wider text-fg-subtle">
            {kind || "visual"}
          </span>
          <span className="text-xs font-medium text-fg-muted">{label}</span>
        </div>
      </div>
      <div className="space-y-3 p-4">
        <Skeleton className="h-4 w-1/3" />
        <Skeleton className="h-40 w-full rounded-lg" />
      </div>
    </div>
  );
}

function PreBlock({ children }: { children?: ReactNode }) {
  const code = extractRawCode(children);
  const language = (extractLang(children) ?? "text").toLowerCase();

  if (language === "mermaid") {
    return <MermaidDiagram code={code} />;
  }

  if (
    language === "math" ||
    language === "latex" ||
    language === "tex" ||
    language === "katex"
  ) {
    return <MathBlock code={code} language={language} />;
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
    return <InteractiveChart code={code} language={language} />;
  }

  if (
    language === "finance" ||
    language === "financial" ||
    language === "dcf" ||
    language === "scenario" ||
    language === "calculator"
  ) {
    return <FinancialModel code={code} />;
  }

  if (language === "kpi" || language === "metric" || language === "metrics") {
    return <MetricCards code={code} />;
  }

  if (isHtmlCanvasCode(code, language) || isProjectCode(code, language)) {
    return <CodexCard code={code} language={language} />;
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
  try {
    const obj = JSON.parse(trimmed);
    if (obj && typeof obj === "object") {
      if (obj.type && ["bar", "line", "area", "pie", "donut"].includes(obj.type)) return true;
      if (Array.isArray(obj.labels) && Array.isArray(obj.series)) return true;
      if (Array.isArray(obj.data) && obj.data.length > 0 && typeof obj.data[0] === "object") return true;
    }
  } catch {}
  return false;
}

/** Interactive LaTeX math formula renderer with rendered view, TeX source toggle, and copy action. */
export const MathBlock = memo(function MathBlock({
  code,
  language,
  title,
}: {
  code: string;
  language: string;
  title?: string;
}) {
  const [copied, setCopied] = useState(false);
  const [viewSource, setViewSource] = useState(false);

  const html = useMemo(() => {
    try {
      return katex.renderToString(code.trim(), {
        displayMode: true,
        throwOnError: false,
        strict: false,
      });
    } catch {
      return null;
    }
  }, [code]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // The source remains selectable when clipboard access is unavailable.
    }
  };

  return (
    <div className="group relative my-3.5 overflow-hidden rounded-[16px] border border-line bg-code-surface shadow-sm">
      {/* macOS Window Header Bar */}
      <div className="flex min-h-9 items-center gap-2.5 border-b border-line bg-panel-soft/60 px-3.5 py-1.5">
        <div className="hidden sm:flex items-center gap-1.5" aria-hidden="true">
          <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f56]/75" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#ffbd2e]/75" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#27c93f]/75" />
        </div>

        <span className="min-w-0 flex-1 truncate px-1 text-[11.5px] font-medium text-frost-dim" title={title}>
          {title || "LaTeX Formula"}
        </span>

        <span className="hidden sm:inline shrink-0 font-mono text-[10px] uppercase tracking-[0.08em] text-frost-faint">
          {language || "math"}
        </span>

        {/* View mode toggle */}
        <button
          type="button"
          title={viewSource ? "Show rendered math formula" : "Show TeX source"}
          onClick={() => setViewSource(!viewSource)}
          className={`spring-press flex shrink-0 items-center gap-1 rounded-full border border-line px-2 py-0.5 text-[10px] transition ${
            viewSource
              ? "bg-teal-core/20 text-teal-bright border-teal-core/40"
              : "bg-panel-soft text-frost-faint hover:text-frost"
          }`}
        >
          <span>{viewSource ? "rendered" : "tex"}</span>
        </button>

        {/* Apple Copy Button */}
        <button
          type="button"
          aria-label={copied ? "Formula copied" : "Copy LaTeX formula"}
          onClick={() => void copy()}
          className="spring-press flex shrink-0 items-center gap-1 rounded-full border border-line bg-panel-soft px-2.5 py-0.5 text-[10.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost focus-visible:opacity-100"
        >
          {copied ? (
            <>
              <span className="text-mint font-bold">✓</span>
              <span>copied</span>
            </>
          ) : (
            <span>copy</span>
          )}
        </button>
      </div>

      <div className="max-h-[62vh] overflow-x-auto overflow-y-auto px-4 py-3.5">
        {viewSource || !html ? (
          <pre className="m-0 whitespace-pre font-mono text-[12.5px] leading-[1.65] text-frost-dim">
            <code>{code}</code>
          </pre>
        ) : (
          <div
            className="katex-display-container my-1 flex justify-center overflow-x-auto text-frost"
            dangerouslySetInnerHTML={{ __html: html }}
          />
        )}
      </div>
    </div>
  );
});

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
      {/* Code block header: language and ghost Copy button (Section 11) */}
      <div className="flex h-8 items-center justify-between border-b border-line bg-surface-2 px-3 text-xs">
        <span className="font-mono text-2xs text-fg-muted font-medium" title={title}>
          {language || "code"}
        </span>

        <div className="flex items-center gap-2">
          {(code.length > 50 || isHtml) && (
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
