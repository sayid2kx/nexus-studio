"use client";

// Left rail — brand, new chat, session memory, workspace context.

import { useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus } from "@/lib/store";
import type { StoredSessionSummary } from "@/types/wire";

export default function Rail() {
  const s = useNexus((x) => x.session);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [draftTitle, setDraftTitle] = useState("");
  const [confirming, setConfirming] = useState<string | null>(null);

  // Every mutation re-pulls the snapshot so the rail matches the store
  // (Mongo summaries + busy/plan flags are server-owned state).
  const refresh = () => void resyncState().catch(() => undefined);

  const busy = s?.busy ?? false;
  const current = s?.sessionId;

  const grouped = group(s?.sessions ?? []);

  return (
    <aside className="hidden w-[264px] shrink-0 flex-col border-r border-white/5 bg-ink-900/60 backdrop-blur-xl md:flex">
      {/* brand */}
      <div className="flex items-center gap-2.5 px-5 pt-5">
        <BrandMark />
        <div className="min-w-0 leading-tight">
          <div className="font-display text-xl italic text-gradteal">nexus</div>
          <div className="truncate text-[11px] text-frost-faint">{s?.cwd}</div>
        </div>
      </div>

      {/* context chips */}
      <div className="mt-3 flex flex-wrap gap-1.5 px-5">
        <Chip icon="⌥" label={s?.gitBranch ?? "no git"} />
        {s?.contextFile && <Chip icon="🧠" label={s.contextFile} />}
        <Chip icon="⚙" label={s?.modelName ?? ""} />
      </div>

      {/* new chat */}
      <button
        onClick={() => void api.newSession().then(refresh).catch(() => undefined)}
        disabled={busy}
        className="mx-4 mt-4 flex items-center justify-center gap-2 rounded-card border border-teal-core/25 bg-teal-core/10 px-4 py-2.5 text-sm font-semibold text-teal-core transition hover:bg-teal-core/20 disabled:cursor-not-allowed disabled:opacity-40"
      >
        <span className="text-base leading-none">＋</span> New chat
      </button>

      {/* sessions */}
      <nav className="mt-5 min-h-0 flex-1 overflow-y-auto px-2.5 pb-4">
        {grouped.map(([label, items]) => (
          <div key={label} className="mb-3">
            <div className="px-2.5 pb-1.5 text-[10.5px] font-semibold uppercase tracking-[0.14em] text-frost-faint">
              {label}
            </div>
            {items.map((it) => {
              const active = it.id === current;
              return (
                <div
                  key={it.id}
                  className={`group flex items-center gap-2 rounded-card px-2.5 py-2 text-[13px] transition ${
                    active
                      ? "bg-white/[0.06] text-frost shadow-[inset_2px_0_0_0_var(--color-teal-core)]"
                      : "text-frost-dim hover:bg-white/[0.035] hover:text-frost"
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
                          void api.renameSession(it.id, draftTitle.trim()).then(refresh);
                          setRenaming(null);
                        }
                        if (e.key === "Escape") setRenaming(null);
                      }}
                      className="min-w-0 flex-1 rounded border border-teal-core/40 bg-ink-900 px-1.5 py-0.5 text-[13px] outline-none"
                    />
                  ) : confirming === it.id ? (
                    <div className="flex min-w-0 flex-1 items-center justify-between gap-1 pl-1">
                      <span className="truncate text-[11.5px] text-ember">Delete “{it.title.slice(0, 22)}”?</span>
                      <button
                        onClick={() => { void api.deleteSession(it.id).then(refresh); setConfirming(null); }}
                        className="rounded px-1.5 py-0.5 text-[10.5px] text-ember hover:bg-ember/15"
                        title="Confirm delete"
                      >
                        ✓
                      </button>
                      <button
                        onClick={() => setConfirming(null)}
                        className="rounded px-1.5 py-0.5 text-[10.5px] text-frost-dim hover:bg-white/10"
                        title="Keep it"
                      >
                        ✕
                      </button>
                    </div>
                  ) : (
                    <>
                      <button
                        className="min-w-0 flex-1 truncate text-left"
                        onClick={() => !active && void api.loadSession(it.id).then(refresh).catch(() => undefined)}
                        onDoubleClick={() => {
                          setRenaming(it.id);
                          setDraftTitle(it.title);
                        }}
                        title={it.title}
                      >
                        {it.title}
                      </button>
                      <span className="shrink-0 text-[10px] text-frost-faint/70">{timeAgo(it.updatedAt)}</span>
                      <button
                        onClick={() => setConfirming(it.id)}
                        className="opacity-0 transition group-hover:opacity-60 hover:!opacity-100"
                        title="Delete session"
                      >
                        <TrashGlyph />
                      </button>
                    </>
                  )}
                </div>
              );
            })}
          </div>
        ))}
        {grouped.length === 0 && (
          <p className="px-2.5 text-xs text-frost-faint">No stored sessions yet.</p>
        )}
      </nav>

      {/* token pressure */}
      {s && <Pressure used={s.tokensUsed} window={s.contextWindow} />}
    </aside>
  );
}

function group(list: StoredSessionSummary[]): [string, StoredSessionSummary[]][] {
  const out: [string, StoredSessionSummary[]][] = [];
  const now = Date.now();
  const dayMs = 86_400_000;
  for (const it of list) {
    const age = now - new Date(it.updatedAt).getTime();
    const label =
      age < dayMs ? "Today" : age < 7 * dayMs ? "This week" : age < 30 * dayMs ? "This month" : "Older";
    let bucket = out.find(([l]) => l === label);
    if (!bucket) {
      bucket = [label, []];
      out.push(bucket);
    }
    bucket[1].push(it);
  }
  return out;
}

function Pressure({ used, window: win }: { used: number; window: number }) {
  const pct = Math.min(100, (used / win) * 100);
  const tone = pct >= 92 ? "text-ember" : pct >= 80 ? "text-amber-hint" : "text-frost-dim";
  return (
    <div className="border-t border-white/5 px-5 py-3.5">
      <div className="flex items-center justify-between text-[11px] text-frost-faint">
        <span>context</span>
        <span className={tone}>{fmtTokens(used)} · {pct < 1 ? "<1" : Math.round(pct)}%</span>
      </div>
      <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-ink-700">
        <div
          className="h-full rounded-full bg-gradient-to-r from-teal-core to-blue-frost transition-[width] duration-500"
          style={{ width: `${Math.max(1.5, pct)}%` }}
        />
      </div>
    </div>
  );
}

export function fmtTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
  return String(n);
}

export function Chip({ icon, label }: { icon: string; label: string }) {
  return (
    <span className="inline-flex max-w-full items-center gap-1 truncate rounded-chip border border-white/8 bg-ink-800/70 px-2 py-0.5 text-[11px] text-frost-dim">
      <span className="text-[10px] leading-none">{icon}</span>
      <span className="truncate">{label}</span>
    </span>
  );
}

function BrandMark() {
  return (
    <div className="grid h-9 w-9 shrink-0 place-items-center rounded-[10px] border border-teal-core/30 bg-gradient-to-br from-teal-core/25 to-violet-frost/20 text-frost shadow-[0_0_16px_-4px_rgb(69_227_200/0.5)]">
      <span className="text-lg leading-none">◆</span>
    </div>
  );
}

/** Compact relative age: `2m · 4h · 3d · Oct 21`. */
function timeAgo(iso: string): string {
  const age = Date.now() - new Date(iso).getTime();
  const min = Math.floor(age / 60_000);
  if (min < 1) return "now";
  if (min < 60) return `${min}m`;
  const h = Math.floor(min / 60);
  if (h < 24) return `${h}h`;
  const d = Math.floor(h / 24);
  if (d < 8) return `${d}d`;
  return new Date(iso).toLocaleDateString([], { month: "short", day: "numeric" });
}

function TrashGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" className="text-ember">
      <path d="M2.5 4h11M5.5 4V2.8c0-.4.4-.8.8-.8h3.4c.4 0 .8.4.8.8V4M4 4l.6 8.4c0 .9.7 1.6 1.6 1.6h3.6c.9 0 1.6-.7 1.6-1.6L12 4" strokeLinecap="round" />
    </svg>
  );
}
