"use client";

// Assistant prose — react-markdown over the frost palette, with shiki for
// fenced code. Highlighting is async + memoized; un-highlighted mono renders
// first so streaming never blocks on it.

import { memo, useEffect, useMemo, useRef, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { codeToHtml } from "shiki";
import type { ReactNode } from "react";

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="nexus-prose text-[15px]">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          pre: PreBlock,
          a: (p) => <a {...p} target="_blank" rel="noreferrer" />,
        }}
      >
        {text}
      </ReactMarkdown>
    </div>
  );
});

// react-markdown passes a <code> child inside <pre>; we render shiki's html.
function PreBlock({ children }: { children?: ReactNode }) {
  const [html, setHtml] = useState<string | null>(null);
  const raw = extractRawCode(children);
  const lang = extractLang(children) ?? "text";

  const key = useMemo(() => `${lang}::${raw.length}::${raw.slice(0, 64)}`, [lang, raw]);
  const lastKey = useRef("");

  useEffect(() => {
    if (lastKey.current === key) return;
    lastKey.current = key;
    let alive = true;
    codeToHtml(raw, {
      lang: lang !== "" && LANGS.has(lang) ? lang : "text",
      theme: "vesper",
    })
      .then((out) => alive && setHtml(out))
      .catch(() => alive && setHtml(null));
    return () => {
      alive = false;
    };
  }, [key, lang, raw]);

  if (!html) {
    return (
      <CodeShell lang={lang}>
        <pre className="whitespace-pre-wrap font-mono text-[13px] leading-relaxed text-frost-dim">
          {raw}
        </pre>
      </CodeShell>
    );
  }
  // shiki output: <pre class="shiki …"><code>…</code></pre> — re-skin it.
  return (
    <CodeShell lang={lang}>
      <div
        className="[&>pre]:!bg-transparent [&>pre]:!p-0 [&_code]:font-mono [&_code]:text-[13px] [&_code]:leading-relaxed"
        dangerouslySetInnerHTML={{ __html: html }}
      />
    </CodeShell>
  );
}

function CodeShell({ lang, children }: { lang: string; children: ReactNode }) {
  return (
    <div className="group relative my-3 overflow-hidden rounded-[14px] border border-white/[0.07] bg-black/45">
      <div className="flex items-center justify-between border-b border-white/6 px-3.5 py-1.5">
        <span className="font-mono text-[10.5px] uppercase tracking-[0.12em] text-frost-faint">
          {lang || "text"}
        </span>
        <button
          className="rounded-full bg-white/[0.07] px-2 py-0.5 text-[10.5px] font-medium text-frost-dim opacity-0 transition hover:bg-white/[0.14] hover:text-frost group-hover:opacity-100"
          onClick={() => void navigator.clipboard.writeText(extractRawCode(children)).catch(() => undefined)}
        >
          copy
        </button>
      </div>
      <div className="overflow-x-auto px-3.5 py-3">{children}</div>
    </div>
  );
}

function extractRawCode(node: ReactNode): string {
  if (typeof node === "string") return node;
  if (Array.isArray(node)) return node.map(extractRawCode).join("");
  // <code> element with children prop in react-markdown v10
  const el = node as { props?: { children?: ReactNode } } | null;
  if (el && typeof el === "object" && el.props?.children !== undefined) {
    return extractRawCode(el.props.children);
  }
  return "";
}

function extractLang(node: ReactNode): string | null {
  const el = node as { props?: { className?: string } } | null;
  const cls = (Array.isArray(node) ? (node[0] as never) : node) as never as {
    props?: { className?: string };
  };
  void el;
  const m = cls?.props?.className?.match(/language-([\w-]+)/);
  return m ? m[1].toLowerCase() : null;
}

const LANGS = new Set([
  "bash", "sh", "shell", "zsh", "json", "yaml", "yml", "toml", "md", "markdown",
  "ts", "typescript", "tsx", "js", "javascript", "jsx", "rs", "rust", "go",
  "py", "python", "c", "cpp", "csharp", "java", "kt", "swift", "rb", "php",
  "html", "css", "scss", "sql", "diff", "docker", "dockerfile", "graphql",
]);
