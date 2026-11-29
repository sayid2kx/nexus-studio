"use client";

// Interactive glass sheets driven by store: permission gate, ask_user
// question sheet, plan approval card. Keyboard-first (1/2/3, ⇧Tab, ⎋ Esc, ↵).

import { useCallback, useEffect, useState } from "react";
import {
  Terminal,
  FileEdit,
  FilePlus,
  KeyRound,
  ShieldAlert,
  Play,
  Check,
  X,
  HelpCircle,
  Radio,
  CheckSquare,
} from "lucide-react";
import { api } from "@/lib/api";
import { approvePendingPlan } from "@/lib/plans";
import { useNexus } from "@/lib/store";
import { useModalFocus } from "@/lib/use-modal-focus";
import { resyncState } from "@/lib/sse";
import { riskAccent, riskLabel } from "@/lib/risk";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { ExportModal } from "./ExportModal";
import { StatsModal } from "./StatsModal";
import { FileExplorer } from "./FileExplorer";
import { TemplatesModal } from "./TemplatesModal";
import { ShortcutsModal } from "./ShortcutsModal";
import { Scratchpad } from "./Scratchpad";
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
      <ComputeModal open={computeModalOpen} onClose={() => setComputeModalOpen(false)} />
    </>
  );
}

/* ═══════════════ permission gate ═══════════════ */

const PERMISSION_TITLE: Record<string, string> = {
  "write file": "Write this file?",
  "edit file": "Apply this edit?",
  "run command": "Run this command?",
  "start background process": "Start this background process?",
};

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

  const isCommand = req.tool === "run_command" || req.tool === "manage_process";
  const headline = PERMISSION_TITLE[req.action] ?? `Allow ${req.tool}?`;
  const previewLabel = req.tool === "write_file"
    ? "First lines of new file"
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
        className="w-full max-w-lg overscroll-contain rounded-2xl border border-line-strong bg-surface-1 p-6 shadow-modal anim-sheet outline-none"
      >
        {/* Action-first headline */}
        <div className="flex items-start gap-3.5">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-attn-soft text-attn">
            <ToolKindGlyph tool={req.tool} />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <span className="text-[11px] font-medium text-attn uppercase tracking-wider">
                Approval required · {riskLabel(req.tool)}
              </span>
            </div>
            <h2 id="permission-title" className="mt-1 text-[17px] font-semibold leading-snug tracking-tight text-fg">
              {headline}
            </h2>
            <div id="permission-detail" className="group/target mt-3.5 flex items-start gap-2.5 rounded-lg border border-line bg-surface-2 px-3.5 py-2.5">
              {isCommand && (
                <span className="select-none pt-px font-mono text-xs text-fg-subtle" aria-hidden="true">$</span>
              )}
              <code className="max-h-28 min-w-0 flex-1 overflow-y-auto overscroll-contain whitespace-pre-wrap break-all font-mono text-xs leading-relaxed text-fg">
                {req.target}
              </code>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={() => void copyTarget()}
                aria-label={copied ? "Target copied" : "Copy target"}
                className="h-6 shrink-0 rounded px-2 text-[11px] font-medium"
              >
                {copied ? <Check className="h-3 w-3 text-ok" /> : "Copy"}
              </Button>
            </div>
            {req.preview && (
              <div className="mt-3.5">
                <div className="mb-1.5 text-[11px] font-medium text-fg-subtle">
                  {previewLabel} <span className="opacity-70">· first 4 lines</span>
                </div>
                <pre className="max-h-36 overflow-auto overscroll-contain whitespace-pre-wrap break-words rounded-lg border border-line bg-surface-2 px-3 py-2 font-mono text-[11.5px] leading-relaxed text-fg-muted">
                  {req.preview}
                </pre>
              </div>
            )}
          </div>
        </div>

        {/* Divider */}
        <Separator className="my-5" />

        {/* Choices — three elevated buttons with keyboard hints */}
        <div className="grid gap-2">
          <Button
            type="button"
            variant="default"
            onClick={() => decide("once")}
            className="flex h-9 w-full items-center justify-between px-3 text-xs font-medium"
          >
            <span className="flex items-center gap-2">
              <ToolKindGlyph tool={req.tool} />
              <span>Allow once</span>
            </span>
            <kbd className="kbd border-primary-fg/20 bg-primary-fg/10 text-primary-fg">1</kbd>
          </Button>

          <Button
            type="button"
            variant="secondary"
            onClick={() => decide("always")}
            className="flex h-9 w-full items-center justify-between px-3 text-xs font-medium"
          >
            <span className="flex items-center gap-2">
              <KeyRound className="h-3.5 w-3.5 text-fg-muted" />
              <span>Always allow</span>
            </span>
            <kbd className="kbd">2</kbd>
          </Button>

          <Button
            type="button"
            variant="destructive"
            onClick={() => decide("no")}
            className="flex h-9 w-full items-center justify-between px-3 text-xs font-medium"
          >
            <span className="flex items-center gap-2">
              <X className="h-3.5 w-3.5 text-err" />
              <span>Deny</span>
            </span>
            <kbd className="kbd">3</kbd>
          </Button>
        </div>

        {/* Footer */}
        <p className="mt-4 text-[11.5px] leading-relaxed text-fg-subtle">
          Nothing runs until you choose — ⎋ Esc denies. &ldquo;Always&rdquo; is remembered for{" "}
          {rememberStatement} in <code className="font-mono text-[10.5px]">~/.nexus-cli/permissions.json</code>.
        </p>
      </div>
    </Overlay>
  );
}

