"use client";

// Left rail — the vertical system dock: brand, primary actions, workspace,
// panels, tools. Every dock item is a one-gesture, keyboard-reachable control.

import { useEffect, useMemo, useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { pushToast, useNexus } from "@/lib/store";
import { Badge } from "@/components/ui/badge";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
} from "@/components/ui/dropdown-menu";
import type { StoredSessionSummary } from "@/types/wire";

export function fmtTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
  return String(n);
}

export default function Rail() {
  const s = useNexus((x) => x.session);
  const vaultOpen = useNexus((x) => x.vault);
  const codexCode = useNexus((x) => x.codexCode);
  const codexOpen = useNexus((x) => x.codexOpen);
  const setCodexOpen = useNexus((x) => x.setCodexOpen);
  const gitModalOpen = useNexus((x) => x.gitModalOpen);
  const setGitModalOpen = useNexus((x) => x.setGitModalOpen);
  const setVault = useNexus((x) => x.setVault);
  const setPaletteOpen = useNexus((x) => x.setPaletteOpen);
  const setScratchpadOpen = useNexus((x) => x.setScratchpadOpen);
  const setShortcutsModalOpen = useNexus((x) => x.setShortcutsModalOpen);
  const setExportModalOpen = useNexus((x) => x.setExportModalOpen);
  const setStatsModalOpen = useNexus((x) => x.setStatsModalOpen);
  const setTemplatesModalOpen = useNexus((x) => x.setTemplatesModalOpen);
  const setComputeModalOpen = useNexus((x) => x.setComputeModalOpen);
  const setWorkspacePanelOpen = useNexus((x) => x.setWorkspacePanelOpen);
  const sidebarOpen = useNexus((x) => x.sidebarOpen);
  const setSidebarOpen = useNexus((x) => x.setSidebarOpen);
  const busy = useNexus((x) => x.session?.busy);

  const refresh = () => void resyncState().catch(() => undefined);
  const sessions = s?.sessions ?? [];
  const count = sessions.length;
  const workspaceOpen = useNexus((x) => x.workspacePanelOpen);

  const [searchQuery, setSearchQuery] = useState("");
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameTitle, setRenameTitle] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const [selectionMode, setSelectionMode] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [confirmBatchDelete, setConfirmBatchDelete] = useState(false);
  const [confirmClearAll, setConfirmClearAll] = useState(false);

  const toggleSelectItem = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleToggleSelectAll = () => {
    if (selectedIds.size === filteredSessions.length) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(filteredSessions.map((x) => x.id)));
    }
  };

  const handleBatchDelete = () => {
    const ids = Array.from(selectedIds);
    if (ids.length === 0) return;
    void api
      .batchDeleteSessions(ids)
      .then((res) => {
        pushToast(`✓ Deleted ${res.deleted ?? ids.length} chats`);
        setSelectionMode(false);
        setSelectedIds(new Set());
        setConfirmBatchDelete(false);
        refresh();
      })
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const handleClearAll = () => {
    void api
      .clearAllSessions()
      .then((res) => {
        pushToast(`✓ Cleared all chat history (${res.deleted ?? 0} chats)`);
        setConfirmClearAll(false);
        refresh();
      })
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const [isDark, setIsDark] = useState(() => {
    if (typeof document !== "undefined") {
      return document.documentElement.getAttribute("data-theme") === "dark";
    }
    return false;
  });

  useEffect(() => {
    const updateTheme = () => {
      setIsDark(document.documentElement.getAttribute("data-theme") === "dark");
    };
    updateTheme();
    const observer = new MutationObserver(updateTheme);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => observer.disconnect();
  }, []);

  const toggleTheme = () => {
    const root = document.documentElement;
    const next = root.dataset.theme === "dark" ? "light" : "dark";
    root.dataset.theme = next;
    root.style.colorScheme = next;
    setIsDark(next === "dark");
    try { localStorage.setItem("nexus-theme", next); } catch {}
    const themeColor = next === "dark" ? "#0a0a0c" : "#fbfbfd";
    document
      .querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')
      .forEach((meta) => {
        meta.content = themeColor;
      });
  };

  const loadSession = (id: string) => {
    if (busy) {
      pushToast("Nexus is busy — please stop the turn first");
      return;
    }
    void api
      .loadSession(id)
      .then(refresh)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const startRename = (it: StoredSessionSummary, e: React.MouseEvent) => {
    e.stopPropagation();
    setRenamingId(it.id);
    setRenameTitle(it.title);
    setConfirmDeleteId(null);
  };

  const commitRename = (id: string) => {
    const title = renameTitle.trim();
    if (title) {
      void api
        .renameSession(id, title)
        .then(refresh)
        .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
    }
    setRenamingId(null);
  };

  const confirmDelete = (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    void api
      .deleteSession(id)
      .then(refresh)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
    setConfirmDeleteId(null);
  };

  const filteredSessions = useMemo(() => {
    if (!searchQuery.trim()) return sessions;
    const q = searchQuery.toLowerCase().trim();
    return sessions.filter(
      (it) => it.title.toLowerCase().includes(q) || (it.mode && it.mode.toLowerCase().includes(q))
    );
  }, [sessions, searchQuery]);

  const grouped = useMemo(() => {
    if (searchQuery.trim()) {
      return [["Search Results", filteredSessions]] as [string, StoredSessionSummary[]][];
    }
    return groupSessions(filteredSessions);
  }, [filteredSessions, searchQuery]);

  if (!sidebarOpen) return null;

  return (
    <aside className="hidden h-full min-h-0 w-[280px] shrink-0 flex-col border-r border-line bg-ink-950/60 backdrop-blur-2xl transition-colors md:flex">
      <nav className="flex min-h-0 flex-1 flex-col overflow-hidden" aria-label="Primary actions">
        {/* Brand Header */}
        <div className="px-3.5 pb-2.5 pt-3.5">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2.5">
              <BrandMark />
              <div className="min-w-0 leading-tight">
                <div className="font-display text-[16.5px] font-semibold tracking-[-0.025em] text-apple-intelligence">
                  nexus studio
                </div>
                <div className="mt-0.5 truncate text-[11px] font-medium text-frost-faint">
                  your workspace co-driver
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setSidebarOpen(false)}
              aria-label="Close sidebar"
              title="Close sidebar (⌘B)"
              className="flex h-8 w-8 items-center justify-center rounded-[10px] border border-transparent text-frost-faint transition hover:border-line hover:bg-panel-soft hover:text-frost cursor-pointer"
            >
              <GlyphSidebarClose />
            </button>
          </div>
        </div>

        {/* Primary Actions: New Chat & Instant Filter / Vault */}
        <div className="px-3 pb-2.5 flex flex-col gap-1.5">
          <button
            type="button"
            disabled={busy}
            onClick={() => { void api.newSession().then(refresh).catch(() => undefined); }}
            className={`spring-press flex h-9 w-full items-center justify-between rounded-[12px] px-3.5 text-[13px] font-semibold transition-all shadow-send ${
              busy
                ? "bg-panel-soft text-frost-faint cursor-not-allowed opacity-60"
                : "bg-teal-core text-white hover:brightness-110 active:scale-[0.98]"
            }`}
          >
            <span className="flex items-center gap-2">
              <GlyphPlus />
              <span>New Chat</span>
            </span>
            <div className="flex items-center gap-1.5">
              {busy && (
                <span className="rounded-full bg-white/20 px-2 py-0.5 text-[10px] font-medium">
                  busy
                </span>
              )}
              <kbd className="hidden lg:inline rounded bg-white/20 px-1.5 py-0.5 font-mono text-[10px] text-white/90">
                ⌘N
              </kbd>
            </div>
          </button>

          {/* Quick Filter Input + Vault Trigger */}
          <div className="relative">
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Filter chats… (⌘L)"
              className="h-8 w-full rounded-[10px] border border-line bg-panel-soft/60 pl-8 pr-12 text-[12px] text-frost placeholder:text-frost-faint/70 outline-none transition focus:border-teal-bright/40 focus:bg-panel-soft focus:ring-1 focus:ring-teal-bright/20"
            />
            <span className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-frost-faint">
              <GlyphSearch />
            </span>
            <div className="absolute right-2 top-1/2 -translate-y-1/2 flex items-center gap-1">
              {searchQuery ? (
                <button
                  type="button"
                  onClick={() => setSearchQuery("")}
                  className="rounded p-0.5 text-frost-faint hover:text-frost text-[11px]"
                  title="Clear filter"
                >
                  ✕
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setVault(true)}
                  aria-label="Open command palette and chats"
                  title="Chats & Command Palette (⌘L, ⌘K)"
                  className="flex items-center gap-1 rounded bg-panel-hover px-1.5 py-0.5 text-[10px] font-medium text-frost-faint hover:text-frost transition cursor-pointer"
                >
                  <span className="tabular-nums font-mono">{count}</span>
                </button>
              )}
            </div>
          </div>
        </div>

        {/* Recent Chats — Direct Inline List with Grouping */}
        <div className="flex min-h-0 flex-1 flex-col border-t border-line/60 px-3 py-1">
          <div className="flex items-center justify-between px-1.5 pb-1 pt-2">
            <div className="flex items-center gap-1.5">
              <span className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-frost-faint">
                {searchQuery.trim() ? "Search Results" : "Recent Chats"}
              </span>
              {sessions.length > 0 && (
                <span className="rounded-full bg-panel-soft px-1.5 py-0.5 font-mono text-[9.5px] font-medium tabular-nums text-frost-faint">
                  {searchQuery.trim() ? filteredSessions.length : sessions.length}
                </span>
              )}
            </div>
            {sessions.length > 0 && !selectionMode && (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => {
                    setSelectionMode(true);
                    setSelectedIds(new Set());
                  }}
                  aria-label="Select chats"
                  title="Select chats to delete"
                  className="flex h-6 items-center rounded-[6px] px-2 text-[11px] font-medium text-frost-faint hover:bg-panel-soft hover:text-frost transition cursor-pointer"
                >
                  Select
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmClearAll(true)}
                  aria-label="Clear whole history"
                  title="Clear entire chat history"
                  className="flex h-6 w-6 items-center justify-center rounded-[6px] text-frost-faint hover:bg-ember/15 hover:text-ember transition cursor-pointer"
                >
                  <GlyphTrash />
                </button>
              </div>
            )}
          </div>

          {/* Inline Clear All Confirmation */}
          {confirmClearAll && (
            <div className="mx-1 my-1.5 rounded-[10px] border border-ember/30 bg-ember/10 p-2.5 text-left anim-fade">
              <div className="flex items-center gap-1.5 text-[12px] font-semibold text-ember">
                <GlyphTrash />
                <span>Clear entire chat history?</span>
              </div>
              <div className="mt-1 text-[11px] leading-relaxed text-frost-dim">
                This will delete all {sessions.length} chats permanently. This action cannot be undone.
              </div>
              <div className="mt-2.5 flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={handleClearAll}
                  className="rounded-[6px] bg-ember px-2.5 py-1 text-[11px] font-semibold text-white transition hover:brightness-110 active:scale-95 cursor-pointer shadow-sm"
                >
                  Clear All
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmClearAll(false)}
                  className="rounded-[6px] bg-panel-soft px-2.5 py-1 text-[11px] text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95 cursor-pointer"
                >
                  Cancel
                </button>
              </div>
            </div>
          )}

          {/* Selection Mode Toolbar */}
          {selectionMode && (
            <div className="mx-1 my-1.5 rounded-[10px] border border-teal-bright/25 bg-teal-bright/8 p-2.5 text-left anim-fade">
              <div className="flex items-center justify-between">
                <label className="flex items-center gap-2 text-[11.5px] font-medium text-frost cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={filteredSessions.length > 0 && selectedIds.size === filteredSessions.length}
                    onChange={handleToggleSelectAll}
                    aria-label="Select all chats"
                    className="h-4 w-4 rounded border-line accent-teal-core cursor-pointer"
                  />
                  <span>Select All ({filteredSessions.length})</span>
                </label>
                <button
                  type="button"
                  onClick={() => {
                    setSelectionMode(false);
                    setSelectedIds(new Set());
                    setConfirmBatchDelete(false);
                  }}
                  className="rounded px-2 py-0.5 text-[11px] font-medium text-frost-faint hover:bg-panel-soft hover:text-frost transition cursor-pointer"
                >
                  Cancel
                </button>
              </div>

              {confirmBatchDelete ? (
                <div className="mt-2.5 flex items-center justify-between gap-1.5 border-t border-teal-bright/20 pt-2">
                  <span className="text-[11.5px] font-medium text-ember">
                    Delete {selectedIds.size} chat{selectedIds.size === 1 ? "" : "s"}?
                  </span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={handleBatchDelete}
                      className="rounded-[6px] bg-ember px-2.5 py-1 text-[11px] font-semibold text-white transition hover:brightness-110 active:scale-95 cursor-pointer shadow-sm"
                    >
                      Delete
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmBatchDelete(false)}
                      className="rounded-[6px] bg-panel-soft px-2.5 py-1 text-[11px] text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95 cursor-pointer"
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              ) : (
                <div className="mt-2 flex items-center justify-between gap-1.5 border-t border-teal-bright/15 pt-1.5">
                  <span className="text-[11px] font-medium text-frost-faint tabular-nums">
                    {selectedIds.size} of {filteredSessions.length} selected
                  </span>
                  <button
                    type="button"
                    disabled={selectedIds.size === 0}
                    onClick={() => setConfirmBatchDelete(true)}
                    className={`rounded-[6px] px-2.5 py-1 text-[11px] font-semibold transition ${
                      selectedIds.size === 0
                        ? "bg-panel-soft text-frost-faint cursor-not-allowed opacity-50"
                        : "bg-ember text-white hover:brightness-110 active:scale-95 cursor-pointer shadow-sm"
                    }`}
                  >
                    Delete Selected ({selectedIds.size})
                  </button>
                </div>
              )}
            </div>
          )}

          <div className="min-h-0 flex-1 overflow-y-auto no-scrollbar space-y-3 pr-0.5 pt-1">
            {filteredSessions.length === 0 ? (
              <div className="flex flex-col items-center justify-center py-8 text-center px-2">
                <span className="grid h-8 w-8 place-items-center rounded-full bg-panel-soft text-frost-faint mb-2">
                  <GlyphNexus />
                </span>
                <span className="text-[12px] font-medium text-frost-dim">
                  {searchQuery ? "No matching chats" : "No conversations yet"}
                </span>
                <span className="text-[10.5px] text-frost-faint mt-0.5">
                  {searchQuery ? "Try a different search query" : "Start chatting to see history here"}
                </span>
              </div>
            ) : (
              grouped.map(([groupLabel, items]) => (
                <div key={groupLabel} className="space-y-1">
                  {!searchQuery.trim() && (
                    <div className="px-2 pt-1 pb-0.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-frost-faint/80">
                      {groupLabel}
                    </div>
                  )}
                  <div className="space-y-0.5">
                    {items.map((it) => {
                      const active = it.id === s?.sessionId;
                      const isSelected = selectedIds.has(it.id);
                      return (
                        <div
                          key={it.id}
                          onClick={selectionMode ? () => toggleSelectItem(it.id) : undefined}
                          className={`group relative flex items-center justify-between rounded-[10px] px-2.5 py-1.5 text-left transition ${
                            selectionMode
                              ? isSelected
                                ? "bg-teal-bright/18 border border-teal-bright/40 text-frost cursor-pointer"
                                : "text-frost-dim hover:bg-panel-soft hover:text-frost border border-transparent cursor-pointer"
                              : active
                                ? "bg-teal-bright/12 border border-teal-bright/25 text-frost shadow-sm"
                                : "text-frost-dim hover:bg-panel-soft hover:text-frost border border-transparent"
                          }`}
                        >
                          {selectionMode ? (
                            <div className="flex w-full items-center gap-2.5 py-0.5">
                              <input
                                type="checkbox"
                                checked={isSelected}
                                onChange={() => toggleSelectItem(it.id)}
                                onClick={(e) => e.stopPropagation()}
                                aria-label={`Select chat "${it.title}"`}
                                className="h-4 w-4 rounded border-line accent-teal-core cursor-pointer shrink-0"
                              />
                              <div className="min-w-0 flex-1">
                                <span className={`truncate text-[12.5px] block ${isSelected ? "font-semibold text-frost" : "font-medium text-frost/90"}`}>
                                  {it.title || "Untitled Session"}
                                </span>
                                <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-frost-faint">
                                  <span className="font-mono text-[9.5px] uppercase tracking-wide opacity-80">{it.mode || "code"}</span>
                                  <span className="text-[6px]">●</span>
                                  <span>{it.messageCount} turns</span>
                                  <span className="ml-auto text-[10px] opacity-75">{timeAgo(it.updatedAt)}</span>
                                </div>
                              </div>
                            </div>
                          ) : confirmDeleteId === it.id ? (
                            <div className="flex w-full items-center justify-between gap-1.5 py-0.5">
                              <span className="truncate text-[11px] font-medium text-ember">Delete chat?</span>
                              <div className="flex items-center gap-1 shrink-0">
                                <button
                                  type="button"
                                  onClick={(e) => confirmDelete(it.id, e)}
                                  className="rounded-[6px] bg-ember px-2 py-0.5 text-[10.5px] font-semibold text-white transition hover:brightness-110 active:scale-95"
                                >
                                  Delete
                                </button>
                                <button
                                  type="button"
                                  onClick={(e) => { e.stopPropagation(); setConfirmDeleteId(null); }}
                                  className="rounded-[6px] bg-panel-soft px-2 py-0.5 text-[10.5px] text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95"
                                >
                                  Cancel
                                </button>
                              </div>
                            </div>
                          ) : renamingId === it.id ? (
                            <form
                              onSubmit={(e) => { e.preventDefault(); commitRename(it.id); }}
                              className="flex w-full items-center gap-1 py-0.5"
                            >
                              <input
                                type="text"
                                autoFocus
                                value={renameTitle}
                                onChange={(e) => setRenameTitle(e.target.value)}
                                onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setRenamingId(null); } }}
                                onBlur={() => commitRename(it.id)}
                                className="min-w-0 flex-1 rounded-[6px] border border-teal-bright/60 bg-surface-inset px-2 py-0.5 text-[12px] text-frost outline-none focus:ring-1 focus:ring-teal-bright/40"
                              />
                            </form>
                          ) : (
                            <>
                              <button
                                type="button"
                                onClick={() => !active && loadSession(it.id)}
                                onDoubleClick={(e) => startRename(it, e)}
                                className="min-w-0 flex-1 text-left outline-none cursor-pointer"
                                aria-current={active ? "true" : undefined}
                                title={it.title}
                              >
                                <div className="flex items-center gap-2">
                                  {active ? (
                                    <span className="h-3 w-1 rounded-full bg-teal-bright shrink-0" aria-hidden="true" />
                                  ) : (
                                    <span className="h-1.5 w-1.5 rounded-full bg-frost-faint/40 shrink-0" aria-hidden="true" />
                                  )}
                                  <span className={`truncate text-[12.5px] ${active ? "font-semibold text-frost" : "font-medium text-frost/90"}`}>
                                    {it.title || "Untitled Session"}
                                  </span>
                                </div>
                                <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-frost-faint pl-3">
                                  <span className="font-mono text-[9.5px] uppercase tracking-wide opacity-80">{it.mode || "code"}</span>
                                  <span className="text-[6px]">●</span>
                                  <span>{it.messageCount} turns</span>
                                  <span className="ml-auto text-[10px] opacity-75">{timeAgo(it.updatedAt)}</span>
                                </div>
                              </button>
                              <div className="flex items-center gap-0.5 shrink-0 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                                <button
                                  type="button"
                                  onClick={(e) => startRename(it, e)}
                                  aria-label={`Rename chat "${it.title.slice(0, 20)}"`}
                                  title="Rename chat"
                                  className="rounded-[6px] p-1 text-frost-faint hover:bg-panel-hover hover:text-frost transition"
                                >
                                  <GlyphEdit />
                                </button>
                                <button
                                  type="button"
                                  onClick={(e) => { e.stopPropagation(); setConfirmDeleteId(it.id); }}
                                  aria-label={`Delete chat "${it.title.slice(0, 20)}"`}
                                  title="Delete chat"
                                  className="rounded-[6px] p-1 text-frost-faint hover:bg-ember/15 hover:text-ember transition"
                                >
                                  <GlyphTrash />
                                </button>
                              </div>
                            </>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              ))
            )}
          </div>
        </div>

        {/* Simplified Workspace & Tools */}
        <div className="border-t border-line/60 pt-1 pb-1">
          <DockGroup title="Workspace">
            <DockButton
              icon={<GlyphWorkspace />}
              label={workspaceOpen ? "Workspace (open)" : "Workspace"}
              kbd="⌘W"
              active={workspaceOpen}
              tone="teal"
              onClick={() => setWorkspacePanelOpen(!workspaceOpen)}
            />
            <DockButton
              icon={<GlyphScratchpad />}
              label="Scratchpad"
              title="Toggle Scratchpad (⌘\)"
              kbd="⌘\"
              tone="amber"
              onClick={() => setScratchpadOpen(!useNexus.getState().scratchpadOpen)}
            />
            <DockRow
              icon={<GlyphGit />}
              label={s?.gitBranch ?? "No git branch"}
              tone="teal"
              mono
              onClick={() => setGitModalOpen(!gitModalOpen)}
            />
            {codexCode && (
              <DockButton
                icon={<span className="text-[12px]">🎨</span>}
                label={codexOpen ? "Canvas (active)" : "Canvas"}
                tone="cyan"
                onClick={() => setCodexOpen(!codexOpen)}
              />
            )}
            <TodoDockRow />
            <GoalDockRow />
            {/* More Tools Dropdown using ShadCN */}
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <button
                  type="button"
                  className="spring-press flex h-8 w-full items-center gap-2 rounded-[10px] px-2.5 text-[12px] font-medium text-frost-dim transition hover:bg-panel-soft hover:text-frost cursor-pointer"
                >
                  <span className="grid h-5.5 w-5.5 place-items-center rounded-[7px] bg-panel-soft text-frost-dim">
                    <GlyphTools />
                  </span>
                  <span className="min-w-0 flex-1 truncate text-left">More Tools</span>
                  <span className="text-[10px] text-frost-faint">▾</span>
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent
                side="right"
                align="end"
                sideOffset={8}
                className="w-56 glass border border-line p-1.5 shadow-xl z-50 rounded-[14px]"
              >
                <DropdownMenuItem
                  onClick={() => setComputeModalOpen(true)}
                  className="flex items-center justify-between gap-2 cursor-pointer text-[12px] rounded-[8px] px-2.5 py-1.5"
                >
                  <span className="flex items-center gap-2">
                    <GlyphCompute />
                    <span>Compute Workbench</span>
                  </span>
                  <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[9.5px] text-frost-faint border border-line">⌘U</kbd>
                </DropdownMenuItem>
                <DropdownMenuItem
                  onClick={() => setStatsModalOpen(true)}
                  className="flex items-center justify-between gap-2 cursor-pointer text-[12px] rounded-[8px] px-2.5 py-1.5"
                >
                  <span className="flex items-center gap-2">
                    <GlyphStats />
                    <span>Session Stats</span>
                  </span>
                  <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[9.5px] text-frost-faint border border-line">⌘S</kbd>
                </DropdownMenuItem>
                <DropdownMenuItem
                  onClick={() => setExportModalOpen(true)}
                  className="flex items-center justify-between gap-2 cursor-pointer text-[12px] rounded-[8px] px-2.5 py-1.5"
                >
                  <span className="flex items-center gap-2">
                    <GlyphExport />
                    <span>Export Transcript</span>
                  </span>
                  <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[9.5px] text-frost-faint border border-line">⌘E</kbd>
                </DropdownMenuItem>
                <DropdownMenuItem
                  onClick={() => setTemplatesModalOpen(true)}
                  className="flex items-center justify-between gap-2 cursor-pointer text-[12px] rounded-[8px] px-2.5 py-1.5"
                >
                  <span className="flex items-center gap-2">
                    <GlyphTemplates />
                    <span>Domain Templates</span>
                  </span>
                  <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[9.5px] text-frost-faint border border-line">⌘T</kbd>
                </DropdownMenuItem>
                <DropdownMenuItem
                  onClick={toggleTheme}
                  aria-label="Toggle light and dark appearance"
                  className="flex items-center justify-between gap-2 cursor-pointer text-[12px] rounded-[8px] px-2.5 py-1.5"
                >
                  <span className="flex items-center gap-2">
                    {isDark ? <GlyphSun /> : <GlyphMoon />}
                    <span>{isDark ? "Light Appearance" : "Dark Appearance"}</span>
                  </span>
                  <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[9.5px] text-frost-faint border border-line">⇧⌘D</kbd>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </DockGroup>
        </div>
      </nav>

      {/* Footer */}
      <footer className="mt-auto shrink-0 flex items-center justify-between border-t border-line px-3.5 py-2.5 bg-ink-950/40">
        <div className="flex items-center gap-2 pl-0.5">
          <span className="h-2 w-2 rounded-full bg-mint animate-pulse" />
          <span className="text-[11.5px] font-medium text-frost-faint select-none">Ready</span>
        </div>
        <div className="flex items-center gap-1">
          <DockButton
            icon={<GlyphKeyboard />}
            label="Shortcuts"
            title="Keyboard Shortcuts (?)"
            kbd="?"
            tone="frost-dim"
            iconOnly
            onClick={() => setShortcutsModalOpen(true)}
          />
          <DockButton
            icon={<GlyphExit />}
            label="Sign Out"
            title="Sign Out"
            tone="ember"
            iconOnly
            onClick={() => {
              void api.logout();
            }}
          />
        </div>
      </footer>
    </aside>
  );
}

const MODE_TONE: Record<string, string> = {
  code: "text-teal-bright bg-teal-bright/12",
  architect: "text-violet-frost bg-violet-frost/12",
  debug: "text-ember bg-ember/12",
  general: "text-teal-bright bg-teal-bright/12",
  creative: "text-violet-frost bg-violet-frost/12",
  medical: "text-teal-bright bg-teal-bright/12",
  tutor: "text-amber-hint bg-amber-hint/12",
};

/* ── Dock primitives �─────────────────────────────────────────────────── */

type DockTone = "teal" | "amber" | "violet" | "cyan" | "ember" | "frost-dim" | "green" | "blue";

const TONE_CLASS: Record<DockTone, string> = {
  teal: "text-teal-bright bg-teal-bright/12",
  amber: "text-amber-hint bg-amber-hint/12",
  violet: "text-violet-frost bg-violet-frost/12",
  cyan: "text-teal-bright bg-teal-bright/12",
  ember: "text-ember bg-ember/12",
  "frost-dim": "text-frost-dim bg-panel-soft",
  green: "text-mint bg-mint/12",
  blue: "text-teal-bright bg-teal-bright/12",
};

function DockGroup({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="mt-1 px-3">
      <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-[0.14em] text-frost-faint">{title}</div>
      <div className="flex flex-col gap-0.5">{children}</div>
    </div>
  );
}

function DockButton({
  icon,
  label,
  kbd,
  tone = "teal",
  active,
  primary,
  disabled,
  badge,
  trailing,
  title,
  ariaLabel,
  iconOnly,
  onClick,
}: {
  icon: React.ReactNode;
  label: string;
  kbd?: string;
  tone?: DockTone;
  active?: boolean;
  primary?: boolean;
  disabled?: boolean;
  badge?: string;
  trailing?: React.ReactNode;
  title?: string;
  ariaLabel?: string;
  iconOnly?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={title ?? label}
      aria-label={ariaLabel ?? label}
      aria-current={active ? "page" : undefined}
      className={`spring-press flex h-8 items-center ${
        iconOnly ? "w-8 justify-center rounded-[8px]" : "w-full gap-2 rounded-[10px] px-2.5 text-[12.5px]"
      } font-medium transition ${
        active
          ? "bg-teal-bright/12 text-teal-bright shadow-sm"
          : "text-frost-dim hover:bg-panel-soft hover:text-frost"
      } ${primary ? "bg-teal-core text-white shadow-send hover:brightness-110" : ""} ${disabled ? "cursor-not-allowed opacity-50" : ""}`}
    >
      <span className={`grid h-5.5 w-5.5 place-items-center rounded-[7px] ${TONE_CLASS[tone]}`}>{icon}</span>
      {!iconOnly && (
        <>
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {badge && <span className="rounded-full bg-panel-hover px-2 py-0.5 text-[10px] font-semibold tabular-nums text-frost-dim">{badge}</span>}
          {kbd && <span className="hidden text-[10px] text-frost-faint lg:inline">{kbd}</span>}
          {trailing}
        </>
      )}
    </button>
  );
}

function DockRow({
  icon,
  label,
  tone,
  mono,
  title,
  onClick,
}: {
  icon: React.ReactNode;
  label: string;
  tone?: DockTone | string;
  mono?: boolean;
  title?: string;
  onClick?: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title ?? label}
      aria-label={title ?? label}
      className="group flex h-8 items-center gap-2 rounded-[10px] px-2.5 text-[12px] text-frost-dim transition hover:bg-panel-soft hover:text-frost"
    >
      <span className={`grid h-5.5 w-5.5 place-items-center rounded-[7px] ${typeof tone === "string" ? tone : TONE_CLASS[tone ?? "frost-dim"]}`}>{icon}</span>
      <span className={`min-w-0 flex-1 truncate ${mono ? "font-mono text-[11px]" : ""}`}>{label}</span>
    </button>
  );
}

