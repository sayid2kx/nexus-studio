"use client";

import { useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { MessageSquare, LayoutTemplate, Hammer, Command, ShieldCheck } from "lucide-react";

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
  const currentMode = s?.mode ?? "code";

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

  // Primary mode segmented control (Chat, Plan, Build)
  // Map current mode into one of the 3 primary pillars
  // The primary workspace modes are general chat, cross-domain planning, and coding.
  const primaryPillar: "chat" | "plan" | "build" =
    currentMode === "architect" ? "plan" : isBuildMode(currentMode) ? "build" : "chat";

  const handleSelectPillar = (pillar: "chat" | "plan" | "build") => {
    const targetMode = pillar === "plan" ? "architect" : pillar === "build" ? "code" : "general";
    const label = pillar === "plan" ? "Plan" : pillar === "build" ? "Coding" : "General";
    void api
      .setMode(targetMode)
      .then(() => {
        useNexus.getState().patchSession({ mode: targetMode, modeName: label });
        if (!isBuildMode(targetMode) && useNexus.getState().routerMode === "codex") {
          useNexus.getState().setRouterMode("auto");
        }
      })
      .catch((err) => pushToast(err instanceof Error ? err.message : String(err)));
  };

  const isWaitingDecision = Boolean(permission || question);

  return (
    <header className="relative z-20 flex h-11 w-full shrink-0 flex-col bg-surface-1 border-b border-line select-none">
      <div className="flex h-11 items-center justify-between px-3 sm:px-6 gap-2">
        {/* Left: Session Title */}
        <div className="flex min-w-0 max-w-[180px] xs:max-w-[220px] sm:max-w-xs items-center gap-2">
          {isEditingTitle ? (
            <input
              type="text"
              autoFocus
              value={editTitleValue}
              onChange={(e) => setEditTitleValue(e.target.value)}
              onBlur={handleSaveRename}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleSaveRename();
                if (e.key === "Escape") setIsEditingTitle(false);
              }}
              className="h-6 w-full rounded border border-field-edge bg-surface-2 px-2 text-xs text-fg outline-none focus:border-live"
            />
          ) : (
            <button
              onClick={handleStartRename}
              className="truncate text-left text-sm font-medium text-fg hover:text-fg-muted transition flex items-center gap-1.5"
              title="Click to rename session"
            >
              <span className="truncate">{title}</span>
            </button>
          )}
        </div>

        {/* Center-left: Segmented Control (Chat, Plan, Build) - 32px high */}
        <div className="flex h-8 items-center rounded-lg border border-line bg-surface-2 p-0.5" role="tablist" aria-label="Workspace mode">
          <button
            type="button"
            onClick={() => handleSelectPillar("chat")}
            role="tab"
            aria-selected={primaryPillar === "chat"}
            aria-label="Chat: general conversation"
            className={`flex items-center gap-1 xs:gap-1.5 h-7 px-1.5 xs:px-3 rounded-md text-xs font-medium transition-all duration-200 ${
              primaryPillar === "chat"
                ? "bg-surface-1 text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <MessageSquare size={13} strokeWidth={1.5} />
            <span>Chat</span>
          </button>
          <button
            type="button"
            onClick={() => handleSelectPillar("plan")}
            role="tab"
            aria-selected={primaryPillar === "plan"}
            aria-label="Plan: cross-domain analysis and recommendations"
            className={`flex items-center gap-1 xs:gap-1.5 h-7 px-1.5 xs:px-3 rounded-md text-xs font-medium transition-all duration-200 ${
              primaryPillar === "plan"
                ? "bg-surface-1 text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <LayoutTemplate size={13} strokeWidth={1.5} />
            <span>Plan</span>
          </button>
          <button
            type="button"
            onClick={() => handleSelectPillar("build")}
            role="tab"
            aria-selected={primaryPillar === "build"}
            aria-label="Build: software development and canvas"
            className={`flex items-center gap-1 xs:gap-1.5 h-7 px-1.5 xs:px-3 rounded-md text-xs font-medium transition-all duration-200 ${
              primaryPillar === "build"
                ? "bg-surface-1 text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <Hammer size={13} strokeWidth={1.5} />
            <span>Build</span>
          </button>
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

          {/* Security & PQC Studio quick toggle */}
          <button
            type="button"
            onClick={() => (sidePanelTab === "security" ? closeSidePanel() : openSidePanel("security"))}
            className={`flex h-7 pointer-coarse:h-8 items-center gap-1 rounded-md border px-1.5 sm:px-2 text-xs transition ${
              sidePanelTab === "security"
                ? "border-live/50 bg-live-soft text-live font-medium"
                : "border-line bg-surface-2 text-fg-muted hover:bg-surface-3 hover:text-fg"
            }`}
            title="Post-Quantum Security Studio (⌥S)"
            aria-label="Open Post-Quantum Security Studio"
            aria-pressed={sidePanelTab === "security"}
          >
            <ShieldCheck size={13} strokeWidth={1.5} className={sidePanelTab === "security" ? "text-live" : "text-fg-subtle"} />
            <span className="hidden lg:inline">Security</span>
          </button>

          {/* Palette trigger / hint */}
          <button
            type="button"
            onClick={() => setPaletteOpen(true)}
            className="flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2 pointer-coarse:px-2.5 text-xs text-fg-muted hover:bg-surface-3 hover:text-fg transition"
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
