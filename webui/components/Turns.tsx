"use client";

import { memo, useState, useId } from "react";
import type { MessageItem, ToolCallEntry, WelcomeInfo } from "@/types/wire";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { Markdown } from "./Markdown";
import {
  Code,
  Blocks,
  Bug,
  MessageSquare,
  PenTool,
  Stethoscope,
  GraduationCap,
  Copy,
  Check,
  Pin,
  PinOff,
  ChevronDown,
  ChevronRight,
  Sparkles,
  GitCommit,
  AlertCircle,
  Paperclip,
} from "lucide-react";

export const MODE_ICONS: Record<string, React.ReactNode> = {
  code: <Code size={14} strokeWidth={1.5} />,
  architect: <Blocks size={14} strokeWidth={1.5} />,
  debug: <Bug size={14} strokeWidth={1.5} />,
  general: <MessageSquare size={14} strokeWidth={1.5} />,
  creative: <PenTool size={14} strokeWidth={1.5} />,
  medical: <Stethoscope size={14} strokeWidth={1.5} />,
  tutor: <GraduationCap size={14} strokeWidth={1.5} />,
};

/* ── Connecting Hero (blank-void guard) ─────────────────────────────────── */

export function ConnectingHero() {
  return (
    <div className="mx-auto my-12 w-full max-w-lg rounded-xl border border-line bg-surface-1 p-8 text-center space-y-3">
      <div className="mx-auto flex h-10 w-10 items-center justify-center rounded-lg border border-line bg-surface-2 text-live">
        <span className="h-2.5 w-2.5 rounded-full bg-live anim-live-pulse" />
      </div>
      <h2 className="text-lg font-semibold text-fg">Connecting to Nexus…</h2>
      <p className="text-xs text-fg-muted max-w-xs mx-auto">
        Nexus Studio runs locally. Initializing context and session state.
      </p>
    </div>
  );
}

/* ── Welcome Hero ───────────────────────────────────────────────────────── */

export function WelcomeHero({ w }: { w: WelcomeInfo }) {
  const currentMode = w.mode.toLowerCase();
  const modeIcon = MODE_ICONS[currentMode] || <Code size={14} strokeWidth={1.5} />;

  return (
    <div className="mx-auto my-8 w-full max-w-2xl rounded-xl border border-line bg-surface-1 p-8 space-y-6 select-none">
      <div className="space-y-2">
        <div className="flex items-center gap-2">
          <div className="flex h-7 w-7 items-center justify-center rounded-md border border-line bg-surface-2 text-live">
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6">
              <path d="M8 1.5 14.5 5.2v5.6L8 14.5 1.5 10.8V5.2L8 1.5Z" strokeLinejoin="round" />
              <circle cx="8" cy="8" r="1.8" fill="currentColor" />
            </svg>
          </div>
          <span className="text-xs font-semibold uppercase tracking-wider text-fg-subtle">Workspace</span>
        </div>
        <h1 className="text-2xl font-semibold tracking-tight text-fg">Nexus Studio</h1>
        <p className="text-sm text-fg-muted max-w-lg">
          Your workspace co-driver — plan, build, review, and verify code with local safety gates.
        </p>
      </div>

      {/* Meta chips */}
      <div className="flex flex-wrap items-center gap-2 pt-1 border-t border-line/60">
        <span className="inline-flex items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 py-1 font-mono text-2xs text-fg-muted">
          <span>◆</span>
          <span>{w.model.replace("gemini-", "").replace("-latest", "")}</span>
        </span>
        <span className="inline-flex items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 py-1 text-2xs text-fg-muted font-medium">
          {modeIcon}
          <span className="capitalize">{w.mode}</span>
        </span>
        {w.gitBranch && (
          <span className="inline-flex items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 py-1 font-mono text-2xs text-fg-muted">
            <span>⌥</span>
            <span>{w.gitBranch}</span>
          </span>
        )}
        <span className={`inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-2xs font-medium ${
          w.hasApiKey
            ? "border-ok/25 bg-ok-soft text-ok"
            : "border-attn/25 bg-attn-soft text-attn"
        }`}>
          <span>{w.hasApiKey ? "●" : "⚠"}</span>
          <span>{w.hasApiKey ? "API Connected" : "No API Key"}</span>
        </span>
      </div>

      {/* Quick-start topic actions */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-2">
        <QuickStartCard
          icon={<Code size={16} strokeWidth={1.5} />}
          title="Software Engineering"
          desc="Architect features, run tests, review pull requests and diffs."
          prompt="Architect a clean implementation for "
        />
        <QuickStartCard
          icon={<Blocks size={16} strokeWidth={1.5} />}
          title="System Architecture"
          desc="Analyze trade-offs, draft specifications and RFC documents."
          prompt="/plan Design a scalable architectural plan for "
        />
        <QuickStartCard
          icon={<Bug size={16} strokeWidth={1.5} />}
          title="Root-Cause Debugging"
          desc="Investigate panics, reproduce race conditions, and fix errors."
          prompt="Debug the following issue: "
        />
        <QuickStartCard
          icon={<PenTool size={16} strokeWidth={1.5} />}
          title="Technical Documentation"
          desc="Draft guides, document design systems, and author manuals."
          prompt="Draft comprehensive technical documentation for "
        />
      </div>
    </div>
  );
}

function QuickStartCard({
  icon,
  title,
  desc,
  prompt,
}: {
  icon: React.ReactNode;
  title: string;
  desc: string;
  prompt: string;
}) {
  return (
    <button
      type="button"
      onClick={() => {
        window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: prompt }));
      }}
      className="flex flex-col gap-1.5 rounded-lg border border-line bg-surface-2/50 p-3.5 text-left transition hover:border-line-strong hover:bg-surface-2 active:scale-[0.99]"
    >
      <div className="flex items-center gap-2 text-fg">
        <span className="text-live">{icon}</span>
        <span className="text-xs font-semibold">{title}</span>
      </div>
      <p className="text-2xs text-fg-muted leading-relaxed">{desc}</p>
    </button>
  );
}

