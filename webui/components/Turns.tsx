"use client";

// Turn renderers — the transcript's atoms.

import { memo, useId, useState } from "react";
import type { MessageItem, ToolCallEntry, WelcomeInfo } from "@/types/wire";
import { RISK } from "@/lib/risk";
import { CodeCard, languageFromPath, Markdown } from "./Markdown";
import { Chip } from "./Rail";

export const MODE_TONE: Record<string, { color: string }> = {
  code: { color: "var(--color-mode-code)" },
  architect: { color: "var(--color-mode-architect)" },
  debug: { color: "var(--color-mode-debug)" },
  general: { color: "var(--color-mode-general)" },
  creative: { color: "var(--color-mode-creative)" },
};

export function WelcomeHero({ w }: { w: WelcomeInfo }) {
  return (
    <div className="glass relative mx-auto mb-10 mt-7 w-full max-w-[42rem] overflow-hidden rounded-[28px] px-6 py-10 text-center shadow-lift anim-rise sm:px-12 sm:py-12">
      <div className="pointer-events-none absolute -right-20 -top-24 h-64 w-64 rounded-full bg-teal-bright/10 blur-3xl" />
      <div className="pointer-events-none absolute -bottom-28 -left-16 h-56 w-56 rounded-full bg-teal-core/10 blur-3xl" />
      <div className="relative">
        <div className="mx-auto grid h-12 w-12 place-items-center rounded-[17px] bg-gradient-to-br from-[#5b8961] to-[#9dbea0] text-white shadow-[0_10px_24px_-12px_rgb(53_96_61/0.55)]">
          <BrandGlyph />
        </div>
        <div className="mt-4 text-[10px] font-semibold uppercase tracking-[0.2em] text-frost-faint">A considered workspace</div>
        <div className="mt-2 font-display text-[58px] italic leading-[0.98] tracking-[-0.045em] text-gradteal sm:text-[68px]">nexus</div>
        <h1 className="mt-5 font-display text-[23px] italic tracking-[-0.02em] text-frost sm:text-[27px]">
          Clear space for your next idea.
        </h1>
        <p className="mx-auto mt-2 max-w-md text-[13.5px] leading-relaxed text-frost-dim">
          Plan, build, and review alongside your workspace co-driver.
        </p>
      </div>
      <div className="relative mx-auto mt-7 flex max-w-2xl flex-wrap items-center justify-center gap-2">
        <Chip icon="◆" label={w.model} />
        <Chip icon="✦" label={w.mode} />
        {w.cwd && <Chip icon="⌂" label={w.cwd} />}
        {w.gitBranch && <Chip icon="⌥" label={w.gitBranch} />}
        {w.contextFile && <Chip icon="🧠" label={w.contextFile} />}
        <Chip
          icon={w.hasApiKey ? "➶" : "⚠"}
          label={w.hasApiKey ? "api key set" : "no api key"}
        />
      </div>
      {!w.hasApiKey && (
        <p className="relative mt-6 rounded-xl bg-amber-hint/10 px-4 py-3 text-[12.5px] leading-relaxed text-amber-hint">
          ⚠️ <b className="font-semibold">GEMINI_API_KEY not set.</b> Configure it in the server&apos;s
          <code className="font-mono text-[12px]">.env</code> to enable turns.
        </p>
      )}
    </div>
  );
}

function BrandGlyph() {
  return (
    <svg width="22" height="22" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path d="M9 1.5 16 6v6l-7 4.5L2 12V6l7-4.5Z" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" opacity="0.95" />
      <circle cx="9" cy="9" r="2" fill="currentColor" opacity="0.95" />
    </svg>
  );
}

export const UserTurn = memo(function UserTurn({ m }: { m: MessageItem }) {
  return (
    <div className="flex flex-col items-end anim-rise">
      <div className="max-w-[85%] rounded-[19px] rounded-br-[7px] border border-teal-core/10 bg-user-bubble px-4 py-2.5 shadow-[0_8px_24px_-18px_rgb(35_80_44/0.5)]">
        <p className="whitespace-pre-wrap text-[15px] leading-relaxed text-frost">{m.content}</p>
        {m.attachments?.length > 0 && (
          <div className="mt-2 flex flex-wrap gap-1.5">
            {m.attachments.map((a) => (
              <span
                key={a.filePath}
                className="inline-flex max-w-full items-center gap-1 truncate rounded-full bg-ink-700/65 px-2.5 py-0.5 text-[11px] font-medium text-frost-dim"
              >
                📎 <span className="truncate">{a.fileName} · {a.formattedSize}</span>
              </span>
            ))}
          </div>
        )}
      </div>
      <div className="mt-1 px-0.5 text-[10.5px] font-medium tabular-nums text-frost-faint">
        you · {hm(m.timestamp)}
      </div>
    </div>
  );
});

