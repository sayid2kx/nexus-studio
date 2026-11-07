"use client";

import { useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { pushToast, useNexus } from "@/lib/store";
import { sounds } from "@/lib/sound";
import ThemeToggle from "./ThemeToggle";

export default function WorkspaceHeader() {
  const session = useNexus((x) => x.session);
  const conn = useNexus((x) => x.conn);
  const searchBarOpen = useNexus((x) => x.searchBarOpen);
  const setSearchBarOpen = useNexus((x) => x.setSearchBarOpen);
  const setExportModalOpen = useNexus((x) => x.setExportModalOpen);
  const setStatsModalOpen = useNexus((x) => x.setStatsModalOpen);
  const setFileExplorerOpen = useNexus((x) => x.setFileExplorerOpen);
  const setTemplatesModalOpen = useNexus((x) => x.setTemplatesModalOpen);
  const setShortcutsModalOpen = useNexus((x) => x.setShortcutsModalOpen);

  const [soundEnabled, setSoundEnabled] = useState(() => sounds.isEnabled());

  const toggleSound = () => {
    const next = !soundEnabled;
    sounds.setEnabled(next);
    setSoundEnabled(next);
    if (next) sounds.playTurnComplete();
  };

  const busy = session?.busy ?? false;
  const label =
    conn === "reconnecting"
      ? "Reconnecting"
      : busy
        ? "Thinking"
        : conn === "live"
          ? "Connected"
          : "Connecting";
  const dotColor =
    conn === "reconnecting"
      ? "bg-amber-hint shadow-[0_0_8px_1px_rgba(255,149,0,0.5)]"
      : conn === "live"
        ? busy
          ? "bg-teal-bright shadow-[0_0_8px_1px_rgba(0,122,255,0.6)] animate-pulse"
          : "bg-mint shadow-[0_0_8px_1px_rgba(52,199,89,0.5)]"
        : "bg-frost-faint/60";

  const newChat = () => {
    void api
      .newSession()
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  return (
    <header className="relative z-20 flex h-[54px] shrink-0 items-center justify-between gap-4 border-b border-line bg-ink-950/70 px-4 backdrop-blur-2xl transition-colors sm:px-6">
      {/* Left: Window info */}
      <div className="flex min-w-0 items-center gap-3">
        {/* Subtle macOS traffic light accents for desktop vibe */}
        <div className="hidden items-center gap-1.5 pr-1 md:flex" aria-hidden="true">
          <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f56]/80 transition-opacity hover:opacity-100" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#ffbd2e]/80 transition-opacity hover:opacity-100" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#27c93f]/80 transition-opacity hover:opacity-100" />
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <h1 className="truncate text-[13px] font-semibold tracking-[-0.015em] text-frost">
              {session?.sessionTitle || "New Conversation"}
            </h1>
          </div>
        </div>

        {session?.gitBranch && (
          <span
            className="hidden max-w-44 items-center gap-1.5 truncate rounded-full border border-line bg-panel-soft/80 px-2.5 py-0.5 font-mono text-[11px] text-frost-dim transition-colors hover:bg-panel-hover lg:inline-flex"
            title={`Branch: ${session.gitBranch}`}
          >
            <BranchGlyph />
            <span className="truncate">{session.gitBranch}</span>
          </span>
        )}
      </div>

      {/* Middle / Right: SOTA Action Tools Toolbar */}
      <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
        {/* Search in chat toggle */}
        <button
          type="button"
          onClick={() => setSearchBarOpen(!searchBarOpen)}
          title="Search in conversation"
          className={`spring-press flex h-7 items-center gap-1 rounded-lg border px-2 text-xs transition ${
            searchBarOpen
              ? "border-teal-core/50 bg-teal-core/20 text-teal-300"
              : "border-line bg-panel-soft text-frost-dim hover:text-frost"
          }`}
        >
          <span>🔍</span>
          <span className="hidden xl:inline text-[11px]">Search</span>
        </button>

        {/* Workspace Files */}
        <button
          type="button"
          onClick={() => setFileExplorerOpen(true)}
          title="Workspace Files (⌘B)"
          className="spring-press hidden md:flex h-7 items-center gap-1 rounded-lg border border-line bg-panel-soft px-2 text-xs text-frost-dim hover:bg-panel-hover hover:text-frost transition"
        >
          <span>🌳</span>
          <span className="hidden xl:inline text-[11px]">Files</span>
        </button>

        {/* Prompt Templates */}
        <button
          type="button"
          onClick={() => setTemplatesModalOpen(true)}
          title="Domain Prompt Templates"
          className="spring-press hidden md:flex h-7 items-center gap-1 rounded-lg border border-line bg-panel-soft px-2 text-xs text-frost-dim hover:bg-panel-hover hover:text-frost transition"
        >
          <span>📑</span>
          <span className="hidden xl:inline text-[11px]">Templates</span>
        </button>

        {/* Session Stats */}
        <button
          type="button"
          onClick={() => setStatsModalOpen(true)}
          title="Session Analytics & Tokens (⌘S)"
          className="spring-press flex h-7 items-center gap-1 rounded-lg border border-line bg-panel-soft px-2 text-xs text-frost-dim hover:bg-panel-hover hover:text-frost transition"
        >
          <span>📊</span>
          <span className="hidden xl:inline text-[11px]">Stats</span>
        </button>

        {/* Export Transcript */}
        <button
          type="button"
          onClick={() => setExportModalOpen(true)}
          title="Export Session (⌘E)"
          className="spring-press flex h-7 items-center gap-1 rounded-lg border border-line bg-panel-soft px-2 text-xs text-frost-dim hover:bg-panel-hover hover:text-frost transition"
        >
          <span>💾</span>
          <span className="hidden xl:inline text-[11px]">Export</span>
        </button>

        {/* Audio chime toggle */}
        <button
          type="button"
          onClick={toggleSound}
          title={soundEnabled ? "Audio chimes active (click to mute)" : "Audio chimes muted (click to enable)"}
          className={`spring-press flex h-7 w-7 items-center justify-center rounded-lg border border-line text-xs transition ${
            soundEnabled ? "bg-panel-soft text-teal-300" : "bg-panel-soft/60 text-frost-faint opacity-60"
          }`}
        >
          <span>{soundEnabled ? "🔔" : "🔕"}</span>
        </button>

        {/* Shortcuts modal */}
        <button
          type="button"
          onClick={() => setShortcutsModalOpen(true)}
          title="Keyboard Shortcuts (?)"
          className="spring-press hidden sm:flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-xs text-frost-dim hover:text-frost transition"
        >
          <span>⌨️</span>
        </button>

        {/* Status indicator capsule */}
        <div className="flex items-center gap-2 rounded-full border border-line bg-panel-soft/70 px-2.5 py-1 backdrop-blur-md transition-colors sm:px-3">
          <span className={`h-1.5 w-1.5 rounded-full transition-all duration-300 ${dotColor}`} />
          <span className="text-[11px] font-medium tracking-tight text-frost-dim">{label}</span>
        </div>

        {/* Mobile New Chat Button */}
        <button
          type="button"
          onClick={newChat}
          disabled={busy}
          className="grid h-8 w-8 place-items-center rounded-full border border-line bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95 disabled:cursor-not-allowed disabled:opacity-40 md:hidden"
          aria-label="Start a new chat"
          title="New chat"
        >
          <PlusGlyph />
        </button>

        <ThemeToggle />
      </div>
    </header>
  );
}

function PlusGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
      <path d="M8 2.5v11M2.5 8h11" />
    </svg>
  );
}

function BranchGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" aria-hidden="true">
      <circle cx="4.5" cy="3.5" r="1.8" />
      <circle cx="4.5" cy="12.5" r="1.8" />
      <circle cx="11.5" cy="6.5" r="1.8" />
      <path d="M4.5 5.3v5.4M6.3 6.5h3.4c1 0 1.8.8 1.8 1.8v.2" />
    </svg>
  );
}
