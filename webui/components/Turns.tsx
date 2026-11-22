"use client";

// Turn renderers — Apple-liquid transcript atoms (heroes, bubbles, tool activity).

import { memo, useEffect, useId, useState } from "react";
import type { MessageItem, ToolCallEntry, WelcomeInfo } from "@/types/wire";
import { useNexus } from "@/lib/store";
import { api } from "@/lib/api";
import { RISK } from "@/lib/risk";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import { CodeCard, languageFromPath, Markdown } from "./Markdown";
import { Chip } from "./Rail";

export const MODE_TONE: Record<string, { color: string }> = {
  code: { color: "var(--color-mode-code)" },
  architect: { color: "var(--color-mode-architect)" },
  debug: { color: "var(--color-mode-debug)" },
  general: { color: "var(--color-mode-general)" },
  creative: { color: "var(--color-mode-creative)" },
  medical: { color: "var(--color-mode-medical)" },
  tutor: { color: "var(--color-mode-tutor)" },
};

/* ── Connecting hero (blank-void guard) ─────────────────────────────────── */

const RELOAD_PHRASES = [
  "Starting the local workspace service…",
  "Indexing your project context…",
  "Checking the connection to your codebase…",
  "Warming up the assistant…",
  "Everything loads locally — give me a moment…",
];
const RELOAD_INTERVAL_MS = 2600;

export function ConnectingHero() {
  const [phrase, setPhrase] = useState(RELOAD_PHRASES[0]);
  useEffect(() => {
    const id = window.setInterval(
      () => setPhrase((p) => (RELOAD_PHRASES.indexOf(p) >= 0 ? RELOAD_PHRASES[(RELOAD_PHRASES.indexOf(p) + 1) % RELOAD_PHRASES.length] : RELOAD_PHRASES[0])),
      RELOAD_INTERVAL_MS,
    );
    return () => window.clearInterval(id);
  }, []);
  return (
    <div className="glass relative mx-auto mb-10 mt-6 w-full max-w-[44rem] overflow-hidden rounded-[30px] px-6 py-12 text-center shadow-lift anim-rise sm:px-12">
      <div className="pointer-events-none absolute -right-16 -top-20 h-64 w-64 rounded-full bg-teal-bright/15 blur-3xl" />
      <div className="pointer-events-none absolute -bottom-24 -left-16 h-60 w-60 rounded-full bg-violet-frost/15 blur-3xl" />

      <div className="relative">
        <div className="apple-glow mx-auto grid h-14 w-14 place-items-center rounded-[20px] bg-gradient-to-br from-[#004080] via-[#003366] to-[#000000] text-white shadow-[0_10px_32px_rgba(0,0,0,0.35)]">
          <BrandGlyph />
        </div>

        <div className="mt-4 text-[10.5px] font-semibold uppercase tracking-[0.2em] text-frost-faint">
          Intelligent Workspace
        </div>
        <h1 className="mt-2 text-[19px] font-semibold tracking-[-0.02em] text-frost sm:text-[22px]">
          Connecting to Nexus…
        </h1>
        <p className="mx-auto mt-2 max-w-md text-[13.5px] leading-relaxed text-frost-dim">
          <span className="anim-fade inline">{phrase}</span>
        </p>

        <div className="mx-auto mt-6 flex max-w-md items-center justify-center gap-2 text-[12px] text-frost-faint">
          <span className="inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-teal-bright" />
          <span className="text-teal-bright font-medium">Waiting for the workspace…</span>
        </div>

        <p className="mx-auto mt-6 max-w-md text-[12px] leading-relaxed text-frost-faint">
          Tip: type <code className="rounded bg-panel-soft px-1 font-mono text-frost-dim">/</code>{" "}
          in the composer for slash commands once the workspace is live.
        </p>
      </div>
    </div>
  );
}

/* ── Welcome hero ───────────────────────────────────────────────────────── */

