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
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm animate-in fade-in"
      onClick={onClose}
    >
      <div
        className="w-full max-w-2xl max-h-[85vh] flex flex-col rounded-2xl bg-slate-900/95 border border-slate-700/80 shadow-2xl overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-900/50">
          <div className="flex items-center gap-3">
            <span className="text-xl">📊</span>
            <div>
              <h2 className="text-base font-semibold text-slate-100">Session Analytics & Performance</h2>
              <p className="text-xs text-slate-400">
                {stats?.title || "Active Session"} · Mode: <span className="text-teal-400 capitalize">{stats?.mode}</span>
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-slate-800 transition-colors"
          >
            ✕
          </button>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-auto p-6 space-y-6">
          {loading ? (
            <div className="py-20 text-center text-xs text-slate-500">Calculating telemetry metrics...</div>
          ) : stats ? (
            <>
              {/* 4 Cards Grid */}
              <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
                <div className="p-3.5 rounded-xl bg-slate-800/50 border border-slate-700/60">
                  <div className="text-[10px] uppercase font-semibold text-slate-400 tracking-wider">Total Turns</div>
                  <div className="text-2xl font-bold text-slate-100 mt-1">{stats.totalMessages}</div>
                  <div className="text-[11px] text-slate-500 mt-0.5">
                    {stats.userMessages} user · {stats.assistantMessages} asst
                  </div>
                </div>

                <div className="p-3.5 rounded-xl bg-slate-800/50 border border-slate-700/60">
                  <div className="text-[10px] uppercase font-semibold text-slate-400 tracking-wider">Context Window</div>
                  <div className="text-2xl font-bold text-amber-400 mt-1">{usagePct}%</div>
                  <div className="text-[11px] text-slate-500 mt-0.5">
                    {stats.tokenCount.toLocaleString()} / 1M tokens
                  </div>
                </div>

                <div className="p-3.5 rounded-xl bg-slate-800/50 border border-slate-700/60">
                  <div className="text-[10px] uppercase font-semibold text-slate-400 tracking-wider">Tool Calls</div>
                  <div className="text-2xl font-bold text-teal-400 mt-1">{stats.toolCallsCount}</div>
                  <div className="text-[11px] text-slate-500 mt-0.5">
                    {toolEntries.length} unique tools
                  </div>
                </div>

                <div className="p-3.5 rounded-xl bg-slate-800/50 border border-slate-700/60">
                  <div className="text-[10px] uppercase font-semibold text-slate-400 tracking-wider">Avg Latency</div>
                  <div className="text-2xl font-bold text-indigo-400 mt-1">
                    {stats.avgLatencyMs > 0 ? `${(stats.avgLatencyMs / 1000).toFixed(1)}s` : "—"}
                  </div>
                  <div className="text-[11px] text-slate-500 mt-0.5">
                    {stats.avgThinkingMs > 0 ? `${stats.avgThinkingMs}ms think` : "fast stream"}
                  </div>
                </div>
              </div>

              {/* Context Usage Progress Bar */}
              <div className="p-4 rounded-xl bg-slate-800/40 border border-slate-700/50">
                <div className="flex justify-between items-center text-xs mb-2">
                  <span className="font-medium text-slate-300">Context Window Consumption</span>
                  <span className="text-slate-400 font-mono">
                    {stats.tokenCount.toLocaleString()} / 1,000,000 tokens ({usagePct}%)
                  </span>
                </div>
                <div className="w-full h-2.5 rounded-full bg-slate-700/80 overflow-hidden">
                  <div
                    className={`h-full transition-all duration-500 ${
                      usagePct > 80 ? "bg-red-500" : usagePct > 60 ? "bg-amber-400" : "bg-teal-400"
                    }`}
                    style={{ width: `${Math.min(usagePct, 100)}%` }}
                  />
                </div>
                <p className="text-[11px] text-slate-500 mt-2">
                  Auto-compaction kicks in automatically at 85% to summarize and carry over pending tasks without losing context.
                </p>
              </div>

              {/* Tool Execution Breakdown */}
              {toolEntries.length > 0 && (
                <div className="space-y-3">
                  <h3 className="text-xs uppercase font-semibold text-slate-400 tracking-wider">
                    Tool Invocation Breakdown
                  </h3>
                  <div className="space-y-2">
                    {toolEntries.map(([toolName, count]) => {
                      const barWidth = Math.round((count / maxToolCount) * 100);
                      return (
                        <div key={toolName} className="flex items-center gap-3 text-xs">
                          <span className="font-mono text-slate-300 w-36 truncate">{toolName}</span>
                          <div className="flex-1 h-2 rounded-full bg-slate-800 overflow-hidden">
                            <div
                              className="h-full bg-teal-500/80 rounded-full"
                              style={{ width: `${barWidth}%` }}
                            />
                          </div>
                          <span className="font-mono text-slate-400 w-8 text-right">{count}</span>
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
        <div className="flex items-center justify-end px-6 py-3 border-t border-slate-800 bg-slate-900/50">
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-1.5 text-xs font-semibold rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-200 transition-colors"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
}
