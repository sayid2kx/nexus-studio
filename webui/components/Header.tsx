"use client";

import { useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";

/**
 * Workspace header: brand + session title (left) and run state (right).
 * Primary navigation lives in the left Sidebar rail.
 */
export default function WorkspaceHeader() {
  const s = useNexus((x) => x.session);
  const busy = Boolean(s?.busy || s?.planRunning || s?.goal?.status === "running");
  const stopping = useNexus((x) => x.stopping);
  const permission = useNexus((x) => x.permission);
  const question = useNexus((x) => x.question);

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

        {/* Right: run state (the composer owns the single Stop control) */}
        <div className="flex items-center gap-2 sm:gap-3 shrink-0">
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
