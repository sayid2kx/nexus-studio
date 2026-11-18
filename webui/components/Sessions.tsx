"use client";

// Chats vault — Apple Spotlight / macOS Command Palette styled session manager.
// Opened by `/sessions`, the rail's Chats button, or ⌘K.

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
      if (flatItems.length > 0) {
        setSelectedIndex((prev) => (prev + 1) % flatItems.length);
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (flatItems.length > 0) {
        setSelectedIndex((prev) => (prev - 1 + flatItems.length) % flatItems.length);
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (flatItems.length > 0 && flatItems[selectedIndex]) {
        load(flatItems[selectedIndex].id);
      }
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 grid place-items-center bg-overlay p-4 anim-fade"
      style={{ backdropFilter: "blur(14px)", WebkitBackdropFilter: "blur(14px)" }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div
        ref={vaultRef}
        tabIndex={-1}
        className="glass flex max-h-[82dvh] w-full max-w-[36rem] flex-col overflow-hidden rounded-[26px] shadow-2xl anim-sheet outline-none"
        role="dialog"
        aria-modal="true"
        aria-labelledby="vault-title"
      >
        {/* Spotlight-Style Search Header */}
        <div className="flex items-center gap-3 border-b border-line px-5 py-3.5">
          <GlyphSearch />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={onSearchKeyDown}
            placeholder="Search all conversations… (↑↓ navigate, ↵ open)"
            className="min-w-0 flex-1 bg-transparent text-[15px] outline-none placeholder:text-frost-faint"
          />
          {query && (
            <button
              onClick={() => setQuery("")}
              className="text-[11px] font-medium text-frost-faint transition hover:text-frost"
            >
              Clear
            </button>
          )}
          <button
            onClick={close}
            className="spring-press grid h-7 w-7 place-items-center rounded-full bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            title="Close (Esc)"
          >
            <GlyphClose />
          </button>
        </div>

        {/* Subtitle / Shortcut tip */}
        <div className="flex items-center justify-between border-b border-line/60 bg-panel-soft/40 px-5 py-2 text-[11px] text-frost-faint">
          <span>↑↓ navigate · ↵ load · Double-click rename</span>
          <span><kbd className="kbd">⌘K</kbd> toggles</span>
        </div>

        {/* Sessions list */}
        <div className="min-h-0 flex-1 overflow-y-auto p-3">
          {(() => {
            let globalIdx = 0;
            return grouped.map(([label, items]) => (
              <section key={label} className="mb-3">
                <div className="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-[0.12em] text-frost-faint">
                  {label}
                </div>
                <div className="space-y-1">
                  {items.map((it) => {
                    const itemIdx = globalIdx++;
                    const active = it.id === current;
                    const isSelected = itemIdx === selectedIndex;
                    return (
                      <div
                        key={it.id}
                        data-session-index={itemIdx}
                        className={`group flex items-center gap-3 rounded-[14px] px-3 py-2.5 transition ${
                          isSelected
                            ? "bg-teal-core/20 ring-1 ring-teal-bright/40 text-frost font-medium"
                            : active
                              ? "bg-teal-core/10 ring-1 ring-teal-bright/25 text-frost font-medium"
                              : "hover:bg-panel-soft text-frost-dim"
                        }`}
                      >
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
                          className="min-w-0 flex-1 rounded-[10px] border border-teal-core/60 bg-surface-inset px-2.5 py-1 text-[13px] outline-none"
                        />
                      ) : confirming === it.id ? (
                        <div className="flex min-w-0 flex-1 items-center justify-between gap-2">
                          <span className="min-w-0 truncate text-[12.5px] text-ember font-medium">
                            Delete &ldquo;{it.title.slice(0, 24)}&rdquo;?
                          </span>
                          <div className="flex shrink-0 items-center gap-1.5">
                            <button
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
                              className="spring-press rounded-full bg-ember px-3 py-0.5 text-[11px] font-semibold text-white transition hover:brightness-110 active:scale-95"
                            >
                              Delete
                            </button>
                            <button
                              onClick={() => setConfirming(null)}
                              className="spring-press rounded-full bg-panel-soft px-2.5 py-0.5 text-[11px] text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95"
                            >
                              Cancel
                            </button>
                          </div>
                        </div>
                      ) : (
                        <>
                          <SessionGlyph active={active} />
                          <button
                            className="min-w-0 flex-1 text-left"
                            onClick={() => !active && load(it.id)}
                            onDoubleClick={() => {
                              setRenaming(it.id);
                              setDraftTitle(it.title);
                            }}
                          >
                            <div className="truncate text-[13.5px] leading-snug">
                              {it.title}
                            </div>
                            <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-frost-faint">
                              <span>{timeAgo(it.updatedAt)}</span>
                              <span className="text-[7px]">●</span>
                              <span className="font-mono text-[10.5px]">{it.mode}</span>
                              <span className="text-[7px]">●</span>
                              <span>{it.messageCount} turns</span>
                            </div>
                          </button>
                          <span className="shrink-0 text-[11px] tabular-nums text-frost-faint">
                            {fmtTokens(it.tokenCount)}
                          </span>
                          <button
                            onClick={() => setConfirming(it.id)}
                            className="spring-press shrink-0 text-frost-dim opacity-0 transition group-hover:opacity-100 pointer-coarse:opacity-100 hover:!text-ember"
                            title="Delete Chat"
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
          ));
        })()}
          {grouped.length === 0 && (
            <div className="py-12 text-center text-[13px] text-frost-faint">
              {query ? `No chats match “${query}”.` : "No saved chats yet."}
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between border-t border-line px-5 py-3 text-[11.5px] text-frost-faint">
          <span><kbd className="kbd">⎋</kbd> closes</span>
          <button
            onClick={close}
            className="spring-press rounded-full bg-teal-core px-4 py-1.5 text-[12px] font-medium text-white shadow-send transition hover:brightness-105 active:scale-95"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
}

function SessionGlyph({ active }: { active: boolean }) {
  return (
    <div
      className={`grid h-8 w-8 shrink-0 place-items-center rounded-[10px] transition ${
        active
          ? "bg-teal-core/20 text-teal-bright"
          : "bg-panel-soft text-frost-faint group-hover:text-frost-dim"
      }`}
    >
      <GlyphChat />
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
  if (d < 8) return `${d}d ago`;
  return new Date(iso).toLocaleDateString([], { month: "short", day: "numeric" });
}

function GlyphChat() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2.5c-3.3 0-6 2.3-6 5.2 0 1.5.75 2.9 2 3.9v2.9l2.5-1.4c.5.1 1 .2 1.5.2 3.3 0 6-2.3 6-5.2s-2.7-5.6-6-5.6Z" />
    </svg>
  );
}

function GlyphClose() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
      <path d="M3.5 3.5 12.5 12.5M12.5 3.5 3.5 12.5" />
    </svg>
  );
}

function GlyphSearch() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" className="shrink-0 text-frost-faint">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function GlyphTrash() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round">
      <path d="M2.5 4h11M5.5 4V2.8c0-.4.4-.8.8-.8h3.4c.4 0 .8.4.8.8V4M4 4l.6 8.4c0 .9.7 1.6 1.6 1.6h3.6c.9 0 1.6-.7 1.6-1.6L12 4" />
    </svg>
  );
}
