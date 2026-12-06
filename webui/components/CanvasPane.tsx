"use client";

import { useRef, useState } from "react";
import { useNexus } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { CodexModal } from "./CodexModal";

export default function CanvasPane() {
  const codexOpen = useNexus((x) => x.codexOpen);
  const codexFullscreen = useNexus((x) => x.codexFullscreen);
  const canvasWidthRatio = useNexus((x) => x.canvasWidthRatio);
  const setCanvasWidthRatio = useNexus((x) => x.setCanvasWidthRatio);
  const setCodexOpen = useNexus((x) => x.setCodexOpen);
  const buildMode = useNexus((x) => isBuildMode(x.session?.mode ?? "code"));

  const [isResizing, setIsResizing] = useState(false);
  const resizeStartX = useRef(0);
  const resizeStartWidth = useRef(0);

  if (!codexOpen || !buildMode) return null;

  const widthPct = `${Math.round(Math.min(0.7, Math.max(0.5, canvasWidthRatio)) * 100)}vw`;

  const handleMouseDown = (e: React.MouseEvent) => {
    e.preventDefault();
    setIsResizing(true);
    resizeStartX.current = e.clientX;
    resizeStartWidth.current = window.innerWidth * canvasWidthRatio;

    const onMouseMove = (moveEvent: MouseEvent) => {
      const deltaX = resizeStartX.current - moveEvent.clientX;
      const nextWidth = resizeStartWidth.current + deltaX;
      const ratio = Math.min(0.7, Math.max(0.5, nextWidth / window.innerWidth));
      setCanvasWidthRatio(ratio);
    };

    const onMouseUp = () => {
      setIsResizing(false);
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };

    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
  };

  return (
    <>
      {/* Mobile backdrop below md */}
      {!codexFullscreen && (
        <div
          className="md:hidden fixed inset-0 z-30 bg-canvas/50 backdrop-blur-[1px] anim-fade"
          onClick={() => setCodexOpen(false)}
          aria-hidden="true"
        />
      )}

      <aside
        style={{ "--canvas-width": widthPct } as React.CSSProperties}
        className={`fixed md:relative right-0 top-0 bottom-0 z-40 md:z-20 flex shrink-0 flex-col border-l border-line bg-surface-1 shadow-modal md:shadow-none anim-panel-right w-full max-w-[100dvw] md:max-w-none md:w-[clamp(50vw,var(--canvas-width),70vw)] ${
          isResizing ? "pointer-events-none cursor-col-resize select-none" : ""
        }`}
        aria-label="Build canvas panel"
      >
        {/* Left-edge drag resizer (desktop/tablet md+) */}
        {!codexFullscreen && (
          <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize canvas panel"
            tabIndex={0}
            onMouseDown={handleMouseDown}
            onKeyDown={(e) => {
              if (e.key === "ArrowLeft") {
                e.preventDefault();
                setCanvasWidthRatio(Math.min(0.7, canvasWidthRatio + 0.05));
              } else if (e.key === "ArrowRight") {
                e.preventDefault();
                setCanvasWidthRatio(Math.max(0.5, canvasWidthRatio - 0.05));
              }
            }}
            className="hidden md:block absolute -left-1.5 top-0 bottom-0 w-3 cursor-col-resize z-30 group focus-visible:outline-none"
          >
            <div className="h-full w-0.5 mx-auto bg-transparent group-hover:bg-live group-focus-visible:bg-live transition-colors" />
          </div>
        )}

        <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-surface-1">
          <CodexModal />
        </div>
      </aside>
    </>
  );
}
