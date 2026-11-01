"use client";

// Interactive modals driven by the store: permission gate, ask_user
// question sheet, plan approval card. Keyboard-first (1/2/3, Esc).

import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import { useNexus } from "@/lib/store";

export default function Modals() {
  const permission = useNexus((x) => x.permission);
  const question = useNexus((x) => x.question);
  const pendingPlan = useNexus((f) => f.session?.pendingPlan);
  const busy = useNexus((f) => f.session?.busy);

  return (
    <>
      <PlanCard plan={pendingPlan} busy={busy} />
      <QuestionModal key={question?.id ?? "closed"} request={question} />
      <PermissionModal req={permission} />
    </>
  );
}

// ═══════════════ permission ═══════════════

function PermissionModal({ req }: { req: ReturnType<typeof useNexus.getState>["permission"] }) {
  const decide = (d: "once" | "always" | "no") => {
    useNexus.setState({ permission: null });
    void api.decide(d).catch(() => undefined);
  };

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
  }, [req]);

  if (!req) return null;

  return (
    <Overlay>
      <div className="glass w-full max-w-md rounded-dialog p-6 anim-sheet" role="dialog">
        <div className="flex items-center gap-2.5 text-[11px] font-semibold uppercase tracking-[0.1em] text-ember">
          <span className="grid h-5 w-5 place-items-center rounded-full bg-ember/15">
            <svg width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
              <path d="M8 4.5v4.2M8 11.6v.2" />
            </svg>
          </span>
          permission · {req.tool}
        </div>
        <p className="mt-3 text-[16px] leading-snug tracking-[-0.01em] text-frost">
          Allow <b className="font-mono text-teal-core">{req.tool}</b> — {req.action}?
        </p>
        <code className="mt-3 block overflow-x-auto whitespace-pre-wrap rounded-[12px] border border-line bg-surface-inset px-3.5 py-2.5 font-mono text-[12px] text-frost-dim">
          {req.target}
        </code>
        {req.preview && (
          <pre className="mt-2 max-h-36 overflow-auto whitespace-pre-wrap break-words rounded-[12px] border border-line bg-surface-inset px-3.5 py-2.5 font-mono text-[11px] leading-relaxed text-frost-faint">
            {req.preview}
          </pre>
        )}
        <div className="mt-5 grid grid-cols-3 gap-2.5">
          <Choice label="Once" hint="1" tone="teal" onClick={() => decide("once")} />
          <Choice label="Always" hint="2" tone="mint" onClick={() => decide("always")} />
          <Choice label="Deny" hint="3 · Esc" tone="ember" onClick={() => decide("no")} />
        </div>
      </div>
    </Overlay>
  );
}

function Choice({
  label, hint, tone, onClick,
}: {
  label: string; hint: string;
  tone: "teal" | "mint" | "ember";
  onClick: () => void;
}) {
  const tones = {
    teal: "bg-teal-core/15 text-teal-core hover:bg-teal-core/25 active:bg-teal-core/30",
    mint: "bg-mint/15 text-mint hover:bg-mint/25 active:bg-mint/30",
    ember: "bg-ember/15 text-ember hover:bg-ember/25 active:bg-ember/30",
  } as const;
  return (
    <button
      onClick={onClick}
      className={`rounded-[12px] px-3 py-2.5 text-[13px] font-semibold transition active:scale-[0.97] ${tones[tone]}`}
    >
      {label}
      <span className="ml-1.5 text-[10px] font-medium opacity-55">{hint}</span>
    </button>
  );
}

// ═══════════════ ask_user ═══════════════

