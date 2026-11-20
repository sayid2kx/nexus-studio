"use client";

// Interactive glass sheets driven by store: permission gate, ask_user
// question sheet, plan approval card. Keyboard-first (1/2/3, ⇧Tab, ⎋ Esc, ↵).

import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "@/lib/api";
import { useNexus } from "@/lib/store";
import { useModalFocus } from "@/lib/use-modal-focus";
import { resyncState } from "@/lib/sse";
import { riskAccent, riskLabel } from "@/lib/risk";
import { ExportModal } from "./ExportModal";
import { StatsModal } from "./StatsModal";
import { FileExplorer } from "./FileExplorer";
import { TemplatesModal } from "./TemplatesModal";
import { ShortcutsModal } from "./ShortcutsModal";
import { Scratchpad } from "./Scratchpad";
import { CodexModal } from "./CodexModal";
import { GitDiffModal } from "./GitDiffModal";
import { ComputeModal } from "./ComputeModal";
import { CommandPalette } from "./CommandPalette";
import { AuthModal } from "./AuthModal";

export default function Modals() {
  const permission = useNexus((x) => x.permission);
  const question = useNexus((x) => x.question);
  const pendingPlan = useNexus((f) => f.session?.pendingPlan);
  const busy = useNexus((f) => f.session?.busy);

  const exportModalOpen = useNexus((x) => x.exportModalOpen);
  const setExportModalOpen = useNexus((x) => x.setExportModalOpen);
  const statsModalOpen = useNexus((x) => x.statsModalOpen);
  const setStatsModalOpen = useNexus((x) => x.setStatsModalOpen);
  const fileExplorerOpen = useNexus((x) => x.fileExplorerOpen);
  const setFileExplorerOpen = useNexus((x) => x.setFileExplorerOpen);
  const templatesModalOpen = useNexus((x) => x.templatesModalOpen);
  const setTemplatesModalOpen = useNexus((x) => x.setTemplatesModalOpen);
  const shortcutsModalOpen = useNexus((x) => x.shortcutsModalOpen);
  const setShortcutsModalOpen = useNexus((x) => x.setShortcutsModalOpen);
  const scratchpadOpen = useNexus((x) => x.scratchpadOpen);
  const setScratchpadOpen = useNexus((x) => x.setScratchpadOpen);
  const gitModalOpen = useNexus((x) => x.gitModalOpen);
  const setGitModalOpen = useNexus((x) => x.setGitModalOpen);
  const computeModalOpen = useNexus((x) => x.computeModalOpen);
  const setComputeModalOpen = useNexus((x) => x.setComputeModalOpen);

  const handleInsertText = (text: string) => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: text }));
  };

  return (
    <>
      <AuthModal />
      <CommandPalette />
      <PlanCard plan={pendingPlan} busy={busy} />
      <QuestionModal key={question?.id ?? "closed"} request={question} />
      <PermissionModal req={permission} />

      <ExportModal open={exportModalOpen} onClose={() => setExportModalOpen(false)} />
      <StatsModal open={statsModalOpen} onClose={() => setStatsModalOpen(false)} />
      <FileExplorer open={fileExplorerOpen} onClose={() => setFileExplorerOpen(false)} onAttachFile={(path) => handleInsertText(`@${path} `)} />
      <TemplatesModal open={templatesModalOpen} onClose={() => setTemplatesModalOpen(false)} onSelectTemplate={(tmpl) => handleInsertText(tmpl)} />
      <ShortcutsModal open={shortcutsModalOpen} onClose={() => setShortcutsModalOpen(false)} />
      <Scratchpad open={scratchpadOpen} onClose={() => setScratchpadOpen(false)} />
      <GitDiffModal open={gitModalOpen} onClose={() => setGitModalOpen(false)} />
      <CodexModal />
      <ComputeModal open={computeModalOpen} onClose={() => setComputeModalOpen(false)} />
    </>
  );
}

