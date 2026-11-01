"use client";

// Left rail — brand + workspace vantage. No chat list lives here:
// every stored chat is a cmd away (/sessions, the Chats button, ⌘L).

import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus } from "@/lib/store";
import type { StoredSessionSummary } from "@/types/wire"; // re-exported helper types

export default function Rail() {
  const s = useNexus((x) => x.session);
  const vaultOpen = useNexus((x) => x.vault);

  // Every mutation re-pulls the snapshot so rail + vault stay in step
  // (Mongo summaries + busy/plan flags are server-owned state).
  const refresh = () => void resyncState().catch(() => undefined);
  const busy = s?.busy ?? false;

  const count = s?.sessions?.length ?? 0;

  return (
    <aside className="hidden w-[264px] shrink-0 flex-col border-r border-line bg-ink-900/72 backdrop-blur-2xl md:flex">
      {/* brand */}
      <div className="flex items-center gap-3 px-5 pt-6">
        <BrandMark />
        <div className="min-w-0 leading-tight">
          <div className="font-display text-[21px] italic tracking-tight text-gradteal">nexus</div>
          <div className="mt-0.5 truncate text-[11px] lowercase text-frost-faint">{s?.cwd}</div>
        </div>
      </div>

      {/* actions */}
      <div className="mt-6 flex flex-col gap-2 px-4">
        <button
          onClick={() => void api.newSession().then(refresh).catch(() => undefined)}
          disabled={busy}
          className="flex items-center justify-center gap-2 rounded-[13px] bg-teal-core px-4 py-2.5 text-[13.5px] font-semibold text-white shadow-send transition hover:brightness-105 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
        >
          <GlyphPlus /> New chat
        </button>
        <button
          onClick={() => useNexus.getState().setVault(!vaultOpen)}
          className="flex items-center justify-between rounded-[13px] border border-line bg-panel-soft px-4 py-2.5 text-[13.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-[0.98]"
          title="Chats (⌘K)"
        >
          <span className="flex items-center gap-2">
            <GlyphChat /> Chats
          </span>
          <span className="rounded-full bg-ink-700/75 px-2 py-px text-[10.5px] font-semibold text-frost-faint">
            {count || "0"}
          </span>
        </button>
      </div>

      {/* workspace vantage */}
      <div className="mt-8 px-2">
        <RailLabel>Workspace</RailLabel>
        <Row glyph={<GlyphGit />} label={s?.gitBranch ?? "no git"} dim={!s?.gitBranch} />
        {s?.contextFile && <Row glyph={<GlyphBrain />} label={s.contextFile} />}
        <Row
          glyph={<GlyphModel />}
          label={shortModel(s?.modelName ?? s?.model ?? "")}
          mono
        />
        {s?.sessionId && (
          <Row glyph={<GlyphBolt />} label={s.mode || "code"} tone={MODE_DOT[s?.mode ?? ""] ?? "#343438"} />
        )}
      </div>

      {/* spacer */}
      <div className="min-h-0 flex-1" />

      {/* token pressure */}
      {s && <Pressure used={s.tokensUsed} window={s.contextWindow} />}
    </aside>
  );
}

const MODE_DOT: Record<string, string> = {
  code: "var(--color-mode-code)",
  architect: "var(--color-mode-architect)",
  debug: "var(--color-mode-debug)",
  general: "var(--color-mode-general)",
  creative: "var(--color-mode-creative)",
};

function shortModel(name: string): string {
  if (!name) return "…";
  if (/lite/i.test(name)) return "Flash Lite";
  return name.replace(/^Gemini\s*/i, "").trim() || name;
}

function RailLabel({ children }: { children: React.ReactNode }) {
  return (
    <div className="px-4 pb-1 text-[11px] font-semibold uppercase tracking-[0.08em] text-frost-faint">
      {children}
    </div>
  );
}

