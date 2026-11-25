"use client";

import { memo, useEffect, useRef, useState } from "react";
import { Network, Code2, Download, ZoomIn, ZoomOut, RotateCcw } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { useTheme } from "@/lib/useTheme";
import { renderMermaid } from "@/lib/mermaid-runtime";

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
  const [zoom, setZoom] = useState<number>(1);
  const containerRef = useRef<HTMLDivElement>(null);

  const theme = useTheme();
  const cleanCode = code.trim();
  const diagramType = detectDiagramType(cleanCode);

  useEffect(() => {
    let alive = true;
    queueMicrotask(() => {
      if (alive) {
        setLoading(true);
        setError(null);
      }
    });

    renderMermaid(cleanCode, theme)
      .then((renderedSvg) => {
        if (alive) {
          setSvg(renderedSvg);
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
  }, [cleanCode, theme]);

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

  const shellState = error ? "error" : loading && !svg ? "streaming" : "ready";

  const actions = [
    {
      id: "toggle-code",
      label: showCode ? "Show diagram" : "View Mermaid DSL",
      icon: <Code2 className="h-3.5 w-3.5" />,
      run: () => setShowCode((v) => !v),
    },
    ...(svg
      ? [
          {
            id: "download-svg",
            label: "Download SVG",
            icon: <Download className="h-3.5 w-3.5" />,
            run: downloadSvg,
          },
        ]
      : []),
  ];

  return (
    <BlockShell
      kind="mermaid"
      title={title || diagramType}
      icon={<Network className="h-3.5 w-3.5 text-live" />}
      state={shellState}
      error={error ?? undefined}
      source={cleanCode}
      actions={actions}
      headerExtra={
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
            aria-label="Reset diagram zoom"
          >
            <RotateCcw className="h-2.5 w-2.5" />
          </button>
        </div>
      }
    >
      <div className="relative min-h-[160px] overflow-auto p-4" ref={containerRef}>
        {showCode ? (
          <pre className="overflow-x-auto rounded-lg bg-surface-2 p-3.5 font-mono text-xs leading-relaxed text-fg-muted">
            <code>{cleanCode}</code>
          </pre>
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
    </BlockShell>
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
