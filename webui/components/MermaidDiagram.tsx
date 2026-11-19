"use client";

import { memo, useEffect, useRef, useState } from "react";

interface MermaidDiagramProps {
  code: string;
  title?: string;
}

export const MermaidDiagram = memo(function MermaidDiagram({
  code,
  title,
}: MermaidDiagramProps) {
  const [svg, setSvg] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [showCode, setShowCode] = useState<boolean>(false);
  const [copied, setCopied] = useState<boolean>(false);
  const [zoom, setZoom] = useState<number>(1);
  const containerRef = useRef<HTMLDivElement>(null);

  const cleanCode = code.trim();
  const diagramType = detectDiagramType(cleanCode);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError(null);

    import("mermaid")
      .then((m) => {
        if (!alive) return;
        const mermaid = m.default;

        const isDark =
          document.documentElement.dataset.theme === "dark" ||
          document.documentElement.classList.contains("dark") ||
          window.matchMedia("(prefers-color-scheme: dark)").matches;

        mermaid.initialize({
          startOnLoad: false,
          securityLevel: "strict",
          theme: isDark ? "dark" : "default",
          themeVariables: {
            fontFamily:
              "-apple-system, BlinkMacSystemFont, 'SF Pro Text', var(--font-inter), system-ui, sans-serif",
            primaryColor: "#007aff",
            primaryTextColor: isDark ? "#f5f5f7" : "#1d1d1f",
            primaryBorderColor: isDark ? "#0a84ff" : "#0071e3",
            lineColor: isDark ? "#86868b" : "#515154",
            secondaryColor: "#af52de",
            tertiaryColor: "#34c759",
            background: isDark ? "#141417" : "#fbfbfd",
            mainBkg: isDark ? "#1c1c21" : "#ffffff",
            nodeBorder: isDark ? "#32323a" : "#d1d1d6",
            clusterBkg: isDark ? "#141417" : "#f5f5f7",
            clusterBorder: isDark ? "#24242a" : "#e5e5ea",
            edgeLabelBackground: isDark ? "#1c1c21" : "#ffffff",
          },
        });

        const id = `mermaid-${Math.random().toString(36).slice(2, 9)}`;

        return mermaid.render(id, cleanCode);
      })
      .then((res) => {
        if (alive && res) {
          setSvg(res.svg);
          setError(null);
          setLoading(false);
        }
      })
      .catch((err: unknown) => {
        if (alive) {
          console.warn("[Mermaid] Render notice:", err);
          setError(err instanceof Error ? err.message : "Failed to parse Mermaid diagram syntax.");
          setLoading(false);
        }
      });

    return () => {
      alive = false;
    };
  }, [cleanCode]);

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(cleanCode);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // fallback
    }
  };

  const downloadSvg = () => {
    if (!svg) return;
    const blob = new Blob([svg], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `diagram-${diagramType.toLowerCase().replace(/\s+/g, "-")}.svg`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  return (
    <figure
      className="group relative my-4 overflow-hidden rounded-[20px] border border-line bg-surface-glass-card shadow-lift backdrop-blur-xl transition-all"
      role="region"
      aria-label={`${title || diagramType} diagram`}
    >
      {/* Chrome Toolbar */}
      <div className="flex min-h-10 items-center justify-between gap-2 border-b border-line bg-panel-soft/70 px-4 py-2">
        <div className="flex items-center gap-2.5">
          <span className="grid h-6 w-6 place-items-center rounded-lg bg-teal-core/12 text-[13px] text-teal-bright">
            📐
          </span>
          <div>
            <figcaption className="text-[12.5px] font-semibold text-frost">
              {title || diagramType}
            </figcaption>
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          {/* Zoom controls */}
          <div className="hidden items-center gap-1 rounded-full border border-line bg-panel-soft px-1.5 py-0.5 sm:flex">
            <button
              type="button"
              onClick={() => setZoom((z) => Math.max(0.5, z - 0.15))}
              className="px-1.5 text-[11px] font-semibold text-frost-dim hover:text-frost"
              title="Zoom out"
              aria-label="Zoom out diagram"
            >
              −
            </button>
            <span className="px-1 text-[10px] font-mono tabular-nums text-frost-faint">
              {Math.round(zoom * 100)}%
            </span>
            <button
              type="button"
              onClick={() => setZoom((z) => Math.min(2.5, z + 0.15))}
              className="px-1.5 text-[11px] font-semibold text-frost-dim hover:text-frost"
              title="Zoom in"
              aria-label="Zoom in diagram"
            >
              +
            </button>
            <button
              type="button"
              onClick={() => setZoom(1)}
              className="border-l border-line pl-1.5 text-[10px] text-frost-faint hover:text-frost"
              title="Reset zoom"
            >
              100%
            </button>
          </div>

          {/* Toggle Code / Diagram */}
          <button
            type="button"
            onClick={() => setShowCode(!showCode)}
            className={`spring-press rounded-full border border-line px-2.5 py-1 text-[11px] font-medium transition ${
              showCode
                ? "bg-teal-core/15 text-teal-bright border-teal-core/30"
                : "bg-panel-soft text-frost-dim hover:text-frost"
            }`}
          >
            {showCode ? "👁 Diagram" : "⟨/⟩ Code"}
          </button>

          {/* Download SVG */}
          {svg && (
            <button
              type="button"
              onClick={downloadSvg}
              title="Download SVG diagram"
              className="spring-press flex items-center gap-1 rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[11px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            >
              <span>save</span>
            </button>
          )}

          {/* Copy Button */}
          <button
            type="button"
            onClick={copyCode}
            aria-label={copied ? "Code copied" : "Copy mermaid code"}
            className="spring-press flex items-center gap-1 rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[11px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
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
      </div>

      {/* Diagram Canvas or Source Code */}
      <div className="relative min-h-[160px] overflow-auto p-5" ref={containerRef}>
        {showCode ? (
          <pre className="overflow-x-auto rounded-[14px] bg-ink-900/60 p-4 font-mono text-[12px] leading-relaxed text-frost-dim">
            <code>{cleanCode}</code>
          </pre>
        ) : loading ? (
          <div className="flex h-44 flex-col items-center justify-center gap-2 text-frost-dim">
            <div className="h-5 w-5 animate-spin rounded-full border-2 border-teal-bright border-t-transparent" />
            <span className="text-[12px] font-medium">Rendering architecture diagram…</span>
          </div>
        ) : error ? (
          <div className="rounded-[14px] border border-ember/20 bg-ember/10 p-4">
            <p className="text-[12px] font-semibold text-ember">Diagram syntax notice</p>
            <p className="mt-1 font-mono text-[11px] text-frost-dim">{error}</p>
            <pre className="mt-3 overflow-x-auto rounded-lg bg-ink-950/40 p-3 font-mono text-[11px] text-frost-faint">
              <code>{cleanCode}</code>
            </pre>
          </div>
        ) : (
          <div
            className="flex items-center justify-center transition-transform duration-150 ease-out [&_svg]:max-w-full [&_svg]:h-auto"
            style={{ transform: `scale(${zoom})`, transformOrigin: "top center" }}
            role="img"
            aria-label={`${diagramType} architectural diagram`}
            dangerouslySetInnerHTML={{ __html: svg || "" }}
          />
        )}
      </div>
    </figure>
  );
});

function detectDiagramType(code: string): string {
  const line = code.split("\n")[0].trim().toLowerCase();
  if (line.startsWith("graph") || line.startsWith("flowchart")) return "Flowchart";
  if (line.startsWith("sequencediagram")) return "Sequence Diagram";
  if (line.startsWith("classdiagram")) return "Class Diagram";
  if (line.startsWith("statediagram")) return "State Diagram";
  if (line.startsWith("erdiagram")) return "Entity Relationship";
  if (line.startsWith("gitgraph")) return "Git Graph";
  if (line.startsWith("pie")) return "Pie Chart";
  if (line.startsWith("mindmap")) return "Mindmap";
  if (line.startsWith("timeline")) return "Timeline";
  return "Mermaid Diagram";
}