function TodoDockRow() {
  const todos = useNexus((x) => x.session?.todos);
  const done = todos?.filter((t) => t.status === "completed").length ?? 0;
  const total = todos?.length ?? 0;
  const remaining = total - done;
  const visible = todos
    ? [...todos.filter((t) => t.status === "in_progress"), ...todos.filter((t) => t.status === "pending")].slice(0, 2)
    : [];
  return (
    <button
      type="button"
      onClick={() => useNexus.getState().setWorkspacePanelOpen(true)}
      aria-label={`Workspace panel — ${done}/${total} tasks done`}
      className="flex h-8 items-center gap-2 rounded-[10px] px-2.5 text-[12px] text-frost-dim transition hover:bg-panel-soft hover:text-frost"
    >
      <span className="grid h-5.5 w-5.5 place-items-center rounded-[7px] bg-panel-soft text-teal-bright">
        <GlyphChecklist />
      </span>
      <span className="min-w-0 flex-1 truncate">{total ? `Tasks ${done}/${total}` : "Tasks"}</span>
      {remaining > 0 && <span className="rounded-full bg-teal-bright/15 px-2 py-0.5 font-medium tabular-nums text-teal-bright">{remaining}</span>}
      {visible.length > 0 && (
        <span className="text-[10.5px] text-frost-faint truncate">{visible[0].status === "in_progress" ? visible[0].activeForm : visible[0].content}</span>
      )}
    </button>
  );
}