export function WelcomeHero({ w }: { w: WelcomeInfo }) {
  return (
    <div className="glass relative mx-auto mb-10 mt-6 w-full max-w-[44rem] overflow-hidden rounded-[30px] px-6 py-10 text-center shadow-lift anim-rise sm:px-12 sm:py-12">
      {/* Ambient orbs */}
      <div className="pointer-events-none absolute -right-16 -top-20 h-64 w-64 rounded-full bg-teal-bright/15 blur-3xl" />
      <div className="pointer-events-none absolute -bottom-24 -left-16 h-60 w-60 rounded-full bg-violet-frost/15 blur-3xl" />

      <div className="relative">
        <div className="apple-glow mx-auto grid h-16 w-16 place-items-center rounded-[20px] bg-gradient-to-br from-[#004080] via-[#003366] to-[#000000] text-white shadow-[0_10px_32px_rgba(0,0,0,0.35)]">
          <BrandGlyph />
        </div>

        <div className="mt-4 text-[10.5px] font-semibold uppercase tracking-[0.2em] text-frost-faint">
          Intelligent Workspace
        </div>
        <div className="mt-1 font-display text-[52px] font-semibold italic leading-none tracking-[-0.045em] text-apple-intelligence sm:text-[64px]">
          nexus studio
        </div>
        <h1 className="mt-3 text-[20px] font-semibold tracking-[-0.02em] text-frost sm:text-[25px]">
          Clear space for your next idea.
        </h1>
        <p className="mx-auto mt-2.5 max-w-md text-[13.5px] leading-relaxed text-frost-dim">
          Your autonomous workspace co-driver — plan, build, review, and verify everything you ship.
        </p>
      </div>

      {/* Chip array */}
      <div className="relative mx-auto mt-7 flex max-w-2xl flex-wrap items-center justify-center gap-2">
        <Chip icon="◆" label={w.model} />
        <Chip icon="✦" label={w.mode} />
        {w.cwd && <Chip icon="⌂" label={w.cwd.split("/").pop() || w.cwd} />}
        {w.gitBranch && <Chip icon="⌥" label={w.gitBranch} />}
        {w.contextFile && <Chip icon="🧠" label={w.contextFile} />}
        <Chip icon={w.hasApiKey ? "✓" : "⚠"} label={w.hasApiKey ? "API Connected" : "No API Key"} />
      </div>

      {/* Quick-start topic cards */}
      <div className="relative mx-auto mt-7 grid grid-cols-1 gap-3 sm:grid-cols-2 max-w-2xl">
        <button
          type="button"
          onClick={() => useNexus.getState().setTemplatesModalOpen(true)}
          className="group flex flex-col gap-1.5 rounded-[20px] border border-line bg-glass-card p-4 text-left transition-all hover:-translate-y-0.5 hover:border-teal-bright/30 hover:shadow-lift"
        >
          <span className="flex items-center gap-2">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[12px] bg-teal-bright/12 text-[16px] text-teal-bright">💻</span>
            <span className="text-xs font-semibold text-frost group-hover:text-teal-bright">Software Engineering</span>
          </span>
          <p className="text-[11.5px] leading-relaxed text-frost-dim">
            Architect systems, review pull requests, investigate root causes, and run test suites.
          </p>
        </button>
        <button
          type="button"
          onClick={() => useNexus.getState().setTemplatesModalOpen(true)}
          className="group flex flex-col gap-1.5 rounded-[20px] border border-line bg-glass-card p-4 text-left transition-all hover:-translate-y-0.5 hover:border-violet-frost/30 hover:shadow-lift"
        >
          <span className="flex items-center gap-2">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[12px] bg-violet-frost/12 text-[16px] text-violet-frost">🎬</span>
            <span className="text-xs font-semibold text-frost group-hover:text-violet-frost">Content Creation</span>
          </span>
          <p className="text-[11.5px] leading-relaxed text-frost-dim">
            Scaffold high-retention video scripts, analyze Flesch readability, and repurpose for social threads.
          </p>
        </button>
        <button
          type="button"
          onClick={() => useNexus.getState().setTemplatesModalOpen(true)}
          className="group flex flex-col gap-1.5 rounded-[20px] border border-line bg-glass-card p-4 text-left transition-all hover:-translate-y-0.5 hover:border-amber-hint/30 hover:shadow-lift"
        >
          <span className="flex items-center gap-2">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[12px] bg-amber-hint/12 text-[16px] text-amber-hint">🩺</span>
            <span className="text-xs font-semibold text-frost group-hover:text-amber-hint">Clinical Medicine</span>
          </span>
          <p className="text-[11.5px] leading-relaxed text-frost-dim">
            Format standardized SOAP notes, verify lab reference intervals, and evaluate CrCl & BMI calculations.
          </p>
        </button>
        <button
          type="button"
          onClick={() => useNexus.getState().setTemplatesModalOpen(true)}
          className="group flex flex-col gap-1.5 rounded-[20px] border border-line bg-glass-card p-4 text-left transition-all hover:-translate-y-0.5 hover:border-teal-bright/30 hover:shadow-lift"
        >
          <span className="flex items-center gap-2">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[12px] bg-teal-bright/12 text-[16px] text-teal-bright">🎓</span>
            <span className="text-xs font-semibold text-frost group-hover:text-teal-bright">Socratic Tutoring</span>
          </span>
          <p className="text-[11.5px] leading-relaxed text-frost-dim">
            Master concepts through guided Socratic questions, the Feynman technique, and practice quizzes.
          </p>
        </button>
      </div>

      {!w.hasApiKey && (
        <div className="relative mt-6 rounded-[16px] border border-amber-hint/30 bg-amber-hint/10 px-4 py-3 text-[12.5px] leading-relaxed text-amber-hint">
          ⚠️ <b className="font-semibold">GEMINI_API_KEY is not set.</b> Configure it in the server&apos;s
          <code className="font-mono text-[12px] bg-amber-hint/15 px-1.5 py-0.5 rounded mx-1">.env</code> to start turns.
        </div>
      )}
    </div>
  );
}