/* ═══════════════ permission gate ═══════════════ */

const PERMISSION_TITLE: Record<string, string> = {
  "write file": "Write this file?",
  "edit file": "Apply this edit?",
  "run command": "Run this command?",
};

const ACCENTS = {
  ember: { kicker: "text-ember", icon: "bg-ember/12 text-ember", ring: "ring-ember/35", choice: "bg-ember/14 text-ember", choiceHover: "bg-ember/20" },
  amber: { kicker: "text-amber-hint", icon: "bg-amber-hint/12 text-amber-hint", ring: "ring-amber-hint/35", choice: "bg-amber-hint/12 text-amber-hint", choiceHover: "bg-amber-hint/20" },
  frost: { kicker: "text-violet-frost", icon: "bg-violet-frost/12 text-violet-frost", ring: "ring-violet-frost/30", choice: "bg-violet-frost/12 text-violet-frost", choiceHover: "bg-violet-frost/20" },
} as const;

function PermissionModal({ req }: { req: ReturnType<typeof useNexus.getState>["permission"] }) {
  const panelRef = useModalFocus<HTMLDivElement>(req?.id ?? null);
  const [copied, setCopied] = useState(false);

  const decide = useCallback((d: "once" | "always" | "no") => {
    useNexus.setState({ permission: null });
    void api
      .decide(d, req?.id)
      .catch(() => undefined)
      .finally(() => resyncState().catch(() => undefined));
  }, [req?.id]);

  useEffect(() => {
    if (!req) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "1") void decide("once");
      if (e.key === "2") void decide("always");
      if (e.key === "3") void decide("no");
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        void decide("no");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [req, decide]);

  if (!req) return null;

  const accent = ACCENTS[riskAccent(req.tool)];
  const isCommand = req.tool === "run_command";
  const headline = PERMISSION_TITLE[req.action] ?? `Allow ${req.tool}?`;
  const previewLabel = req.tool === "write_file"
    ? "First lines of the new file"
    : req.tool === "edit_file"
      ? "Text being replaced"
      : "Preview";
  const rememberStatement = isCommand ? "this exact command" : "this file (reads and edits)";

  const copyTarget = async () => {
    try {
      await navigator.clipboard.writeText(req.target);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    } catch {
      // The target stays selectable when clipboard access is unavailable.
    }
  };

  return (
    <Overlay>
      <div
        ref={panelRef}
        tabIndex={-1}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="permission-title"
        aria-describedby="permission-detail"
        className={`glass glass-card w-full max-w-md rounded-[26px] p-7 shadow-2xl anim-sheet outline-none ring-1 ${accent.ring}`}
      >
        {/* Action-first headline */}
        <div className="flex items-start gap-3">
          <span className={`grid h-9 w-9 shrink-0 place-items-center rounded-[13px] ${accent.icon}`}>
            <ToolKindGlyph tool={req.tool} />
          </span>
          <div className="min-w-0 flex-1">
            <div className={`text-[10px] font-semibold uppercase tracking-[0.16em] ${accent.kicker}`}>
              Approval Required · {riskLabel(req.tool)}
            </div>
            <h2 id="permission-title" className="mt-1.5 text-[18px] font-semibold leading-snug tracking-[-0.02em] text-frost">
              {headline}
            </h2>
            <div id="permission-detail" className="group/target mt-4 flex items-start gap-2.5 rounded-[14px] border border-line bg-surface-inset px-3.5 py-3">
              {isCommand && (
                <span className="select-none pt-px font-mono text-[12px] text-frost-faint" aria-hidden="true">$</span>
              )}
              <code className="max-h-32 min-w-0 flex-1 overflow-y-auto whitespace-pre-wrap break-all font-mono text-[12px] leading-relaxed text-frost">
                {req.target}
              </code>
              <button
                type="button"
                onClick={() => void copyTarget()}
                aria-label={copied ? "Target copied" : "Copy target"}
                className="spring-press shrink-0 rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[10.5px] font-medium text-frost-dim transition hover:text-frost focus-visible:opacity-100"
              >
                {copied ? <span className="text-mint font-semibold">✓</span> : "Copy"}
              </button>
            </div>
            {req.preview && (
              <div className="mt-4">
                <div className="mb-2 text-[10.5px] font-medium uppercase tracking-[0.1em] text-frost-faint">
                  {previewLabel} <span className="normal-case tracking-normal opacity-70">· first 4 lines</span>
                </div>
                <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-[12px] border border-line bg-surface-inset px-3.5 py-2.5 font-mono text-[11.5px] leading-relaxed text-frost-dim">
                  {req.preview}
                </pre>
              </div>
            )}
          </div>
        </div>

        {/* Divider */}
        <div className="my-5 h-px w-full bg-gradient-to-r from-transparent via-line to-transparent" />

        {/* Choices — three elevated buttons with risk icons */}
        <div className="grid gap-2">
          <Choice
            label="Allow Once"
            hint="1"
            primary
            tone="teal"
            icon={<TerminalGlyph />}
            onClick={() => decide("once")}
          />
          <Choice
            label="Always Allow"
            hint="2"
            tone="mint"
            icon={<KeyholeGlyph />}
            onClick={() => decide("always")}
          />
          <Choice
            label="Deny"
            hint="3"
            tone="ember"
            icon={<StopGlyph />}
            onClick={() => decide("no")}
          />
        </div>

        {/* Footer */}
        <p className="mt-4 text-[11.5px] leading-relaxed text-frost-faint">
          Nothing runs until you choose — ⎋ Esc denies. &ldquo;Always&rdquo; is remembered for{" "}
          {rememberStatement} in <code className="font-mono text-[10.5px]">~/.nexus-cli/permissions.json</code>.
        </p>
      </div>
    </Overlay>
  );
}