function GoalDockRow() {
  const goal = useNexus((x) => x.session?.goal ?? null);
  const live = goal && ["planning", "running", "verifying"].includes(goal.status);
  if (!goal) return null;
  const progress = goal.steps.length ? goal.steps.filter((s) => s.status === "completed").length / goal.steps.length : 0;
  return (
    <button
      type="button"
      onClick={() => undefined}
      aria-label={`Goal progress — ${goal.objective.slice(0, 40)}`}
      className={`flex h-8 items-center gap-2 rounded-[10px] px-2.5 text-[12px] transition ${live ? "bg-violet-frost/10 text-frost-dim" : "text-frost-dim"}`}
    >
      <span className="grid h-5.5 w-5.5 place-items-center rounded-[7px] bg-violet-frost/15 text-violet-frost">
        <GlyphCompass />
      </span>
      <span className="min-w-0 flex-1 truncate" title={goal.objective}>
        {goal.objective}
      </span>
      <span className="rounded-full bg-teal-bright/15 px-2 py-0.5 font-medium tabular-nums text-teal-bright">
        {Math.round(progress * 100)}%
      </span>
      {live && <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-violet-frost" />}
    </button>
  );
}

function ThemeDockButton({ iconOnly }: { iconOnly?: boolean } = {}) {
  const root = typeof document !== "undefined" ? document.documentElement.getAttribute("data-theme") : "light";
  const toggle = () => {
    const next = root === "dark" ? "light" : "dark";
    const r = document.documentElement;
    r.dataset.theme = next;
    r.style.colorScheme = next;
    try { localStorage.setItem("nexus-theme", next); } catch {}
    const themeColor = next === "dark" ? "#0a0a0c" : "#fbfbfd";
    document
      .querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')
      .forEach((meta) => {
        meta.content = themeColor;
      });
  };
  return (
    <DockButton
      icon={root === "dark" ? <GlyphSun /> : <GlyphMoon />}
      label={root === "dark" ? "Light mode" : "Dark mode"}
      title="Toggle light and dark appearance"
      ariaLabel="Toggle light and dark appearance"
      tone="frost-dim"
      iconOnly={iconOnly}
      onClick={toggle}
    />
  );
}

function shortModel(name: string): string {
  if (!name) return "…";
  if (/lite/i.test(name)) return "Flash Lite";
  return name.replace(/^Gemini\s*/i, "").trim() || name;
}

/* ── Glyphs ────────────────────────────────────────────────────────────── */

function BrandMark() {
  return (
    <div className="grid h-8 w-8 shrink-0 place-items-center rounded-[10px] bg-gradient-to-br from-[#004080] via-[#003366] to-[#000000] text-white shadow-[0_2px_8px_rgba(0,0,0,0.3)]">
      <GlyphNexus />
    </div>
  );
}

function GlyphNexus() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none">
      <path
        d="M8 1.5 14.5 5.2v5.6L8 14.5 1.5 10.8V5.2L8 1.5Z"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <circle cx="8" cy="8" r="1.8" fill="currentColor" />
    </svg>
  );
}

