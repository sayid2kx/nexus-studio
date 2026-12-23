"use client";

import { memo, useEffect, useState } from "react";
import type { MessageItem, ToolCallEntry, WelcomeInfo } from "@/types/wire";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { shortModelName } from "@/lib/modes";
import { getCachedHighlight, highlightCode } from "@/lib/highlighter";
import {
  normalizeVerificationLanguage,
  parseRunCodeOutput,
  parseToolArgs,
  shouldAutoExpandToolCall,
} from "@/lib/tool-calls";
import {
  fallbackModelFor,
  findRetryPrompt,
  parseNoOutputTurn,
  parseSystemNotice,
  parseUserTurn,
  type ErrorCategory,
  type ParsedNoOutput,
  type ParsedSystemNotice,
} from "@/lib/errors";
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
  AlertCircle,
  AlertTriangle,
  Clock,
  Gauge,
  KeyRound,
  WifiOff,
  RotateCcw,
  Database,
  Paperclip,
  GitBranch,
  Folder,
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
  const workspaceName = w.cwd ? w.cwd.split("/").filter(Boolean).pop() || "nexus-rs" : "nexus-rs";
  const gitBranch = w.gitBranch || "master";

  const suggestions = [
    {
      num: 1,
      title: "Build a feature",
      desc: "Architect it, run the tests, review the diff",
      prompt: "Architect a clean implementation for ",
      active: true,
    },
    {
      num: 2,
      title: "Design a system",
      desc: "Weigh trade-offs and draft specs or RFCs",
      prompt: "Analyze read-only and design a scalable architectural plan for ",
      active: false,
    },
    {
      num: 3,
      title: "Find a root cause",
      desc: "Investigate panics and reproduce race conditions",
      prompt: "Debug the following issue: ",
      active: false,
    },
    {
      num: 4,
      title: "Write documentation",
      desc: "Guides, design docs and manuals",
      prompt: "Draft comprehensive technical documentation for ",
      active: false,
    },
  ];

  const handleSelect = (prompt: string) => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: prompt }));
  };

  return (
    <div className="mx-auto my-0 sm:my-auto w-full max-w-2xl py-1.5 sm:py-6 space-y-3 sm:space-y-6 select-none">
      <div className="space-y-1.5 sm:space-y-2">
        <h1 className="text-2xl sm:text-[28px] font-semibold tracking-tight text-fg">
          What are we building?
        </h1>
        <p className="text-sm text-fg-muted max-w-lg">
          Plan, build, review and verify code with local safety gates.
        </p>

        {/* Git & Workspace meta line */}
        <div className="flex items-center gap-4 text-xs font-mono text-fg-subtle pt-0.5 sm:pt-1 pb-0.5 sm:pb-1">
          <div className="flex items-center gap-1.5">
            <GitBranch size={13} strokeWidth={1.5} className="text-fg-subtle" />
            <span>{gitBranch}</span>
          </div>
          <div className="flex items-center gap-1.5">
            <Folder size={13} strokeWidth={1.5} className="text-fg-subtle" />
            <span>{workspaceName}</span>
          </div>
        </div>
      </div>

      {/* Suggestions list on The Thread line */}
      <div className="relative pl-6 space-y-0.5 sm:space-y-1.5 pt-0.5 sm:pt-1">
        {/* Continuous vertical line */}
        <div className="absolute left-[7px] top-3.5 bottom-3.5 w-px bg-line" />

        {suggestions.map((item) => (
          <button
            key={item.num}
            type="button"
            onClick={() => handleSelect(item.prompt)}
            className="group relative flex w-full items-center justify-between rounded-lg px-3 py-1.5 sm:py-2 text-left transition hover:bg-surface-2/60 active:scale-[0.99] cursor-pointer"
          >
            {/* Thread node on the vertical line */}
            <div className="absolute -left-6 top-1/2 -translate-y-1/2 flex items-center justify-center">
              {item.active ? (
                <div className="h-2.5 w-2.5 rounded-full bg-fg ring-4 ring-canvas" />
              ) : (
                <div className="h-2.5 w-2.5 rounded-full border border-line-strong bg-canvas group-hover:border-fg transition-colors" />
              )}
            </div>

            {/* Title & Description */}
            <div className="flex flex-col sm:flex-row sm:items-center gap-1 sm:gap-6 min-w-0 pr-4">
              <span className="w-36 sm:w-44 shrink-0 text-xs font-medium text-fg group-hover:text-fg transition-colors">
                {item.title}
              </span>
              <span className="text-xs text-fg-muted truncate">
                {item.desc}
              </span>
            </div>

            {/* Badge [ 1 ] */}
            <kbd className="shrink-0 rounded border border-line bg-surface-2/60 px-2 py-0.5 font-mono text-xs text-fg-subtle group-hover:border-line-strong group-hover:text-fg transition-colors">
              {item.num}
            </kbd>
          </button>
        ))}
      </div>
    </div>
  );
}