function Row({
  glyph,
  label,
  dim,
  mono,
  tone,
}: {
  glyph: React.ReactNode;
  label: string;
  dim?: boolean;
  mono?: boolean;
  tone?: string;
}) {
  return (
    <div
      className={`flex items-center gap-2.5 rounded-[10px] px-4 py-[7px] text-[13px] ${
        dim ? "text-frost-faint" : "text-frost-dim"
      }`}
      title={label}
    >
      <span className="shrink-0 text-frost-faint">{glyph}</span>
      {tone && (
        <span
          className="h-[7px] w-[7px] shrink-0 rounded-full"
          style={{ background: tone }}
        />
      )}
      <span className={`min-w-0 flex-1 truncate ${mono ? "font-mono text-[12px]" : ""}`}>
        {label}
      </span>
    </div>
  );
}

function Pressure({ used, window: win }: { used: number; window: number }) {
  const pct = Math.min(100, (used / win) * 100);
  const tone = pct >= 92 ? "text-ember" : pct >= 80 ? "text-amber-hint" : "text-frost-dim";
  return (
    <div className="border-t border-line px-5 py-4">
      <div className="flex items-center justify-between text-[11.5px]">
        <span className="font-medium text-frost-dim">Context</span>
        <span className={`tabular-nums font-medium ${tone}`}>
          {fmtTokens(used)} · {pct < 1 ? "<1" : Math.round(pct)}%
        </span>
      </div>
      <div className="mt-2 h-[5px] overflow-hidden rounded-full bg-ink-700">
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
    <span className="inline-flex max-w-full items-center gap-1.5 truncate rounded-full border border-line bg-panel-soft px-3 py-1 text-[11.5px] font-medium text-frost-dim">
      <span className="shrink-0 text-teal-bright">{icon}</span>
      <span className="truncate">{label}</span>
    </span>
  );
}

function BrandMark() {
  return (
      <div className="grid h-10 w-10 shrink-0 place-items-center rounded-[14px] bg-gradient-to-br from-[#5b8961] to-[#9dbea0] text-white shadow-[0_8px_20px_-8px_rgb(53_96_61/0.42)]">
      <GlyphNexus />
    </div>
  );
}

/* ── glyphs ── */

function GlyphNexus() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" fill="none">
      <path d="M9 1.5 16 6v6l-7 4.5L2 12V6l7-4.5Z" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" opacity="0.95" />
      <circle cx="9" cy="9" r="2" fill="currentColor" opacity="0.95" />
    </svg>
  );
}

function GlyphPlus() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
      <path d="M8 2.5v11M2.5 8h11" />
    </svg>
  );
}

function GlyphChat() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2.5c-3.3 0-6 2.3-6 5.2 0 1.5.75 2.9 2 3.9v2.9l2.5-1.4c.5.1 1 .2 1.5.2 3.3 0 6-2.3 6-5.2s-2.7-5.6-6-5.6Z" />
    </svg>
  );
}

function GlyphGit() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round">
      <circle cx="4.5" cy="3.5" r="1.8" />
      <circle cx="4.5" cy="12.5" r="1.8" />
      <circle cx="11.5" cy="6.5" r="1.8" />
      <path d="M4.5 5.3v5.4M6.3 6.5h3.4c1 0 1.8.8 1.8 1.8v.2" />
    </svg>
  );
}

function GlyphBrain() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round">
      <path d="M6.5 2A2.5 2.5 0 0 0 4 4.5c-1 .4-1.8 1.3-1.8 2.6 0 .8.3 1.5.9 2-.3.5-.4 1-.4 1.5 0 1.4 1.1 2.4 2.5 2.4h1.3V2Zm3 0A2.5 2.5 0 0 1 12 4.5c1 .4 1.8 1.3 1.8 2.6 0 .8-.3 1.5-.9 2 .3.5.4 1 .4 1.5 0 1.4-1.1 2.4-2.5 2.4H9.5V2Z" />
    </svg>
  );
}

function GlyphModel() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="8" cy="8" r="2.4" />
      <path d="M8 1.6 9 3.9h-2l1-2.3Zm6.4 6.4-2.3 1v-2l2.3 1Zm-6.4 6.4-1-2.3h2l-1 2.3ZM1.6 8l2.3-1v2L1.6 8Z" />
    </svg>
  );
}

function GlyphBolt() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8.5 1.5 4 9h3l-.5 5.5L11 7H8l.5-5.5Z" />
    </svg>
  );
}

/** Kept for type compatibility with the session store snapshot. */
export type { StoredSessionSummary };