function GlyphPlus() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
      <path d="M8 2.5v11M2.5 8h11" />
    </svg>
  );
}

function GlyphSearch() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function GlyphGit() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round">
      <circle cx="4.5" cy="3.5" r="1.8" />
      <circle cx="4.5" cy="12.5" r="1.8" />
      <circle cx="11.5" cy="6.5" r="1.8" />
      <path d="M4.5 5.3v5.4M6.3 6.5h3.4c1 0 1.8.8 1.8 1.8v.2" />
    </svg>
  );
}

function GlyphBrain() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M6.5 2A2.5 2.5 0 0 0 4 4.5c-1 .4-1.8 1.3-1.8 2.6 0 .8.3 1.5.9 2-.3.5-.4 1-.4 1.5 0 1.4 1.1 2.4 2.5 2.4h1.3V2Zm3 0A2.5 2.5 0 0 1 12 4.5c1 .4 1.8 1.3 1.8 2.6 0 .8-.3 1.5-.9 2 .3.5.4 1 .4 1.5 0 1.4-1.1 2.4-2.5 2.4H9.5V2Z" />
    </svg>
  );
}

function GlyphModel() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <rect x="3.5" y="3.5" width="9" height="9" rx="2" />
      <path d="M6 1.5v2M10 1.5v2M6 12.5v2M10 12.5v2M1.5 6h2M1.5 10h2M12.5 6h2M12.5 10h2" />
    </svg>
  );
}