/* ── User Turn ──────────────────────────────────────────────────────────── */

export const UserTurn = memo(function UserTurn({ m }: { m: MessageItem }) {
  const parsed = parseUserTurn(m.content);
  const busy = useNexus((x) =>
    Boolean(x.session?.busy || x.session?.planRunning || x.session?.goal?.status === "running"),
  );
  const onBranch = () => {
    void api
      .branch(m.id)
      .then((res) => {
        if (res.prompt) {
          useNexus.getState().requestComposerPrefill(res.prompt);
          pushToast("Branched here — edit the prompt and resend", "info");
        }
      })
      .catch((err) => pushToast(err instanceof Error ? err.message : String(err), "error"));
  };
  return (
    <div className="group flex flex-col items-end gap-1.5 self-end max-w-[85%]">
      {/* User message: surface-2 bubble anchored to the right edge */}
      <div className="rounded-2xl rounded-br-md border border-line bg-surface-2 px-4 py-3 text-fg shadow-raised">
        {parsed.routeLabel && parsed.routeLabel !== "Auto" && (
          <div className="mb-1.5 inline-flex items-center gap-1 rounded border border-line bg-surface-1 px-2 py-0.5 text-[10.5px] font-medium text-fg-muted">
            <Sparkles size={10} className="text-live" aria-hidden="true" />
            <span>{parsed.routeLabel}</span>
          </div>
        )}
        <p className="whitespace-pre-wrap text-sm leading-relaxed text-fg selection:bg-live-soft">
          {parsed.body}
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
        <button
          type="button"
          onClick={onBranch}
          disabled={busy}
          aria-label="Edit and branch from here"
          title="Edit and branch from here — drops this turn and everything after it, then loads the prompt in the composer"
          className="inline-flex items-center gap-1 rounded px-1 py-0.5 text-fg-subtle transition-opacity hover:text-fg focus-visible:opacity-100 focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-40 sm:opacity-0 sm:group-hover:opacity-100 sm:pointer-coarse:opacity-100"
        >
          <GitBranch size={11} aria-hidden="true" />
          <span>Edit</span>
        </button>
      </div>
    </div>
  );
});

/* ── System Notice & Inline Errors ──────────────────────────────────────── */

function categoryIcon(category?: ErrorCategory, isWarning?: boolean) {
  if (isWarning) return <AlertTriangle size={15} strokeWidth={1.75} />;
  switch (category) {
    case "high_demand":
      return <Gauge size={15} strokeWidth={1.75} />;
    case "rate_limit":
      return <Clock size={15} strokeWidth={1.75} />;
    case "auth":
      return <KeyRound size={15} strokeWidth={1.75} />;
    case "network":
      return <WifiOff size={15} strokeWidth={1.75} />;
    case "context_limit":
      return <Database size={15} strokeWidth={1.75} />;
    default:
      return <AlertCircle size={15} strokeWidth={1.75} />;
  }
}

