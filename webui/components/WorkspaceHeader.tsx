"use client";

import { useEffect } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { pushToast, useNexus } from "@/lib/store";
import ThemeToggle from "./ThemeToggle";

export default function WorkspaceHeader() {
  const session = useNexus((x) => x.session);
  const conn = useNexus((x) => x.conn);
  const searchBarOpen = useNexus((x) => x.searchBarOpen);
  const setSearchBarOpen = useNexus((x) => x.setSearchBarOpen);
  const setShortcutsModalOpen = useNexus((x) => x.setShortcutsModalOpen);
  const setPaletteOpen = useNexus((x) => x.setPaletteOpen);
  const scratchpadOpen = useNexus((x) => x.scratchpadOpen);
  const setScratchpadOpen = useNexus((x) => x.setScratchpadOpen);
  const gitModalOpen = useNexus((x) => x.gitModalOpen);
  const setGitModalOpen = useNexus((x) => x.setGitModalOpen);
  const codexOpen = useNexus((x) => x.codexOpen);
  const setCodexOpen = useNexus((x) => x.setCodexOpen);
  const codexCode = useNexus((x) => x.codexCode);
  const codexVersions = useNexus((x) => x.codexVersions);
  const mobileTab = useNexus((x) => x.mobileTab);
  const setMobileTab = useNexus((x) => x.setMobileTab);
  const computeModalOpen = useNexus((x) => x.computeModalOpen);
  const setComputeModalOpen = useNexus((x) => x.setComputeModalOpen);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "g" && !e.shiftKey) {
        e.preventDefault();
        setGitModalOpen(!useNexus.getState().gitModalOpen);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [setGitModalOpen]);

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
    <header className="relative z-20 flex h-[52px] shrink-0 items-center justify-between gap-3 border-b border-line bg-ink-950/70 px-4 backdrop-blur-2xl transition-colors sm:px-6">
      {/* Left: Window & Branch Info */}
      <div className="flex min-w-0 items-center gap-3">
        <h1 className="truncate text-[13.5px] font-semibold tracking-[-0.015em] text-frost">
          {session?.sessionTitle || "New Conversation"}
        </h1>

        {session?.gitBranch && (
          <button
            type="button"
            onClick={() => setGitModalOpen(!gitModalOpen)}
            className="spring-press hidden max-w-44 items-center gap-1.5 truncate rounded-full border border-line bg-panel-soft/80 px-2.5 py-1 h-7 pointer-fine:h-6.5 font-mono text-[11px] text-frost-dim transition-colors hover:bg-panel-hover hover:text-frost lg:inline-flex cursor-pointer"
            title={`Branch: ${session.gitBranch} — Click to inspect git changes & diffs (⌘G)`}
          >
            <BranchGlyph />
            <span className="truncate">{session.gitBranch}</span>
          </button>
        )}

        {session?.autoMode && (
          <span
            className="flex items-center gap-1.5 rounded-full border border-amber-500/50 bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-amber-400 shadow-[0_0_10px_rgba(245,158,11,0.25)] animate-pulse"
            title="YOLO Mode Active: Tool commands and mutations are automatically approved (/permissions off to disable)"
          >
            <span>⚠️</span>
            <span className="hidden xs:inline">YOLO Mode</span>
          </span>
        )}
      </div>

      {/* Right: Clean, Purposeful Controls */}
      <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
        {/* Codex Canvas Toggle Button */}
        {codexCode && (
          <button
            type="button"
            onClick={() => {
              if (!codexOpen) {
                setCodexOpen(true);
                setMobileTab("codex");
              } else {
                if (typeof window !== "undefined" && window.innerWidth < 1024) {
                  setMobileTab(mobileTab === "codex" ? "chat" : "codex");
                } else {
                  setCodexOpen(false);
                }
              }
            }}
            title={codexOpen ? "Toggle Codex Canvas" : "Open Codex Canvas"}
            className={`spring-press flex h-8 pointer-fine:h-7 items-center gap-1.5 rounded-lg border px-2 sm:px-2.5 text-xs transition ${
              codexOpen
                ? "border-teal-core/50 bg-teal-core/20 text-teal-bright font-medium shadow-sm"
                : "border-line bg-panel-soft text-frost-dim hover:text-frost hover:bg-panel-hover"
            }`}
          >
            <span className="text-[11px]">🎨</span>
            <span className="hidden xs:inline font-medium">Canvas</span>
            {codexVersions.length > 0 && (
              <span className="rounded-full bg-teal-core/30 px-1.5 py-0.2 font-mono text-[9.5px] text-teal-bright">
                v{codexVersions.length}
              </span>
            )}
          </button>
        )}

        {/* Search in chat toggle */}
        <button
          type="button"
          onClick={() => setSearchBarOpen(!searchBarOpen)}
          title="Search conversation (⌘F)"
          className={`spring-press flex h-8 pointer-fine:h-7 items-center gap-1.5 rounded-lg border px-2 text-xs transition ${
            searchBarOpen
              ? "border-teal-core/50 bg-teal-core/20 text-teal-bright"
              : "border-line bg-panel-soft text-frost-dim hover:text-frost hover:bg-panel-hover"
          }`}
        >
          <SearchGlyph />
          <span className="hidden md:inline font-mono text-[10px] text-frost-faint">⌘F</span>
        </button>

        {/* Command Palette Trigger */}
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          title="Command Palette (⌘K)"
          aria-label="Open command palette"
          className="spring-press flex h-8 pointer-fine:h-7 items-center gap-1.5 rounded-lg border border-line bg-panel-soft px-2 sm:px-2.5 text-xs text-frost-dim hover:bg-panel-hover hover:text-frost transition"
        >
          <CommandGlyph />
          <span className="hidden sm:inline text-[11px] font-medium">Palette</span>
          <kbd className="hidden md:inline font-mono text-[10px] text-frost-faint">⌘K</kbd>
        </button>

        {/* Git Changes Trigger */}
        <button
          type="button"
          onClick={() => setGitModalOpen(!gitModalOpen)}
          title="Git Changes & Diff (⌘G)"
          aria-label="Open Git Changes and Diff Viewer"
          className={`spring-press flex h-8 pointer-fine:h-7 items-center gap-1.5 rounded-lg border px-2 sm:px-2.5 text-xs transition ${
            gitModalOpen
              ? "border-teal-core/50 bg-teal-core/20 text-teal-bright font-medium"
              : "border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost"
          }`}
        >
          <span className="text-[12px]">📊</span>
          <span className="hidden sm:inline text-[11px] font-medium">Changes</span>
          <kbd className="hidden md:inline font-mono text-[10px] text-frost-faint">⌘G</kbd>
        </button>

        {/* Compute & Dev Workbench Trigger */}
        <button
          type="button"
          onClick={() => setComputeModalOpen(!computeModalOpen)}
          title="Compute & Dev Workbench (Complexity, Hashes, Diff, Base64)"
          aria-label="Open Compute & Dev Workbench"
          className={`spring-press flex h-8 pointer-fine:h-7 items-center gap-1.5 rounded-lg border px-2 sm:px-2.5 text-xs transition ${
            computeModalOpen
              ? "border-teal-core/50 bg-teal-core/20 text-teal-bright font-medium"
              : "border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost"
          }`}
        >
          <span className="text-[12px]">⚡</span>
          <span className="hidden sm:inline text-[11px] font-medium">Compute</span>
        </button>

        {/* Scratchpad Trigger */}
        <button
          type="button"
          onClick={() => setScratchpadOpen(!scratchpadOpen)}
          title="Toggle Scratchpad (⌘\)"
          className={`spring-press hidden md:flex h-7 items-center gap-1 rounded-lg border px-2 text-xs transition ${
            scratchpadOpen
              ? "border-teal-core/50 bg-teal-core/20 text-teal-bright"
              : "border-line bg-panel-soft text-frost-dim hover:text-frost hover:bg-panel-hover"
          }`}
        >
          <span className="text-[11px]">📝</span>
          <span className="font-mono text-[10px] text-frost-faint">⌘\</span>
        </button>

        {/* Keyboard Shortcuts Trigger */}
        <button
          type="button"
          onClick={() => setShortcutsModalOpen(true)}
          title="Keyboard Shortcuts (?)"
          className="spring-press flex h-8 pointer-fine:h-7 w-8 pointer-fine:w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-xs text-frost-dim hover:bg-panel-hover hover:text-frost transition"
        >
          <KeyboardGlyph />
        </button>

        {/* Status indicator capsule */}
        <div className="flex items-center gap-1.5 sm:gap-2 rounded-full border border-line bg-panel-soft/70 px-2 sm:px-3 py-1 backdrop-blur-md transition-colors shrink-0">
          <span className={`h-1.5 w-1.5 rounded-full transition-all duration-300 ${dotColor}`} />
          <span className="hidden xs:inline text-[11px] font-medium tracking-tight text-frost-dim">{label}</span>
        </div>

        {/* Mobile New Chat Button */}
        <button
          type="button"
          onClick={newChat}
          disabled={busy}
          className="grid h-8 pointer-fine:h-7 w-8 pointer-fine:w-7 place-items-center rounded-lg border border-line bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95 disabled:cursor-not-allowed disabled:opacity-40 md:hidden"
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

function SearchGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function CommandGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
      <path d="M5.5 3.5A2 2 0 0 1 7.5 5.5v5A2 2 0 0 1 5.5 12.5 2 2 0 0 1 3.5 10.5v-5A2 2 0 0 1 5.5 3.5zm5 0A2 2 0 0 1 12.5 5.5v5A2 2 0 0 1 10.5 12.5 2 2 0 0 1 8.5 10.5v-5A2 2 0 0 1 10.5 3.5z" />
    </svg>
  );
}

function KeyboardGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round">
      <rect x="2" y="3.5" width="12" height="9" rx="2" />
      <path d="M4.5 6.5h.01M7 6.5h.01M9.5 6.5h.01M12 6.5h.01M5 9.5h6" />
    </svg>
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