function GlyphBolt() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8.5 1.5 4 9h3l-.5 5.5L11 7H8l.5-5.5Z" />
    </svg>
  );
}

function GlyphWorkspace() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2 2.5 8 8 14l5.5-6H8Z" />
    </svg>
  );
}

function GlyphChecklist() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4 2h7a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1Z" />
      <path d="m5 7 1.4 1.4L9 5" />
    </svg>
  );
}

function GlyphCompass() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="8" cy="8" r="6.2" />
      <path d="m10.4 5.6-1.5 3.3-3.3 1.5 1.5-3.3 3.3-1.5Z" />
    </svg>
  );
}

function GlyphScratchpad() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 5.5V3a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-3" />
    </svg>
  );
}

function GlyphCompute() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <rect x="2.5" y="2.5" width="11" height="11" rx="2" />
      <path d="M5.5 6.5h1M7 6.5h1M8.5 10h3" />
    </svg>
  );
}

function GlyphStats() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 14V10M8 14V6M13 14v-3" />
    </svg>
  );
}

function GlyphExport() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 10.5V3m0 0 3 3M8 3 5 6" />
      <path d="M3 10v2.5A1 1 0 0 0 4 14h8a1 1 0 0 0 1-1V10" />
    </svg>
  );
}

function GlyphTemplates() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4.5 4h7a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z" />
      <path d="M7 2h5a1 1 0 0 1 1 1v1H7V2Z" />
    </svg>
  );
}