function ToolKindGlyph({ tool }: { tool: string }) {
  if (tool === "run_command") {
    return <Terminal className="h-3.5 w-3.5" />;
  }
  if (tool === "manage_process") {
    return <Play className="h-3.5 w-3.5" />;
  }
  if (tool === "write_file") {
    return <FilePlus className="h-3.5 w-3.5" />;
  }
  return <FileEdit className="h-3.5 w-3.5" />;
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
        className="w-full max-w-xl max-h-[85vh] overflow-y-auto overscroll-contain rounded-2xl border border-line bg-surface-1 p-6 shadow-modal anim-sheet outline-none"
      >
        {/* Question header */}
        <div className="mb-5">
          <div className="flex items-center gap-2 text-[11px] font-medium text-fg-subtle">
            <span>
              Question {answers.length + 1} of {request.questions.length}
            </span>
            {multi && (
              <>
                <span>·</span>
                <span>Multi-select</span>
              </>
            )}
            <span className="ml-auto flex gap-1.5" aria-hidden="true">
              {request.questions.map((_, i) => (
                <span
                  key={i}
                  className={`h-1.5 w-5 rounded-full transition-all duration-200 ${
                    i < answers.length
                      ? "bg-live"
                      : i === answers.length
                        ? "bg-attn animate-pulse"
                        : "bg-surface-3"
                  }`}
                />
              ))}
            </span>
          </div>

          {q.header && (
            <Badge variant="secondary" className="mt-3 px-2.5 py-0.5 text-[11px] font-medium">
              {q.header}
            </Badge>
          )}

          <h2 id="question-title" className="mt-2 text-[18px] font-semibold leading-snug tracking-tight text-fg">
            {q.question}
          </h2>
        </div>

        {/* Options grid — large secondary buttons with trade-offs in muted text beneath each */}
        <div role={multi ? "group" : "radiogroup"} aria-label={q.question} className="grid gap-2">
          {q.options.map((o, i) => {
            const checked = sel.includes(i);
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
                className={`group flex items-start gap-3 rounded-xl border p-3.5 text-left transition active:scale-[0.99] ${
                  checked
                    ? "border-live/60 bg-live-soft/30 text-fg"
                    : "border-line bg-surface-2 text-fg hover:border-line-strong hover:bg-surface-3"
                }`}
              >
                <span
                  className={`mt-0.5 grid h-4 w-4 shrink-0 place-items-center rounded border transition ${
                    multi ? "rounded" : "rounded-full"
                  } ${
                    checked
                      ? "border-live bg-live text-white"
                      : "border-line-strong bg-surface-1"
                  }`}
                >
                  {checked && <Check className="h-3 w-3 stroke-[3]" />}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-center justify-between gap-2">
                    <span className="text-[13px] font-medium leading-snug text-fg">{o.label}</span>
                    <kbd className="kbd">{i + 1}</kbd>
                  </span>
                  {o.description && (
                    <span className="mt-1 block text-[11.5px] leading-relaxed text-fg-subtle">
                      {o.description}
                    </span>
                  )}
                </span>
              </button>
            );
          })}
        </div>

        {/* Free-text input */}
        <div className="mt-4">
          <Input
            value={other}
            onChange={(e) => setOther(e.target.value)}
            placeholder={
              multi ? "Other answer (submits with checked)…" : "Or type custom answer and press Enter…"
            }
            className="h-9 rounded-lg"
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.currentTarget.value.trim() && !multi) {
                e.stopPropagation();
                commit(e.currentTarget.value.trim());
              }
            }}
          />
          {multi && (
            <Button
              type="button"
              variant="default"
              size="sm"
              onClick={() => commit(multiTranslate())}
              disabled={!sel.length && !other.trim()}
              className="mt-2.5"
            >
              {sel.length ? `Answer (${sel.length})` : "Submit"}
            </Button>
          )}
        </div>

        {/* Shortcuts footer */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t border-line pt-3.5 text-[11px] text-fg-subtle">
          <div className="flex items-center gap-3">
            <span>
              <kbd className="kbd">1–{q.options.length}</kbd> select
            </span>
            {multi && (
              <span>
                <kbd className="kbd">↵</kbd> submit
              </span>
            )}
            <span>
              <kbd className="kbd">⎋</kbd> skip
            </span>
          </div>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => commit("")}
            title="Skip this question (Esc)"
            className="h-7 px-2.5 text-xs"
          >
            Skip question
          </Button>
        </div>
      </div>
    </Overlay>
  );
}

