"use client";

// Chats vault — modern glass sheet with live search, grouped time buckets,
// and confirm-before-delete. Opened by /sessions, ⌘L, or the Rail.

import { useEffect, useMemo, useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus, pushToast } from "@/lib/store";
import type { StoredSessionSummary } from "@/types/wire";
import { fmtTokens } from "./Rail";
import { useModalFocus } from "@/lib/use-modal-focus";

export function openVault() {
  useNexus.getState().setVault(true);
}

export default function Sessions() {
  const open = useNexus((x) => x.vault);
  const session = useNexus((f) => f.session);
  const cached = session?.sessions ?? [];
  const [fresh, setFresh] = useState<StoredSessionSummary[] | null>(null);
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [prevQuery, setPrevQuery] = useState(query);
  if (prevQuery !== query) {
    setPrevQuery(query);
    setSelectedIndex(0);
  }
  const [renaming, setRenaming] = useState<string | null>(null);
  const [draftTitle, setDraftTitle] = useState("");
  const [confirming, setConfirming] = useState<string | null>(null);
  const vaultRef = useModalFocus<HTMLDivElement>(open ? "vault" : null);

  useEffect(() => {
    if (!open) return;
    api
      .sessions()
      .then((r) => setFresh(r.sessions))
      .catch(() => undefined);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !renaming && !confirming) {
        e.preventDefault();
        e.stopImmediatePropagation();
        useNexus.getState().setVault(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, renaming, confirming]);

  const busy = session?.busy ?? false;
  const current = session?.sessionId;
  const list = fresh ?? cached;
  const refresh = () => void resyncState().catch(() => undefined);
  const grouped = useMemo(() => group(filter(list, query)), [list, query]);
  const flatItems = useMemo(() => grouped.flatMap(([, items]) => items), [grouped]);

  // Scroll active item into view
  useEffect(() => {
    if (flatItems.length > 0 && open) {
      const el = document.querySelector(`[data-session-index="${selectedIndex}"]`);
      el?.scrollIntoView({ block: "nearest" });
    }
  }, [selectedIndex, flatItems.length, open]);

  if (!open) return null;

  const close = () => {
    setRenaming(null);
    setConfirming(null);
    useNexus.getState().setVault(false);
  };

  const load = (id: string) => {
    if (busy) {
      pushToast("Nexus is busy — please stop the turn first");
      return;
    }
    void api
      .loadSession(id)
      .then(() => {
        close();
        refresh();
      })
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const onSearchKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (flatItems.length > 0) setSelectedIndex((prev) => (prev + 1) % flatItems.length);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (flatItems.length > 0) setSelectedIndex((prev) => (prev - 1 + flatItems.length) % flatItems.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (flatItems.length > 0 && flatItems[selectedIndex]) load(flatItems[selectedIndex].id);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 grid place-items-center bg-overlay backdrop-blur-md p-4 anim-fade"
      role="dialog"
      aria-modal="true"
      aria-label="Chats vault"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div
        ref={vaultRef}
        tabIndex={-1}
        className="glass glass-card flex max-h-[82dvh] w-full max-w-[38rem] flex-col overflow-hidden rounded-[26px] shadow-2xl anim-sheet outline-none"
      >
        {/* Header with search */}
        <div className="flex items-start gap-3 border-b border-line bg-panel-soft/40 px-5 py-4">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[13px] bg-teal-bright/12 text-[18px] text-teal-bright">
            <GlyphChat />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h2 className="text-[15px] font-semibold tracking-[-0.02em] text-frost">Chats</h2>
              <span className="rounded-full bg-panel-hover px-2.5 py-0.5 text-[10.5px] font-semibold tabular-nums text-frost-dim">
                {list.length}
              </span>
            </div>
            <div className="mt-0.5 text-[10.5px] text-frost-faint">
              {query ? `${flatItems.length} of ${list.length} chats · ↑↓ navigate, ↵ open` : "Search or open any conversation"}
            </div>
          </div>
          <button onClick={close} aria-label="Close chats vault" className="grid h-7 w-7 place-items-center rounded-full text-frost-dim transition hover:bg-panel-soft hover:text-frost">
            ✕
          </button>
        </div>

        {/* Search field */}
        <div className="relative flex items-center gap-2.5 border-b border-line bg-surface-inset px-5 py-3">
          <GlyphSearch />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={onSearchKeyDown}
            placeholder="Search all conversations…"
            className="min-w-0 flex-1 bg-transparent text-[13px] text-frost outline-none placeholder:text-frost-faint"
          />
          {query && (
            <button onClick={() => setQuery("")} aria-label="Clear search" className="text-[11px] font-medium text-frost-faint transition hover:text-frost">
              Clear
            </button>
          )}
          <span className="hidden text-[10.5px] text-frost-faint lg:block">
            <kbd className="kbd">↑↓</kbd> <kbd className="kbd">↵</kbd>
          </span>
        </div>

        {/* Sessions list */}
        <div className="min-h-0 flex-1 overflow-y-auto p-2.5">
          {(() => {
            let idx = 0;
            return grouped.map(([label, items]) => {
              const startIdx = idx;
              return (
                <section key={label} className="mb-3">
                  <div className="px-3 pb-1.5 pt-2 text-[10.5px] font-semibold uppercase tracking-[0.12em] text-frost-faint">
                    {label}
                  </div>
                  <div className="space-y-1">
                    {items.map((it, i) => {
                      const itemIdx = startIdx + i;
                      idx++;
                      const active = it.id === current;
                      const isSelected = itemIdx === selectedIndex;
                      return (
                        <div
                          key={it.id}
                          data-session-index={itemIdx}
                          className={`group flex items-center gap-3 rounded-[13px] px-3.5 py-3 transition ${
                            isSelected
                              ? "bg-teal-bright/14 text-frost font-medium"
                              : active
                                ? "bg-teal-bright/8 text-frost font-medium"
                                : "hover:bg-panel-soft text-frost-dim"
                          }`}
                        >
                          <div className="grid h-8 w-8 shrink-0 place-items-center rounded-[10px] bg-panel-soft text-frost-faint">
                            <GlyphChat />
                          </div>

                          {renaming === it.id ? (
                            <input
                              autoFocus
                              value={draftTitle}
                              onChange={(e) => setDraftTitle(e.target.value)}
                              onBlur={() => setRenaming(null)}
                              onKeyDown={(e) => {
                                if (e.key === "Enter" && draftTitle.trim()) {
                                  const title = draftTitle.trim();
                                  void api
                                    .renameSession(it.id, title)
                                    .then(() => setFresh((l) => (l ?? list).map((x) => x.id === it.id ? { ...x, title } : x)))
                                    .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                                  setRenaming(null);
                                }
                                if (e.key === "Escape") setRenaming(null);
                                e.stopPropagation();
                              }}
                              className="min-w-0 flex-1 rounded-[10px] border border-teal-bright/60 bg-surface-inset px-2.5 py-1.5 text-[13px] outline-none"
                              placeholder="Rename chat…"
                            />
                          ) : confirming === it.id ? (
                            <div className="flex min-w-0 flex-1 items-center justify-between gap-3">
                              <span className="min-w-0 truncate text-[12.5px] text-ember font-medium">
                                Delete &ldquo;{it.title.slice(0, 28)}&rdquo;?
                              </span>
                              <div className="flex shrink-0 items-center gap-2">
                                <button
                                  type="button"
                                  onClick={() => {
                                    void api
                                      .deleteSession(it.id)
                                      .then(() => {
                                        setFresh((l) => (l ?? list).filter((x) => x.id !== it.id));
                                        if (active) refresh();
                                      })
                                      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                                    setConfirming(null);
                                  }}
                                  className="spring-press rounded-full bg-ember px-3 py-1 text-[11px] font-semibold text-white transition hover:brightness-110 active:scale-95"
                                >
                                  Delete
                                </button>
                                <button
                                  type="button"
                                  onClick={() => setConfirming(null)}
                                  className="spring-press rounded-full border border-line bg-panel-soft px-3 py-1 text-[11px] text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95"
                                >
                                  Keep
                                </button>
                              </div>
                            </div>
                          ) : (
                            <>
                              <button
                                className="min-w-0 flex-1 text-left"
                                onClick={() => !active && load(it.id)}
                                onDoubleClick={() => {
                                  setRenaming(it.id);
                                  setDraftTitle(it.title);
                                }}
                                aria-current={active ? "true" : undefined}
                              >
                                <div className="flex items-center gap-2">
                                  <span
                                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${active ? "bg-teal-bright" : "bg-frost-faint/40"}`}
                                    aria-hidden="true"
                                  />
                                  <span className="truncate text-[13px] font-medium text-frost">{it.title}</span>
                                </div>
                                <div className="mt-1 flex items-center gap-1.5 text-[11px] text-frost-faint">
                                  <span>{timeAgo(it.updatedAt)}</span>
                                  <span className="text-[7px]">●</span>
                                  <span className="font-mono text-[10.5px]">{it.mode}</span>
                                  <span className="text-[7px]">●</span>
                                  <span>{it.messageCount} turns</span>
                                  {it.tokenCount > 0 && (
                                    <>
                                      <span className="text-[7px]">●</span>
                                      <span className="font-mono text-[10.5px]">{fmtTokens(it.tokenCount)}</span>
                                    </>
                                  )}
                                </div>
                              </button>
                              <button
                                onClick={() => setConfirming(it.id)}
                                aria-label={`Delete chat "${it.title.slice(0, 24)}"`}
                                className="pointer-coarse:opacity-100 spring-press shrink-0 text-frost-dim opacity-0 transition hover:!text-ember group-hover:opacity-100 focus-visible:opacity-100"
                                title="Delete chat"
                              >
                                <GlyphTrash />
                              </button>
                            </>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </section>
              );
            });
          })()}
          {grouped.length === 0 && (
            <div className="flex h-36 flex-col items-center justify-center rounded-[16px] border border-dashed border-line bg-panel-soft/30 text-center text-[12.5px] text-frost-faint">
              {query ? `No chats match “${query}”.` : "No saved chats yet."}
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex shrink-0 items-center justify-between gap-3 border-t border-line bg-panel-soft/40 px-5 py-3">
          <span className="flex items-center gap-1.5 text-[11px] text-frost-faint">
            <kbd className="kbd">⎋</kbd> closes · double-click renames
          </span>
          <button
            type="button"
            onClick={close}
            className="spring-press rounded-[12px] bg-panel-soft px-4 py-2 text-[12.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
}

function group(list: StoredSessionSummary[]): [string, StoredSessionSummary[]][] {
  const buckets = new Map<string, StoredSessionSummary[]>();
  const now = Date.now();
  const dayMs = 86_400_000;
  for (const it of list) {
    const age = now - new Date(it.updatedAt).getTime();
    const label =
      age < dayMs ? "Today" : age < 7 * dayMs ? "This Week" : age < 30 * dayMs ? "This Month" : "Older";
    const bucket = buckets.get(label);
    if (bucket) bucket.push(it);
    else buckets.set(label, [it]);
  }
  return [...buckets.entries()];
}

function filter(list: StoredSessionSummary[], q: string): StoredSessionSummary[] {
  const query = q.trim().toLowerCase();
  if (!query) return list;
  return list.filter(
    (it) => it.title.toLowerCase().includes(query) || it.id.toLowerCase().includes(query),
  );
}

function timeAgo(iso: string): string {
  const age = Date.now() - new Date(iso).getTime();
  const min = Math.floor(age / 60_000);
  if (min < 1) return "now";
  if (min < 60) return `${min}m ago`;
  const h = Math.floor(min / 60);
  if (h < 24) return `${h}h ago`;
  const d = Math.floor(h / 24);
  if (d <= 3) return `${d}d ago`;
  return new Date(iso).toLocaleDateString([], { month: "short", day: "numeric" });
}

function GlyphChat() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M8 2.5c-3.3 0-6 2.3-6 5 0 1.5.75 2.9 2 3.9v2.9l2.5-1.4c.5.1 1 .2 1.5.2 3.3 0 6-2.3 6-5.2s-2.7-5.6-6-5.6Z" />
    </svg>
  );
}

function GlyphSearch() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" className="shrink-0 text-frost-faint" aria-hidden="true">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function GlyphTrash() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" aria-hidden="true">
      <path d="M2.5 4h11M5.5 4V2.8c0-.4.4-.8.8-.8h3.4c.4 0 .8.4.8.8V4M4 4l.6 8.4c0 .9.7 1.6 1.6 1.6h3.6c.9 0 1.6-.7 1.6-1.6L12 4" />
    </svg>
  );
}