/* ── User Turn ──────────────────────────────────────────────────────────── */

export const UserTurn = memo(function UserTurn({ m }: { m: MessageItem }) {
  return (
    <div className="group flex flex-col items-end gap-1.5 self-end max-w-[85%]">
      {/* User message: surface-2 block with 12px radius, no avatar (Section 12) */}
      <div className="rounded-xl border border-line bg-surface-2 px-4 py-3 text-fg shadow-raised">
        <p className="whitespace-pre-wrap text-sm leading-relaxed text-fg selection:bg-live-soft">
          {m.content}
        </p>
        {m.attachments && m.attachments.length > 0 && (
          <div className="mt-2.5 flex flex-wrap gap-1.5">
            {m.attachments.map((a) => (
              <span
                key={a.filePath}
                className="inline-flex max-w-full items-center gap-1.5 truncate rounded-md bg-surface-3 border border-line px-2 py-0.5 text-xs text-fg-muted font-mono"
              >
                <Paperclip className="h-3 w-3 shrink-0 text-fg-subtle" />
                <span className="truncate">{a.fileName} · {a.formattedSize}</span>
              </span>
            ))}
          </div>
        )}
      </div>
      <div className="flex items-center gap-1.5 px-1 font-mono text-2xs tabular-nums text-fg-subtle opacity-70 group-hover:opacity-100 transition-opacity">
        {hm(m.timestamp)}
      </div>
    </div>
  );
});

/* ── System Notice ──────────────────────────────────────────────────────── */

export const SystemNotice = memo(function SystemNotice({ m }: { m: MessageItem }) {
  return (
    <div className="flex justify-center my-2">
      <div className="rounded-full border border-line bg-surface-2 px-4 py-1 text-center text-xs font-medium text-fg-muted">
        {m.content.replace(/^\*\*|\*\*$/g, "").replace(/\*\*/g, "")}
      </div>
    </div>
  );
});

/* ── Assistant Turn ─────────────────────────────────────────────────────── */

export const AssistantTurn = memo(function AssistantTurn({ m }: { m: MessageItem }) {
  const model = m.modelId ?? "";
  const hasBody = Boolean(m.content.trim()) || (m.toolCalls && m.toolCalls.length > 0);

  return (
    <div className="space-y-3">
      {/* Turn Header */}
      <TurnHeader model={model} mode={m.modeId} m={m} />

      {/* The Thread: Tool Activity with signature hairline & step nodes */}
      {m.toolCalls && m.toolCalls.length > 0 && (
        <TheThread calls={m.toolCalls} live={false} />
      )}

      {/* Assistant message: plain prose on the canvas, no bubble (Section 12) */}
      {m.content.trim() ? (
        <Markdown text={m.content} />
      ) : (!m.toolCalls || m.toolCalls.length === 0) ? (
        <div className="rounded-lg border border-line bg-surface-2 p-3 text-xs text-fg-muted">
          Empty response received.
        </div>
      ) : null}

      {/* Footer stats */}
      {turnFooter(m)}
    </div>
  );
});