/* ═══════════════ plan card ═══════════════ */

function PlanCard({ plan, busy }: { plan?: { objective: string; planText: string } | null; busy?: boolean }) {
  const [open, setOpen] = useState(false);
  if (!plan) return null;

  const discard = () => {
    useNexus.setState((st) => ({
      session: st.session ? { ...st.session, pendingPlan: undefined } : st.session,
    }));
    void api.plan("discard").catch(() => undefined).finally(() => resyncState().catch(() => undefined));
  };

  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-24 z-40 flex justify-center px-4" role="region" aria-label="Plan ready for review">
      <div className="pointer-events-auto w-full max-w-lg rounded-xl border border-line-strong bg-surface-1 p-4 shadow-raised anim-rise">
        <div className="flex items-center gap-3">
          <span className="grid h-8 w-8 shrink-0 place-items-center rounded-lg bg-attn-soft text-attn">
            <HelpCircle className="h-4 w-4" />
          </span>
          <div className="min-w-0 flex-1">
            <Badge variant="secondary" className="bg-attn-soft text-attn text-[10px] font-medium uppercase tracking-wider">
              Plan ready · awaiting approval
            </Badge>
            <div className="truncate text-sm font-medium text-fg mt-0.5" title={plan.objective}>
              {plan.objective}
            </div>
          </div>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => setOpen((v) => !v)}
            className="text-xs"
          >
            {open ? "Hide" : "Review"}
          </Button>
        </div>
        {open && (
          <pre className="mt-3 max-h-56 overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-surface-2 p-3 font-mono text-xs leading-relaxed text-fg-muted">
            {plan.planText}
          </pre>
        )}
        <div className="mt-3.5 flex items-center gap-2">
          <Button
            disabled={busy}
            onClick={() => { void approvePendingPlan(); }}
            variant="default"
            size="sm"
            className="gap-1.5"
          >
            <Play className="h-3.5 w-3.5 fill-current" />
            <span>Approve &amp; Build</span>
          </Button>
          <Button
            onClick={() => window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: "Refine plan: " }))}
            variant="ghost"
            size="sm"
          >
            Refine
          </Button>
          <Button
            onClick={discard}
            variant="secondary"
            size="sm"
          >
            Discard
          </Button>
          <span className="ml-auto text-[11px] text-fg-subtle">Runs autonomous rounds</span>
        </div>
      </div>
    </div>
  );
}

function Overlay({ children }: { children: React.ReactNode }) {
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-canvas/70 backdrop-blur-sm p-4 anim-fade" role="presentation">
      {children}
    </div>
  );
}