function ToolKindGlyph({ tool }: { tool: string }) {
  if (tool === "run_command") {
    return (
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M4.5 5 7 7.5 4.5 10M8.5 10.5h3" />
        <rect x="1.8" y="2.4" width="12.4" height="11.2" rx="1.8" />
      </svg>
    );
  }
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M4.6 2.2h4.4l2.6 2.6v8.3a1.7 1.7 0 0 1-1.7 1.7H4.6a1.7 1.7 0 0 1-1.7-1.7V3.9a1.7 1.7 0 0 1 1.7-1.7Z" />
      <path d="M8.9 2.3v2.7H11.6" />
      <path d="M5.2 8h5.6M5.2 11h3.4" />
    </svg>
  );
}

function Choice({
  label,
  hint,
  tone,
  icon,
  primary = false,
  onClick,
}: {
  label: string;
  hint: string;
  tone: "teal" | "mint" | "ember";
  icon: React.ReactNode;
  primary?: boolean;
  onClick: () => void;
}) {
  const bg = primary
    ? "bg-teal-bright text-white shadow-send hover:brightness-110"
    : tone === "mint"
      ? "bg-mint/12 text-mint hover:bg-mint/22"
      : "bg-ember/12 text-ember hover:bg-ember/20";
  return (
    <button
      type="button"
      onClick={onClick}
      className={`spring-press flex h-10 items-center gap-2.5 rounded-[13px] text-[13px] font-medium transition active:scale-[0.98] ${bg}`}
    >
      <span className="grid h-6 w-6 shrink-0 place-items-center rounded-[8px] bg-white/10">{icon}</span>
      <span className="min-w-0 flex-1 text-left">{label}</span>
      <span className={`kbd ${primary ? "kbd-on-solid" : ""}`}>{hint}</span>
    </button>
  );
}

function TerminalGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M4.5 5 7 7.5 4.5 10M8.5 10.5h3" />
    </svg>
  );
}

function KeyholeGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="4.5" y="3.5" width="7" height="9" rx="3" />
      <circle cx="8" cy="8" r="1.3" fill="currentColor" />
    </svg>
  );
}

function StopGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="3" y="3" width="10" height="10" rx="2" />
    </svg>
  );
}

/* ═══════════════ ask_user question sheet ═══════════════ */

function QuestionModal({ request }: { request: ReturnType<typeof useNexus.getState>["question"] }) {
  const panelRef = useModalFocus<HTMLDivElement>(request?.id ?? null, { restoreFocus: false });
  const [answers, setAnswers] = useState<string[]>([]);
  const [sel, setSel] = useState<number[]>([]);
  const [other, setOther] = useState("");
  const [focused, setFocused] = useState(0);

  const q = request?.questions[Math.min(answers.length, request.questions.length - 1)];
  const multi = Boolean(q?.multiSelect);
  const currentAnswers = [...answers];

  const commit = (answer: string) => {
    if (!request) return;
    const next = [...answers, answer];
    if (next.length < request.questions.length) {
      setAnswers(next);
      setFocused(0);
      setSel([]);
      setOther("");
      return;
    }
    useNexus.setState({ question: null });
    void api
      .answer(next, request?.id)
      .catch(() => undefined)
      .finally(() => resyncState().catch(() => undefined));
  };

  useEffect(() => {
    if (!request || !q) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        commit("");
        return;
      }
      const target = e.target as HTMLElement | null;
      const typing = target?.tagName === "INPUT" || target?.tagName === "TEXTAREA";
      const digit = /^[1-9]$/.test(e.key) ? Number(e.key) : NaN;
      if (!Number.isNaN(digit) && digit <= q.options.length && !typing) {
        e.preventDefault();
        e.stopImmediatePropagation();
        const index = digit - 1;
        if (multi) {
          setSel((cur) => (cur.includes(index) ? cur.filter((x) => x !== index) : [...cur, index]));
        } else {
          commit(q.options[index].label);
        }
        return;
      }
      if (e.key !== "Enter" || e.shiftKey || !multi) return;
      if (!typing) e.preventDefault();
      if (e.defaultPrevented || !typing) {
        const labels = sel.map((i) => q.options[i]?.label).filter(Boolean) as string[];
        const free = other.trim();
        commit([...labels, ...(free ? [free] : [])].join(", "));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!request || !q) return null;

  const multiTranslate = () => {
    const labels = sel.map((i) => q.options[i]?.label).filter(Boolean) as string[];
    const free = other.trim();
    return [...labels, ...(free ? [free] : [])].join(", ");
  };

  return (
    <Overlay>
      <div
        ref={panelRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="question-title"
        className="glass-card w-full max-w-2xl rounded-[28px] p-7 shadow-2xl anim-sheet outline-none"
      >
        {/* Question header */}
        <div className="mb-5">
          <div className="flex items-center gap-2.5 text-[10.5px] font-semibold uppercase tracking-[0.18em] text-violet-frost">
            Question {answers.length + 1} of {request.questions.length}
            {multi && (
              <>
                <span className="text-frost-faint">·</span>
                <span className="text-[10.5px] font-medium text-frost-faint">Multi-select</span>
              </>
            )}
            <span className="ml-auto flex gap-1.5" aria-hidden="true">
              {request.questions.map((_, i) => (
                <span key={i} className={`h-2 w-6 rounded-full transition-all duration-300 ${i < answers.length ? "bg-teal-bright" : i === answers.length ? "bg-violet-frost animate-pulse" : "bg-frost-faint/25"}`} />
              ))}
            </span>
          </div>
          <span className="mt-3 inline-block rounded-full bg-violet-frost/14 px-3 py-1 text-[11px] font-medium text-violet-frost">
            {q.header}
          </span>
          <h2 id="question-title" className="mt-2 text-[22px] font-semibold leading-tight tracking-[-0.02em] text-frost">
            {q.question}
          </h2>
        </div>

        {/* Options grid — rich selectable cards */}
        <div role={multi ? "group" : "radiogroup"} aria-label={q.question} className="grid gap-2">
          {q.options.map((o, i) => {
            const checked = sel.includes(i);
            const focusedOpt = i === focused;
            return (
              <button
                key={i}
                type="button"
                role={multi ? "checkbox" : "radio"}
                aria-checked={multi ? checked : false}
                aria-label={o.label}
                onClick={() =>
                  multi
                    ? setSel((cur) => (checked ? cur.filter((x) => x !== i) : [...cur, i]))
                    : commit(o.label)
                }
                className={`group flex flex-1 items-center gap-3 rounded-[16px] border px-4 py-3.5 text-left transition-all active:scale-[0.982] ${
                  focusedOpt
                    ? "border-teal-bright/70 bg-teal-bright/10 shadow-sm"
                    : checked
                      ? "border-violet-frost/50 bg-violet-frost/10 text-frost font-medium"
                      : "border-line/70 bg-panel-soft text-frost-dim hover:border-line hover:bg-panel-hover hover:text-frost"
                }`}
              >
                <span
                  className={`grid h-7 w-7 shrink-0 place-items-center rounded-full border text-[12px] font-semibold transition ${
                    multi ? "rounded-[7px]" : "border-frost-faint/60 text-frost-faint"
                  } ${
                    checked && multi
                      ? "border-violet-frost/70 bg-violet-frost text-white"
                      : checked && !multi
                        ? "border-violet-frost/70 bg-violet-frost text-white"
                        : checked
                          ? "border-violet-frost/70 bg-violet-frost text-white"
                          : "bg-transparent"
                  }`}
                >
                  {multi ? (checked ? <CheckGlyph /> : null) : <DotGlyph />}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block text-[13.5px] font-medium leading-snug">{o.label}</span>
                  {o.description && (
                    <span className="mt-0.5 block text-[11.5px] leading-snug text-frost-faint">{o.description}</span>
                  )}
                </span>
              </button>
            );
          })}
        </div>

        {/* Free-text input */}
        <div className="mt-5">
          <label className="flex min-w-0 items-center gap-2.5 rounded-[13px] border border-line bg-surface-inset px-3.5 py-2.5 transition focus-within:border-teal-bright/60">
            <PencilGlyph />
            <input
              value={other}
              onChange={(e) => setOther(e.target.value)}
              placeholder={
                multi ? "Other answer (submits with checked)…" : "Type custom answer and press Enter…"
              }
              className="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-frost-faint/60"
              onKeyDown={(e) => {
                if (e.key === "Enter" && e.currentTarget.value.trim() && !multi) {
                  e.stopPropagation();
                  commit(e.currentTarget.value.trim());
                }
              }}
            />
          </label>
          {multi && (
            <button
              type="button"
              onClick={() => commit(multiTranslate())}
              disabled={!sel.length && !other.trim()}
              className="mt-2.5 spring-press rounded-full bg-teal-bright px-4 py-1.5 text-[12px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95 disabled:opacity-40"
            >
              {sel.length ? `Answer (${sel.length})` : "Submit"}
            </button>
          )}
        </div>

        {/* Shortcuts footer */}
        <div className="mt-5 flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-line/70 pt-3.5 text-[10.5px] text-frost-faint">
          <span className="flex items-center gap-1.5">
            <span className="kbd">1–{q.options.length}</span> select
          </span>
          {multi && (
            <span className="flex items-center gap-1.5">
              <span className="kbd">↵</span> submit
            </span>
          )}
          <span className="flex items-center gap-1.5">
            <span className="kbd">⎋</span> skip
          </span>
          <button
            type="button"
            onClick={() => commit("")}
            title="Skip this question (Esc)"
            className="spring-press rounded-full border border-line bg-panel-soft px-3 py-1.5 text-[11.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            Skip Question
          </button>
          {currentAnswers.length > 0 && (
            <span className="ml-auto flex flex-wrap gap-1.5">
              <span className="uppercase tracking-[0.1em] text-frost-faint text-[10px] font-semibold">Recorded:</span>
              {currentAnswers.map((a, i) => (
                <span key={i} className="max-w-full truncate rounded-full bg-mint/12 px-3 py-1 font-medium text-mint">
                  {a || "skipped"}
                </span>
              ))}
            </span>
          )}
        </div>
      </div>
    </Overlay>
  );
}

function CheckGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m3.5 7.5 3 3 6-6" />
    </svg>
  );
}

