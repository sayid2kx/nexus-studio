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
      <QuestionModal request={question} />
      <PermissionModal req={permission} />
    </>
  );
}

// ═══════════════ permission ═══════════════

function PermissionModal({ req }: { req: ReturnType<typeof useNexus.getState>["permission"] }) {
  useEffect(() => {
    if (!req) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "1") void decide("once");
      if (e.key === "2") void decide("always");
      if (e.key === "3" || e.key === "Escape") void decide("no");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [req]);

  if (!req) return null;

  const decide = (d: "once" | "always" | "no") => {
    useNexus.setState({ permission: null });
    void api.decide(d).catch(() => undefined);
  };

  return (
    <Overlay>
      <div className="glass w-full max-w-md rounded-dialog p-5 anim-rise" role="dialog">
        <div className="flex items-center gap-2 text-[12px] font-semibold uppercase tracking-[0.13em] text-ember">
          <span className="h-2 w-2 rounded-full bg-ember" />
          permission · {req.tool}
        </div>
        <p className="mt-2.5 text-[15px] text-frost">
          Allow <b className="font-mono text-teal-core">{req.tool}</b> — {req.action}?
        </p>
        <code className="mt-3 block overflow-x-auto whitespace-pre-wrap rounded-card border border-white/8 bg-ink-950/80 px-3 py-2 font-mono text-[12px] text-frost-dim">
          {req.target}
        </code>
        {req.preview && (
          <pre className="mt-2 max-h-36 overflow-auto whitespace-pre-wrap break-words rounded-card border border-white/6 bg-ink-950/60 px-3 py-2 font-mono text-[11px] leading-relaxed text-frost-faint">
            {req.preview}
          </pre>
        )}
        <div className="mt-4 grid grid-cols-3 gap-2">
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
    teal: "border-teal-core/35 text-teal-core hover:bg-teal-core/12",
    mint: "border-mint/35 text-mint hover:bg-mint/12",
    ember: "border-ember/35 text-ember hover:bg-ember/12",
  } as const;
  return (
    <button
      onClick={onClick}
      className={`rounded-card border px-3 py-2 text-[13px] font-semibold transition ${tones[tone]}`}
    >
      {label}
      <span className="ml-1.5 text-[10px] opacity-60">{hint}</span>
    </button>
  );
}

// ═══════════════ ask_user ═══════════════

