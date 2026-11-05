"use client";

// Chats vault — every stored session, in one sheet.
// Opened by `/sessions` (or `/session`), the rail's Chats button, or ⌘K.
// Server stays the source of truth: instant paint from the last snapshot,
// then a fresh GET /api/sessions while the sheet is up.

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
  /** refreshed list from GET /api/sessions while the vault is open */
  const [fresh, setFresh] = useState<StoredSessionSummary[] | null>(null);
  const [query, setQuery] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [draftTitle, setDraftTitle] = useState("");
  const [confirming, setConfirming] = useState<string | null>(null);
  const vaultRef = useModalFocus<HTMLDivElement>(open ? "vault" : null);

  useEffect(() => {
    if (!open) return;
    // Refresh in the background — the snapshot (cached) paints instantly.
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

  if (!open) return null;

  const close = () => {
    setRenaming(null);
    setConfirming(null);
    useNexus.getState().setVault(false);
  };

  const load = (id: string) => {
    if (busy) {
      pushToast("nexus is busy — stop the turn first");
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

  return (
    <div
      className="fixed inset-0 z-50 grid place-items-center bg-overlay p-4 anim-fade"
      style={{ backdropFilter: "blur(3px)" }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div
        ref={vaultRef}
        tabIndex={-1}
        className="glass flex max-h-[80dvh] w-full max-w-[34rem] flex-col overflow-hidden rounded-dialog anim-sheet outline-none"
        role="dialog"
        aria-modal="true"
        aria-labelledby="vault-title"
      >
        {/* header */}
        <div className="flex items-center gap-3 px-5 pb-1 pt-4">
          <h2 id="vault-title" className="flex-1 text-[17px] font-semibold tracking-[-0.014em] text-frost">
            Chats
          </h2>
          <button
            onClick={close}
            className="grid h-8 w-8 place-items-center rounded-full bg-panel-soft text-[12px] text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            title="Close (Esc)"
          >
            <GlyphClose />
          </button>
        </div>
        <p className="px-5 pb-2 text-[12.5px] text-frost-dim">
          double-click a chat to rename · click to open
        </p>

        {/* search */}
        <div className="px-5 pb-3">
          <div className="flex items-center gap-2 rounded-[12px] border border-line bg-surface-inset px-3 py-2 transition focus-within:border-teal-core">
            <GlyphSearch />
            <input
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search chats"
              className="min-w-0 flex-1 bg-transparent text-[13.5px] outline-none placeholder:text-frost-faint"
            />
            {query && (
              <button
                onClick={() => setQuery("")}
                className="text-[11px] text-frost-faint transition hover:text-frost-dim"
              >
                clear
              </button>
            )}
          </div>
        </div>

        {/* list */}
        <div className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
          {grouped.map(([label, items]) => (
            <section key={label} className="mb-2">
              <div className="px-2.5 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
                {label}
              </div>
              {items.map((it) => {
                const active = it.id === current;
                return (
                  <div
                    key={it.id}
                    className={`group flex items-center gap-2.5 rounded-[10px] px-2.5 py-2 transition ${
                      active ? "bg-teal-core/15" : "hover:bg-panel-soft"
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
                        className="min-w-0 flex-1 rounded-[8px] border border-teal-core/50 bg-surface-inset px-2 py-1 text-[13px] outline-none"
                      />
                    ) : confirming === it.id ? (
                      <div className="flex min-w-0 flex-1 items-center justify-between gap-2">
                        <span className="min-w-0 truncate text-[12.5px] text-ember">
                          Delete “{it.title.slice(0, 24)}”?
                        </span>
                        <div className="flex shrink-0 items-center gap-1">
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
                            className="rounded-full bg-ember/90 px-2.5 py-0.5 text-[11px] font-semibold text-white transition hover:bg-ember"
                          >
                            Delete
                          </button>
                          <button
                            onClick={() => setConfirming(null)}
                            className="rounded-full px-2 py-0.5 text-[11px] text-frost-dim transition hover:bg-panel-hover hover:text-frost"
                          >
                            Keep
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
                          <div
                            className={`truncate text-[13.5px] leading-tight ${active ? "text-frost" : "text-frost/90"}`}
                          >
                            {it.title}
                          </div>
                          <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-frost-faint">
                            <span>{timeAgo(it.updatedAt)}</span>
                            <span className="text-[8px]">●</span>
                            <span className="font-mono">{it.mode}</span>
                            <span className="text-[8px]">●</span>
                            <span>{it.messageCount} messages</span>
                          </div>
                        </button>
                        <span className="shrink-0 text-[10.5px] font-medium tabular-nums text-frost-faint">
                          {fmtTokens(it.tokenCount)}
                        </span>
                        <button
                          onClick={() => setConfirming(it.id)}
                          className="shrink-0 text-frost-faint opacity-0 transition group-hover:opacity-100 hover:!text-ember"
                          title="Delete"
                        >
                          <GlyphTrash />
                        </button>
                      </>
                    )}
                  </div>
                );
              })}
            </section>
          ))}
          {grouped.length === 0 && (
            <p className="px-2.5 py-10 text-center text-[13px] text-frost-faint">
              {query ? `No chats match “${query}”.` : "No stored chats yet."}
            </p>
          )}
        </div>

        {/* footer */}
        <div className="flex items-center justify-between border-t border-line px-5 py-3 text-[11px] text-frost-faint">
          <span>Esc closes</span>
          <button
            onClick={close}
            className="rounded-full bg-teal-core px-3.5 py-1.5 text-[12px] font-semibold text-white transition hover:brightness-105"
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
      className={`grid h-8 w-8 shrink-0 place-items-center rounded-[9px] transition ${
        active
          ? "bg-teal-core/20 text-teal-core"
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
      age < dayMs ? "Today" : age < 7 * dayMs ? "This week" : age < 30 * dayMs ? "This month" : "Older";
    const bucket = buckets.get(label);
    if (bucket) bucket.push(it);
    else buckets.set(label, [it]);
  }
  // Preserve recency ordering: buckets are inserted in encounter order,
  // and the list arrives sorted by recency from the server.
  return [...buckets.entries()];
}

function filter(list: StoredSessionSummary[], q: string): StoredSessionSummary[] {
  const query = q.trim().toLowerCase();
  if (!query) return list;
  return list.filter(
    (it) => it.title.toLowerCase().includes(query) || it.id.toLowerCase().includes(query),
  );
}

/** Compact relative age: `2m · 4h · 3d · Oct 21`. */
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

/* ── SF-Symbols-flavored glyphs — 1.3px stroke, no fills ── */

function GlyphChat() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2.5c-3.3 0-6 2.3-6 5.2 0 1.5.75 2.9 2 3.9v2.9l2.5-1.4c.5.1 1 .2 1.5.2 3.3 0 6-2.3 6-5.2s-2.7-5.6-6-5.6Z" />
    </svg>
  );
}

function GlyphClose() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
      <path d="M3.5 3.5 12.5 12.5M12.5 3.5 3.5 12.5" />
    </svg>
  );
}

function GlyphSearch() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" className="shrink-0 text-frost-faint">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function GlyphTrash() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round">
      <path d="M2.5 4h11M5.5 4V2.8c0-.4.4-.8.8-.8h3.4c.4 0 .8.4.8.8V4M4 4l.6 8.4c0 .9.7 1.6 1.6 1.6h3.6c.9 0 1.6-.7 1.6-1.6L12 4" />
    </svg>
  );
}
