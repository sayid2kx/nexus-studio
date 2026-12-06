"use client";

import { useEffect, useMemo, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import type { StoredSessionSummary } from "@/types/wire";
import { Search, Plus, Trash2, Edit2, Check, X } from "lucide-react";

export default function SessionsView() {
  const session = useNexus((x) => x.session);
  const currentId = session?.sessionId;
  const sessions = session?.sessions ?? [];
  const [query, setQuery] = useState("");
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [deletingId, setDeletingId] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return sessions;
    return sessions.filter(
      (s) => s.title.toLowerCase().includes(q) || s.id.toLowerCase().includes(q),
    );
  }, [sessions, query]);

  const grouped = useMemo(() => {
    const buckets = new Map<string, StoredSessionSummary[]>();
    const now = Date.now();
    const dayMs = 86_400_000;
    for (const it of filtered) {
      const age = now - new Date(it.updatedAt).getTime();
      const label =
        age < dayMs ? "Today" : age < 7 * dayMs ? "This week" : age < 30 * dayMs ? "This month" : "Older";
      const b = buckets.get(label);
      if (b) b.push(it);
      else buckets.set(label, [it]);
    }
    return [...buckets.entries()];
  }, [filtered]);

  const handleSelect = (id: string) => {
    if (id === currentId) return;
    void api
      .loadSession(id)
      .then(() => resyncState())
      .catch((e: unknown) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const handleStartRename = (s: StoredSessionSummary, e: React.MouseEvent) => {
    e.stopPropagation();
    setRenamingId(s.id);
    setRenameValue(s.title);
  };

  const handleSaveRename = (id: string) => {
    const next = renameValue.trim();
    if (!next) {
      setRenamingId(null);
      return;
    }
    setRenamingId(null);
    void api
      .renameSession(id, next)
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const handleDelete = (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setDeletingId(null);
    void api
      .deleteSession(id)
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col p-3 space-y-3">
      {/* Search Header */}
      <div className="relative">
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search sessions…"
          className="h-8 w-full rounded-md border border-field-edge bg-surface-2 pl-8 pr-3 text-xs text-fg placeholder:text-fg-subtle outline-none focus:border-live"
        />
        <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 text-fg-subtle" />
      </div>

      {/* Sessions List */}
      <div className="min-h-0 flex-1 overflow-y-auto space-y-4">
        {grouped.length === 0 ? (
          <div className="rounded-lg border border-line bg-surface-2 p-6 text-center">
            <p className="text-xs text-fg-muted">No sessions found</p>
          </div>
        ) : (
          grouped.map(([groupLabel, items]) => (
            <div key={groupLabel} className="space-y-1">
              <div className="px-2 text-2xs font-medium text-fg-subtle uppercase tracking-wider">
                {groupLabel}
              </div>
              <div className="space-y-0.5">
                {items.map((it) => {
                  const isActive = it.id === currentId;
                  const isRenaming = renamingId === it.id;
                  const isDeleting = deletingId === it.id;

                  return (
                    <div
                      key={it.id}
                      onClick={() => !isRenaming && handleSelect(it.id)}
                      className={`group relative flex items-center justify-between rounded-md px-2.5 py-2 text-xs transition cursor-pointer ${
                        isActive
                          ? "bg-surface-2 text-fg font-medium"
                          : "text-fg-muted hover:bg-surface-2/60 hover:text-fg"
                      }`}
                    >
                      {/* Active indicator */}
                      {isActive && (
                        <span className="absolute left-0 top-1.5 bottom-1.5 w-0.5 rounded-full bg-live" />
                      )}

                      {isRenaming ? (
                        <div className="flex w-full items-center gap-1.5" onClick={(e) => e.stopPropagation()}>
                          <input
                            type="text"
                            autoFocus
                            value={renameValue}
                            onChange={(e) => setRenameValue(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") handleSaveRename(it.id);
                              if (e.key === "Escape") {
                                e.preventDefault();
                                e.stopPropagation();
                                setRenamingId(null);
                              }
                            }}
                            className="h-6 flex-1 rounded border border-field-edge bg-surface-1 px-1.5 text-xs text-fg"
                          />
                          <button
                            onClick={() => handleSaveRename(it.id)}
                            className="p-1 text-ok hover:opacity-80"
                          >
                            <Check size={13} />
                          </button>
                          <button
                            onClick={() => setRenamingId(null)}
                            className="p-1 text-fg-subtle hover:text-fg"
                          >
                            <X size={13} />
                          </button>
                        </div>
                      ) : isDeleting ? (
                        <div className="flex w-full items-center justify-between gap-2" onClick={(e) => e.stopPropagation()}>
                          <span className="text-2xs text-err font-medium truncate">Delete session?</span>
                          <div className="flex items-center gap-1 shrink-0">
                            <button
                              onClick={(e) => handleDelete(it.id, e)}
                              className="rounded bg-err px-2 py-0.5 text-2xs font-semibold text-primary-fg hover:opacity-90"
                            >
                              Delete
                            </button>
                            <button
                              onClick={() => setDeletingId(null)}
                              className="rounded bg-surface-3 px-2 py-0.5 text-2xs text-fg hover:bg-surface-2"
                            >
                              Cancel
                            </button>
                          </div>
                        </div>
                      ) : (
                        <>
                          <div className="min-w-0 flex-1 pr-2">
                            <span className="truncate block">{it.title || "Untitled Session"}</span>
                            <span className="text-2xs text-fg-subtle">
                              {it.messageCount} turns · {timeAgo(it.updatedAt)}
                            </span>
                          </div>

                          <div className="hidden group-hover:flex items-center gap-1 shrink-0">
                            <button
                              onClick={(e) => handleStartRename(it, e)}
                              className="p-1 text-fg-subtle hover:text-fg rounded hover:bg-surface-3 transition"
                              title="Rename session"
                            >
                              <Edit2 size={12} />
                            </button>
                            <button
                              onClick={(e) => {
                                e.stopPropagation();
                                setDeletingId(it.id);
                              }}
                              className="p-1 text-fg-subtle hover:text-err rounded hover:bg-surface-3 transition"
                              title="Delete session"
                            >
                              <Trash2 size={12} />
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
  );
}

function timeAgo(iso: string): string {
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