function useTurnRecovery(messageId: string) {
  const busy = useNexus((x) =>
    Boolean(x.session?.busy || x.session?.planRunning || x.session?.goal?.status === "running"),
  );
  const currentModel = useNexus((x) => x.session?.model);
  const hasPrompt = useNexus((x) =>
    Boolean(findRetryPrompt(x.session?.history ?? [], messageId)),
  );
  const fallback = fallbackModelFor(currentModel);

  const retry = (modelOverride?: { id: string; fullName: string }) => {
    const state = useNexus.getState();
    const isBusy = Boolean(
      state.session?.busy || state.session?.planRunning || state.session?.goal?.status === "running",
    );
    if (isBusy) return;
    const prompt = findRetryPrompt(state.session?.history ?? [], messageId);
    if (!prompt) {
      pushToast("No previous prompt found to retry", "info");
      return;
    }
    if (modelOverride) {
      void api
        .message(prompt, { model: modelOverride.id })
        .then(() => {
          useNexus.getState().patchSession({
            model: modelOverride.id,
            modelName: modelOverride.fullName,
          });
        })
        .catch((err) => pushToast(err instanceof Error ? err.message : String(err), "error"));
      return;
    }
    void api
      .message(prompt)
      .catch((err) => pushToast(err instanceof Error ? err.message : String(err), "error"));
  };

  const compact = () => {
    const state = useNexus.getState();
    if (state.session?.busy) return;
    void api
      .message("/compact")
      .then(() => pushToast("Compacting session history…", "info"))
      .catch((err) => pushToast(err instanceof Error ? err.message : String(err), "error"));
  };

  return { busy, hasPrompt, fallback, retry, compact };
}

function CopyDetailsControl({ text }: { text: string }) {
  const [status, setStatus] = useState<"idle" | "copied" | "failed">("idle");

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setStatus("copied");
    } catch {
      setStatus("failed");
    }
    window.setTimeout(() => setStatus("idle"), 2000);
  };

  return (
    <span className="inline-flex items-center gap-1.5">
      <button
        type="button"
        onClick={() => void copy()}
        aria-label="Copy error details"
        className="inline-flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-xs font-medium text-fg-muted hover:bg-surface-3 hover:text-fg active:scale-[0.98] transition"
      >
        {status === "copied" ? <Check size={12} className="text-ok" /> : <Copy size={12} />}
        <span>Copy details</span>
      </button>
      <span role="status" className="text-2xs text-fg-subtle">
        {status === "copied" ? "Copied" : status === "failed" ? "Copy failed" : ""}
      </span>
    </span>
  );
}

function InlineNoticeCard({ m, parsed }: { m: MessageItem; parsed: ParsedSystemNotice }) {
  const { busy, hasPrompt, fallback, retry, compact } = useTurnRecovery(m.id);
  const isError = parsed.kind === "error";
  const showActions =
    (parsed.retryable && hasPrompt) ||
    parsed.suggestCompact ||
    Boolean(parsed.rawDetails);

  return (
    <div
      role={isError ? "alert" : "status"}
      className={`rounded-xl border bg-surface-1 p-4 shadow-raised space-y-3 ${
        isError ? "border-err/30" : "border-attn/35"
      }`}
    >
      <div className="flex items-start gap-3">
        <span
          aria-hidden="true"
          className={`mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${
            isError
              ? "border-err/25 bg-err-soft text-err"
              : "border-attn/25 bg-attn-soft text-attn"
          }`}
        >
          {categoryIcon(parsed.category, !isError)}
        </span>

        <div className="min-w-0 flex-1 space-y-1.5">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-semibold leading-snug text-fg">
              {parsed.title ?? (isError ? "Request failed" : "Attention")}
            </span>
            {parsed.badge && (
              <span
                className={`rounded-md border px-1.5 py-0.5 font-mono text-[10.5px] font-medium ${
                  isError
                    ? "border-err/25 bg-err-soft text-err"
                    : "border-attn/25 bg-attn-soft text-attn"
                }`}
              >
                {parsed.badge}
              </span>
            )}
          </div>

          {parsed.markdownBody ? (
            <div className="text-xs leading-relaxed text-fg-muted">
              <Markdown text={parsed.markdownBody} />
            </div>
          ) : parsed.summary ? (
            <p className="text-xs leading-relaxed text-fg-muted break-words">
              {parsed.summary}
            </p>
          ) : null}

          {parsed.hint && (
            <p className="text-xs leading-relaxed text-fg-subtle">{parsed.hint}</p>
          )}
        </div>
      </div>

      {showActions && (
        <div className="flex flex-wrap items-center gap-2 pl-10">
          {parsed.retryable && hasPrompt && (
            <button
              type="button"
              disabled={busy}
              onClick={() => retry()}
              className="inline-flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-medium text-primary-fg shadow-raised hover:opacity-90 active:scale-[0.98] transition disabled:opacity-40 disabled:pointer-events-none"
            >
              <RotateCcw size={12} />
              <span>Retry</span>
            </button>
          )}

          {parsed.retryable && parsed.suggestModelSwitch && hasPrompt && (
            <button
              type="button"
              disabled={busy}
              onClick={() => retry(fallback)}
              className="inline-flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-xs font-medium text-fg hover:bg-surface-3 active:scale-[0.98] transition disabled:opacity-40 disabled:pointer-events-none"
            >
              <Sparkles size={12} className="text-live" />
              <span>{fallback.label}</span>
            </button>
          )}

          {parsed.suggestCompact && (
            <button
              type="button"
              disabled={busy}
              onClick={compact}
              className="inline-flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-xs font-medium text-fg hover:bg-surface-3 active:scale-[0.98] transition disabled:opacity-40 disabled:pointer-events-none"
            >
              <Database size={12} />
              <span>Compact context</span>
            </button>
          )}

          {parsed.rawDetails && <CopyDetailsControl text={parsed.rawDetails} />}
        </div>
      )}

      {parsed.rawDetails && (
        <details className="group/details pl-10">
          <summary className="inline-flex cursor-pointer list-none items-center gap-1.5 rounded px-1 py-0.5 text-2xs font-medium text-fg-subtle hover:text-fg select-none [&::-webkit-details-marker]:hidden">
            <ChevronRight
              size={12}
              className="shrink-0 transition-transform duration-150 group-open/details:rotate-90"
            />
            <span>Technical details</span>
          </summary>
          <pre className="mt-2 max-h-48 overflow-auto rounded-lg border border-line bg-surface-2 p-3 font-mono text-2xs leading-relaxed text-fg-muted whitespace-pre-wrap break-words">
            {parsed.rawDetails}
          </pre>
        </details>
      )}
    </div>
  );
}