export const SystemNotice = memo(function SystemNotice({ m }: { m: MessageItem }) {
  const failure = failureDetails(m.content);
  if (failure) return <FailureCard failure={failure} />;

  return (
    <div className="anim-fade flex justify-center">
      <div className="max-w-[85%] rounded-full border border-line bg-panel-soft px-3.5 py-1.5 text-center text-[12px] leading-relaxed text-frost-dim">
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
      recovery: "Set GEMINI_API_KEY in the server’s .env file, restart nexus-server, then send your prompt again.",
      detail,
    };
  }
  if (/\b401\b|\b403\b|unauthori[sz]ed|invalid.*(api )?key|api key.*invalid/.test(text)) {
    return {
      category: "Authentication",
      title: "Gemini rejected the API key",
      recovery: "Check that the key is valid and has access to the Gemini API, then restart the server.",
      detail,
    };
  }
  if (/unknown model|\b404\b|model.{0,40}(unavailable|not found|not available|does not exist|not supported)|(?:not found|not available).{0,40}model/.test(text)) {
    return {
      category: "Model",
      title: "This model isn’t available",
      recovery: "Choose Flash Lite or Flash from the model control in the composer, then resend your prompt.",
      detail,
    };
  }
  if (/\b429\b|rate.?limit|quota|resource_exhausted/.test(text)) {
    return {
      category: "Capacity",
      title: "Gemini is temporarily rate limited",
      recovery: "Wait a moment, check the project’s usage quota, then try again.",
      detail,
    };
  }
  if (/\b50[0234]\b|service unavailable|overloaded|temporarily unavailable/.test(text)) {
    return {
      category: "Provider",
      title: "Gemini is temporarily unavailable",
      recovery: "The model service may be overloaded. Wait briefly and send your prompt again.",
      detail,
    };
  }
  if (/timeout|timed out|connection|network|dns|request failed/.test(text)) {
    return {
      category: "Connection",
      title: "The connection to Gemini was interrupted",
      recovery: "Check the server’s internet connection, then retry the request.",
      detail,
    };
  }
  return {
    category: "Turn error",
    title: "The model couldn’t complete this turn",
    recovery: "Review the diagnostic details and try again, or choose another model in the composer.",
    detail,
  };
}

function FailureCard({ failure }: { failure: FailureInfo }) {
  return (
    <div className="anim-fade mx-auto w-full max-w-[40rem] rounded-[16px] border border-ember/22 bg-ember/6 px-4 py-3.5" role="alert" aria-live="polite">
      <div className="flex items-start gap-3">
        <span className="mt-0.5 grid h-7 w-7 shrink-0 place-items-center rounded-full bg-ember/12 text-[14px] font-semibold text-ember">!</span>
        <div className="min-w-0 flex-1">
          <div className="text-[9px] font-semibold uppercase tracking-[0.14em] text-ember/80">{failure.category}</div>
          <h3 className="mt-0.5 text-[13.5px] font-semibold tracking-[-0.01em] text-frost">{failure.title}</h3>
          <p className="mt-1 text-[12px] leading-relaxed text-frost-dim">{failure.recovery}</p>
          <details className="mt-2.5 rounded-[10px] border border-ember/12 bg-surface-inset/65">
            <summary className="cursor-pointer list-none px-3 py-2 text-[10.5px] font-medium text-frost-faint hover:text-frost-dim">
              View diagnostic details
            </summary>
            <pre className="max-h-52 overflow-auto whitespace-pre-wrap break-words border-t border-line px-3 py-2.5 font-mono text-[10.5px] leading-relaxed text-frost-dim">{failure.detail}</pre>
          </details>
        </div>
      </div>
    </div>
  );
}

