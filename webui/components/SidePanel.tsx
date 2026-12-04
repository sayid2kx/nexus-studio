"use client";

import { useEffect, useRef, useState } from "react";
import { useNexus } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { X, History, Layout, GitBranch, Folder, CheckSquare, BarChart2, ShieldCheck } from "lucide-react";
import SessionsView from "./SessionsView";
import { CodexModal } from "./CodexModal";
import GitDiffView from "./GitDiffView";
import FileExplorerView from "./FileExplorerView";
import TasksView from "./TasksView";
import StatsView from "./StatsView";
import SecurityStudioView from "./SecurityStudioView";

export default function SidePanel() {
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);
  const openSidePanel = useNexus((x) => x.openSidePanel);
  const sidePanelWidth = useNexus((x) => x.sidePanelWidth);
  const canvasWidthRatio = useNexus((x) => x.canvasWidthRatio);
  const setSidePanelWidth = useNexus((x) => x.setSidePanelWidth);
  const buildMode = useNexus((x) => isBuildMode(x.session?.mode ?? "code"));

  const [isResizing, setIsResizing] = useState(false);
  const resizeStartX = useRef(0);
  const resizeStartWidth = useRef(sidePanelWidth);

  useEffect(() => {
    if (sidePanelTab !== "canvas") return;
    const syncCanvasWidth = () => setSidePanelWidth(window.innerWidth * canvasWidthRatio);
    window.addEventListener("resize", syncCanvasWidth);
    return () => window.removeEventListener("resize", syncCanvasWidth);
  }, [sidePanelTab, canvasWidthRatio, setSidePanelWidth]);

  // Keyboard shortcut to close side panel (Esc or ⌘W)
  useEffect(() => {
    if (!sidePanelTab) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (useNexus.getState().codexFullscreen) {
          e.preventDefault();
          e.stopImmediatePropagation();
          useNexus.getState().setCodexFullscreen(false);
          return;
        }
        closeSidePanel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sidePanelTab, closeSidePanel]);

  // Resizing handler
  const handleMouseDown = (e: React.MouseEvent) => {
    e.preventDefault();
    setIsResizing(true);
    resizeStartX.current = e.clientX;
    resizeStartWidth.current = sidePanelWidth;

    const onMouseMove = (moveEvent: MouseEvent) => {
      const deltaX = resizeStartX.current - moveEvent.clientX;
      const nextWidth = resizeStartWidth.current + deltaX;
      setSidePanelWidth(nextWidth);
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

  return (
    <>
      {/* Mobile backdrop to dismiss side panel on outside click */}
      <div
        className="md:hidden fixed inset-0 z-30 bg-black/40 backdrop-blur-xs anim-fade"
        onClick={closeSidePanel}
        aria-hidden="true"
      />

      <aside
        style={{ "--side-panel-width": `${sidePanelWidth}px` } as React.CSSProperties}
        className={`fixed md:relative right-0 top-0 bottom-0 z-40 flex flex-col border-l border-line bg-surface-1 shadow-modal md:shadow-none transition-[width] duration-75 select-none w-full max-w-[100vw] sm:max-w-[480px] md:max-w-none ${
          sidePanelTab === "canvas"
            ? "md:w-[min(var(--side-panel-width),70vw)]"
            : "md:w-[var(--side-panel-width)]"
        } ${
          isResizing ? "pointer-events-none cursor-col-resize select-none" : ""
        }`}
        aria-label="Workspace side panel"
      >
      {/* Draggable Resizer Bar on left edge (desktop only) */}
      <div
        onMouseDown={handleMouseDown}
        className="hidden md:block absolute -left-1.5 top-0 bottom-0 w-3 cursor-col-resize z-50 group"
      >
        <div className="h-full w-0.5 mx-auto bg-transparent group-hover:bg-live transition-colors" />
      </div>

      {/* Side Panel Header: 40px height */}
      <div className="flex h-10 w-full shrink-0 items-center justify-between border-b border-line px-3 bg-surface-2/60">
        <div role="tablist" aria-label="Workspace panels" className="flex items-center gap-1 overflow-x-auto no-scrollbar">
          <TabButton
            active={sidePanelTab === "sessions"}
            icon={<History size={13} strokeWidth={1.5} />}
            label="Sessions"
            onClick={() => openSidePanel("sessions")}
          />
          {buildMode && (
            <TabButton
              active={sidePanelTab === "canvas"}
              icon={<Layout size={13} strokeWidth={1.5} />}
              label="Canvas"
              onClick={() => openSidePanel("canvas")}
            />
          )}
          <TabButton
            active={sidePanelTab === "git"}
            icon={<GitBranch size={13} strokeWidth={1.5} />}
            label="Git"
            onClick={() => openSidePanel("git")}
          />
          <TabButton
            active={sidePanelTab === "files"}
            icon={<Folder size={13} strokeWidth={1.5} />}
            label="Files"
            onClick={() => openSidePanel("files")}
          />
          <TabButton
            active={sidePanelTab === "tasks"}
            icon={<CheckSquare size={13} strokeWidth={1.5} />}
            label="Tasks"
            onClick={() => openSidePanel("tasks")}
          />
          <TabButton
            active={sidePanelTab === "security"}
            icon={<ShieldCheck size={13} strokeWidth={1.5} />}
            label="Security"
            onClick={() => openSidePanel("security")}
          />
          <TabButton
            active={sidePanelTab === "stats"}
            icon={<BarChart2 size={13} strokeWidth={1.5} />}
            label="Stats"
            onClick={() => openSidePanel("stats")}
          />
        </div>

        <button
          type="button"
          onClick={closeSidePanel}
          className="flex h-7 w-7 pointer-coarse:h-8 pointer-coarse:w-8 items-center justify-center rounded text-fg-muted hover:bg-surface-3 hover:text-fg transition"
          title="Close panel (Esc)"
          aria-label="Close side panel"
        >
          <X size={15} strokeWidth={1.5} />
        </button>
      </div>

      {/* Side Panel Content View */}
      <div className={`flex min-h-0 flex-1 flex-col bg-surface-1 ${sidePanelTab === "canvas" ? "overflow-hidden" : "overflow-y-auto"}`}>
        {sidePanelTab === "sessions" && <SessionsView />}
        {sidePanelTab === "canvas" && buildMode && <CodexModal />}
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

function TabButton({
  active,
  icon,
  label,
  onClick,
}: {
  active: boolean;
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={active}
      onClick={onClick}
      className={`flex items-center gap-1.5 shrink-0 h-6 pointer-coarse:h-7 px-2 pointer-coarse:px-2.5 rounded text-xs transition ${
        active
          ? "bg-surface-1 text-fg font-medium shadow-sm border border-line"
          : "text-fg-muted hover:text-fg hover:bg-surface-3"
      }`}
    >
      <span className={active ? "text-live" : "text-fg-subtle"}>{icon}</span>
      <span>{label}</span>
    </button>
  );
}