function QuestionModal({ request }: { request: ReturnType<typeof useNexus.getState>["question"] }) {
  const [answers, setAnswers] = useState<string[]>([]);
  const [sel, setSel] = useState<number[]>([]);
  const [other, setOther] = useState("");
  const q = request?.questions[request.questions.length - 1];
  const multi = Boolean(q?.multiSelect);

  const commit = (answer: string) => {
    if (!request) return;
    const next = [...answers, answer];
    if (next.length < request.questions.length) {
      setAnswers(next);
      return;
    }
    useNexus.setState({ question: null });
    void api.answer(next).catch(() => undefined);
  };

  // Multi-select behavior: Enter submits the
  // checked set as one string (labels joined, free-text "Other" appended);
  // Esc answers "" (skip). Skip is ALWAYS available — a question is never
  // a hard wall.
  useEffect(() => {
    if (!request || !q) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        commit("");
        return;
      }
      if (e.key !== "Enter" || e.shiftKey || !multi) return;
      const typing = (e.target as HTMLElement | null)?.tagName === "INPUT";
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

  const idx = request.questions.length - 1;

  const multiTranslate = () => {
    const labels = sel.map((i) => q.options[i]?.label).filter(Boolean) as string[];
    const free = other.trim();
    return [...labels, ...(free ? [free] : [])].join(", ");
  };

  return (
    <Overlay>
      <div className="glass w-full max-w-lg rounded-dialog p-6 anim-sheet" role="dialog">
        <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.1em] text-violet-frost">
          <span>❓ question {idx + 1} of {request.questions.length}</span>
          {multi && (
            <span className="text-frost-faint normal-case tracking-normal">· checkboxes · Enter submits</span>
          )}
        </div>
        <span className="mt-3 inline-block rounded-full bg-violet-frost/15 px-2.5 py-0.5 text-[11px] font-semibold text-violet-frost">
          {q.header}
        </span>
        <p className="mt-2.5 text-[16px] leading-snug tracking-[-0.01em] text-frost">{q.question}</p>

        <div className={`mt-4 grid gap-2 ${multi ? "grid-cols-1" : "grid-cols-2"}`}>
          {q.options.map((o, i) => {
            const checked = sel.includes(i);
            return (
              <button
                key={i}
                onClick={() =>
                  multi
                    ? setSel((cur) => (checked ? cur.filter((x) => x !== i) : [...cur, i]))
                    : commit(o.label)
                }
                className={`flex items-start gap-2.5 rounded-[12px] px-3.5 py-2.5 text-left text-[13.5px] transition active:scale-[0.98] ${
                  checked
                    ? "bg-violet-frost/20 text-frost"
                    : "bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost"
                }`}
              >
                <span
                  className={`mt-[1px] grid h-[18px] w-[18px] shrink-0 place-items-center rounded-full border text-[10px] leading-none transition ${
                    checked
                      ? "border-teal-core bg-teal-core text-white"
                      : multi
                        ? "border-frost-faint/70 text-transparent"
                        : "border-frost-faint text-violet-frost"
                  }`}
                >
                  {multi ? (checked ? "✓" : "") : i + 1}
                </span>
                <span className="min-w-0">
                  {o.label}
                  {o.description && (
                    <span className="mt-0.5 block text-[11.5px] leading-snug text-frost-faint">{o.description}</span>
                  )}
                </span>
              </button>
            );
          })}
        </div>

        <div className="mt-4 flex items-center gap-2">
          <input
            value={other}
            onChange={(e) => setOther(e.target.value)}
            placeholder={
              multi ? "Other — your text rides with the checked answer…" : "Other — type and press Enter…"
            }
            className="min-w-0 flex-1 rounded-[10px] border border-line bg-surface-inset px-3 py-2 text-[13px] outline-none transition placeholder:text-frost-faint/70 focus:border-violet-frost/50"
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.currentTarget.value.trim() && !multi) {
                e.stopPropagation();
                commit(e.currentTarget.value.trim());
              }
            }}
          />
          {multi && (
            <button
              className="rounded-full bg-teal-core px-3.5 py-1.5 text-[11.5px] font-semibold text-white transition hover:brightness-110 active:scale-95 disabled:opacity-40"
              disabled={!sel.length && !other.trim()}
              onClick={() => commit(multiTranslate())}
            >
              {sel.length ? `answer (${sel.length})` : "submit"}
            </button>
          )}
          <button
            className="rounded-full bg-panel-soft px-3 py-1.5 text-[11.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            onClick={() => commit("")}
            title="Skip this question (Esc)"
          >
            skip (Esc)
          </button>
        </div>
        {answers.length > 0 && (
          <p className="mt-2.5 text-[11px] text-frost-faint">
            recorded: {answers.map((a) => (a ? `"${a}"` : "(skip)")).join(" · ")}
          </p>
        )}
      </div>
    </Overlay>
  );
}

// ═══════════════ plan card ═══════════════

function PlanCard({
  plan,
  busy,
}: {
  plan?: { objective: string; planText: string } | null;
  busy?: boolean;
}) {
  const [open, setOpen] = useState(false);
  if (!plan) return null;

  const go = (action: "execute" | "discard") => {
    useNexus.setState((st) => ({
      session: st.session ? { ...st.session, pendingPlan: undefined } : st.session,
    }));
    void api.plan(action).catch(() => undefined);
  };

  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-24 z-40 flex justify-center px-4">
      <div className="glass pointer-events-auto w-full max-w-xl rounded-dialog p-4.5 anim-rise">
        <div className="flex items-center gap-3">
          <span className="grid h-7 w-7 shrink-0 place-items-center rounded-[9px] bg-violet-frost/15 text-violet-frost">
            <GlyphCompass />
          </span>
          <span className="shrink-0 text-[11px] font-semibold uppercase tracking-[0.1em] text-violet-frost">
            plan ready
          </span>
          <span className="min-w-0 flex-1 truncate text-[14px] font-medium text-frost">{plan.objective}</span>
          <button
            onClick={() => setOpen((v) => !v)}
            className="shrink-0 rounded-full bg-panel-soft px-3 py-1 text-[11.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            {open ? "hide" : "view"}
          </button>
        </div>
        {open && (
          <pre className="mt-3 max-h-64 overflow-auto whitespace-pre-wrap rounded-[12px] border border-line bg-surface-inset px-3.5 py-2.5 font-mono text-[12px] leading-relaxed text-frost-dim">
            {plan.planText}
          </pre>
        )}
        <div className="mt-3.5 flex items-center gap-2">
          <button
            disabled={busy}
            onClick={() => go("execute")}
            className="rounded-[11px] bg-teal-core px-4 py-2 text-[13px] font-semibold text-white transition hover:brightness-110 active:scale-[0.98] disabled:opacity-40"
          >
            🚀 Execute plan
          </button>
          <button
            onClick={() => go("discard")}
            className="rounded-[11px] border border-line bg-panel-soft px-4 py-2 text-[13px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-[0.98]"
          >
            Discard
          </button>
          <span className="ml-auto text-[11px] text-frost-faint">
            runs one focused round per task
          </span>
        </div>
      </div>
    </div>
  );
}

function GlyphCompass() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="8" cy="8" r="6.2" />
      <path d="m10.4 5.6-1.5 3.3-3.3 1.5 1.5-3.3 3.3-1.5Z" />
    </svg>
  );
}

function Overlay({ children }: { children: React.ReactNode }) {
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-overlay p-4 anim-fade" style={{ backdropFilter: "blur(7px)" }}>
      {children}
    </div>
  );
}