function EmptyReply() {
  return (
    <div className="flex items-start gap-3 rounded-[14px] border border-amber-hint/20 bg-amber-hint/7 px-4 py-3" role="status">
      <span className="grid h-6 w-6 shrink-0 place-items-center rounded-full bg-amber-hint/12 text-[12px] text-amber-hint">…</span>
      <div>
        <div className="text-[12.5px] font-semibold text-frost">No reply came back</div>
        <p className="mt-0.5 text-[11.5px] leading-relaxed text-frost-dim">
          Gemini finished without returning text. Resend your prompt or switch models from the composer and try again.
        </p>
      </div>
    </div>
  );
}

export const AssistantTurn = memo(function AssistantTurn({ m }: { m: MessageItem }) {
  const model = m.modelId ?? "";
  return (
    <div className="anim-rise">
      <Header model={model} mode={m.modeId} m={m} />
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
  const tone = mode ? MODE_TONE[mode]?.color : undefined;
  return (
    <div className="mb-2 flex items-center gap-2.5">
      <span className="text-[13px] leading-none text-teal-bright">◆</span>
      <span className="text-[12px] font-semibold tracking-[-0.005em] text-frost-dim">nexus</span>
      <span className="text-[11px] font-medium tabular-nums text-frost-faint">
        {hm(m.timestamp)}
      </span>
      {mode && (
        <span
          className="rounded-full px-2 py-px text-[10.5px] font-medium"
          style={{ color: tone, background: `color-mix(in srgb, ${tone} 13%, transparent)` }}
        >
          {mode}
        </span>
      )}
      {model && <span className="font-mono text-[10.5px] text-frost-faint/70">{model}</span>}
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
    <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line pt-2.5 text-[11px] text-frost-faint">
      {bits.map((b, i) => (
        <span key={i}>{b}</span>
      ))}
    </div>
  );
}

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

  return (
    <section className="mb-4" aria-label="Tool activity">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={bodyId}
        onClick={() => setOpen((v) => !v)}
        className="group/tg mb-2 flex w-full items-center gap-2 rounded-[10px] px-1.5 py-1.5 text-left transition hover:bg-panel-soft/70"
      >
        <span className="grid h-5 w-5 place-items-center rounded-[7px] bg-teal-core/12 text-teal-bright">
          <ToolGlyph />
        </span>
        <span className="text-[11.5px] font-semibold tracking-[-0.005em] text-frost-dim transition group-hover/tg:text-frost">Tool activity</span>
        <span className="rounded-full bg-panel-soft px-1.5 py-px text-[10px] font-medium tabular-nums text-frost-faint">
          {calls.length}
        </span>
        <span className="ml-auto flex items-center gap-2.5 text-[10px] tabular-nums text-frost-faint">
          {active > 0 && (
            <span className="flex items-center gap-1.5 font-medium text-teal-bright">
              <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-teal-bright" />
              {active} running
            </span>
          )}
          {active === 0 && totalMs > 0 && <span>{(totalMs / 1000).toFixed(1)}s total</span>}
          {completed > 0 && <span>{completed} done</span>}
          {failed > 0 && <span className="rounded-full bg-ember/12 px-1.5 py-px font-semibold text-ember">{failed} failed</span>}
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
    ? "border-ember/35"
    : c.status === "awaiting"
      ? "border-amber-hint/45"
      : c.status === "running"
        ? "border-teal-core/35"
        : "border-line";

  return (
    <details className={`tool-card glass-soft group overflow-hidden rounded-[14px] border ${tone}`} open={defaultOpen}>
      {c.status === "running" && <div className="tool-progress h-[2px] w-full" aria-hidden />}
      <summary className="flex min-h-11 cursor-pointer list-none flex-col justify-center gap-0.5 px-3 py-2 text-[12px] transition hover:bg-panel-hover/40">
        <span className="flex min-w-0 items-center gap-2.5">
          <StatusPip status={c.status} live={live} />
          <span className="shrink-0 font-mono text-[11.5px] font-semibold tracking-[-0.01em] text-frost">{c.name}</span>
          <span className="ml-auto flex shrink-0 items-center gap-2">
            {c.durationMs !== undefined && c.status === "done" && (
              <span className="hidden text-[10px] tabular-nums text-frost-faint md:inline">{c.durationMs}ms</span>
            )}
            <StatusPill status={c.status} />
            <ChevronGlyph />
          </span>
        </span>
        <span className="flex min-w-0 items-center gap-2 pl-[30px]">
          <span className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-frost-faint" title={argLine}>
            {argLine}
          </span>
          <span className="hidden shrink-0 text-[9px] font-medium uppercase tracking-[0.09em] text-frost-faint/75 sm:inline">
            {riskWord}
          </span>
        </span>
      </summary>

      <div className="space-y-2.5 border-t border-line px-3 py-3">
        {c.output && !c.error && (
          <div className="flex max-h-44 items-start gap-2 overflow-y-auto rounded-[10px] bg-mint/8 px-3 py-2 text-[11.5px] leading-relaxed text-frost-dim">
            <span className="mt-px text-mint">✓</span>
            <span className="min-w-0 break-words">{c.output}</span>
          </div>
        )}
        {c.error && (
          <div className="rounded-[10px] border border-ember/20 bg-ember/8 px-3 py-2.5" role="alert">
            <div className="mb-1 text-[11px] font-semibold text-ember">Tool failed</div>
            <pre className="max-h-52 overflow-auto whitespace-pre-wrap break-words font-mono text-[11px] leading-relaxed text-frost-dim">{c.error}</pre>
          </div>
        )}
        {c.status === "done" && !c.output && !c.error && !fileEdit &&
          c.name !== "todo_write" && c.name !== "ask_user" && c.name !== "think_again" && (
          <div className="px-1 font-mono text-[10.5px] text-frost-faint">completed with no output</div>
        )}
        {generated !== undefined && (
          <CodeCard
            code={generated}
            language={languageFromPath(path ?? "")}
            title={`Generated file${path ? ` · ${path}` : ""}`}
          />
        )}
        {before !== undefined && (
          <div className="grid gap-2.5 lg:grid-cols-2">
            <CodeCard
              code={before}
              language={languageFromPath(path ?? "")}
              title={`Removed${path ? ` · ${path}` : ""}`}
            />
            <CodeCard
              code={after ?? ""}
              language={languageFromPath(path ?? "")}
              title={`Added${path ? ` · ${path}` : ""}`}
            />
          </div>
        )}
        {!fileEdit && (
          <details className="rounded-[10px] border border-line bg-panel-soft">
            <summary className="cursor-pointer list-none px-3 py-2 text-[10.5px] font-medium text-frost-faint hover:text-frost-dim">
              Inspect arguments
            </summary>
            <pre className="max-h-56 overflow-auto border-t border-line px-3 py-2.5 font-mono text-[10.5px] leading-relaxed text-frost-dim">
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
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[7px] bg-teal-core/15">
          <span className="anim-breathe h-2.5 w-[3px] rounded-full bg-teal-bright" />
        </span>
      );
    case "awaiting":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[7px] bg-amber-hint/15 text-amber-hint">
          <svg width="9" height="9" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
            <rect x="3.5" y="2.5" width="3.2" height="11" rx="1.4" />
            <rect x="9.3" y="2.5" width="3.2" height="11" rx="1.4" />
          </svg>
        </span>
      );
    case "done":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[7px] bg-mint/14 text-mint">
          <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="m3 8.6 3.3 3.2L13 4.8" />
          </svg>
        </span>
      );
    case "error":
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[7px] bg-ember/14 text-ember">
          <svg width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
            <path d="M4 4l8 8M12 4l-8 8" />
          </svg>
        </span>
      );
    default:
      return (
        <span className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[7px] bg-panel-soft">
          <span className={`h-1.5 w-1.5 rounded-full bg-frost-faint/70 ${live ? "animate-pulse" : ""}`} />
        </span>
      );
  }
}

function StatusPill({ status }: { status: ToolCallEntry["status"] }) {
  const tone =
    status === "error"
      ? "bg-ember/12 text-ember"
      : status === "done"
        ? "bg-mint/10 text-mint"
        : status === "awaiting"
          ? "bg-amber-hint/14 text-amber-hint"
          : "bg-teal-core/10 text-teal-bright";
  return (
    <span className={`shrink-0 rounded-full px-2 py-0.5 text-[9.5px] font-medium ${tone}`}>
      {statusLabel(status)}
    </span>
  );
}

function statusLabel(status: ToolCallEntry["status"]): string {
  switch (status) {
    case "pending": return "Queued";
    case "awaiting": return "Needs approval";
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
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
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
      strokeWidth="1.5"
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
