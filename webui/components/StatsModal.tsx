"use client";

import { useEffect, useState } from "react";

interface StatsModalProps {
  open: boolean;
  onClose: () => void;
}

interface SessionStats {
  ok: boolean;
  sessionId: string;
  title: string;
  mode: string;
  model: string;
  tokenCount: number;
  contextUsagePct: number;
  totalMessages: number;
  userMessages: number;
  assistantMessages: number;
  systemMessages: number;
  toolCallsCount: number;
  toolBreakdown: Record<string, number>;
  avgLatencyMs: number;
  avgThinkingMs: number;
}

export function StatsModal({ open, onClose }: StatsModalProps) {
  const [stats, setStats] = useState<SessionStats | null>(null);
  const [loading, setLoading] = useState<boolean>(false);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (alive) setLoading(true);
    });
    fetch("/api/stats")
      .then((res) => res.json())
      .then((data) => {
        if (alive && data.ok) setStats(data);
      })
      .catch(() => {})
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open]);

  if (!open) return null;

  const usagePct = stats?.contextUsagePct ?? 0;
  const toolEntries = stats ? Object.entries(stats.toolBreakdown).sort((a, b) => b[1] - a[1]) : [];
  const maxToolCount = toolEntries.length > 0 ? Math.max(...toolEntries.map((e) => e[1])) : 1;

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass w-full max-w-2xl max-h-[85vh] flex flex-col rounded-2xl border border-line shadow-2xl overflow-hidden anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-4 sm:px-6 py-3.5 border-b border-line bg-panel-soft/60">
          <div className="flex items-center gap-2.5">
            <span className="text-xl">📊</span>
            <div>
              <h2 className="text-[14px] sm:text-base font-semibold text-frost">Session Analytics & Performance</h2>
              <p className="text-[11px] sm:text-xs text-frost-dim">
                {stats?.title || "Active Session"} · Mode: <span className="text-teal-bright capitalize">{stats?.mode}</span>
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-frost-dim hover:text-frost hover:bg-panel-soft transition-colors"
          >
            ✕
          </button>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-auto p-4 sm:p-6 space-y-5 sm:space-y-6">
          {loading ? (
            <div className="py-20 text-center text-xs text-frost-faint">Calculating telemetry metrics...</div>
          ) : stats ? (
            <>
              {/* 4 Cards Grid */}
              <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5 sm:gap-3">
                <div className="p-3 sm:p-3.5 rounded-xl bg-panel-soft border border-line">
                  <div className="text-[10px] uppercase font-semibold text-frost-faint tracking-wider truncate">Total Turns</div>
                  <div className="text-xl sm:text-2xl font-bold text-frost mt-1">{stats.totalMessages}</div>
                  <div className="text-[10.5px] sm:text-[11px] text-frost-faint mt-0.5 truncate">
                    {stats.userMessages} user · {stats.assistantMessages} asst
                  </div>
                </div>

                <div className="p-3 sm:p-3.5 rounded-xl bg-panel-soft border border-line">
                  <div className="text-[10px] uppercase font-semibold text-frost-faint tracking-wider truncate">Context Window</div>
                  <div className="text-xl sm:text-2xl font-bold text-amber-hint mt-1">{usagePct}%</div>
                  <div className="text-[10.5px] sm:text-[11px] text-frost-faint mt-0.5 truncate">
                    {stats.tokenCount.toLocaleString()} / 1M tokens
                  </div>
                </div>

                <div className="p-3 sm:p-3.5 rounded-xl bg-panel-soft border border-line">
                  <div className="text-[10px] uppercase font-semibold text-frost-faint tracking-wider truncate">Tool Calls</div>
                  <div className="text-xl sm:text-2xl font-bold text-teal-bright mt-1">{stats.toolCallsCount}</div>
                  <div className="text-[10.5px] sm:text-[11px] text-frost-faint mt-0.5 truncate">
                    {toolEntries.length} unique tools
                  </div>
                </div>

                <div className="p-3 sm:p-3.5 rounded-xl bg-panel-soft border border-line">
                  <div className="text-[10px] uppercase font-semibold text-frost-faint tracking-wider truncate">Avg Latency</div>
                  <div className="text-xl sm:text-2xl font-bold text-violet-frost mt-1">
                    {stats.avgLatencyMs > 0 ? `${(stats.avgLatencyMs / 1000).toFixed(1)}s` : "—"}
                  </div>
                  <div className="text-[10.5px] sm:text-[11px] text-frost-faint mt-0.5 truncate">
                    {stats.avgThinkingMs > 0 ? `${stats.avgThinkingMs}ms think` : "fast stream"}
                  </div>
                </div>
              </div>

              {/* Context Usage Progress Bar */}
              <div className="p-4 rounded-xl bg-panel-soft border border-line">
                <div className="flex justify-between items-center text-xs mb-2">
                  <span className="font-medium text-frost">Context Window Consumption</span>
                  <span className="text-frost-faint font-mono">
                    {stats.tokenCount.toLocaleString()} / 1,000,000 tokens ({usagePct}%)
                  </span>
                </div>
                <div className="w-full h-2 rounded-full bg-ink-700/60 overflow-hidden">
                  <div
                    className={`h-full transition-all duration-500 rounded-full ${
                      usagePct > 80 ? "bg-ember" : usagePct > 60 ? "bg-amber-hint" : "bg-teal-core"
                    }`}
                    style={{ width: `${Math.min(usagePct, 100)}%` }}
                  />
                </div>
                <p className="text-[11px] text-frost-faint mt-2">
                  Auto-compaction kicks in automatically at 85% to summarize and carry over pending tasks without losing context.
                </p>
              </div>

              {/* Tool Execution Breakdown */}
              {toolEntries.length > 0 && (
                <div className="space-y-3">
                  <h3 className="text-xs uppercase font-semibold text-frost-faint tracking-wider">
                    Tool Invocation Breakdown
                  </h3>
                  <div className="space-y-2">
                    {toolEntries.map(([toolName, count]) => {
                      const barWidth = Math.round((count / maxToolCount) * 100);
                      return (
                        <div key={toolName} className="flex items-center gap-3 text-xs">
                          <span className="font-mono text-frost w-32 sm:w-36 truncate">{toolName}</span>
                          <div className="flex-1 h-2 rounded-full bg-surface-inset overflow-hidden">
                            <div
                              className="h-full bg-teal-core rounded-full"
                              style={{ width: `${barWidth}%` }}
                            />
                          </div>
                          <span className="font-mono text-frost-faint w-8 text-right tabular-nums">{count}</span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </>
          ) : null}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end px-4 sm:px-6 py-2.5 border-t border-line bg-panel-soft/60">
          <button
            type="button"
            onClick={onClose}
            className="spring-press px-4 py-1.5 text-xs font-semibold rounded-lg border border-line bg-panel-soft hover:bg-panel-hover text-frost transition-colors"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
}
