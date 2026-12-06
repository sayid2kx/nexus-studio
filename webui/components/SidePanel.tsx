"use client";

import { useEffect, useId, useRef, useState } from "react";
import { useNexus, type LeftPanelTab } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { X, History, GitBranch, Folder, CheckSquare, BarChart2, ShieldCheck } from "lucide-react";
import SessionsView from "./SessionsView";
import GitDiffView from "./GitDiffView";
import FileExplorerView from "./FileExplorerView";
import TasksView from "./TasksView";
import StatsView from "./StatsView";
import SecurityStudioView from "./SecurityStudioView";

const PANEL_META: Record<
  LeftPanelTab,
  {
    title: string;
    icon: React.ComponentType<{ size?: number; strokeWidth?: number; className?: string }>;
    selfScrolling?: boolean;
  }
> = {
  sessions: { title: "Sessions", icon: History, selfScrolling: true },
  files: { title: "Files", icon: Folder, selfScrolling: true },
  git: { title: "Git Review", icon: GitBranch, selfScrolling: true },
  tasks: { title: "Tasks & Goal", icon: CheckSquare },
  security: { title: "Security & PQC", icon: ShieldCheck, selfScrolling: true },
  stats: { title: "Session Stats", icon: BarChart2 },
};

export default function SidePanel() {
  const titleId = useId();
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);
  const sidePanelWidth = useNexus((x) => x.sidePanelWidth);
  const setSidePanelWidth = useNexus((x) => x.setSidePanelWidth);
  const railPinned = useNexus((x) => x.railPinned);
  const codexOpen = useNexus((x) => x.codexOpen);
  const buildMode = useNexus((x) => isBuildMode(x.session?.mode ?? "code"));

  const isCanvasMode = codexOpen && buildMode;

  const [isWideViewport, setIsWideViewport] = useState(true);
  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(min-width: 1280px)");
    const sync = () => setIsWideViewport(mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  }, []);

  const isOverlay = isCanvasMode || !isWideViewport;

  const [isResizing, setIsResizing] = useState(false);
  const resizeStartX = useRef(0);
  const resizeStartWidth = useRef(sidePanelWidth);

  const handleMouseDown = (e: React.MouseEvent) => {
    e.preventDefault();
    setIsResizing(true);
    resizeStartX.current = e.clientX;
    resizeStartWidth.current = sidePanelWidth;

    const onMouseMove = (moveEvent: MouseEvent) => {
      const deltaX = moveEvent.clientX - resizeStartX.current;
      setSidePanelWidth(resizeStartWidth.current + deltaX);
    };

    const onMouseUp = () => {
      setIsResizing(false);
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };

    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
  };

  if (!sidePanelTab) return null;

  const meta = PANEL_META[sidePanelTab];
  const HeaderIcon = meta.icon;
  const railOffsetVar = railPinned
    ? "[--rail-offset:0px] md:[--rail-offset:232px]"
    : "[--rail-offset:0px] md:[--rail-offset:56px]";

  return (
    <>
      {/* Light scrim when overlaying Main (Medium/Narrow viewports, or Canvas temporary overlay) */}
      <div
        data-testid="sidepanel-scrim"
        className={`fixed inset-y-0 right-0 z-[35] bg-canvas/45 backdrop-blur-[1px] anim-fade left-[var(--rail-offset)] ${railOffsetVar} ${
          isCanvasMode ? "" : "xl:hidden"
        }`}
        onClick={closeSidePanel}
        aria-hidden="true"
      />

      <aside
        data-side-panel={sidePanelTab}
        data-panel-mode={isCanvasMode ? "canvas-overlay" : isOverlay ? "overlay" : "docked"}
        role={isOverlay ? "dialog" : undefined}
        aria-modal={isOverlay ? true : undefined}
        aria-labelledby={titleId}
        style={{ "--side-panel-width": `${sidePanelWidth}px` } as React.CSSProperties}
        className={`fixed inset-y-0 left-[var(--rail-offset)] z-40 flex h-dvh flex-col border-r border-line bg-surface-1 shadow-modal anim-panel-left select-none w-full xs:max-w-[380px] md:max-w-none md:w-[clamp(240px,var(--side-panel-width),min(max(360px,40dvw),calc(100dvw-var(--rail-offset))))] ${railOffsetVar} ${
          isCanvasMode
            ? "xl:w-[clamp(240px,var(--side-panel-width),40dvw)]"
            : "xl:relative xl:left-auto xl:inset-y-auto xl:z-20 xl:h-full xl:shrink-0 xl:shadow-none xl:w-[clamp(240px,var(--side-panel-width),40dvw)]"
        } ${isResizing ? "pointer-events-none cursor-col-resize" : ""}`}
      >
        {/* Right-edge draggable resizer handle (md+) */}
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize side panel"
          tabIndex={0}
          onMouseDown={handleMouseDown}
          onKeyDown={(e) => {
            if (e.key === "ArrowRight") {
              e.preventDefault();
              setSidePanelWidth(sidePanelWidth + 16);
            } else if (e.key === "ArrowLeft") {
              e.preventDefault();
              setSidePanelWidth(sidePanelWidth - 16);
            }
          }}
          className="hidden md:block absolute -right-1.5 top-0 bottom-0 w-3 cursor-col-resize z-50 group focus-visible:outline-none"
        >
          <div className="h-full w-0.5 mx-auto bg-transparent group-hover:bg-live group-focus-visible:bg-live transition-colors" />
        </div>

        {/* Panel Header: Title + optional overlay badge + Close button (no tab strip) */}
        <div className="flex h-11 w-full shrink-0 items-center justify-between gap-2 border-b border-line px-3.5 bg-surface-2/60">
          <div className="flex min-w-0 items-center gap-2">
            <HeaderIcon size={15} strokeWidth={1.6} className="shrink-0 text-live" />
            <h2 id={titleId} className="truncate text-sm font-semibold tracking-tight text-fg">
              {meta.title}
            </h2>
            {isCanvasMode && (
              <span className="shrink-0 rounded-full border border-line bg-surface-2 px-1.5 py-0.5 text-[10px] font-medium text-fg-subtle">
                Overlay
              </span>
            )}
          </div>

          <button
            type="button"
            onClick={closeSidePanel}
            className="flex h-7 w-7 pointer-coarse:h-8 pointer-coarse:w-8 shrink-0 items-center justify-center rounded-md text-fg-muted hover:bg-surface-3 hover:text-fg transition"
            title="Close panel (Esc)"
            aria-label="Close side panel"
          >
            <X size={15} strokeWidth={1.6} />
          </button>
        </div>

        {/* Panel Body */}
        <div
          className={`flex min-h-0 flex-1 flex-col overscroll-contain bg-surface-1 ${
            meta.selfScrolling ? "overflow-hidden" : "overflow-y-auto"
          }`}
        >
          {sidePanelTab === "sessions" && <SessionsView />}
          {sidePanelTab === "git" && <GitDiffView />}
          {sidePanelTab === "files" && <FileExplorerView />}
          {sidePanelTab === "tasks" && <TasksView />}
          {sidePanelTab === "security" && <SecurityStudioView />}
          {sidePanelTab === "stats" && <StatsView />}
        </div>
      </aside>
    </>
  );
}