function QuestionModal({ request }: { request: ReturnType<typeof useNexus.getState>["question"] }) {
  const [answers, setAnswers] = useState<string[]>([]);
  const [sel, setSel] = useState<number[]>([]);
  const [other, setOther] = useState("");
  const q = request?.questions[request.questions.length - 1];

  useEffect(() => {
    // one question at a time — sheet of N answered sequentially
    setAnswers([]);
    setSel([]);
    setOther("");
  }, [request?.id]);

  if (!request || !q) return null;

  const idx = request.questions.length - 1;
  const multi = q.multiSelect;

  const commit = (answer: string) => {
    const next = [...answers, answer];
    if (next.length < request.questions.length) {
      setAnswers(next);
      return;
    }
    useNexus.setState({ question: null });
    void api.answer(next).catch(() => undefined);
  };

  // Multi-select parity with the CLI question modal: Enter submits the
  // checked set as one string (labels joined, free-text "Other" appended);
  // Esc answers "" (skip). Skip is ALWAYS available — a question is never
  // a hard wall.
  useEffect(() => {
    if (!request || !q) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.preventDefault(); commit(""); return; }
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

  const multiTranslate = () => {
    const labels = sel.map((i) => q.options[i]?.label).filter(Boolean) as string[];
    const free = other.trim();
    return [...labels, ...(free ? [free] : [])].join(", ");
  };

  return (
    <Overlay>
      <div className="glass w-full max-w-lg rounded-dialog p-5 anim-rise" role="dialog">
        <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.13em] text-violet-frost">
          <span>❓ question {idx + 1} of {request.questions.length}</span>
          {multi && (
            <span className="text-frost-faint normal-case tracking-normal">· checkboxes · Enter submits</span>
          )}
        </div>
        <span className="mt-2.5 inline-block rounded-chip border border-violet-frost/30 bg-violet-frost/10 px-2.5 py-0.5 text-[11px] font-semibold text-violet-frost">
          {q.header}
        </span>
        <p className="mt-2 text-[15.5px] leading-snug text-frost">{q.question}</p>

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
                className={`rounded-card border px-3.5 py-2.5 text-left text-[13.5px] transition ${
                  checked
                    ? "border-violet-frost/60 bg-violet-frost/12 text-frost"
                    : "border-white/10 bg-ink-900/70 text-frost hover:border-violet-frost/35 hover:bg-violet-frost/10"
                }`}
              >
                <span className="mr-2 inline-block w-3.5 text-center align-[-2px] text-[11px] leading-none text-violet-frost">
                  {multi ? (checked ? "☑" : "☐") : i + 1}
                </span>
                {o.label}
                {o.description && (
                  <span className="block pl-6 text-[11.5px] text-frost-faint">{o.description}</span>
                )}
              </button>
            );
          })}
        </div>

        <div className="mt-3 flex items-center gap-2">
          <input
            value={other}
            onChange={(e) => setOther(e.target.value)}
            placeholder={
              multi ? "Other — your text rides with the checked answer…" : "Other — type and press Enter…"
            }
            className="min-w-0 flex-1 rounded-card border border-white/10 bg-ink-900/70 px-3 py-2 text-[13px] outline-none transition focus:border-violet-frost/50"
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.currentTarget.value.trim() && !multi) {
                e.stopPropagation();
                commit(e.currentTarget.value.trim());
              }
            }}
          />
          {multi && (
            <button
              className="rounded-chip bg-violet-frost/90 px-3 py-1.5 text-[11px] font-semibold text-ink-950 transition hover:bg-violet-frost"
              onClick={() => commit(multiTranslate())}
            >
              {sel.length ? `answer (${sel.length})` : "submit"}
            </button>
          )}
          <button
            className="rounded-chip border border-white/10 px-3 py-1.5 text-[11px] text-frost-dim hover:text-frost"
            onClick={() => commit("")}
            title="Skip this question (Esc)"
          >
            skip (Esc)
          </button>
        </div>
        {answers.length > 0 && (
          <p className="mt-2 text-[11px] text-frost-faint">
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
      <div className="glass pointer-events-auto w-full max-w-xl rounded-dialog p-4 anim-rise">
        <div className="flex items-center gap-2.5">
          <span className="text-violet-frost">🧭</span>
          <span className="text-[12px] font-semibold uppercase tracking-[0.13em] text-violet-frost">
            plan ready
          </span>
          <span className="min-w-0 flex-1 truncate text-[13.5px] text-frost">{plan.objective}</span>
          <button
            onClick={() => setOpen((v) => !v)}
            className="rounded-chip border border-white/10 px-2.5 py-1 text-[11px] text-frost-dim hover:text-frost"
          >
            {open ? "hide" : "view"}
          </button>
        </div>
        {open && (
          <pre className="mt-2.5 max-h-64 overflow-auto whitespace-pre-wrap rounded-card border border-white/6 bg-ink-950/70 px-3 py-2.5 font-mono text-[12px] leading-relaxed text-frost-dim">
            {plan.planText}
          </pre>
        )}
        <div className="mt-3 flex items-center gap-2">
          <button
            disabled={busy}
            onClick={() => go("execute")}
            className="rounded-card bg-teal-core/90 px-4 py-1.5 text-[13px] font-semibold text-ink-950 transition hover:bg-teal-core disabled:opacity-40"
          >
            🚀 Execute plan
          </button>
          <button
            onClick={() => go("discard")}
            className="rounded-card border border-white/12 px-4 py-1.5 text-[13px] text-frost-dim transition hover:text-frost"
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

function Overlay({ children }: { children: React.ReactNode }) {
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-ink-950/70 p-4 backdrop-blur-sm anim-fade">
      {children}
    </div>
  );
}
