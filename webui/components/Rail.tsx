"use client";

// Left rail — Apple macOS Sequoia translucent sidebar vantage.
// Every stored chat is a keystroke away (/sessions, Chats button, ⌘K).

import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus } from "@/lib/store";
import type { StoredSessionSummary } from "@/types/wire";

export default function Rail() {
  const s = useNexus((x) => x.session);
  const vaultOpen = useNexus((x) => x.vault);
  const codexCode = useNexus((x) => x.codexCode);
  const codexOpen = useNexus((x) => x.codexOpen);
  const setCodexOpen = useNexus((x) => x.setCodexOpen);
  const gitModalOpen = useNexus((x) => x.gitModalOpen);
  const setGitModalOpen = useNexus((x) => x.setGitModalOpen);

  const refresh = () => void resyncState().catch(() => undefined);
  const busy = s?.busy ?? false;
  const count = s?.sessions?.length ?? 0;

  return (
    <aside className="hidden w-[260px] shrink-0 flex-col border-r border-line bg-ink-950/65 backdrop-blur-3xl transition-colors md:flex">
      {/* Brand Header */}
      <div className="flex items-center gap-3 px-5 pt-5 pb-1">
        <BrandMark />
        <div className="min-w-0 leading-tight">
          <div className="font-display text-[19px] font-semibold tracking-[-0.025em] text-apple-intelligence">
            nexus studio
          </div>
          <div className="mt-0.5 truncate text-[11px] font-medium text-frost-faint">
            {s?.cwd ? s.cwd.split("/").pop() || s.cwd : "workspace"}
          </div>
        </div>
      </div>

      {/* Primary Actions */}
      <div className="mt-5 flex flex-col gap-2 px-3.5">
        <button
          onClick={() => void api.newSession().then(refresh).catch(() => undefined)}
          disabled={busy}
          className="spring-press flex items-center justify-center gap-2 rounded-[12px] bg-teal-core px-4 py-2.5 text-[13px] font-medium text-white shadow-send transition hover:brightness-105 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
        >
          <GlyphPlus /> New Chat
        </button>
        <button
          onClick={() => useNexus.getState().setVault(!vaultOpen)}
          className="spring-press flex items-center justify-between rounded-[12px] border border-line bg-panel-soft px-3.5 py-2 text-[13px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-[0.98]"
          title="Chats (⌘K)"
        >
          <span className="flex items-center gap-2.5">
            <GlyphChat />
            <span>Chats</span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="rounded-full bg-panel-hover px-2 py-0.5 text-[10.5px] font-semibold tabular-nums text-frost-dim">
              {count}
            </span>
            <kbd className="hidden font-mono text-[9.5px] text-frost-faint xl:inline">⌘K</kbd>
          </span>
        </button>
      </div>

      {/* Workspace Vantage Section */}
      <div className="mt-6 px-3">
        <RailLabel>Workspace</RailLabel>
        <div className="mt-1 space-y-0.5">
          <button
            type="button"
            onClick={() => setGitModalOpen(!gitModalOpen)}
            className="w-full text-left"
            title="Inspect Git Working Tree Changes & Diffs (⌘G)"
          >
            <Row
              glyph={<GlyphGit />}
              label={s?.gitBranch ?? "No git branch"}
              dim={!s?.gitBranch}
            />
          </button>
          {s?.contextFile && (
            <Row glyph={<GlyphBrain />} label={s.contextFile} />
          )}
          <Row
            glyph={<GlyphModel />}
            label={shortModel(s?.modelName ?? s?.model ?? "")}
            mono
          />
          {s?.sessionId && (
            <Row
              glyph={<GlyphBolt />}
              label={s.mode || "code"}
              tone={MODE_DOT[s?.mode ?? ""] ?? "var(--color-teal-bright)"}
            />
          )}
          {codexCode && (
            <button
              type="button"
              onClick={() => setCodexOpen(!codexOpen)}
              className="w-full text-left"
              title={codexOpen ? "Hide Codex Canvas" : "Open Codex Canvas"}
            >
              <Row
                glyph={<span className="text-[12px]">🎨</span>}
                label={codexOpen ? "Canvas (Active)" : "Canvas (Open)"}
                tone="var(--color-teal-bright)"
              />
            </button>
          )}
        </div>
      </div>

      {/* Spacer */}
      <div className="min-h-0 flex-1" />

      {/* Token Context Pressure Gauge */}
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
  medical: "var(--color-mode-medical)",
  tutor: "var(--color-mode-tutor)",
};

function shortModel(name: string): string {
  if (!name) return "…";
  if (/lite/i.test(name)) return "Flash Lite";
  return name.replace(/^Gemini\s*/i, "").trim() || name;
}

function RailLabel({ children }: { children: React.ReactNode }) {
  return (
    <div className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-[0.12em] text-frost-faint">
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
      className={`group flex items-center gap-2.5 rounded-[10px] px-3 py-1.5 text-[12.5px] transition-colors hover:bg-panel-soft ${
        dim ? "text-frost-faint" : "text-frost-dim hover:text-frost"
      }`}
      title={label}
    >
      <span className="shrink-0 text-frost-faint transition-colors group-hover:text-frost-dim">
        {glyph}
      </span>
      {tone && (
        <span
          className="h-[6.5px] w-[6.5px] shrink-0 rounded-full shadow-[0_0_6px_rgba(0,122,255,0.4)]"
          style={{ background: tone }}
        />
      )}
      <span
        className={`min-w-0 flex-1 truncate ${
          mono ? "font-mono text-[11.5px]" : "font-medium"
        }`}
      >
        {label}
      </span>
    </div>
  );
}

function Pressure({ used, window: win }: { used: number; window: number }) {
  const pct = Math.min(100, (used / win) * 100);
  const tone =
    pct >= 90
      ? "text-ember font-semibold"
      : pct >= 75
        ? "text-amber-hint font-medium"
        : "text-frost-faint";

  return (
    <div className="border-t border-line px-4 py-3.5">
      <div className="flex items-center justify-between text-[11.5px]">
        <span className="font-medium text-frost-dim">Context Memory</span>
        <span className={`tabular-nums text-[11px] ${tone}`}>
          {fmtTokens(used)} <span className="opacity-60">/ {fmtTokens(win)}</span>
        </span>
      </div>
      <div className="mt-2 h-[5px] overflow-hidden rounded-full bg-ink-700/60 p-[0.5px]">
        <div
          className="h-full rounded-full bg-gradient-to-r from-teal-bright via-violet-frost to-pink-frost transition-all duration-500"
          style={{ width: `${Math.max(2, pct)}%` }}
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
    <span className="inline-flex max-w-full items-center gap-1.5 truncate rounded-full border border-line bg-panel-soft/80 px-2.5 py-1 text-[11px] font-medium text-frost-dim backdrop-blur-md transition-colors hover:bg-panel-hover hover:text-frost">
      <span className="shrink-0 text-teal-bright">{icon}</span>
      <span className="truncate">{label}</span>
    </span>
  );
}

function BrandMark() {
  return (
    <div className="grid h-8 w-8 shrink-0 place-items-center rounded-[10px] bg-gradient-to-br from-[#007aff] via-[#5856d6] to-[#af52de] text-white shadow-[0_4px_12px_rgba(0,122,255,0.35)]">
      <GlyphNexus />
    </div>
  );
}

/* ── SF Symbols Inspired Glyphs ── */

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

function GlyphChat() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2.5c-3.3 0-6 2.2-6 5 0 1.4.7 2.7 1.8 3.7v2.8l2.4-1.3c.6.2 1.2.3 1.8.3 3.3 0 6-2.2 6-5s-2.7-5.5-6-5.5Z" />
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

/** Kept for type compatibility with the session store snapshot. */
export type { StoredSessionSummary };