function DotGlyph() {
  return <span className="h-2 w-2 rounded-full" />;
}

function PencilGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" className="shrink-0 text-frost-faint" aria-hidden="true">
      <path d="m11.3 2.9 1.8 1.8-7.8 7.8-2.4.6.6-2.4 7.8-7.8Z" />
    </svg>
  );
}

/* ═══════════════ plan card ═══════════════ */

function PlanCard({ plan, busy }: { plan?: { objective: string; planText: string } | null; busy?: boolean }) {
  const [open, setOpen] = useState(false);
  if (!plan) return null;

  const go = (action: "execute" | "discard") => {
    useNexus.setState((st) => ({
      session: st.session ? { ...st.session, pendingPlan: undefined } : st.session,
    }));
    void api.plan(action).catch(() => undefined);
  };

  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-24 z-40 flex justify-center px-4" role="region" aria-label="Plan ready for review">
      <div className="glass glass-card pointer-events-auto w-full max-w-xl rounded-[24px] p-5 shadow-2xl anim-rise">
        <div className="flex items-center gap-3">
          <span className="grid h-8 w-8 shrink-0 place-items-center rounded-[12px] bg-violet-frost/15 text-violet-frost">
            <GlyphCompass />
          </span>
          <div className="min-w-0 flex-1">
            <div className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-violet-frost">
              Plan Ready
            </div>
            <div className="truncate text-[15px] font-medium text-frost" title={plan.objective}>{plan.objective}</div>
          </div>
          <button
            type="button"
            onClick={() => setOpen((v) => !v)}
            className="spring-press shrink-0 rounded-full bg-panel-soft px-3.5 py-1.5 text-[11.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            {open ? "Hide" : "Review"}
          </button>
        </div>
        {open && (
          <pre className="mt-3 max-h-64 overflow-auto whitespace-pre-wrap rounded-[14px] border border-line bg-surface-inset px-3.5 py-2.5 font-mono text-[12.5px] leading-relaxed text-frost-dim">
            {plan.planText}
          </pre>
        )}
        <div className="mt-4 flex items-center gap-2">
          <button
            disabled={busy}
            onClick={() => go("execute")}
            className="spring-press rounded-[13px] bg-teal-bright px-5 py-2 text-[13px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:opacity-40"
          >
            🚀 Execute Plan
          </button>
          <button
            onClick={() => go("discard")}
            className="spring-press rounded-[13px] border border-line bg-panel-soft px-4 py-2 text-[13px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-[0.98]"
          >
            Discard
          </button>
          <span className="ml-auto text-[11px] text-frost-faint">Runs autonomous rounds</span>
        </div>
      </div>
    </div>
  );
}

function GlyphCompass() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="8" cy="8" r="6.2" />
      <path d="m10.4 5.6-1.5 3.3-3.3 1.5 1.5-3.3 3.3-1.5Z" />
    </svg>
  );
}

function Overlay({ children }: { children: React.ReactNode }) {
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-overlay p-4 anim-fade" role="presentation">
      <div style={{ backdropFilter: "blur(14px)", WebkitBackdropFilter: "blur(14px)" }}>
        {children}
      </div>
    </div>
  );
}
