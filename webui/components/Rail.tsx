"use client";

import { useNexus, pushToast, type LeftPanelTab } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { useTheme } from "@/lib/useTheme";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  Plus,
  History,
  Folder,
  GitBranch,
  CheckSquare,
  ShieldCheck,
  BarChart2,
  Cpu,
  Sun,
  Moon,
  Keyboard,
  PanelLeftClose,
  PanelLeftOpen,
} from "lucide-react";

export function fmtTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${Math.round(n / 1_000)}k`;
  return `${n}`;
}

export default function Rail() {
  const s = useNexus((x) => x.session);
  const busy = s?.busy ?? false;
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const openSidePanel = useNexus((x) => x.openSidePanel);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);
  const railPinned = useNexus((x) => x.railPinned);
  const setRailPinned = useNexus((x) => x.setRailPinned);
  const setShortcutsModalOpen = useNexus((x) => x.setShortcutsModalOpen);
  const computeModalOpen = useNexus((x) => x.computeModalOpen);
  const setComputeModalOpen = useNexus((x) => x.setComputeModalOpen);
  const codexOpen = useNexus((x) => x.codexOpen);
  const buildMode = useNexus((x) => isBuildMode(x.session?.mode ?? "code"));
  const isCanvasMode = codexOpen && buildMode;

  const isExpanded = railPinned;

  const handleToggleExpand = () => {
    setRailPinned(!railPinned);
  };

  const theme = useTheme();

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    if (typeof document !== "undefined") {
      document.documentElement.dataset.theme = next;
      document.documentElement.style.colorScheme = next;
      try {
        localStorage.setItem("nexus-theme", next);
      } catch {}
    }
  };

  const handleNewSession = () => {
    void api
      .newSession()
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const toggleTab = (tab: LeftPanelTab) => {
    if (sidePanelTab === tab) {
      closeSidePanel();
    } else {
      openSidePanel(tab);
    }
  };

  const panelTip = (label: string, shortcut: string) =>
    isCanvasMode
      ? `${label} (${shortcut}) — Opens as overlay (exit Canvas to dock)`
      : `${label} (${shortcut})`;

  return (
    <>
      {/* Desktop Rail: 56px wide, expands to 232px when toggled */}
      <aside
        className={`hidden md:flex shrink-0 flex-col justify-between z-40 h-full border-r border-line bg-surface-1 transition-[width] duration-200 select-none ${
          isExpanded ? "w-[232px] shadow-float" : "w-14"
        }`}
        aria-label="Sidebar navigation"
      >
        {/* Top: Brand & Primary Navigation */}
        <div className="flex flex-1 min-h-0 flex-col gap-1 p-2 overflow-y-auto no-scrollbar">
          {/* Brand Logo */}
          <div className="flex h-10 items-center px-2.5 mb-2 gap-3 text-fg overflow-hidden">
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-surface-2 border border-line text-live">
              <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
                <path d="M8 1.5 14.5 5.2v5.6L8 14.5 1.5 10.8V5.2L8 1.5Z" strokeLinejoin="round" />
                <circle cx="8" cy="8" r="1.8" fill="currentColor" />
              </svg>
            </div>
            {isExpanded && (
              <div className="flex flex-col min-w-0">
                <span className="font-semibold text-xs tracking-tight truncate">Nexus Studio</span>
                <span className="text-2xs text-fg-subtle truncate">workspace</span>
              </div>
            )}
          </div>

          {/* New Chat Button */}
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                disabled={busy}
                onClick={handleNewSession}
                aria-label="New session"
                className={`group relative flex h-9 items-center rounded-md px-2.5 transition active:scale-[0.98] ${
                  busy
                    ? "opacity-50 cursor-not-allowed bg-surface-2 text-fg-subtle"
                    : "bg-surface-2 hover:bg-surface-3 text-fg border border-line"
                }`}
              >
                <Plus size={18} strokeWidth={1.5} className="shrink-0 text-live" />
                {isExpanded && (
                  <span className="ml-3 text-xs font-medium truncate flex-1 text-left">
                    New session
                  </span>
                )}
                {isExpanded && <kbd className="kbd h-4 min-w-4 px-1 text-[9.5px]">⌘N</kbd>}
              </button>
            </TooltipTrigger>
            {!isExpanded && <TooltipContent side="right">New session (⌘N)</TooltipContent>}
          </Tooltip>

          {/* Divider */}
          <div className="my-1.5 h-px w-full bg-line" />

          {/* Rail Items */}
          <RailItem
            icon={<History size={18} strokeWidth={1.5} />}
            label="Sessions"
            shortcut="⌘L"
            tooltip={panelTip("Sessions", "⌘L")}
            active={sidePanelTab === "sessions"}
            canvasOverlayMode={isCanvasMode}
            expanded={isExpanded}
            onClick={() => toggleTab("sessions")}
          />
          <RailItem
            icon={<Folder size={18} strokeWidth={1.5} />}
            label="Files"
            shortcut="⌘O"
            tooltip={panelTip("Files", "⌘O")}
            active={sidePanelTab === "files"}
            canvasOverlayMode={isCanvasMode}
            expanded={isExpanded}
            onClick={() => toggleTab("files")}
          />
          <RailItem
            icon={<GitBranch size={18} strokeWidth={1.5} />}
            label="Git Review"
            shortcut="⌘G"
            tooltip={panelTip("Git Review", "⌘G")}
            active={sidePanelTab === "git"}
            canvasOverlayMode={isCanvasMode}
            expanded={isExpanded}
            onClick={() => toggleTab("git")}
          />
          <RailItem
            icon={<CheckSquare size={18} strokeWidth={1.5} />}
            label="Tasks & Goal"
            shortcut="⌘W"
            tooltip={panelTip("Tasks & Goal", "⌘W")}
            active={sidePanelTab === "tasks"}
            canvasOverlayMode={isCanvasMode}
            expanded={isExpanded}
            onClick={() => toggleTab("tasks")}
          />
          <RailItem
            icon={<ShieldCheck size={18} strokeWidth={1.5} />}
            label="Security & PQC"
            shortcut="⌥S"
            tooltip={panelTip("Security & PQC", "⌥S")}
            active={sidePanelTab === "security"}
            canvasOverlayMode={isCanvasMode}
            expanded={isExpanded}
            onClick={() => toggleTab("security")}
          />
          <RailItem
            icon={<BarChart2 size={18} strokeWidth={1.5} />}
            label="Session Stats"
            shortcut="⌘S"
            tooltip={panelTip("Session Stats", "⌘S")}
            active={sidePanelTab === "stats"}
            canvasOverlayMode={isCanvasMode}
            expanded={isExpanded}
            onClick={() => toggleTab("stats")}
          />
          <RailItem
            icon={<Cpu size={18} strokeWidth={1.5} />}
            label="Workbench"
            tooltip="Compute Workbench"
            active={computeModalOpen}
            expanded={isExpanded}
            onClick={() => setComputeModalOpen(true)}
          />
        </div>

        {/* Bottom: Utilities */}
        <div className="flex flex-col gap-1 p-2 pb-2.5 border-t border-line">
          {/* Expand / Collapse Sidebar Toggle */}
          <RailItem
            icon={isExpanded ? <PanelLeftClose size={18} strokeWidth={1.5} /> : <PanelLeftOpen size={18} strokeWidth={1.5} />}
            label={isExpanded ? "Collapse sidebar" : "Expand sidebar"}
            shortcut="⌘B"
            tooltip={isExpanded ? "Collapse sidebar (⌘B)" : "Expand sidebar (⌘B)"}
            ariaLabel={isExpanded ? "Collapse sidebar" : "Expand sidebar"}
            expanded={isExpanded}
            onClick={handleToggleExpand}
          />

          {/* Theme Toggle */}
          <RailItem
            icon={theme === "dark" ? <Sun size={18} strokeWidth={1.5} /> : <Moon size={18} strokeWidth={1.5} />}
            label={theme === "dark" ? "Light theme" : "Dark theme"}
            tooltip="Toggle light and dark appearance"
            ariaLabel="Toggle light and dark appearance"
            expanded={isExpanded}
            onClick={toggleTheme}
          />

          {/* Shortcuts */}
          <RailItem
            icon={<Keyboard size={18} strokeWidth={1.5} />}
            label="Shortcuts"
            shortcut="?"
            tooltip="Keyboard shortcuts (?)"
            expanded={isExpanded}
            onClick={() => setShortcutsModalOpen(true)}
          />

          {/* User / Workspace Avatar */}
          <div
            className={`flex items-center gap-2.5 rounded-md transition cursor-default ${
              isExpanded ? "px-1.5 py-1 hover:bg-surface-2/50" : "justify-center py-1"
            }`}
            title="Nexus Workspace"
          >
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-surface-2 border border-line text-xs font-semibold text-fg">
              N
            </div>
            {isExpanded && (
              <div className="flex flex-col min-w-0">
                <span className="text-xs font-medium text-fg truncate">Nexus Workspace</span>
                <span className="text-2xs text-fg-subtle truncate">Local Agent</span>
              </div>
            )}
          </div>
        </div>
      </aside>

      {/* Mobile Bottom Bar: below 768px */}
      <nav
        className="md:hidden fixed bottom-0 left-0 right-0 z-30 flex h-[calc(3.5rem+env(safe-area-inset-bottom,0px))] pb-[env(safe-area-inset-bottom,0px)] items-center justify-around border-t border-line bg-surface-1 px-1 select-none"
        aria-label="Mobile navigation"
      >
        <button
          type="button"
          onClick={handleNewSession}
          className="flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg text-fg hover:bg-surface-2 transition"
          aria-label="New session"
        >
          <Plus size={19} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("sessions")}
          aria-pressed={sidePanelTab === "sessions"}
          className={`flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg transition ${
            sidePanelTab === "sessions" ? "bg-live-soft text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Sessions"
        >
          <History size={19} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("files")}
          aria-pressed={sidePanelTab === "files"}
          className={`flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg transition ${
            sidePanelTab === "files" ? "bg-live-soft text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Files"
        >
          <Folder size={19} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("git")}
          aria-pressed={sidePanelTab === "git"}
          className={`flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg transition ${
            sidePanelTab === "git" ? "bg-live-soft text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Git review"
        >
          <GitBranch size={19} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("tasks")}
          aria-pressed={sidePanelTab === "tasks"}
          className={`flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg transition ${
            sidePanelTab === "tasks" ? "bg-live-soft text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Tasks and goal"
        >
          <CheckSquare size={19} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("security")}
          aria-pressed={sidePanelTab === "security"}
          className={`flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg transition ${
            sidePanelTab === "security" ? "bg-live-soft text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Security & PQC studio"
        >
          <ShieldCheck size={19} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={toggleTheme}
          className="flex h-11 flex-1 max-w-12 items-center justify-center rounded-lg text-fg-muted hover:text-fg transition"
          aria-label="Toggle light and dark appearance"
          title="Toggle light and dark appearance"
        >
          {theme === "dark" ? <Sun size={19} strokeWidth={1.5} /> : <Moon size={19} strokeWidth={1.5} />}
        </button>
      </nav>
    </>
  );
}

function RailItem({
  icon,
  label,
  shortcut,
  tooltip,
  ariaLabel,
  active = false,
  canvasOverlayMode = false,
  danger = false,
  expanded = false,
  onClick,
}: {
  icon: React.ReactNode;
  label: string;
  shortcut?: string;
  tooltip?: string;
  ariaLabel?: string;
  active?: boolean;
  canvasOverlayMode?: boolean;
  danger?: boolean;
  expanded?: boolean;
  onClick: () => void;
}) {
  const showTooltip = Boolean(tooltip && (!expanded || canvasOverlayMode));

  const button = (
    <button
      type="button"
      onClick={onClick}
      aria-label={ariaLabel || label}
      aria-pressed={active}
      aria-expanded={active}
      data-canvas-overlay={canvasOverlayMode ? "true" : undefined}
      className={`relative flex h-9 w-full items-center rounded-md px-2.5 transition-colors duration-150 ${
        active
          ? "bg-surface-2 text-fg font-medium"
          : danger
            ? "text-err hover:bg-err-soft"
            : canvasOverlayMode
              ? "text-fg-subtle hover:bg-surface-2 hover:text-fg"
              : "text-fg-muted hover:bg-surface-2 hover:text-fg"
      }`}
    >
      {/* 2px tide marker on active item */}
      {active && (
        <span className="absolute left-0 top-1.5 bottom-1.5 w-0.5 rounded-full bg-live" />
      )}

      <span className={`shrink-0 ${active ? "text-live" : ""}`}>{icon}</span>

      {expanded && (
        <span className="ml-3 truncate text-xs flex-1 text-left">{label}</span>
      )}

      {expanded && shortcut && (
        <kbd className="kbd h-4 min-w-4 px-1 text-[9.5px] opacity-70">{shortcut}</kbd>
      )}
    </button>
  );

  if (!showTooltip) return button;

  return (
    <Tooltip>
      <TooltipTrigger asChild>{button}</TooltipTrigger>
      <TooltipContent side="right">{tooltip}</TooltipContent>
    </Tooltip>
  );
}
