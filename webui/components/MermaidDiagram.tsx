"use client";

import { memo, useEffect, useRef, useState } from "react";
import { Network, Code2, Download, ZoomIn, ZoomOut, RotateCcw, Maximize } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { useTheme } from "@/lib/useTheme";
import { renderMermaid } from "@/lib/mermaid-runtime";
import { reportRenderOutcome } from "@/lib/telemetry";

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

    const startedAt = performance.now();
    renderMermaid(cleanCode, theme)
      .then((renderedSvg) => {
        if (alive) {
          setSvg(renderedSvg);
          setError(null);
          setLoading(false);
          reportRenderOutcome("mermaid", "ok", performance.now() - startedAt);
        }
      })
      .catch((err: unknown) => {
        if (alive) {
          console.warn("[Mermaid] Render notice:", err);
          setError(err instanceof Error ? err.message : "Failed to parse Mermaid diagram syntax.");
          setLoading(false);
          reportRenderOutcome("mermaid", "parse", performance.now() - startedAt);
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
      expandContent={svg ? <MermaidPanZoomCanvas svg={svg} diagramType={diagramType} /> : undefined}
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

function MermaidPanZoomCanvas({ svg, diagramType }: { svg: string; diagramType: string }) {
  const viewportRef = useRef<HTMLDivElement>(null);
  const svgWrapRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const pointersRef = useRef<Map<number, { x: number; y: number }>>(new Map());
  const pinchBaseRef = useRef<{ dist: number; scale: number } | null>(null);
  const dragLastRef = useRef<{ x: number; y: number } | null>(null);

  const clampScale = (s: number) => Math.min(4, Math.max(0.35, s));

  const fitToWidth = () => {
    const vp = viewportRef.current;
    const svgEl = svgWrapRef.current?.querySelector("svg");
    if (!vp || !svgEl) return;
    const svgWidth = svgEl.viewBox?.baseVal?.width || svgEl.getBoundingClientRect().width || 1;
    const next = clampScale((vp.clientWidth - 48) / svgWidth);
    setScale(next);
    setPan({ x: 0, y: 0 });
  };

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    pointersRef.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointersRef.current.size === 1) {
      dragLastRef.current = { x: e.clientX, y: e.clientY };
      pinchBaseRef.current = null;
    } else if (pointersRef.current.size === 2) {
      const pts = [...pointersRef.current.values()];
      const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
      pinchBaseRef.current = { dist: Math.max(1, dist), scale };
      dragLastRef.current = null;
    }
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!pointersRef.current.has(e.pointerId)) return;
    pointersRef.current.set(e.pointerId, { x: e.clientX, y: e.clientY });

    if (pointersRef.current.size === 2 && pinchBaseRef.current) {
      const pts = [...pointersRef.current.values()];
      const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
      const ratio = dist / pinchBaseRef.current.dist;
      setScale(clampScale(pinchBaseRef.current.scale * ratio));
    } else if (pointersRef.current.size === 1 && dragLastRef.current) {
      const dx = e.clientX - dragLastRef.current.x;
      const dy = e.clientY - dragLastRef.current.y;
      dragLastRef.current = { x: e.clientX, y: e.clientY };
      setPan((p) => ({ x: p.x + dx, y: p.y + dy }));
    }
  };

  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    pointersRef.current.delete(e.pointerId);
    if (pointersRef.current.size < 2) pinchBaseRef.current = null;
    if (pointersRef.current.size === 1) {
      const pt = [...pointersRef.current.values()][0];
      dragLastRef.current = { x: pt.x, y: pt.y };
    } else {
      dragLastRef.current = null;
    }
  };

  const onWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || Math.abs(e.deltaY) > 0) {
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.1 : 0.9;
      setScale((s) => clampScale(s * factor));
    }
  };

  return (
    <div className="flex h-full flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-line bg-surface-2 px-3 py-1.5 text-xs">
        <span className="text-fg-subtle">Drag to pan · Scroll or pinch to zoom</span>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setScale((s) => clampScale(s - 0.2))}
            className="rounded p-1.5 text-fg-muted hover:bg-surface-3 hover:text-fg"
            aria-label="Zoom out expanded diagram"
          >
            <ZoomOut className="h-3.5 w-3.5" />
          </button>
          <span className="min-w-[3.2rem] text-center font-mono text-[11px] tabular-nums text-fg">
            {Math.round(scale * 100)}%
          </span>
          <button
            type="button"
            onClick={() => setScale((s) => clampScale(s + 0.2))}
            className="rounded p-1.5 text-fg-muted hover:bg-surface-3 hover:text-fg"
            aria-label="Zoom in expanded diagram"
          >
            <ZoomIn className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={fitToWidth}
            className="flex items-center gap-1 rounded px-2 py-1 text-[11px] text-fg-muted hover:bg-surface-3 hover:text-fg"
            title="Fit diagram to width"
          >
            <Maximize className="h-3 w-3" />
            <span>Fit</span>
          </button>
          <button
            type="button"
            onClick={() => {
              setScale(1);
              setPan({ x: 0, y: 0 });
            }}
            className="flex items-center gap-1 rounded px-2 py-1 text-[11px] text-fg-muted hover:bg-surface-3 hover:text-fg"
            title="Reset view"
          >
            <RotateCcw className="h-3 w-3" />
            <span>Reset</span>
          </button>
        </div>
      </div>

      <div
        ref={viewportRef}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onWheel={onWheel}
        className="relative flex-1 min-h-[300px] overflow-hidden rounded-xl border border-line bg-surface-2/40 touch-none cursor-grab active:cursor-grabbing flex items-center justify-center p-4"
      >
        <div
          ref={svgWrapRef}
          style={{
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${scale})`,
            transformOrigin: "center center",
          }}
          role="img"
          aria-label={`Expanded ${diagramType} diagram`}
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      </div>
    </div>
  );
}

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