export const TurnHeader = memo(function TurnHeader({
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

  const modeIcon = mode ? MODE_ICONS[mode.toLowerCase()] : null;

  return (
    <div className="group mb-2 flex items-center gap-2.5 text-xs select-none">
      <div className="flex h-5 w-5 items-center justify-center rounded bg-surface-2 text-live border border-line">
        <Sparkles size={11} strokeWidth={1.5} />
      </div>
      <span className="font-semibold text-fg text-xs">nexus studio</span>
      <span className="font-mono text-2xs tabular-nums text-fg-subtle">{hm(m.timestamp)}</span>

      {mode && (
        <span className="inline-flex items-center gap-1 rounded bg-surface-2 border border-line px-1.5 py-0.5 text-2xs font-medium text-fg-muted capitalize">
          {modeIcon}
          <span>{mode}</span>
        </span>
      )}

      <span className="flex-1" />

      {/* Action buttons (Pin, Copy) */}
      <div className="flex items-center gap-1">
        <button
          type="button"
          onClick={togglePin}
          title={isPinned ? "Unpin turn" : "Pin turn as ground truth"}
          className={`flex h-6 items-center gap-1 rounded px-2 text-2xs transition ${
            isPinned
              ? "bg-attn-soft text-attn font-medium border border-attn/30"
              : "text-fg-subtle hover:text-fg hover:bg-surface-2"
          }`}
        >
          {isPinned ? <PinOff size={11} /> : <Pin size={11} />}
          <span>{isPinned ? "Pinned" : "Pin"}</span>
        </button>

        {m.content.trim() && (
          <button
            type="button"
            onClick={copy}
            title="Copy response markdown"
            className="flex h-6 items-center gap-1 rounded px-2 text-2xs text-fg-subtle hover:text-fg hover:bg-surface-2 transition"
          >
            {copied ? <Check size={11} className="text-ok" /> : <Copy size={11} />}
            <span>{copied ? "Copied" : "Copy"}</span>
          </button>
        )}
      </div>
    </div>
  );
});

function turnFooter(m: MessageItem) {
  const bits: string[] = [];
  if (m.totalMs) bits.push(`${(m.totalMs / 1000).toFixed(1)}s`);
  if (m.thinkingMs) bits.push(`${(m.thinkingMs / 1000).toFixed(1)}s think`);
  if (m.modelId) bits.push(m.modelId.replace("gemini-", "").replace("-latest", ""));
  if (!bits.length) return null;
  return (
    <div className="flex items-center gap-3 pt-2 text-2xs font-mono text-fg-subtle tabular-nums border-t border-line/40">
      {bits.map((b, i) => (
        <span key={i}>{b}</span>
      ))}
    </div>
  );
}

/* ── The Signature: The Thread (Section 9 & 12) ─────────────────────────── */

export function TheThread({
  calls,
  live,
}: {
  calls: ToolCallEntry[];
  live: boolean;
}) {
  if (calls.length === 0) return null;

  // Group consecutive read calls as specified in Section 9
  const groupedSteps = groupThreadCalls(calls);

  return (
    <div className="relative pl-6 my-4 space-y-3">
      {/* 1px Vertical Thread Hairline */}
      <div className="absolute left-2.5 top-2 bottom-2 w-px bg-line" />

      {groupedSteps.map((step, idx) => (
        <ThreadStepCard key={idx} step={step} live={live} />
      ))}
    </div>
  );
}

interface ThreadStep {
  id: string;
  kind: "single" | "grouped_reads";
  title: string;
  detail?: string;
  meta?: string;
  status: ToolCallEntry["status"];
  calls: ToolCallEntry[];
}

function groupThreadCalls(calls: ToolCallEntry[]): ThreadStep[] {
  const steps: ThreadStep[] = [];
  let readBuffer: ToolCallEntry[] = [];

  const flushReads = () => {
    if (readBuffer.length === 0) return;
    if (readBuffer.length === 1) {
      const c = readBuffer[0];
      steps.push({
        id: c.id,
        kind: "single",
        title: c.name,
        detail: getCallPath(c),
        meta: c.durationMs ? `${c.durationMs}ms` : undefined,
        status: c.status,
        calls: [c],
      });
    } else {
      const paths = readBuffer.map((c) => getCallPath(c) || c.name).filter(Boolean).join(", ");
      const totalMs = readBuffer.reduce((acc, c) => acc + (c.durationMs ?? 0), 0);
      const isAnyRunning = readBuffer.some((c) => c.status === "running");
      const isAnyError = readBuffer.some((c) => c.status === "error");
      steps.push({
        id: `grouped-${readBuffer[0].id}`,
        kind: "grouped_reads",
        title: `Read ${readBuffer.length} files`,
        detail: paths,
        meta: totalMs > 0 ? `${totalMs}ms` : undefined,
        status: isAnyError ? "error" : isAnyRunning ? "running" : "done",
        calls: [...readBuffer],
      });
    }
    readBuffer = [];
  };

  for (const c of calls) {
    const isRead =
      c.name === "read_file" ||
      c.name === "list_directory" ||
      c.name === "glob_search" ||
      c.name === "search_files";

    if (isRead) {
      readBuffer.push(c);
    } else {
      flushReads();
      steps.push({
        id: c.id,
        kind: "single",
        title: c.name,
        detail: getCallPath(c),
        meta: c.durationMs ? `${c.durationMs}ms` : undefined,
        status: c.status,
        calls: [c],
      });
    }
  }
  flushReads();
  return steps;
}

function getCallPath(c: ToolCallEntry): string | undefined {
  const args = (c.args ?? {}) as Record<string, unknown>;
  if (typeof args.path === "string") return args.path;
  if (typeof args.command === "string") return args.command.slice(0, 50);
  return undefined;
}

function ThreadStepCard({ step, live }: { step: ThreadStep; live: boolean }) {
  const [open, setOpen] = useState(step.status === "error" || step.status === "awaiting");
  const isWait = step.status === "awaiting";
  const isRunning = step.status === "running";
  const isError = step.status === "error";

  return (
    <div className="relative group">
      {/* Node shape & color (Section 9) */}
      <div className="absolute -left-[19px] top-1">
        {isWait ? (
          <div className="h-2.5 w-2.5 rounded-full border-2 border-attn bg-surface-1" />
        ) : isRunning ? (
          <div className="h-2.5 w-2.5 rounded-full bg-live anim-live-pulse" />
        ) : isError ? (
          <div className="h-2 w-2 rounded-full bg-err" />
        ) : (
          <div className="h-2 w-2 rounded-full bg-fg-subtle" />
        )}
      </div>

      {/* Step Header: one line (title, detail, meta) */}
      <button
        type="button"
        onClick={() => setOpen(!open)}
        className="flex h-6 w-full items-center gap-2 text-left text-xs hover:bg-surface-2/40 px-1 rounded transition select-none"
      >
        <span
          className={`font-mono text-xs ${
            isWait
              ? "text-attn font-semibold"
              : isRunning
                ? "text-live font-semibold"
                : isError
                  ? "text-err font-medium"
                  : "text-fg font-medium"
          }`}
        >
          {step.title}
        </span>

        {step.detail && (
          <span className="hidden sm:inline font-mono text-2xs text-fg-subtle truncate max-w-sm">
            {step.detail}
          </span>
        )}

        <span className="ml-auto flex items-center gap-1.5 font-mono text-2xs tabular-nums text-fg-subtle shrink-0">
          {step.meta}
          {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        </span>
      </button>

      {/* Expandable Step Body (Grid rows 0 -> 1 expansion) */}
      {open && (
        <div className="mt-2 pl-2 space-y-2 border-l border-line/60">
          {step.calls.map((c) => (
            <div key={c.id} className="space-y-1.5">
              {c.error && (
                <div className="rounded border border-err/30 bg-err-soft p-2.5 text-2xs text-err font-mono">
                  {c.error}
                </div>
              )}
              {c.output && (
                <pre className="max-h-48 overflow-auto rounded border border-line bg-surface-2 p-2.5 font-mono text-2xs text-fg-muted leading-relaxed whitespace-pre-wrap">
                  {c.output}
                </pre>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/* ── Inline Decision Card (Section 9 & 11) ──────────────────────────────── */

export function InlineDecisionCard({
  title,
  detail,
  primaryLabel,
  secondaryLabel,
  ghostLabel,
  onPrimary,
  onSecondary,
  onGhost,
}: {
  title: string;
  detail: string;
  primaryLabel: string;
  secondaryLabel?: string;
  ghostLabel?: string;
  onPrimary: () => void;
  onSecondary?: () => void;
  onGhost?: () => void;
}) {
  return (
    <div className="rounded-xl border border-attn/35 bg-attn-soft p-4 space-y-3">
      <div className="flex items-center justify-between">
        <span className="text-sm font-medium text-fg">{title}</span>
        <span className="text-2xs font-mono text-attn bg-attn/10 px-2 py-0.5 rounded border border-attn/20">
          decision needed
        </span>
      </div>
      <p className="text-xs text-fg-muted leading-relaxed font-mono">{detail}</p>
      <div className="flex items-center gap-2 pt-1">
        <button
          type="button"
          onClick={onPrimary}
          className="h-8 rounded-md bg-primary px-3 text-xs font-medium text-primary-fg hover:opacity-90 active:scale-[0.98] transition"
        >
          {primaryLabel}
        </button>
        {secondaryLabel && onSecondary && (
          <button
            type="button"
            onClick={onSecondary}
            className="h-8 rounded-md border border-line bg-surface-2 px-3 text-xs font-medium text-fg hover:bg-surface-3 active:scale-[0.98] transition"
          >
            {secondaryLabel}
          </button>
        )}
        {ghostLabel && onGhost && (
          <button
            type="button"
            onClick={onGhost}
            className="h-8 rounded-md px-3 text-xs font-medium text-fg-muted hover:text-fg active:scale-[0.98] transition"
          >
            {ghostLabel}
          </button>
        )}
      </div>
    </div>
  );
}

function hm(iso: string): string {
  const d = new Date(iso);
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}
