"use client";

// Every KaTeX import in the app lives in this module. It is loaded lazily
// (React.lazy from Markdown.tsx), so pages without math never download or
// parse KaTeX.
//
// Three renderers:
// - MathInline / MathDisplay: the rehype-katex replacement for `$…$` and
//   `$$…$$` (see `rehypeMathToComponents` in lib/markdown.ts);
// - MathBlock: the chrome-wrapped formula card for fenced ```latex/```tex
//   code blocks (BlockShell header, source toggle, copy).

import { memo, useMemo, useState } from "react";
import katex from "katex";
import { BlockShell } from "./BlockShell";

function render(tex: string, displayMode: boolean): string | null {
    try {
        return katex.renderToString(tex.trim(), {
            displayMode,
            throwOnError: false,
            strict: false,
        });
    } catch {
        return null;
    }
}

/** Inline `$…$` math (span-level KaTeX HTML). */
export const MathInline = memo(function MathInline({ code }: { code: string }) {
    const html = useMemo(() => render(code, false), [code]);
    if (!html) return <code>{code}</code>;
    return <span dangerouslySetInnerHTML={{ __html: html }} />;
});

/** Display `$$…$$` math, centered with horizontal overflow like rehype-katex. */
export const MathDisplay = memo(function MathDisplay({ code }: { code: string }) {
    const html = useMemo(() => render(code, true), [code]);
    if (!html) {
        return (
            <pre className="m-0 overflow-x-auto font-mono text-[12.5px] text-frost-dim">
                <code>{code}</code>
            </pre>
        );
    }
    return (
        <div
            className="katex-display-container my-1 flex justify-center overflow-x-auto text-frost"
            dangerouslySetInnerHTML={{ __html: html }}
        />
    );
});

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
    const [viewSource, setViewSource] = useState(false);
    const html = useMemo(() => render(code, true), [code]);

    return (
        <BlockShell
            kind={language || "math"}
            title={title || "LaTeX Formula"}
            state={html ? "ready" : "error"}
            error={html ? undefined : "Failed to parse LaTeX formula."}
            source={code}
            headerExtra={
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
            }
        >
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
        </BlockShell>
    );
});
