"use client";

import { memo, useEffect, useRef, useState } from "react";
import { Network, Code2, Download, Copy, Check, ZoomIn, ZoomOut, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";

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
              "var(--font-sans, -apple-system, BlinkMacSystemFont, sans-serif)",
            primaryColor: isDark ? "#5EC6EC" : "#006E9A",
            primaryTextColor: isDark ? "#E6E8EA" : "#121517",
            primaryBorderColor: isDark ? "#5EC6EC" : "#006E9A",
            lineColor: isDark ? "#474D56" : "#CCD1D7",
            secondaryColor: isDark ? "#EBBC63" : "#915C08",
            tertiaryColor: isDark ? "#70C392" : "#167E44",
            background: isDark ? "#121517" : "#F5F7F8",
            mainBkg: isDark ? "#1A1D20" : "#FFFFFF",
            nodeBorder: isDark ? "#282C30" : "#E2E5E8",
            clusterBkg: isDark ? "#121517" : "#F5F7F8",
            clusterBorder: isDark ? "#282C30" : "#E2E5E8",
            edgeLabelBackground: isDark ? "#1A1D20" : "#FFFFFF",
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
      className="group relative my-4 overflow-hidden rounded-xl border border-line bg-surface-1 shadow-sm transition-all"
      role="region"
      aria-label={`${title || diagramType} diagram`}
    >
      {/* Chrome Toolbar */}
      <div className="flex min-h-10 items-center justify-between gap-2 border-b border-line bg-surface-2 px-4 py-2">
        <div className="flex items-center gap-2">
          <span className="grid h-6 w-6 place-items-center rounded-md bg-surface-3 text-fg-muted">
            <Network className="h-3.5 w-3.5 text-live" />
          </span>
          <div>
            <figcaption className="text-xs font-semibold text-fg">
              {title || diagramType}
            </figcaption>
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          {/* Zoom controls */}
          <div className="hidden items-center gap-1 rounded-lg border border-line bg-surface-3 px-1.5 py-0.5 sm:flex">
            <button
              type="button"
              onClick={() => setZoom((z) => Math.max(0.5, z - 0.15))}
              className="p-1 text-fg-subtle hover:text-fg"
              title="Zoom out"
              aria-label="Zoom out diagram"
            >
              <ZoomOut className="h-3 w-3" />
            </button>
            <span className="px-1 text-[10.5px] font-mono tabular-nums text-fg-subtle">
              {Math.round(zoom * 100)}%
            </span>
            <button
              type="button"
              onClick={() => setZoom((z) => Math.min(2.5, z + 0.15))}
              className="p-1 text-fg-subtle hover:text-fg"
              title="Zoom in"
              aria-label="Zoom in diagram"
            >
              <ZoomIn className="h-3 w-3" />
            </button>
            <button
              type="button"
              onClick={() => setZoom(1)}
              className="border-l border-line pl-1.5 text-fg-subtle hover:text-fg p-1"
              title="Reset zoom"
            >
              <RotateCcw className="h-2.5 w-2.5" />
            </button>
          </div>

          {/* Toggle Code / Diagram */}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => setShowCode(!showCode)}
            className="h-7 px-2.5 text-xs gap-1 text-fg-subtle hover:text-fg"
          >
            <Code2 className="h-3 w-3" />
            <span>{showCode ? "Diagram" : "Code"}</span>
          </Button>

          {/* Download SVG */}
          {svg && (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={downloadSvg}
              title="Download SVG diagram"
              className="h-7 px-2 text-xs gap-1 text-fg-subtle hover:text-fg"
            >
              <Download className="h-3 w-3" />
              <span>SVG</span>
            </Button>
          )}

          {/* Copy Button */}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={copyCode}
            aria-label={copied ? "Code copied" : "Copy mermaid code"}
            className="h-7 px-2 text-xs gap-1 text-fg-subtle hover:text-fg"
          >
            {copied ? <Check className="h-3 w-3 text-ok" /> : <Copy className="h-3 w-3" />}
            <span>{copied ? "Copied" : "Copy"}</span>
          </Button>
        </div>
      </div>

      {/* Diagram Canvas or Source Code */}
      <div className="relative min-h-[160px] overflow-auto p-4" ref={containerRef}>
        {showCode ? (
          <pre className="overflow-x-auto rounded-lg bg-surface-2 p-3.5 font-mono text-xs leading-relaxed text-fg-muted">
            <code>{cleanCode}</code>
          </pre>
        ) : loading ? (
          <div className="flex h-36 flex-col items-center justify-center gap-2 text-fg-subtle">
            <div className="h-4 w-4 animate-spin rounded-full border-2 border-live border-t-transparent" />
            <span className="text-xs">Rendering diagram…</span>
          </div>
        ) : error ? (
          <div className="rounded-lg border border-err/20 bg-err-soft p-3.5">
            <p className="text-xs font-semibold text-err">Diagram syntax notice</p>
            <p className="mt-1 font-mono text-[11px] text-fg-subtle">{error}</p>
            <pre className="mt-2.5 overflow-x-auto rounded-md bg-surface-2 p-2.5 font-mono text-[11px] text-fg-muted">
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
  if (line.startsWith("sequencediagram")) return "Sequence diagram";
  if (line.startsWith("classdiagram")) return "Class diagram";
  if (line.startsWith("statediagram")) return "State diagram";
  if (line.startsWith("erdiagram")) return "Entity relationship";
  if (line.startsWith("gitgraph")) return "Git graph";
  if (line.startsWith("pie")) return "Pie chart";
  if (line.startsWith("mindmap")) return "Mindmap";
  if (line.startsWith("timeline")) return "Timeline";
  return "Mermaid diagram";
}
