"use client";

// Panel overlay — Sessions / Files / Git / Tasks / Security / Stats.
// There is no sidebar in this product: these views open as a centred modal
// sheet (bottom sheet on small screens) over the transcript, opened from
// the header buttons, ⌘K palette, keyboard shortcuts, or slash commands.
// The store API (`openSidePanel` / `sidePanelTab`) is unchanged.

import { useEffect, useId, useRef } from "react";
import { useNexus, type LeftPanelTab } from "@/lib/store";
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
    widthClass: string;
  }
> = {
  sessions: { title: "Sessions", icon: History, selfScrolling: true, widthClass: "sm:max-w-md" },
  files: { title: "Files", icon: Folder, selfScrolling: true, widthClass: "sm:max-w-md" },
  git: { title: "Git Review", icon: GitBranch, selfScrolling: true, widthClass: "sm:max-w-2xl" },
  tasks: { title: "Tasks & Goal", icon: CheckSquare, widthClass: "sm:max-w-lg" },
  security: { title: "Security & PQC", icon: ShieldCheck, selfScrolling: true, widthClass: "sm:max-w-3xl" },
  stats: { title: "Session Stats", icon: BarChart2, widthClass: "sm:max-w-lg" },
};

export default function SidePanel() {
  const titleId = useId();
  const panelRef = useRef<HTMLElement>(null);
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);

  // Move focus into the sheet on open/tab-switch; Esc is handled globally.
  useEffect(() => {
    if (sidePanelTab) panelRef.current?.focus({ preventScroll: true });
  }, [sidePanelTab]);

  if (!sidePanelTab) return null;

  const meta = PANEL_META[sidePanelTab];
  const HeaderIcon = meta.icon;

  return (
    <div
      className="fixed inset-0 z-[55] flex items-end justify-center bg-canvas/60 backdrop-blur-sm anim-fade sm:items-center sm:p-6"
      onClick={closeSidePanel}
    >
      <aside
        ref={panelRef}
        tabIndex={-1}
        key={sidePanelTab}
        data-side-panel={sidePanelTab}
        data-panel-mode="overlay"
        role="dialog"
        aria-modal="true"
        aria-label={meta.title}
        aria-labelledby={titleId}
        onClick={(e) => e.stopPropagation()}
        className={`flex h-[92dvh] w-full flex-col overflow-hidden rounded-t-2xl border border-line bg-surface-1 shadow-modal outline-none anim-sheet sm:h-[min(85dvh,760px)] sm:rounded-2xl ${meta.widthClass}`}
      >
        {/* Panel header: icon, title, close */}
        <div className="flex h-11 w-full shrink-0 items-center justify-between gap-2 border-b border-line px-3.5 bg-surface-2/60">
          <div className="flex min-w-0 items-center gap-2">
            <HeaderIcon size={15} strokeWidth={1.6} className="shrink-0 text-live" />
            <h2 id={titleId} className="truncate text-sm font-semibold tracking-tight text-fg">
              {meta.title}
            </h2>
          </div>

          <button
            type="button"
            onClick={closeSidePanel}
            className="flex h-7 w-7 pointer-coarse:h-8 pointer-coarse:w-8 shrink-0 items-center justify-center rounded-md text-fg-muted hover:bg-surface-3 hover:text-fg transition"
            title="Close panel (Esc)"
            aria-label="Close panel"
          >
            <X size={15} strokeWidth={1.6} />
          </button>
        </div>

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
    </div>
  );
}
