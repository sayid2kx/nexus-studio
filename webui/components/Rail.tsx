"use client";

import { useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import {
  Plus,
  History,
  Layout,
  GitBranch,
  Folder,
  CheckSquare,
  Sun,
  Moon,
  Keyboard,
  Pin,
  PinOff,
  LogOut,
  PenLine,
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
  const scratchpadOpen = useNexus((x) => x.scratchpadOpen);
  const setScratchpadOpen = useNexus((x) => x.setScratchpadOpen);

  const [isHovered, setIsHovered] = useState(false);
  const isExpanded = railPinned || isHovered;

  const [theme, setTheme] = useState<"dark" | "light">(() => {
    if (typeof document !== "undefined") {
      return (document.documentElement.dataset.theme as "dark" | "light") || "dark";
    }
    return "dark";
  });

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    setTheme(next);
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

  const toggleTab = (tab: "sessions" | "canvas" | "git" | "files" | "tasks") => {
    if (sidePanelTab === tab) {
      closeSidePanel();
    } else {
      openSidePanel(tab);
    }
  };

  return (
    <>
      {/* Desktop Rail: 56px wide, expands to 232px on hover or pin */}
      <aside
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
        className={`hidden md:flex flex-col justify-between z-30 h-full border-r border-line bg-surface-1 transition-all duration-200 select-none ${
          isExpanded ? "w-[232px] shadow-float" : "w-14"
        }`}
        aria-label="Sidebar navigation"
      >
        {/* Top: Brand & Primary Navigation */}
        <div className="flex flex-col gap-1 p-2">
          {/* Brand Logo */}
          <div className="flex h-10 items-center px-2.5 mb-2 gap-3 text-fg overflow-hidden">
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-surface-2 border border-line text-live">
              <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6">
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
          <button
            type="button"
            disabled={busy}
            onClick={handleNewSession}
            title="New session (⌘N)"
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

          {/* Divider */}
          <div className="my-1.5 h-px w-full bg-line" />

          {/* Rail Items */}
          <RailItem
            icon={<History size={18} strokeWidth={1.5} />}
            label="Sessions Vault"
            shortcut="⌘L"
            active={sidePanelTab === "sessions"}
            expanded={isExpanded}
            onClick={() => toggleTab("sessions")}
          />

          <RailItem
            icon={<Layout size={18} strokeWidth={1.5} />}
            label="Codex Canvas"
            shortcut="⌥C"
            active={sidePanelTab === "canvas"}
            expanded={isExpanded}
            onClick={() => toggleTab("canvas")}
          />

          <RailItem
            icon={<GitBranch size={18} strokeWidth={1.5} />}
            label="Git Review"
            shortcut="⌘G"
            active={sidePanelTab === "git"}
            expanded={isExpanded}
            onClick={() => toggleTab("git")}
          />

          <RailItem
            icon={<Folder size={18} strokeWidth={1.5} />}
            label="File Explorer"
            shortcut="⌘O"
            active={sidePanelTab === "files"}
            expanded={isExpanded}
            onClick={() => toggleTab("files")}
          />

          <RailItem
            icon={<CheckSquare size={18} strokeWidth={1.5} />}
            label="Tasks & Goal"
            shortcut="⌘W"
            active={sidePanelTab === "tasks"}
            expanded={isExpanded}
            onClick={() => toggleTab("tasks")}
          />

          <RailItem
            icon={<PenLine size={18} strokeWidth={1.5} />}
            label="Scratchpad"
            shortcut="⌘\"
            title="Toggle Scratchpad (⌘\)"
            active={scratchpadOpen}
            expanded={isExpanded}
            onClick={() => setScratchpadOpen(!scratchpadOpen)}
          />
        </div>

        {/* Bottom: Utilities */}
        <div className="flex flex-col gap-1 p-2 pb-2.5 border-t border-line">
          {/* Theme Toggle */}
          <RailItem
            icon={theme === "dark" ? <Sun size={18} strokeWidth={1.5} /> : <Moon size={18} strokeWidth={1.5} />}
            label={theme === "dark" ? "Light theme" : "Dark theme"}
            title="Toggle light and dark appearance"
            ariaLabel="Toggle light and dark appearance"
            expanded={isExpanded}
            onClick={toggleTheme}
          />

          {/* Shortcuts */}
          <RailItem
            icon={<Keyboard size={18} strokeWidth={1.5} />}
            label="Shortcuts"
            shortcut="?"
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

      {/* Mobile Bottom Bar: below 768px (Section 10) */}
      <nav
        className="md:hidden fixed bottom-0 left-0 right-0 z-40 flex h-14 items-center justify-around border-t border-line bg-surface-1 px-2 select-none"
        aria-label="Mobile navigation"
      >
        <button
          type="button"
          onClick={handleNewSession}
          className="flex h-10 w-10 items-center justify-center rounded-lg text-fg hover:bg-surface-2 transition"
          aria-label="New session"
        >
          <Plus size={20} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("sessions")}
          className={`flex h-10 w-10 items-center justify-center rounded-lg transition ${
            sidePanelTab === "sessions" ? "bg-surface-2 text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Sessions vault"
        >
          <History size={20} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("canvas")}
          className={`flex h-10 w-10 items-center justify-center rounded-lg transition ${
            sidePanelTab === "canvas" ? "bg-surface-2 text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Canvas"
        >
          <Layout size={20} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={() => toggleTab("tasks")}
          className={`flex h-10 w-10 items-center justify-center rounded-lg transition ${
            sidePanelTab === "tasks" ? "bg-surface-2 text-live" : "text-fg-muted hover:text-fg"
          }`}
          aria-label="Tasks"
        >
          <CheckSquare size={20} strokeWidth={1.5} />
        </button>

        <button
          type="button"
          onClick={toggleTheme}
          className="flex h-10 w-10 items-center justify-center rounded-lg text-fg-muted hover:text-fg transition"
          aria-label="Toggle light and dark appearance"
          title="Toggle light and dark appearance"
        >
          {theme === "dark" ? <Sun size={20} strokeWidth={1.5} /> : <Moon size={20} strokeWidth={1.5} />}
        </button>
      </nav>
    </>
  );
}

function RailItem({
  icon,
  label,
  shortcut,
  title,
  ariaLabel,
  active = false,
  danger = false,
  expanded = false,
  onClick,
}: {
  icon: React.ReactNode;
  label: string;
  shortcut?: string;
  title?: string;
  ariaLabel?: string;
  active?: boolean;
  danger?: boolean;
  expanded?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title || (shortcut ? `${label} (${shortcut})` : label)}
      aria-label={ariaLabel || label}
      className={`relative flex h-9 w-full items-center rounded-md px-2.5 transition-colors duration-150 ${
        active
          ? "bg-surface-2 text-fg font-medium"
          : danger
            ? "text-err hover:bg-err-soft"
            : "text-fg-muted hover:bg-surface-2 hover:text-fg"
      }`}
    >
      {/* 2px tide marker on active item */}
      {active && (
        <span className="absolute left-0 top-1.5 bottom-1.5 w-0.5 rounded-full bg-live" />
      )}

      <span className="shrink-0">{icon}</span>

      {expanded && (
        <span className="ml-3 truncate text-xs flex-1 text-left">{label}</span>
      )}

      {expanded && shortcut && (
        <kbd className="kbd h-4 min-w-4 px-1 text-[9.5px] opacity-70">{shortcut}</kbd>
      )}
    </button>
  );
}
