"use client";

import { useEffect, useState } from "react";
import {
  BarChart3,
  X,
  MessageSquare,
  Cpu,
  Wrench,
  Clock,
} from "lucide-react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";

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
    setStats(null);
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
  const messagesTotal = (stats?.userMessages ?? 0) + (stats?.assistantMessages ?? 0);
  const spanPct = messagesTotal ? ((stats?.userMessages ?? 0) / messagesTotal) * 100 : 50;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Session analytics"
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-5 bg-canvas/70 backdrop-blur-sm anim-fade"
      onClick={onClose}
    >
      <div
        className="w-full max-w-3xl max-h-[85vh] flex flex-col rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line px-6 py-4">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-fg-muted">
            <BarChart3 className="h-4 w-4" />
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-sm font-semibold tracking-tight text-fg">Session analytics and performance</h2>
            <p className="mt-0.5 text-xs text-fg-subtle">
              {stats?.title || "Active session"} · Mode: <span className="text-fg capitalize">{stats?.mode}</span> ·{" "}
              {stats?.model || "—"}
            </p>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close stats"
            className="text-fg-subtle hover:text-fg"
          >
            <X className="h-4 w-4" />
          </Button>
        </div>

        {/* Content */}
        <div className="flex-1 space-y-4 overflow-auto p-5 sm:p-6 text-xs">
          {loading ? (
            <div className="flex items-center justify-center py-16 text-xs text-fg-subtle">
              Calculating telemetry metrics…
            </div>
          ) : stats ? (
            <>
              {/* Metric cards */}
              <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                <MetricCard
                  value={String(stats.totalMessages)}
                  label="Total turns"
                  hint={`${stats.userMessages} user · ${stats.assistantMessages} asst`}
                  icon={<MessageSquare className="h-3.5 w-3.5" />}
                />
                <MetricCard
                  value={`${usagePct}%`}
                  label="Context window"
                  hint={`${stats.tokenCount.toLocaleString()} / 1M tokens`}
                  tone={usagePct >= 80 ? "err" : usagePct >= 60 ? "attn" : "live"}
                  icon={<Cpu className="h-3.5 w-3.5" />}
                />
                <MetricCard
                  value={String(stats.toolCallsCount)}
                  label="Tool calls"
                  hint={`${toolEntries.length} unique tools`}
                  icon={<Wrench className="h-3.5 w-3.5" />}
                />
                <MetricCard
                  value={stats.avgLatencyMs > 0 ? `${(stats.avgLatencyMs / 1000).toFixed(1)}s` : "—"}
                  label="Avg latency"
                  hint={stats.avgThinkingMs > 0 ? `${stats.avgThinkingMs}ms think` : "fast stream"}
                  icon={<Clock className="h-3.5 w-3.5" />}
                />
              </div>

              {/* Context usage card */}
              <section className="rounded-xl border border-line bg-surface-2 p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="text-xs font-semibold text-fg">Context consumption</div>
                    <div className="text-[11px] text-fg-subtle font-mono tabular-nums mt-0.5">
                      {stats.tokenCount.toLocaleString()} / 1,000,000 tokens ({usagePct}%)
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <span
                      className={`h-2 w-2 rounded-full ${
                        usagePct >= 85
                          ? "bg-err"
                          : usagePct >= 60
                            ? "bg-attn"
                            : "bg-live"
                      }`}
                    />
                    <Badge
                      variant="secondary"
                      className="text-[10px] font-medium uppercase font-mono"
                    >
                      {usagePct >= 85 ? "dense" : usagePct >= 60 ? "warm" : "roomy"}
                    </Badge>
                    {usagePct >= 85 && (
                      <Button
                        type="button"
                        variant="destructive"
                        size="sm"
                        onClick={() => {
                          void api.message("/compact").catch((e) => pushToast(String(e)));
                          onClose();
                        }}
                        className="h-6 px-2 text-[10.5px]"
                      >
                        Compact context
                      </Button>
                    )}
                  </div>
                </div>

                <div className="mt-3 h-1.5 overflow-hidden rounded-full bg-surface-3">
                  <div
                    className={`h-full rounded-full transition-all duration-500 ${
                      usagePct >= 85 ? "bg-err" : usagePct >= 60 ? "bg-attn" : "bg-live"
                    }`}
                    style={{ width: `${Math.min(usagePct, 100)}%` }}
                  />
                </div>

                {/* User/assistant mix bar */}
                <div
                  className="mt-2.5 flex h-1.5 overflow-hidden rounded-full bg-surface-3"
                  role="img"
                  aria-label={`${stats.userMessages} user messages, ${stats.assistantMessages} assistant messages`}
                >
                  <div className="bg-live" style={{ width: `${spanPct}%` }} aria-hidden="true" />
                  <div className="bg-primary/40" style={{ width: `${100 - spanPct}%` }} aria-hidden="true" />
                </div>

                <p className="text-[11px] leading-relaxed text-fg-subtle mt-2.5">
                  Auto-compaction kicks in automatically at 85% to summarize and carry over pending tasks without losing context.
                </p>
              </section>

              {/* Tool breakdown */}
              {toolEntries.length > 0 && (
                <section className="rounded-xl border border-line bg-surface-2 p-4">
                  <h3 className="text-[11px] font-medium text-fg-subtle uppercase tracking-wider">
                    Tool invocation breakdown
                  </h3>
                  <div className="mt-3 space-y-2">
                    {toolEntries.map(([toolName, count]) => {
                      const barWidth = Math.round((count / maxToolCount) * 100);
                      return (
                        <div key={toolName} className="flex items-center gap-3 text-xs">
                          <span className="font-mono text-fg w-36 shrink-0 truncate" title={toolName}>
                            {toolName}
                          </span>
                          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-3">
                            <div className="h-full rounded-full bg-live transition-all" style={{ width: `${barWidth}%` }} />
                          </div>
                          <span className="font-mono tabular-nums text-fg-subtle w-8 text-right">
                            {count}
                          </span>
                        </div>
                      );
                    })}
                  </div>
                </section>
              )}
            </>
          ) : null}
        </div>

        <div className="flex items-center justify-end border-t border-line px-6 py-3">
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={onClose}
          >
            Done
          </Button>
        </div>
      </div>
    </div>
  );
}

function MetricCard({
  value,
  label,
  hint,
  tone,
  icon,
}: {
  value: string;
  label: string;
  hint: string;
  tone?: "live" | "attn" | "ok" | "err";
  icon: React.ReactNode;
}) {
  const toneClass =
    tone === "attn"
      ? "text-attn"
      : tone === "err"
        ? "text-err"
        : tone === "ok"
          ? "text-ok"
          : tone === "live"
            ? "text-live"
            : "text-fg";

  return (
    <div className="rounded-xl border border-line bg-surface-2 p-3.5">
      <div className="flex items-center justify-between text-fg-subtle">
        <span className="text-[11px] font-medium">{label}</span>
        {icon}
      </div>
      <div className={`mt-2 font-mono text-lg font-semibold tabular-nums tracking-tight ${toneClass}`}>
        {value}
      </div>
      <div className="mt-0.5 text-[11px] text-fg-subtle truncate">{hint}</div>
    </div>
  );
}
