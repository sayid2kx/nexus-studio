"use client";

import { useState } from "react";
import { useNexus, pushToast, type LeftPanelTab } from "@/lib/store";
import { useTheme } from "@/lib/useTheme";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import {
  BarChart2,
  CheckSquare,
  Command,
  Cpu,
  Folder,
  GitBranch,
  History,
  Keyboard,
  Moon,
  Plus,
  ShieldCheck,
  Sun,
} from "lucide-react";

export default function WorkspaceHeader() {
  const s = useNexus((x) => x.session);
  const busy = Boolean(s?.busy || s?.planRunning || s?.goal?.status === "running");
  const stopping = useNexus((x) => x.stopping);
  const permission = useNexus((x) => x.permission);
  const question = useNexus((x) => x.question);
  const setPaletteOpen = useNexus((x) => x.setPaletteOpen);
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const openSidePanel = useNexus((x) => x.openSidePanel);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);
  const setComputeModalOpen = useNexus((x) => x.setComputeModalOpen);
  const setShortcutsModalOpen = useNexus((x) => x.setShortcutsModalOpen);
  const theme = useTheme();

  const togglePanel = (tab: LeftPanelTab) => {
    if (sidePanelTab === tab) closeSidePanel();
    else openSidePanel(tab);
  };

  const handleNewSession = () => {
    void api
      .newSession()
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    document.documentElement.style.colorScheme = next;
    try {
      localStorage.setItem("nexus-theme", next);
    } catch {}
  };

  // Active session title
  const currentSessionId = s?.sessionId;
  const activeSession = s?.sessions?.find((it) => it.id === currentSessionId);
  const title = activeSession?.title || (s ? "Active workspace" : "Nexus Studio");

  const [isEditingTitle, setIsEditingTitle] = useState(false);
  const [editTitleValue, setEditTitleValue] = useState("");

  const handleStartRename = () => {
    if (!currentSessionId) return;
    setEditTitleValue(title);
    setIsEditingTitle(true);
  };

  const handleSaveRename = () => {
    if (!currentSessionId || !editTitleValue.trim()) {
      setIsEditingTitle(false);
      return;
    }
    const nextTitle = editTitleValue.trim();
    setIsEditingTitle(false);
    void api
      .renameSession(currentSessionId, nextTitle)
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const isWaitingDecision = Boolean(permission || question);

  return (
    <header className="relative z-20 flex h-11 w-full shrink-0 flex-col bg-surface-1 border-b border-line select-none">
      <div className="flex h-11 items-center justify-between px-3 sm:px-6 gap-2">
        {/* Left: Brand mark + session title */}
        <div className="flex min-w-0 max-w-[220px] sm:max-w-sm items-center gap-2">
          <span
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md border border-line bg-surface-2 text-live"
            aria-hidden="true"
          >
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6">
              <path d="M8 1.5 14.5 5.2v5.6L8 14.5 1.5 10.8V5.2L8 1.5Z" strokeLinejoin="round" />
              <circle cx="8" cy="8" r="1.8" fill="currentColor" />
            </svg>
          </span>
          {isEditingTitle ? (
            <input
              type="text"
              autoFocus
              value={editTitleValue}
              onChange={(e) => setEditTitleValue(e.target.value)}
              onBlur={handleSaveRename}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleSaveRename();
                if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  setIsEditingTitle(false);
                }
              }}
              className="h-6 w-full rounded border border-field-edge bg-surface-2 px-2 text-xs text-fg outline-none focus:border-live"
            />
          ) : (
            <button
              type="button"
              onClick={handleStartRename}
              className="flex min-h-7 pointer-coarse:min-h-8 items-center gap-1.5 rounded px-1 -mx-1 text-left text-sm font-medium text-fg hover:text-fg-muted transition truncate"
              title="Click to rename session"
            >
              <span className="truncate">{title}</span>
            </button>
          )}
        </div>

        {/* Right: Run state & Palette hint (⌘K) */}
        <div className="flex items-center gap-2 sm:gap-3 shrink-0">
          {/* Run state indicator; the composer owns the single Stop control. */}
          {busy ? (
            <div role="status" aria-live="polite" className="flex items-center gap-1.5 text-xs text-fg-subtle">
              <span className={`h-1.5 w-1.5 rounded-full ${stopping ? "bg-err" : "bg-live animate-pulse"}`} />
              <span className="hidden sm:inline">{stopping ? "Stopping…" : "Working"}</span>
            </div>
          ) : isWaitingDecision ? (
            <div className="flex items-center gap-1.5 text-xs text-attn font-medium">
              <span className="h-2 w-2 rounded-full border-2 border-attn bg-surface-1" />
              <span className="hidden sm:inline">Waiting for decision</span>
            </div>
          ) : (
            <div className="flex items-center gap-1.5 text-xs text-fg-subtle">
              <span className="h-1.5 w-1.5 rounded-full bg-line-strong" />
              <span className="hidden sm:inline">Idle</span>
            </div>
          )}

          {/* Primary navigation — formerly the left rail/sidebar. Panels open
              as centred overlays; on small screens the overflow lives in ⌘K
              and the `/` slash menu. */}
          <button
            type="button"
            onClick={handleNewSession}
            disabled={busy}
            className="flex h-8 w-8 pointer-coarse:h-9 pointer-coarse:w-9 shrink-0 items-center justify-center rounded-md border border-line bg-surface-2 text-fg transition hover:bg-surface-3 active:scale-[0.97] disabled:opacity-50 disabled:cursor-not-allowed"
            title="New session (⌘N)"
            aria-label="New session"
          >
            <Plus size={16} strokeWidth={1.8} className="text-live" />
          </button>

          <span className="hidden h-5 w-px bg-line lg:block" aria-hidden="true" />

          <NavBtn
            label="Sessions"
            shortcut="⌘L"
            active={sidePanelTab === "sessions"}
            onClick={() => togglePanel("sessions")}
            icon={<History size={16} strokeWidth={1.5} />}
          />
          <NavBtn
            label="Files"
            shortcut="⌘O"
            active={sidePanelTab === "files"}
            className="hidden sm:inline-flex"
            onClick={() => togglePanel("files")}
            icon={<Folder size={16} strokeWidth={1.5} />}
          />
          <NavBtn
            label="Git review"
            shortcut="⌘G"
            active={sidePanelTab === "git"}
            className="hidden lg:inline-flex"
            onClick={() => togglePanel("git")}
            icon={<GitBranch size={16} strokeWidth={1.5} />}
          />
          <NavBtn
            label="Tasks and goal"
            shortcut="⌘W"
            active={sidePanelTab === "tasks"}
            className="hidden lg:inline-flex"
            onClick={() => togglePanel("tasks")}
            icon={<CheckSquare size={16} strokeWidth={1.5} />}
          />
          <NavBtn
            label="Security and PQC studio"
            shortcut="⌥S"
            active={sidePanelTab === "security"}
            className="hidden md:inline-flex"
            onClick={() => togglePanel("security")}
            icon={<ShieldCheck size={16} strokeWidth={1.5} />}
          />
          <NavBtn
            label="Session statistics"
            shortcut="⌘S"
            active={sidePanelTab === "stats"}
            className="hidden lg:inline-flex"
            onClick={() => togglePanel("stats")}
            icon={<BarChart2 size={16} strokeWidth={1.5} />}
          />
          <NavBtn
            label="Compute workbench"
            className="hidden lg:inline-flex"
            onClick={() => setComputeModalOpen(true)}
            icon={<Cpu size={16} strokeWidth={1.5} />}
          />

          <span className="hidden h-5 w-px bg-line sm:block" aria-hidden="true" />

          <NavBtn
            label="Toggle light and dark appearance"
            className="hidden sm:inline-flex"
            onClick={toggleTheme}
            icon={
              theme === "dark" ? (
                <Sun size={16} strokeWidth={1.5} />
              ) : (
                <Moon size={16} strokeWidth={1.5} />
              )
            }
          />
          <NavBtn
            label="Keyboard shortcuts"
            shortcut="?"
            className="hidden sm:inline-flex"
            onClick={() => setShortcutsModalOpen(true)}
            icon={<Keyboard size={16} strokeWidth={1.5} />}
          />

          {/* Palette trigger / hint */}
          <button
            type="button"
            onClick={() => setPaletteOpen(true)}
            className="flex h-8 pointer-coarse:min-h-9 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2 pointer-coarse:px-2.5 text-xs text-fg-muted hover:bg-surface-3 hover:text-fg transition"
            title="Command palette (⌘K)"
            aria-label="Open command palette and chats"
          >
            <Command size={13} strokeWidth={1.5} />
            <kbd className="hidden xs:inline-flex kbd h-4 min-w-4 px-1 text-[9.5px]">⌘K</kbd>
          </button>
        </div>
      </div>

      {/* Signature RunLine: 1px hairline directly under header */}
      <div className="relative h-px w-full bg-line overflow-hidden">
        {busy && <div className="absolute inset-y-0 w-1/3 bg-live anim-runline" />}
        {isWaitingDecision && !busy && <div className="absolute inset-y-0 w-1/3 bg-attn anim-runline" />}
      </div>
    </header>
  );
}

function NavBtn({
  label,
  shortcut,
  active = false,
  className = "",
  onClick,
  icon,
}: {
  label: string;
  shortcut?: string;
  active?: boolean;
  className?: string;
  onClick: () => void;
  icon: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      aria-pressed={active}
      aria-expanded={active}
      title={shortcut ? `${label} (${shortcut})` : label}
      className={`inline-flex h-8 w-8 pointer-coarse:h-9 pointer-coarse:w-9 shrink-0 items-center justify-center rounded-md transition active:scale-[0.97] ${
        active
          ? "bg-live-soft text-live"
          : "text-fg-muted hover:bg-surface-2 hover:text-fg"
      } ${className}`}
    >
      {icon}
    </button>
  );
}
