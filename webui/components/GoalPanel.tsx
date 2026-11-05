"use client";

import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { pushToast, useNexus } from "@/lib/store";
import type { GoalStatusWire, GoalStateWire } from "@/types/wire";

const STATUS: Record<GoalStatusWire, { label: string; tone: string }> = {
  idle: { label: "Ready", tone: "text-frost-faint" },
  planning: { label: "Planning", tone: "text-violet-frost" },
  running: { label: "Working", tone: "text-teal-bright" },
  verifying: { label: "Verifying", tone: "text-amber-hint" },
  completed: { label: "Complete", tone: "text-mint" },
  failed: { label: "Blocked", tone: "text-ember" },
  aborted: { label: "Stopped", tone: "text-frost-faint" },
};

export default function GoalPanel() {
  const goal = useNexus((s) => s.session?.goal ?? null);
  if (!goal) return null;

  const live = goal.status === "planning" || goal.status === "running" || goal.status === "verifying";
  const completed = goal.steps.filter((step) => step.status === "completed").length;
  const progress = goal.steps.length ? completed / goal.steps.length : 0;
  const status = STATUS[goal.status];

  return (
    <section className="mx-auto w-full max-w-[50rem] px-4 pt-3" aria-label="Autonomous goal progress">
      <div className="glass overflow-hidden rounded-[16px] border border-violet-frost/15">
        <div className="flex items-start gap-3 px-4 py-3.5">
          <span className="mt-0.5 grid h-8 w-8 shrink-0 place-items-center rounded-[11px] bg-violet-frost/12 text-[16px] text-violet-frost">🎯</span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
              <span className="text-[10px] font-semibold uppercase tracking-[0.11em] text-violet-frost">Goal</span>
              <span className={`text-[10px] font-medium ${status.tone}`}>{status.label}</span>
              {live && <span className="text-[10px] tabular-nums text-frost-faint">iteration {goal.iteration}/{goal.maxIterations}</span>}
            </div>
            <h2 className="mt-1 truncate text-[13.5px] font-semibold text-frost" title={goal.objective}>{goal.objective}</h2>
            <p className="mt-1 text-[11.5px] leading-relaxed text-frost-dim">{goal.currentAction}</p>
            {goal.steps.length > 0 && (
              <div className="mt-2.5">
                <div className="mb-1 flex items-center justify-between text-[10px] text-frost-faint">
                  <span>{completed} of {goal.steps.length} milestones complete</span>
                  {goal.activeToolCalls.length > 0 && <span>{goal.activeToolCalls.length} active tool{goal.activeToolCalls.length === 1 ? "" : "s"}</span>}
                </div>
                <div className="h-1 overflow-hidden rounded-full bg-ink-700">
                  <div className="h-full rounded-full bg-gradient-to-r from-violet-frost to-teal-bright transition-[width] duration-300" style={{ width: `${progress * 100}%` }} />
                </div>
              </div>
            )}
            {goal.finalSummary && <p className="mt-2 text-[11.5px] leading-relaxed text-frost-dim">{goal.finalSummary}</p>}
          </div>
          {live && (
            <button
              type="button"
              aria-label="Stop goal with Escape"
              onClick={() => void api.cancel().catch((e) => pushToast(e instanceof Error ? e.message : String(e))).finally(() => resyncState().catch(() => undefined))}
              className="flex shrink-0 items-center gap-1.5 rounded-full bg-ember/12 px-2.5 py-1.5 text-[10.5px] font-semibold text-ember transition hover:bg-ember/20"
            >
              Stop <kbd className="rounded-[4px] border border-ember/20 px-1 py-0.5 font-mono text-[9px]">Esc</kbd>
            </button>
          )}
        </div>
        {(goal.steps.length > 0 || goal.logs.length > 0) && (
          <details className="border-t border-line/70 px-4 py-2">
            <summary className="cursor-pointer text-[10.5px] font-medium text-frost-faint hover:text-frost-dim">
              View milestones and activity
            </summary>
            <GoalDetails goal={goal} />
          </details>
        )}
      </div>
    </section>
  );
}

function GoalDetails({ goal }: { goal: GoalStateWire }) {
  return (
    <div className="grid gap-3 pb-2 pt-3 sm:grid-cols-2">
      <ol className="space-y-1.5">
        {goal.steps.map((step) => (
          <li key={step.id} className="flex items-start gap-2 text-[11px] leading-relaxed">
            <span className={step.status === "completed" ? "text-mint" : step.status === "running" ? "text-teal-bright" : step.status === "failed" ? "text-ember" : "text-frost-faint"}>
              {step.status === "completed" ? "✓" : step.status === "running" ? "▸" : step.status === "failed" ? "!" : "○"}
            </span>
            <span className={step.status === "completed" ? "text-frost-faint" : "text-frost-dim"}>{step.title}</span>
          </li>
        ))}
      </ol>
      {goal.logs.length > 0 && (
        <ul className="max-h-36 space-y-1 overflow-auto font-mono text-[9.5px] leading-relaxed text-frost-faint">
          {goal.logs.slice(-8).map((line, index) => <li key={`${index}-${line}`}>{line}</li>)}
        </ul>
      )}
    </div>
  );
}
