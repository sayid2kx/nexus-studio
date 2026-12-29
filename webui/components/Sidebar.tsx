"use client";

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

/**
 * Left workspace rail: primary navigation formerly in the header.
 * Panels open as centred overlays; on small screens everything also
 * remains reachable from the ⌘K palette and the `/` slash menu.
 */
export default function Sidebar() {
  const s = useNexus((x) => x.session);
  const busy = Boolean(s?.busy || s?.planRunning || s?.goal?.status === "running");
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const openSidePanel = useNexus((x) => x.openSidePanel);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);
  const setPaletteOpen = useNexus((x) => x.setPaletteOpen);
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

  return (
    <nav
      aria-label="Workspace"
      className="relative z-20 flex w-12 sm:w-14 shrink-0 flex-col items-center gap-1 border-r border-line bg-surface-1 py-2 select-none"
    >
      <button
        type="button"
        onClick={handleNewSession}
        disabled={busy}
        className="flex h-9 w-9 pointer-coarse:h-10 pointer-coarse:w-10 shrink-0 items-center justify-center rounded-md border border-line bg-surface-2 text-fg transition hover:bg-surface-3 active:scale-[0.97] disabled:opacity-50 disabled:cursor-not-allowed"
        title="New session (⌘N)"
        aria-label="New session"
      >
        <Plus size={16} strokeWidth={1.8} className="text-live" />
      </button>

      <span className="my-1.5 h-px w-6 bg-line" aria-hidden="true" />

      <RailBtn
        label="Sessions"
        shortcut="⌘L"
        active={sidePanelTab === "sessions"}
        onClick={() => togglePanel("sessions")}
        icon={<History size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Files"
        shortcut="⌘O"
        active={sidePanelTab === "files"}
        onClick={() => togglePanel("files")}
        icon={<Folder size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Git review"
        shortcut="⌘G"
        active={sidePanelTab === "git"}
        onClick={() => togglePanel("git")}
        icon={<GitBranch size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Tasks and goal"
        shortcut="⌘W"
        active={sidePanelTab === "tasks"}
        onClick={() => togglePanel("tasks")}
        icon={<CheckSquare size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Security and PQC studio"
        shortcut="⌥S"
        active={sidePanelTab === "security"}
        onClick={() => togglePanel("security")}
        icon={<ShieldCheck size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Session statistics"
        shortcut="⌘S"
        active={sidePanelTab === "stats"}
        onClick={() => togglePanel("stats")}
        icon={<BarChart2 size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Compute workbench"
        onClick={() => setComputeModalOpen(true)}
        icon={<Cpu size={16} strokeWidth={1.5} />}
      />

      <div className="flex-1" aria-hidden="true" />

      <RailBtn
        label="Toggle light and dark appearance"
        onClick={toggleTheme}
        icon={
          theme === "dark" ? (
            <Sun size={16} strokeWidth={1.5} />
          ) : (
            <Moon size={16} strokeWidth={1.5} />
          )
        }
      />
      <RailBtn
        label="Keyboard shortcuts"
        shortcut="?"
        onClick={() => setShortcutsModalOpen(true)}
        icon={<Keyboard size={16} strokeWidth={1.5} />}
      />
      <RailBtn
        label="Open command palette and chats"
        shortcut="⌘K"
        onClick={() => setPaletteOpen(true)}
        icon={<Command size={16} strokeWidth={1.5} />}
      />
    </nav>
  );
}

function RailBtn({
  label,
  shortcut,
  active = false,
  onClick,
  icon,
}: {
  label: string;
  shortcut?: string;
  active?: boolean;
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
      className={`inline-flex h-9 w-9 pointer-coarse:h-10 pointer-coarse:w-10 shrink-0 items-center justify-center rounded-md transition active:scale-[0.97] ${
        active
          ? "bg-live-soft text-live"
          : "text-fg-muted hover:bg-surface-2 hover:text-fg"
      }`}
    >
      {icon}
    </button>
  );
}