function GlyphTools() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M10.5 2.5a3.5 3.5 0 0 0-4.3 4.3L1.5 11.5a1.4 1.4 0 0 0 2 2l4.7-4.7a3.5 3.5 0 0 0 4.3-4.3l-2.2 2.2-1.6-1.6 2.2-2.2Z" />
    </svg>
  );
}

function GlyphHelp() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2.5c-3 0-5.5 2.2-5.5 4.8 0 1.5.8 2.9 2 3.8v1.3l2.4-1.4c.5.2 1 .3 1.5.3 3 0 5.5-2.2 5.5-4.8S11 4.5 8 4.5Z" />
    </svg>
  );
}

function GlyphKeyboard() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <rect x="2" y="3.5" width="12" height="9" rx="2" />
      <path d="M4.5 6.5h.01M7 6.5h.01M9.5 6.5h.01M12 6.5h.01M5 9.5h6" />
    </svg>
  );
}

function GlyphSun() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="8" cy="8" r="3.5" />
      <path d="M8 2v1.2M8 12.8v1.2M2 8h1.2M12.8 8h1.2M4.2 4.2l.85-.85M10.95 10.95l.85.85M4.2 11.8l-.85.85M10.95 4.2l-.85-.85" />
    </svg>
  );
}

function GlyphMoon() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M11.5 5.2a5 5 0 0 1-4.5 4.7 6.5 6.5 0 1 0 4.5-4.7Z" />
    </svg>
  );
}