function BrandGlyph() {
  return (
    <svg width="22" height="22" viewBox="0 0 16 16" fill="none" aria-hidden="true">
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

/* ── User turn ──────────────────────────────────────────────────────────── */

export const UserTurn = memo(function UserTurn({ m }: { m: MessageItem }) {
  return (
    <div className="group flex flex-col items-end gap-1 anim-rise">
      <div className="max-w-[90%] rounded-2xl rounded-br-[11px] bg-teal-bright px-3.5 py-2.5 text-white shadow-send transition-all hover:shadow-[0_6px_24px_-4px_rgba(0,113,227,0.45)]">
        <p className="whitespace-pre-wrap text-[15px] leading-relaxed text-white selection:bg-white/30">
          {m.content}
        </p>
        {m.attachments?.length > 0 && (
          <div className="mt-2 flex flex-wrap gap-1.5">
            {m.attachments.map((a) => (
              <span
                key={a.filePath}
                className="inline-flex max-w-full items-center gap-1.5 truncate rounded-full bg-white/20 backdrop-blur-md px-2.5 py-0.5 text-[11px] font-medium text-white"
              >
                📎 <span className="truncate">{a.fileName} · {a.formattedSize}</span>
              </span>
            ))}
          </div>
        )}
      </div>
      <div className="flex items-center gap-1.5 px-1 text-[10.5px] font-medium tabular-nums text-frost-faint opacity-70 transition-opacity group-hover:opacity-100">
        {"you · " + hm(m.timestamp)}
      </div>
    </div>
  );
});

/* ── System notice ──────────────────────────────────────────────────────── */

export const SystemNotice = memo(function SystemNotice({ m }: { m: MessageItem }) {
  const failure = failureDetails(m.content);
  if (failure) return <FailureCard failure={failure} />;

  return (
    <div className="anim-fade flex justify-center">
      <div className="max-w-[85%] rounded-full border border-line bg-panel-soft/80 px-4 py-1.5 text-center text-[12px] font-medium text-frost-dim backdrop-blur-md">
        {m.content.replace(/^\*\*|\*\*$/g, "").replace(/\*\*/g, "")}
      </div>
    </div>
  );
});

type FailureInfo = {
  category: string;
  title: string;
  recovery: string;
  detail: string;
};

function failureDetails(content: string): FailureInfo | null {
  const detail = content
    .replace(/^\s*\*\*Error:\*\*\s*/i, "")
    .replace(/\*\*/g, "")
    .trim();
  const text = detail.toLowerCase();
  const explicitError = /^\s*\*\*Error:\*\*/i.test(content)
    || /unknown model|^\s*(could not|failed to)|gemini request failed/i.test(detail);
  const missingKey = /gemini_api_key|api key/.test(text) && /not set|missing|not configured/.test(text);
  if (!explicitError && !missingKey) return null;

  if (missingKey) {
    return {
      category: "Setup",
      title: "Gemini API key is missing",
      recovery: "Set GEMINI_API_KEY in the server’s .env file, restart nexus-server, then resend your prompt.",
      detail,
    };
  }
  if (/\b401\b|\b403\b|unauthori[sz]ed|invalid.*(api )?key|api key.*invalid/.test(text)) {
    return {
      category: "Authentication",
      title: "Gemini rejected the API key",
      recovery: "Verify that the API key is valid and has Gemini API enabled, then restart the server.",
      detail,
    };
  }
  if (/unknown model|\b404\b|model.{0,40}(unavailable|not found|not available|does not exist|not supported)|(?:not found|not available).{0,40}model/.test(text)) {
    return {
      category: "Model",
      title: "This model is currently unavailable",
      recovery: "Select Flash Lite or Flash from the model picker in the composer, then retry.",
      detail,
    };
  }
  if (/\b429\b|rate.?limit|quota|resource_exhausted/.test(text)) {
    return {
      category: "Rate Limit",
      title: "Gemini quota temporarily exceeded",
      recovery: "Wait a moment for quota replenishment, then try again.",
      detail,
    };
  }
  if (/\b50[0234]\b|service unavailable|overloaded|temporarily unavailable/.test(text)) {
    return {
      category: "Provider",
      title: "Gemini service temporarily overloaded",
      recovery: "The service is temporarily unavailable. Resend in a few seconds.",
      detail,
    };
  }
  if (/timeout|timed out|connection|network|dns|request failed/.test(text)) {
    return {
      category: "Connection",
      title: "Connection to Gemini was interrupted",
      recovery: "Check your internet connection and verify the server can reach Google's APIs.",
      detail,
    };
  }
  return {
    category: "Turn error",
    title: "Model could not complete this turn",
    recovery: "Review diagnostic details below or select an alternate model in the composer.",
    detail,
  };
}

function FailureCard({ failure }: { failure: FailureInfo }) {
  return (
    <div className="glass anim-fade mx-auto w-full max-w-[42rem] rounded-[20px] border border-ember/30 bg-ember/6 p-4 shadow-sm" role="alert" aria-live="polite">
      <div className="flex items-start gap-3">
        <span className="mt-0.5 grid h-7 w-7 shrink-0 place-items-center rounded-full bg-ember/15 text-[13px] font-bold text-ember">!</span>
        <div className="min-w-0 flex-1">
          <div className="text-[10px] font-semibold uppercase tracking-[0.14em] text-ember">{failure.category}</div>
          <h3 className="mt-0.5 text-[14px] font-semibold tracking-[-0.01em] text-frost">{failure.title}</h3>
          <p className="mt-1 text-[12.5px] leading-relaxed text-frost-dim">{failure.recovery}</p>
          <details className="mt-2.5 rounded-[12px] border border-line bg-surface-inset">
            <summary className="cursor-pointer list-none px-3 py-2 text-[11px] font-medium text-frost-faint transition hover:text-frost">
              Diagnostic Details
            </summary>
            <pre className="max-h-52 overflow-auto whitespace-pre-wrap break-words border-t border-line px-3.5 py-2.5 font-mono text-[11px] leading-relaxed text-frost-dim">{failure.detail}</pre>
          </details>
        </div>
      </div>
    </div>
  );
}

function EmptyReply() {
  return (
    <div className="glass-soft flex items-start gap-3 rounded-[16px] border border-amber-hint/25 bg-amber-hint/8 px-4 py-3" role="status">
      <span className="grid h-6 w-6 shrink-0 place-items-center rounded-full bg-amber-hint/15 text-[12px] text-amber-hint font-bold">…</span>
      <div>
        <div className="text-[13px] font-semibold text-frost">No response content received</div>
        <p className="mt-0.5 text-[12px] leading-relaxed text-frost-dim">
          The model completed without emitting text tokens. Resend your query or switch models.
        </p>
      </div>
    </div>
  );
}

/* ── Assistant turn + header ────────────────────────────────────────────── */

export const AssistantTurn = memo(function AssistantTurn({ m }: { m: MessageItem }) {
  const model = m.modelId ?? "";
  const hasBody = Boolean(m.content.trim()) || (m.toolCalls && m.toolCalls.length > 0);
  return (
    <div className="anim-rise">
      <Header model={model} mode={m.modeId} m={m} />
      {hasBody && <div className="mt-2 h-px w-full border-t border-line/60" />}
      {m.toolCalls?.length > 0 && <ToolGroup calls={m.toolCalls} live={false} />}
      {m.content.trim() ? (
        <Markdown text={m.content} />
      ) : (!m.toolCalls || m.toolCalls.length === 0) ? (
        <EmptyReply />
      ) : null}
      {footer(m)}
    </div>
  );
});

export const Header = memo(function Header({
  m,
  model,
  mode,
}: {
  m: MessageItem;
  model: string;
  mode?: string;
}) {
  const [copied, setCopied] = useState(false);
  const isPinned = m.isPinned ?? false;

  const togglePin = () => {
    useNexus.getState().toggleMessagePin(m.id);
    void api.pinMessage(m.id, !isPinned).catch(() => undefined);
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(m.content);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {}
  };
  const tone = mode ? MODE_TONE[mode]?.color : undefined;
  return (
    <div className="group mb-2.5 flex flex-wrap items-center gap-2.5">
      <span className="text-[13.5px] leading-none font-bold text-teal-bright">✦</span>
      <span className="text-[13.5px] font-semibold tracking-[-0.01em] text-frost">nexus studio</span>
      <span className="text-[11px] font-medium tabular-nums text-frost-faint">
        {hm(m.timestamp)}
      </span>
      {mode && (
        <span
          className="rounded-full px-2.5 py-0.5 text-[10.5px] font-semibold"
          style={{ color: tone, background: `color-mix(in srgb, ${tone} 12%, transparent)` }}
        >
          {mode}
        </span>
      )}
      {model && <span className="font-mono text-[10px] text-frost-faint/75">{model}</span>}
      {isPinned && (
        <Badge
          variant="amber"
          className="inline-flex items-center gap-1 text-[10.5px] font-medium shadow-sm"
          title="Pinned Ground Truth — protected from context pruning and compaction"
        >
          <span>📌</span>
          <span>Pinned</span>
        </Badge>
      )}
      <span className="flex-1" />
      <div className="flex items-center gap-1">
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={togglePin}
          title={isPinned ? "Unpin turn (enable context pruning)" : "Pin turn as Ground Truth (prevent pruning & compaction)"}
          aria-label={isPinned ? "Unpin this turn" : "Pin this turn as ground truth"}
          className={`h-7 rounded-full px-2.5 pointer-fine:h-6 pointer-fine:px-2 text-[10.5px] transition flex items-center gap-1 pointer-coarse:opacity-100 ${
            isPinned
              ? "text-amber-hint font-medium hover:brightness-110"
              : "text-frost-dim hover:text-frost hover:bg-panel-soft opacity-75 pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100"
          }`}
        >
          <span>{isPinned ? "📌 Pinned" : "📌 Pin"}</span>
        </Button>
        {m.content.trim() && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={copy}
            aria-label={copied ? "Answer copied" : "Copy markdown"}
            className="h-7 rounded-full px-2.5 pointer-fine:h-6 pointer-fine:px-2 text-[10.5px] text-frost-dim transition pointer-coarse:opacity-100 hover:text-frost hover:bg-panel-soft pointer-fine:opacity-75 pointer-fine:group-hover:opacity-100"
          >
            {copied ? "✓ Copied" : "Copy"}
          </Button>
        )}
      </div>
    </div>
  );
});

function footer(m: MessageItem) {
  const bits: string[] = [];
  if (m.totalMs) bits.push(`▸ ${(m.totalMs / 1000).toFixed(1)}s`);
  if (m.thinkingMs) bits.push(`⏳ ${(m.thinkingMs / 1000).toFixed(1)}s think`);
  if (m.modelId) bits.push(`⚙ ${m.modelId}`);
  if (!bits.length) return null;
  return (
    <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line/60 pt-2 text-[10.5px] font-medium text-frost-faint">
      {bits.map((b, i) => (
        <span key={i}>{b}</span>
      ))}
    </div>
  );
}

/* ── Tool activity ──────────────────────────────────────────────────────── */

export const ToolGroup = memo(function ToolGroup({
  calls,
  live,
}: {
  calls: ToolCallEntry[];
  live: boolean;
}) {
  const bodyId = useId();
  const [open, setOpen] = useState(true);
  if (calls.length === 0) return null;
  const completed = calls.filter((call) => call.status === "done").length;
  const failed = calls.filter((call) => call.status === "error").length;
  const active = calls.filter((call) => call.status === "running" || call.status === "awaiting").length;
  const totalMs = calls.reduce((sum, call) => sum + (call.durationMs ?? 0), 0);
  const risk = RISK[calls[0]?.name] ?? "neutral";
  const riskTone = risk === "mutating"
    ? "text-amber-hint"
    : risk === "dangerous"
      ? "text-ember"
      : "text-teal-bright";

  return (
    <section className="mb-4" aria-label="Tool activity">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={bodyId}
        onClick={() => setOpen((v) => !v)}
        className="group/tg glass spring-press mb-2 flex w-full items-center gap-2.5 rounded-[16px] border border-line bg-panel-soft/60 px-3.5 py-2.5 text-left transition hover:border-line/80 hover:bg-panel-hover/40"
      >
        <span className={`grid h-6 w-6 place-items-center rounded-[9px] ${
          risk === "dangerous"
            ? "bg-ember/14 text-ember"
            : risk === "mutating"
              ? "bg-amber-hint/12 text-amber-hint"
              : "bg-teal-bright/12 text-teal-bright"
        }`}>
          <ToolGlyph />
        </span>
        <span className="text-[12.5px] font-semibold tracking-[-0.01em] text-frost-dim transition group-hover/tg:text-frost">
          Tool Activity
        </span>
        <Badge variant="secondary" className="px-2 py-0 text-[10px] font-medium tabular-nums">
          {calls.length}
        </Badge>
        <span className="ml-auto flex items-center gap-2.5 text-[10.5px] tabular-nums text-frost-faint">
          {active > 0 && (
            <span className="flex items-center gap-1.5 font-medium text-teal-bright">
              <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-teal-bright" />
              {active} running
            </span>
          )}
          {active === 0 && totalMs > 0 && <span>{(totalMs / 1000).toFixed(1)}s</span>}
          {completed > 0 && <span>{completed} done</span>}
          {failed > 0 && (
            <Badge variant="destructive" className="px-1.5 py-0 text-[9.5px] font-semibold">
              {failed} failed
            </Badge>
          )}
          <ChevronGlyph className="group-chevron" open={open} />
        </span>
      </button>

      {open && (
        <div id={bodyId} className="space-y-2">
          {calls.map((c) => (
            <ToolCard key={c.id} call={c} live={live && c.status !== "done" && c.status !== "error"} />
          ))}
        </div>
      )}
    </section>
  );
});

const ToolCard = memo(function ToolCard({ call: c, live }: { call: ToolCallEntry; live: boolean }) {
  const risk = RISK[c.name] ?? "neutral";
  const args = asRecord(c.args);
  const path = stringArg(args, "path");
  const argLine = path ?? argSummary(c);
  const generated = c.name === "write_file" ? stringArg(args, "content") : undefined;
  const before = c.name === "edit_file" ? stringArg(args, "old_text") : undefined;
  const after = c.name === "edit_file" ? stringArg(args, "new_text") : undefined;
  const fileEdit = c.name === "write_file" || c.name === "edit_file";
  const defaultOpen = c.status === "error" || fileEdit;
  const riskWord = risk === "mutating"
    ? "File change"
    : risk === "dangerous"
      ? "Runs command"
      : c.name === "todo_write"
        ? "Updates tasks"
        : c.name === "ask_user"
          ? "Needs input"
          : c.name === "think_again"
            ? "Review step"
            : "Read only";
  const tone = c.status === "error"
    ? "border-ember/40 bg-ember/5"
    : c.status === "awaiting"
      ? "border-amber-hint/45 bg-amber-hint/5"
      : c.status === "running"
        ? "border-teal-bright/40 bg-teal-bright/5"
        : "border-line bg-panel-soft/70";
  const riskTone = risk === "dangerous" ? "text-ember" : risk === "mutating" ? "text-amber-hint" : "text-teal-bright";

  return (
    <details className={`tool-card glass-soft group overflow-hidden rounded-[16px] border ${tone} transition-all`} open={defaultOpen}>
      {c.status === "running" && <div className="tool-progress h-[2px] w-full" aria-hidden />}
      <summary className="flex min-h-11 cursor-pointer list-none flex-col justify-center gap-0.5 px-3.5 py-2 text-[12px] transition hover:bg-panel-hover/50">
        <span className="flex min-w-0 items-center gap-2.5">
          <StatusPip status={c.status} live={live} />
          <span className="shrink-0 font-mono text-[12px] font-semibold tracking-[-0.01em] text-frost">{c.name}</span>
          <span className="ml-auto flex shrink-0 items-center gap-2">
            {c.durationMs !== undefined && c.status === "done" && (
              <span className="hidden text-[10px] tabular-nums text-frost-faint md:inline">{c.durationMs}ms</span>
            )}
            <StatusPill status={c.status} />
            <ChevronGlyph />
          </span>
        </span>
        <span className="flex min-w-0 items-center gap-2 pl-[32px]">
          <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-frost-faint" title={argLine}>
            {argLine}
          </span>
          <span className="hidden shrink-0 items-center gap-1 text-[9.5px] font-medium uppercase tracking-[0.08em] text-frost-faint/80 sm:flex">
            <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${riskTone}`} />
            {riskWord}
          </span>
        </span>
      </summary>

      <div className="space-y-2.5 border-t border-line/70 px-3.5 py-3">
        {c.output && !c.error && (
          <div className="flex max-h-48 items-start gap-2 overflow-y-auto rounded-[12px] bg-mint/10 px-3 py-2 text-[12px] leading-relaxed text-frost-dim">
            <span className="mt-px text-mint font-bold">✓</span>
            <span className="min-w-0 break-words">{c.output}</span>
          </div>
        )}
        {c.error && (
          <div className="rounded-[12px] border border-ember/25 bg-ember/8 px-3.5 py-2.5" role="alert">
            <div className="mb-1 text-[11px] font-semibold text-ember">Tool execution failed</div>
            <pre className="max-h-52 overflow-auto whitespace-pre-wrap break-words font-mono text-[11px] leading-relaxed text-frost-dim">{c.error}</pre>
          </div>
        )}
        {c.status === "done" && !c.output && !c.error && !fileEdit &&
          c.name !== "todo_write" && c.name !== "ask_user" && c.name !== "think_again" && (
          <div className="px-1 font-mono text-[11px] text-frost-faint">Completed with no output</div>
        )}
        {generated !== undefined && (
          <CodeCard
            code={generated}
            language={languageFromPath(path ?? "")}
            title={`Generated: ${path ?? "file"}`}
          />
        )}
        {before !== undefined && (
          <div className="grid gap-2.5 lg:grid-cols-2">
            <CodeCard
              code={before}
              language={languageFromPath(path ?? "")}
              title={`Original: ${path ?? "file"}`}
            />
            <CodeCard
              code={after ?? ""}
              language={languageFromPath(path ?? "")}
              title={`Modified: ${path ?? "file"}`}
            />
          </div>
        )}
        {!fileEdit && (
          <details className="rounded-[12px] border border-line bg-surface-inset">
            <summary className="cursor-pointer list-none px-3 py-2 text-[11px] font-medium text-frost-faint hover:text-frost">
              Inspect Arguments
            </summary>
            <pre className="max-h-56 overflow-auto border-t border-line px-3.5 py-2.5 font-mono text-[11px] leading-relaxed text-frost-dim">
              {argsJson(c)}
            </pre>
          </details>
        )}
      </div>
    </details>
  );
});

function StatusPip({ status, live }: { status: ToolCallEntry["status"]; live: boolean }) {
  switch (status) {
    case "running":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[8px] bg-teal-bright/15">
          <span className="anim-breathe h-2.5 w-[3px] rounded-full bg-teal-bright" />
        </span>
      );
    case "awaiting":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[8px] bg-amber-hint/15 text-amber-hint">
          <svg width="10" height="10" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
            <rect x="3.5" y="2.5" width="3.2" height="11" rx="1.4" />
            <rect x="9.3" y="2.5" width="3.2" height="11" rx="1.4" />
          </svg>
        </span>
      );
    case "done":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[8px] bg-mint/15 text-mint">
          <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="m3 8.6 3.3 3.2L13 4.8" />
          </svg>
        </span>
      );
    case "error":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[8px] bg-ember/15 text-ember">
          <svg width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M4 4l8 8M12 4l-8 8" />
          </svg>
        </span>
      );
    default:
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[8px] bg-panel-soft">
          <span className={`h-1.5 w-1.5 rounded-full bg-frost-faint/70 ${live ? "animate-pulse" : ""}`} />
        </span>
      );
  }
}

function StatusPill({ status }: { status: ToolCallEntry["status"] }) {
  const variant =
    status === "error"
      ? "destructive"
      : status === "done"
        ? "mint"
        : status === "awaiting"
          ? "amber"
          : "teal";
  return (
    <Badge variant={variant} className="shrink-0 px-2 py-0.5 text-[9.5px] font-semibold">
      {statusLabel(status)}
    </Badge>
  );
}

function statusLabel(status: ToolCallEntry["status"]): string {
  switch (status) {
    case "pending": return "Queued";
    case "awaiting": return "Approval needed";
    case "running": return "Running";
    case "done": return "Completed";
    case "error": return "Failed";
  }
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

function stringArg(args: Record<string, unknown>, key: string): string | undefined {
  return typeof args[key] === "string" ? args[key] as string : undefined;
}

function ToolGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m5.5 4-4 4 4 4M10.5 4l4 4-4 4M9.5 2l-3 12" />
    </svg>
  );
}

function ChevronGlyph({ className = "tool-chevron", open }: { className?: string; open?: boolean }) {
  return (
    <svg
      className={`${className} shrink-0 text-frost-faint transition-transform`}
      data-open={open}
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="m6 3 5 5-5 5" />
    </svg>
  );
}

function argSummary(c: ToolCallEntry): string {
  const a = (c.args ?? {}) as Record<string, unknown>;
  const first = Object.values(a)[0];
  if (typeof first === "string") return first.length > 90 ? first.slice(0, 90) + "…" : first;
  return Object.keys(a).slice(0, 3).join(", ");
}

function argsJson(c: ToolCallEntry): string {
  try {
    return JSON.stringify(c.args, null, 2);
  } catch {
    return String(c.args);
  }
}

function hm(iso: string): string {
  const d = new Date(iso);
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}