function NoOutputCard({ m, info }: { m: MessageItem; info: ParsedNoOutput }) {
  const { busy, hasPrompt, fallback, retry } = useTurnRecovery(m.id);

  return (
    <div
      role="status"
      className="rounded-xl border border-attn/35 bg-surface-1 p-4 shadow-raised space-y-3"
    >
      <div className="flex items-start gap-3">
        <span
          aria-hidden="true"
          className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-attn/25 bg-attn-soft text-attn"
        >
          <AlertTriangle size={15} strokeWidth={1.75} />
        </span>

        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-semibold leading-snug text-fg">{info.title}</span>
            {info.badge && (
              <span className="rounded-md border border-attn/25 bg-attn-soft px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-attn">
                {info.badge}
              </span>
            )}
          </div>
          <p className="text-xs leading-relaxed text-fg-muted">{info.summary}</p>
          <p className="text-xs leading-relaxed text-fg-subtle">{info.hint}</p>
        </div>
      </div>

      {info.retryable && hasPrompt && (
        <div className="flex flex-wrap items-center gap-2 pl-10">
          <button
            type="button"
            disabled={busy}
            onClick={() => retry()}
            className="inline-flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-medium text-primary-fg shadow-raised hover:opacity-90 active:scale-[0.98] transition disabled:opacity-40 disabled:pointer-events-none"
          >
            <RotateCcw size={12} />
            <span>Retry</span>
          </button>

          {info.suggestModelSwitch && (
            <button
              type="button"
              disabled={busy}
              onClick={() => retry(fallback)}
              className="inline-flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-xs font-medium text-fg hover:bg-surface-3 active:scale-[0.98] transition disabled:opacity-40 disabled:pointer-events-none"
            >
              <Sparkles size={12} className="text-live" />
              <span>{fallback.label}</span>
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export const SystemNotice = memo(function SystemNotice({ m }: { m: MessageItem }) {
  const parsed = parseSystemNotice(m.content);

  if (parsed.kind === "error" || parsed.kind === "warning") {
    return <InlineNoticeCard m={m} parsed={parsed} />;
  }

  if (parsed.kind === "rich") {
    return (
      <div className="rounded-xl border border-line bg-surface-1 px-4 py-3 shadow-raised">
        <Markdown text={parsed.markdownBody ?? m.content} />
      </div>
    );
  }

  return (
    <div className="flex justify-center my-2">
      <div className="rounded-full border border-line bg-surface-2 px-4 py-1 text-center text-xs font-medium text-fg-muted">
        {parsed.pillText}
      </div>
    </div>
  );
});

/* ── Assistant Turn ─────────────────────────────────────────────────────── */

export const AssistantTurn = memo(function AssistantTurn({
  m,
  routeLabel,
}: {
  m: MessageItem;
  routeLabel?: string;
}) {
  const model = m.modelId ?? "";
  const noOutput = parseNoOutputTurn(m.content, m.toolCalls?.length ?? 0);

  return (
    <div className="space-y-3">
      {/* Turn Header */}
      <TurnHeader model={model} mode={m.modeId} routeLabel={routeLabel} m={m} hideCopy={Boolean(noOutput)} />

      {m.thought && <ThinkingDisclosure text={m.thought} />}

      {/* The Thread: Tool Activity with signature hairline & step nodes */}
      {m.toolCalls && m.toolCalls.length > 0 && (
        <TheThread calls={m.toolCalls} live={false} />
      )}

      {/* Assistant message: plain prose on the canvas, or structured NoOutputCard */}
      {noOutput ? (
        <NoOutputCard m={m} info={noOutput} />
      ) : (
        <Markdown text={m.content} large />
      )}

      {/* Footer stats */}
      {turnFooter(m)}
    </div>
  );
});

export function ThinkingDisclosure({ text, live = false }: { text: string; live?: boolean }) {
  const [expanded, setExpanded] = useState(live);
  if (!text.trim()) return null;

  return (
    <section className="overflow-hidden rounded-xl border border-line bg-surface-1" aria-label="Model thinking">
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((value) => !value)}
        className="flex min-h-9 w-full items-center gap-2 px-3 py-2 text-left text-xs text-fg-muted transition hover:bg-surface-2 hover:text-fg"
      >
        {expanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
        <span className="font-medium text-fg">Thinking</span>
        <span className="text-2xs text-fg-subtle">{live ? "Live reasoning" : "Model reasoning"}</span>
        {live && <span className="ml-auto h-1.5 w-1.5 rounded-full bg-live anim-live-pulse" aria-label="Streaming" />}
      </button>
      {expanded && (
        <div className="border-t border-line px-3 py-2.5 whitespace-pre-wrap break-words text-xs leading-relaxed text-fg-muted">
          {text}
        </div>
      )}
    </section>
  );
}

export const TurnHeader = memo(function TurnHeader({
  m,
  model,
  mode,
  routeLabel,
  hideCopy = false,
}: {
  m: MessageItem;
  model: string;
  mode?: string;
  routeLabel?: string;
  hideCopy?: boolean;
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
  const pickedModelLabel = model ? shortModelName(model) : "";
  const showAutoRoute = routeLabel === "Auto" && pickedModelLabel && pickedModelLabel !== "Model";

  return (
    <div className="group mb-2 flex flex-wrap items-center gap-2 text-xs select-none">
      <div className="flex h-5 w-5 items-center justify-center rounded bg-surface-2 text-live border border-line">
        <Sparkles size={11} strokeWidth={1.5} />
      </div>
      <span className="font-semibold text-fg text-xs">nexus studio</span>
      <span className="font-mono text-2xs tabular-nums text-fg-subtle">{hm(m.timestamp)}</span>
      {m.thinkingMs !== undefined && m.thinkingMs !== null && (
        <span
          className="rounded-full border border-live/25 bg-live-soft px-2 py-0.5 font-mono text-2xs tabular-nums text-live"
          title="Time spent thinking before the first response token"
        >
          Thinking {(m.thinkingMs / 1000).toFixed(1)}s
        </span>
      )}

      {mode && (
        <span className="inline-flex items-center gap-1 rounded bg-surface-2 border border-line px-1.5 py-0.5 text-2xs font-medium text-fg-muted capitalize">
          {modeIcon}
          <span>{mode}</span>
        </span>
      )}

      {showAutoRoute && (
        <span
          className="inline-flex items-center gap-1 rounded bg-surface-2 border border-line px-1.5 py-0.5 text-2xs font-medium text-fg-muted"
          title={`Auto router selected ${pickedModelLabel}`}
        >
          <span>Auto</span>
          <span aria-hidden="true" className="text-fg-subtle">→</span>
          <span className="text-fg">{pickedModelLabel}</span>
        </span>
      )}

      <span className="flex-1" />

      {/* Action buttons (Pin, Copy): quiet until hover/focus (always on touch) */}
      <div
        className={`flex items-center gap-1 transition-opacity duration-150 focus-within:opacity-100 group-hover:opacity-100 ${
          isPinned ? "opacity-100" : "sm:opacity-0 sm:pointer-coarse:opacity-100"
        }`}
      >
        <button
          type="button"
          onClick={togglePin}
          title={isPinned ? "Unpin turn" : "Pin turn as ground truth"}
          className={`flex h-6 pointer-coarse:h-8 items-center gap-1 rounded px-2 pointer-coarse:px-2.5 text-2xs transition ${
            isPinned
              ? "bg-attn-soft text-attn font-medium border border-attn/30"
              : "text-fg-subtle hover:text-fg hover:bg-surface-2"
          }`}
        >
          {isPinned ? <PinOff size={11} /> : <Pin size={11} />}
          <span>{isPinned ? "Pinned" : "Pin"}</span>
        </button>

        {!hideCopy && m.content.trim() && (
          <button
            type="button"
            onClick={copy}
            title="Copy response markdown"
            className="flex h-6 pointer-coarse:h-8 items-center gap-1 rounded px-2 pointer-coarse:px-2.5 text-2xs text-fg-subtle hover:text-fg hover:bg-surface-2 transition"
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
  if (m.totalMs !== undefined && m.totalMs !== null) bits.push(`Completed in ${(m.totalMs / 1000).toFixed(1)}s`);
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

      {groupedSteps.map((step) => (
        <ThreadStepCard key={step.id} step={step} live={live} />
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
      c.name === "file_tree" ||
      c.name === "code_symbols" ||
      c.name === "grep" ||
      c.name === "glob" ||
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
  const args = parseToolArgs(c.args);
  if (c.name === "manage_process") {
    const action = typeof args.action === "string" ? args.action : "list";
    const cmd = typeof args.command === "string" ? args.command.slice(0, 48) : "";
    const id = typeof args.id === "string" ? args.id.slice(0, 8) : "";
    if (cmd) return `${action}: ${cmd}`;
    if (id) return `${action} (${id})`;
    return action;
  }
  if (c.name === "data_visualize") {
    const kind = typeof args.chart_type === "string" ? args.chart_type : "chart";
    const title = typeof args.title === "string" ? args.title.slice(0, 42) : "";
    return title ? `${kind}: ${title}` : kind;
  }
  if (c.name === "todo_write" && Array.isArray(args.todos)) {
    return `${args.todos.length} task${args.todos.length === 1 ? "" : "s"}`;
  }
  if (c.name === "calc_eval" && typeof args.expression === "string") {
    return args.expression.slice(0, 48);
  }
  if (c.name === "run_code") {
    const lang = normalizeVerificationLanguage(args.language);
    const firstLine =
      typeof args.code === "string"
        ? args.code
            .split("\n")
            .map((l) => l.trim())
            .find((l) => l.length > 0 && !l.startsWith("#include") && !l.startsWith("//")) ?? ""
        : "";
    return firstLine ? `${lang} · ${firstLine.slice(0, 42)}` : lang;
  }
  if (typeof args.path === "string") return args.path;
  if (typeof args.pattern === "string") return args.pattern;
  if (typeof args.query === "string") return args.query.slice(0, 48);
  if (typeof args.url === "string") return args.url;
  if (typeof args.command === "string") return args.command.slice(0, 50);
  return undefined;
}

function CopyTextButton({ text, label = "Copy" }: { text: string; label?: string }) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Clipboard may be unavailable in non-secure contexts; text stays selectable.
    }
  };

  return (
    <button
      type="button"
      onClick={() => void handleCopy()}
      aria-label={copied ? `${label} copied` : label}
      className="flex h-6 pointer-coarse:h-7 items-center gap-1 rounded px-1.5 text-[10.5px] font-sans text-fg-subtle hover:bg-surface-3 hover:text-fg transition"
    >
      {copied ? (
        <>
          <Check size={11} className="text-ok" />
          <span className="text-ok">Copied</span>
        </>
      ) : (
        <>
          <Copy size={11} />
          <span>Copy</span>
        </>
      )}
    </button>
  );
}

function ExecutedCodePanel({
  code,
  language,
  label = "Executed code",
}: {
  code: string;
  language: string;
  label?: string;
}) {
  const safeLanguage = normalizeVerificationLanguage(language);
  const cached = getCachedHighlight(code, safeLanguage);
  const [asyncHighlight, setAsyncHighlight] = useState<{
    code: string;
    language: string;
    html: string;
  } | null>(null);

  useEffect(() => {
    if (cached) return;
    let alive = true;
    void highlightCode(code, safeLanguage).then((out) => {
      if (alive && out !== null) {
        setAsyncHighlight({ code, language: safeLanguage, html: out });
      }
    });
    return () => {
      alive = false;
    };
  }, [code, safeLanguage, cached]);

  const html =
    cached ??
    (asyncHighlight?.code === code && asyncHighlight.language === safeLanguage
      ? asyncHighlight.html
      : null);
  const lineCount = code.split("\n").length;

  return (
    <div className="overflow-hidden rounded-lg border border-line bg-surface-1">
      <div className="flex h-7 items-center justify-between border-b border-line bg-surface-2/80 px-2.5 text-2xs">
        <div className="flex items-center gap-2 min-w-0">
          <span className="font-mono font-medium text-fg">{safeLanguage}</span>
          <span className="text-[10px] uppercase tracking-wider text-fg-subtle">{label}</span>
          <span className="hidden sm:inline font-mono text-[10px] text-fg-subtle tabular-nums">
            {lineCount} {lineCount === 1 ? "line" : "lines"}
          </span>
        </div>
        <CopyTextButton text={code} label="Copy executed code" />
      </div>
      <div className="max-h-72 overflow-auto px-3 py-2.5">
        {html ? (
          <div
            className="[&_pre]:!m-0 [&_pre]:!bg-transparent [&_pre]:!p-0 [&_code]:font-mono [&_code]:text-[11.5px] [&_code]:leading-relaxed"
            dangerouslySetInnerHTML={{ __html: html }}
          />
        ) : (
          <pre className="m-0 whitespace-pre font-mono text-[11.5px] leading-relaxed text-fg">
            <code>{code}</code>
          </pre>
        )}
      </div>
    </div>
  );
}

function RunCodeOutputPanel({ output }: { output: string }) {
  const parsed = parseRunCodeOutput(output);
  if (!parsed.structured) {
    return (
      <div className="overflow-hidden rounded-lg border border-line bg-surface-2">
        <div className="flex h-7 items-center justify-between border-b border-line px-2.5 text-2xs">
          <span className="text-[10px] uppercase tracking-wider text-fg-subtle">Execution output</span>
          <CopyTextButton text={parsed.raw} label="Copy output" />
        </div>
        <pre className="max-h-56 overflow-auto p-2.5 font-mono text-2xs text-fg-muted leading-relaxed whitespace-pre-wrap">
          {parsed.raw}
        </pre>
      </div>
    );
  }

  const copyTarget = parsed.stdout || parsed.stderr || output;
  return (
    <div className="overflow-hidden rounded-lg border border-line bg-surface-2">
      <div className="flex h-7 items-center justify-between border-b border-line px-2.5 text-2xs">
        <div className="flex items-center gap-2 min-w-0 truncate">
          <span className="text-[10px] uppercase tracking-wider text-fg-subtle">Execution output</span>
          {parsed.runtime && (
            <span className="font-mono text-[10.5px] text-fg-muted truncate">{parsed.runtime}</span>
          )}
          {parsed.statusText && (
            <span
              className={`rounded px-1.5 py-0.2 font-mono text-[10px] ${
                parsed.isFailure
                  ? "bg-err-soft text-err border border-err/25"
                  : "bg-surface-1 text-fg-subtle border border-line"
              }`}
            >
              {parsed.statusText}
            </span>
          )}
        </div>
        {copyTarget && <CopyTextButton text={copyTarget} label="Copy output" />}
      </div>
      <div className="space-y-1.5 p-2.5">
        {parsed.stdout && (
          <pre className="max-h-56 overflow-auto font-mono text-2xs text-fg leading-relaxed whitespace-pre-wrap">
            {parsed.stdout}
          </pre>
        )}
        {parsed.stderr && (
          <div className="rounded border border-err/25 bg-err-soft/50 p-2">
            <div className="mb-1 text-[10px] font-mono uppercase tracking-wider text-err">stderr</div>
            <pre className="max-h-40 overflow-auto font-mono text-2xs text-err leading-relaxed whitespace-pre-wrap">
              {parsed.stderr}
            </pre>
          </div>
        )}
        {parsed.note && (
          <div className="font-mono text-[11px] italic text-fg-subtle">{parsed.note}</div>
        )}
      </div>
    </div>
  );
}

function ThreadStepCard({ step, live }: { step: ThreadStep; live: boolean }) {
  const autoOpen =
    step.status === "error" ||
    step.status === "awaiting" ||
    step.calls.some(shouldAutoExpandToolCall);
  const [manualOpen, setManualOpen] = useState<boolean | null>(null);
  const open = manualOpen ?? autoOpen;
  const isWait = step.status === "awaiting";
  const isRunning = step.status === "running";
  const isError = step.status === "error";

  return (
    <div className="relative group">
      {/* Node shape & color (Section 9) */}
      <div className="absolute -left-[19px] top-1.5">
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
        aria-expanded={open}
        onClick={() => setManualOpen(!open)}
        className="flex min-h-7 pointer-coarse:min-h-8 w-full items-center gap-2 text-left text-xs hover:bg-surface-2/40 px-1.5 py-0.5 rounded transition select-none"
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

      {/* Expandable Step Body */}
      {open && (
        <div className="mt-2 pl-2 space-y-2 border-l border-line/60">
          {step.calls.map((c) => {
            const args = parseToolArgs(c.args);
            const runCodeSnippet =
              c.name === "run_code" && typeof args.code === "string" ? args.code : null;
            const runCodeLang =
              c.name === "run_code" ? normalizeVerificationLanguage(args.language) : "code";
            const runCodeStdin =
              c.name === "run_code" && typeof args.stdin === "string" && args.stdin.length > 0
                ? args.stdin
                : null;
            const calcExpression =
              c.name === "calc_eval" && typeof args.expression === "string" ? args.expression : null;
            const shellCommand =
              c.name === "run_command" && typeof args.command === "string" ? args.command : null;

            return (
              <div key={c.id} className="space-y-2">
                {runCodeSnippet && (
                  <ExecutedCodePanel code={runCodeSnippet} language={runCodeLang} />
                )}
                {runCodeStdin && (
                  <div className="overflow-hidden rounded-lg border border-line bg-surface-1">
                    <div className="flex h-6 items-center border-b border-line bg-surface-2/60 px-2.5 text-[10px] uppercase tracking-wider text-fg-subtle">
                      stdin
                    </div>
                    <pre className="max-h-32 overflow-auto p-2.5 font-mono text-2xs text-fg-muted leading-relaxed whitespace-pre-wrap">
                      {runCodeStdin}
                    </pre>
                  </div>
                )}
                {calcExpression && (
                  <div className="overflow-hidden rounded-lg border border-line bg-surface-1">
                    <div className="flex h-7 items-center justify-between border-b border-line bg-surface-2/80 px-2.5 text-2xs">
                      <span className="text-[10px] uppercase tracking-wider text-fg-subtle">
                        Expression
                      </span>
                      <CopyTextButton text={calcExpression} label="Copy expression" />
                    </div>
                    <pre className="overflow-x-auto p-2.5 font-mono text-2xs text-fg leading-relaxed whitespace-pre-wrap">
                      {calcExpression}
                    </pre>
                  </div>
                )}
                {shellCommand && (
                  <ExecutedCodePanel code={shellCommand} language="bash" label="Command" />
                )}
                {c.status === "running" && !c.output && !c.error && (live || runCodeSnippet) && (
                  <div className="flex items-center gap-2 rounded-lg border border-line bg-surface-2 px-3 py-2 text-2xs font-mono text-fg-subtle">
                    <span className="h-1.5 w-1.5 rounded-full bg-live anim-live-pulse" />
                    <span>Executing…</span>
                  </div>
                )}
                {c.error && (
                  <div className="rounded-lg border border-err/30 bg-err-soft p-2.5 text-2xs text-err font-mono whitespace-pre-wrap">
                    {c.error}
                  </div>
                )}
                {c.output && (
                  c.name === "run_code" ? (
                    <RunCodeOutputPanel output={c.output} />
                  ) : (
                    <pre className="max-h-48 overflow-auto rounded-lg border border-line bg-surface-2 p-2.5 font-mono text-2xs text-fg-muted leading-relaxed whitespace-pre-wrap">
                      {c.output}
                    </pre>
                  )
                )}
              </div>
            );
          })}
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
