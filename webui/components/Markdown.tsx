"use client";

// Assistant prose and complete, copyable source panels.

import { memo, useEffect, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import type { AnchorHTMLAttributes, ReactNode } from "react";
import { repairCompactPipeTables } from "@/lib/markdown";
import { highlightCode } from "@/lib/highlighter";

const remarkPlugins = [remarkGfm];

// Stable component mapping — a fresh object every render defeats react-markdown's
// internal reconciliation of the hast tree.
const markdownComponents = {
  pre: PreBlock,
  table: ({ children }: { children?: ReactNode }) => (
    <div className="nexus-table-scroll" role="region" aria-label="Scrollable table" tabIndex={0}>
      <table>{children}</table>
    </div>
  ),
  a: (p: AnchorHTMLAttributes<HTMLAnchorElement>) => <a {...p} target="_blank" rel="noreferrer" />,
};

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="nexus-prose">
      <ReactMarkdown remarkPlugins={remarkPlugins} components={markdownComponents}>
        {repairCompactPipeTables(text)}
      </ReactMarkdown>
    </div>
  );
});

function PreBlock({ children }: { children?: ReactNode }) {
  const code = extractRawCode(children);
  const language = extractLang(children) ?? "text";
  return <CodeCard code={code} language={language} />;
}

/** Shared highlighted source view for markdown fences and generated files. */
export const CodeCard = memo(function CodeCard({
  code,
  language,
  title,
}: {
  code: string;
  language: string;
  title?: string;
}) {
  const [highlighted, setHighlighted] = useState<{
    code: string;
    language: string;
    html: string;
  } | null>(null);
  const [copied, setCopied] = useState(false);
  const safeLanguage = language.toLowerCase();
  const lineCount = countLines(code);

  useEffect(() => {
    let alive = true;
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
    <CodeShell language={safeLanguage} title={title} lineCount={lineCount} onCopy={copy} copied={copied}>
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
  children,
}: {
  language: string;
  title?: string;
  lineCount: number;
  onCopy: () => void;
  copied: boolean;
  children: ReactNode;
}) {
  return (
    <div className="group relative my-3 overflow-hidden rounded-[14px] border border-line bg-code-surface">
      <div className="flex min-h-9 items-center gap-3 border-b border-line px-3.5 py-1.5">
        <span className="min-w-0 flex-1 truncate text-[11px] font-medium text-frost-dim" title={title}>
          {title || language || "text"}
        </span>
        <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.1em] text-frost-faint">
          {language || "text"}
        </span>
        <span className="shrink-0 text-[10px] tabular-nums text-frost-faint">
          {lineCount} {lineCount === 1 ? "line" : "lines"}
        </span>
        <button
          type="button"
          aria-label={copied ? "Code copied" : "Copy code"}
          onClick={() => void onCopy()}
          className="shrink-0 rounded-full border border-line bg-panel-soft px-2 py-0.5 text-[10px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost focus-visible:opacity-100"
        >
          {copied ? "copied" : "copy"}
        </button>
      </div>
      <div className="max-h-[62vh] overflow-auto px-3.5 py-3">{children}</div>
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