function GlyphExit() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M6 2h6v12H6V2ZM2 8l3-3m-3 3 3 3" />
    </svg>
  );
}

function GlyphSidebarClose() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="2" y="2.5" width="12" height="11" rx="2" />
      <path d="M6 2.5v11M10 6l-2 2 2 2" />
    </svg>
  );
}

function GlyphEdit() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M11.5 2.5a1.8 1.8 0 0 1 2.5 2.5L5.5 13.5 2 14.5l1-3.5 8.5-8.5Z" />
    </svg>
  );
}

function GlyphTrash() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" aria-hidden="true">
      <path d="M2.5 4h11M5.5 4V2.8c0-.4.4-.8.8-.8h3.4c.4 0 .8.4.8.8V4M4 4l.6 8.4c0 .9.7 1.6 1.6 1.6h3.6c.9 0 1.6-.7 1.6-1.6L12 4" />
    </svg>
  );
}

function groupSessions(sessions: StoredSessionSummary[]): [string, StoredSessionSummary[]][] {
  const now = Date.now();
  const dayMs = 86_400_000;
  const today: StoredSessionSummary[] = [];
  const yesterday: StoredSessionSummary[] = [];
  const prev7Days: StoredSessionSummary[] = [];
  const older: StoredSessionSummary[] = [];

  for (const s of sessions) {
    const time = new Date(s.updatedAt || 0).getTime();
    const diff = now - time;
    if (diff < dayMs) {
      today.push(s);
    } else if (diff < 2 * dayMs) {
      yesterday.push(s);
    } else if (diff < 7 * dayMs) {
      prev7Days.push(s);
    } else {
      older.push(s);
    }
  }

  const result: [string, StoredSessionSummary[]][] = [];
  if (today.length > 0) result.push(["Today", today]);
  if (yesterday.length > 0) result.push(["Yesterday", yesterday]);
  if (prev7Days.length > 0) result.push(["Previous 7 Days", prev7Days]);
  if (older.length > 0) result.push(["Older", older]);
  return result;
}

function timeAgo(iso: string): string {
  if (!iso) return "";
  const age = Date.now() - new Date(iso).getTime();
  const min = Math.floor(age / 60_000);
  if (min < 1) return "just now";
  if (min < 60) return `${min}m ago`;
  const h = Math.floor(min / 60);
  if (h < 24) return `${h}h ago`;
  const d = Math.floor(h / 24);
  if (d <= 3) return `${d}d ago`;
  return new Date(iso).toLocaleDateString([], { month: "short", day: "numeric" });
}

export type { StoredSessionSummary };

/* ── Exported badge chip (used by Turns) ────────────────────────────────── */

export function Chip({ icon, label }: { icon: string; label: string }) {
  return (
    <Badge variant="secondary" className="inline-flex max-w-full items-center gap-1.5 truncate border border-line bg-panel-soft/80 px-2.5 py-1 text-[11px] font-medium text-frost-dim backdrop-blur-md transition-colors hover:bg-panel-hover hover:text-frost">
      <span className="shrink-0 text-teal-bright">{icon}</span>
      <span className="truncate">{label}</span>
    </Badge>
  );
}
