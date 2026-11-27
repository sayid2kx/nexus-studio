"use client";

import { useCallback, useEffect, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import type { GoalStateWire, ProcessInfoWire } from "@/types/wire";
import {
  Check,
  CheckSquare,
  ChevronRight,
  RefreshCw,
  Square,
  Target,
  Terminal,
} from "lucide-react";

export default function TasksView() {
  const todos = useNexus((x) => x.session?.todos) ?? [];
  const goal = useNexus((x) => x.session?.goal) ?? null;

  return (
    <div className="flex flex-col gap-6 p-4">
      {/* Goal Engine Section */}
      {goal && <GoalSection goal={goal} />}

      {/* Todo Checklist Section */}
      <section className="space-y-3">
        <div className="flex items-center justify-between border-b border-line pb-2">
          <div className="flex items-center gap-2">
            <CheckSquare size={15} strokeWidth={1.5} className="text-live" aria-hidden="true" />
            <h2 className="text-xs font-semibold text-fg">Tasks checklist</h2>
          </div>
          <span className="font-mono text-2xs text-fg-subtle tabular-nums">
            {todos.filter((t) => t.status === "completed").length} / {todos.length} done
          </span>
        </div>

        {todos.length === 0 ? (
          <div className="rounded-lg border border-line bg-surface-2 p-4 text-center">
            <p className="text-xs text-fg-muted">No active tasks in this turn.</p>
            <p className="text-2xs text-fg-subtle mt-1">Tasks appear as the agent breaks down your work.</p>
          </div>
        ) : (
          <ul className="divide-y divide-line rounded-lg border border-line bg-surface-1 overflow-hidden">
            {todos.map((t, idx) => (
              <li
                key={idx}
                className="flex items-start gap-2.5 px-3 py-2.5 text-xs hover:bg-surface-2/60 transition"
              >
                <div className="mt-0.5 shrink-0" aria-hidden="true">
                  {t.status === "completed" ? (
                    <div className="flex h-3.5 w-3.5 items-center justify-center rounded bg-ok-soft text-ok border border-ok/30">
                      <Check size={10} strokeWidth={2} />
                    </div>
                  ) : t.status === "in_progress" ? (
                    <div className="flex h-3.5 w-3.5 items-center justify-center rounded bg-live-soft text-live border border-live/30">
                      <span className="h-1.5 w-1.5 rounded-full bg-live anim-live-pulse" />
                    </div>
                  ) : (
                    <div className="h-3.5 w-3.5 rounded border border-line-strong bg-surface-2" />
                  )}
                </div>

                <div className="min-w-0 flex-1 leading-relaxed">
                  <span className="sr-only">
                    {t.status === "completed"
                      ? "Completed: "
                      : t.status === "in_progress"
                        ? "In progress: "
                        : "Pending: "}
                  </span>
                  <span
                    className={
                      t.status === "completed"
                        ? "text-fg-subtle line-through"
                        : t.status === "in_progress"
                          ? "text-fg font-medium"
                          : "text-fg-muted"
                    }
                  >
                    {t.status === "in_progress" && t.activeForm ? t.activeForm : t.content}
                  </span>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      {/* Background Processes Section */}
      <ProcessesSection />
    </div>
  );
}

function formatProcessStatus(st: ProcessInfoWire["status"]): {
  label: string;
  running: boolean;
  toneClass: string;
} {
  if (st === "running") {
    return {
      label: "Running",
      running: true,
      toneClass: "border-live/30 bg-live-soft text-live",
    };
  }
  if (st === "killed") {
    return {
      label: "Stopped",
      running: false,
      toneClass: "border-line bg-surface-2 text-fg-subtle",
    };
  }
  const code = typeof st === "object" && "exited" in st ? st.exited : 0;
  return {
    label: `Exited (${code})`,
    running: false,
    toneClass: code === 0 ? "border-ok/30 bg-ok-soft text-ok" : "border-err/30 bg-err-soft text-err",
  };
}

function ProcessesSection() {
  const [processes, setProcesses] = useState<ProcessInfoWire[]>([]);
  const [loading, setLoading] = useState(false);
  const [logsById, setLogsById] = useState<Record<string, string[]>>({});
  const [stoppingId, setStoppingId] = useState<string | null>(null);
  const liveToolsCount = useNexus((x) => x.liveTools.length);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.processList();
      setProcesses(res.processes ?? []);
    } catch {
      // Server may be temporarily unreachable during restart.
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    void api
      .processList()
      .then((res) => {
        if (!cancelled) setProcesses(res.processes ?? []);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [liveToolsCount]);

  const hasRunning = processes.some((p) => p.status === "running");

  useEffect(() => {
    if (!hasRunning) return;
    let cancelled = false;
    const id = window.setInterval(() => {
      void api
        .processList()
        .then((res) => {
          if (!cancelled) setProcesses(res.processes ?? []);
        })
        .catch(() => undefined);
    }, 4000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [hasRunning]);

  const loadLogs = async (procId: string) => {
    try {
      const res = await api.processLogs(procId, 80);
      setLogsById((prev) => ({ ...prev, [procId]: res.lines ?? [] }));
    } catch (err) {
      pushToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  const stopProcess = async (procId: string) => {
    setStoppingId(procId);
    try {
      await api.processStop(procId);
      pushToast("Stopped background process");
      await refresh();
    } catch (err) {
      pushToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setStoppingId(null);
    }
  };

  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between border-b border-line pb-2">
        <div className="flex items-center gap-2">
          <Terminal size={15} strokeWidth={1.5} className="text-fg-muted" aria-hidden="true" />
          <h2 className="text-xs font-semibold text-fg">Background processes</h2>
        </div>
        <button
          type="button"
          onClick={() => void refresh()}
          aria-label="Refresh background processes"
          title="Refresh background processes"
          className="inline-flex min-h-7 pointer-coarse:min-h-8 items-center gap-1 rounded px-2 text-2xs font-medium text-fg-muted hover:bg-surface-2 hover:text-fg transition"
        >
          <RefreshCw size={11} className={loading ? "animate-spin" : ""} aria-hidden="true" />
          <span>Refresh</span>
        </button>
      </div>

      {processes.length === 0 ? (
        <div className="rounded-lg border border-line bg-surface-2 p-4 text-center">
          <p className="text-xs text-fg-muted">No managed background processes.</p>
          <p className="text-2xs text-fg-subtle mt-1">
            Dev servers or watchers launched via <code className="font-mono">manage_process</code> appear here.
          </p>
        </div>
      ) : (
        <ul className="space-y-2">
          {processes.map((proc) => {
            const st = formatProcessStatus(proc.status);
            const logLines = logsById[proc.id];
            return (
              <li
                key={proc.id}
                className="rounded-lg border border-line bg-surface-1 p-3 space-y-2"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0 flex-1 space-y-1">
                    <code className="block truncate font-mono text-xs text-fg" title={proc.command}>
                      {proc.command}
                    </code>
                    <div className="flex flex-wrap items-center gap-2 text-2xs font-mono text-fg-subtle">
                      <span>pid {proc.pid}</span>
                      <span className={`rounded border px-1.5 py-0.5 text-[10px] font-medium ${st.toneClass}`}>
                        {st.label}
                      </span>
                    </div>
                  </div>
                  {st.running && (
                    <button
                      type="button"
                      disabled={stoppingId === proc.id}
                      onClick={() => void stopProcess(proc.id)}
                      aria-label={`Stop process ${proc.command}`}
                      className="inline-flex min-h-7 pointer-coarse:min-h-8 shrink-0 items-center gap-1 rounded-md border border-err/30 bg-err-soft px-2.5 text-2xs font-medium text-err hover:bg-err/20 active:scale-95 transition disabled:opacity-50"
                    >
                      <Square size={10} fill="currentColor" aria-hidden="true" />
                      <span>{stoppingId === proc.id ? "Stopping…" : "Stop"}</span>
                    </button>
                  )}
                </div>

                <details
                  className="group/proclogs"
                  onToggle={(e) => {
                    if (e.currentTarget.open) {
                      void loadLogs(proc.id);
                    }
                  }}
                >
                  <summary className="inline-flex min-h-7 cursor-pointer list-none items-center gap-1.5 rounded px-1 text-2xs font-medium text-fg-subtle hover:text-fg select-none [&::-webkit-details-marker]:hidden">
                    <ChevronRight
                      size={12}
                      aria-hidden="true"
                      className="shrink-0 transition-transform duration-150 group-open/proclogs:rotate-90"
                    />
                    <span>Recent output</span>
                  </summary>
                  <div className="mt-2 space-y-1.5">
                    <pre className="max-h-40 overflow-auto rounded border border-line bg-surface-2 p-2.5 font-mono text-2xs leading-relaxed text-fg-muted whitespace-pre-wrap break-words">
                      {logLines === undefined
                        ? "Loading logs…"
                        : logLines.length === 0
                          ? "(no output captured yet)"
                          : logLines.join("\n")}
                    </pre>
                  </div>
                </details>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function GoalSection({ goal }: { goal: GoalStateWire }) {
  const steps = goal.steps ?? [];
  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between border-b border-line pb-2">
        <div className="flex items-center gap-2">
          <Target size={15} strokeWidth={1.5} className="text-attn" aria-hidden="true" />
          <h2 className="text-xs font-semibold text-fg">Goal engine</h2>
        </div>
        <span className="text-2xs font-medium text-attn bg-attn-soft px-2 py-0.5 rounded border border-attn/20 capitalize">
          {goal.status}
        </span>
      </div>

      <div className="rounded-lg border border-line bg-surface-1 p-3.5 space-y-2">
        <div className="text-xs font-medium text-fg">{goal.objective}</div>

        {/* Progress is a Thread (Guideline Section 12) */}
        {steps.length > 0 && (
          <div className="relative pl-5 pt-2 space-y-3">
            <div className="absolute left-2 top-3 bottom-3 w-px bg-line" />
            {steps.map((st, i) => {
              const isDone = st.status === "completed";
              const isRunning = st.status === "running";
              return (
                <div key={i} className="relative flex items-start gap-2.5 text-xs">
                  <div
                    className={`absolute -left-[15px] top-1 h-2 w-2 rounded-full ${
                      isDone
                        ? "bg-ok"
                        : isRunning
                          ? "bg-live anim-live-pulse"
                          : "bg-surface-3 border border-line-strong"
                    }`}
                  />
                  <span
                    className={`leading-tight ${
                      isDone ? "text-fg-subtle" : isRunning ? "text-live font-medium" : "text-fg-muted"
                    }`}
                  >
                    {st.title}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
}
