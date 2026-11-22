"use client";

import { api } from "@/lib/api";
import { useEffect, useState } from "react";
import { pushToast } from "@/lib/store";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";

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
  const totalBars = [stats?.userMessages ?? 0, stats?.assistantMessages ?? 0];
  const messagesTotal = (stats?.userMessages ?? 0) + (stats?.assistantMessages ?? 0);
  const spanPct = messagesTotal ? ((stats?.userMessages ?? 0) / messagesTotal) * 100 : 50;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Session analytics"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass glass-card w-full max-w-3xl max-h-[85vh] flex flex-col rounded-[26px] shadow-2xl anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line bg-panel-soft/40 px-6 py-4 sm:px-7">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[13px] bg-violet-frost/12 text-[18px] text-violet-frost">
            📊
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold tracking-[-0.02em] text-frost">Session Analytics & Performance</h2>
            <p className="mt-0.5 text-[11.5px] text-frost-dim">
              {stats?.title || "Active Session"} · Mode: <span className="text-teal-bright capitalize">{stats?.mode}</span> ·{" "}
              {stats?.model || "—"}
            </p>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close stats"
            className="rounded-full text-frost-dim hover:text-frost"
          >
            ✕
          </Button>
        </div>

        {/* Content */}
        <div className="flex-1 space-y-5 overflow-auto p-5 sm:p-6 sm:space-y-6">
          {loading ? (
            <div className="flex items-center justify-center py-16 text-[13px] text-frost-faint">Calculating telemetry metrics…</div>
          ) : stats ? (
            <>
              {/* Metric cards */}
              <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                <MetricCard
                  value={String(stats.totalMessages)}
                  label="Total turns"
                  hint={`${stats.userMessages} user · ${stats.assistantMessages} asst`}
                  tone="teal"
                  icon={<TurnsGlyph />}
                />
                <MetricCard
                  value={`${usagePct}%`}
                  label="Context window"
                  hint={`${stats.tokenCount.toLocaleString()} / 1M tokens`}
                  tone="amber"
                  icon={<WindowGlyph />}
                />
                <MetricCard
                  value={String(stats.toolCallsCount)}
                  label="Tool calls"
                  hint={`${toolEntries.length} unique tools`}
                  tone="teal"
                  icon={<ToolGlyph />}
                />
                <MetricCard
                  value={stats.avgLatencyMs > 0 ? `${(stats.avgLatencyMs / 1000).toFixed(1)}s` : "—"}
                  label="Avg latency"
                  hint={stats.avgThinkingMs > 0 ? `${stats.avgThinkingMs}ms think` : "fast stream"}
                  tone="violet"
                  icon={<ClockGlyph />}
                />
              </div>

              {/* Context usage card */}
              <section className="glass-soft rounded-[18px] border border-line p-4 shadow-sm">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span className="grid h-7 w-7 place-items-center rounded-[10px] bg-teal-bright/12 text-[14px] text-teal-bright">
                      <WindowGlyph />
                    </span>
                    <div>
                      <div className="text-[12.5px] font-semibold text-frost">Context consumption</div>
                      <div className="text-[10.5px] text-frost-faint font-mono tabular-nums">
                        {stats.tokenCount.toLocaleString()} / 1,000,000 tokens ({usagePct}%)
                      </div>
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <span
                      className={`h-2 w-2 rounded-full ${
                        usagePct >= 90
                          ? "bg-ember"
                          : usagePct >= 60
                            ? "bg-amber-hint"
                            : "bg-teal-bright"
                      }`}
                    />
                    <Badge
                      variant={usagePct >= 90 ? "destructive" : usagePct >= 60 ? "amber" : "teal"}
                      className="text-[10.5px] font-semibold uppercase tracking-[0.08em]"
                    >
                      {usagePct >= 90 ? "dense" : usagePct >= 60 ? "warm" : "roomy"}
                    </Badge>
                    {usagePct >= 85 && (
                      <Button
                        type="button"
                        variant="destructive"
                        size="sm"
                        onClick={() => { void api.message("/compact").catch((e) => pushToast(String(e))); onClose(); }}
                        className="h-6 rounded-full px-2.5 text-[10.5px] font-semibold"
                      >
                        Compact context
                      </Button>
                    )}
                  </div>
                </div>
                <div className="mt-3 h-2 overflow-hidden rounded-full bg-ink-700/50">
                  <div
                    className={`h-full rounded-full transition-all duration-500 ${
                      usagePct > 80 ? "bg-ember" : usagePct > 60 ? "bg-amber-hint" : "bg-teal-bright"
                    }`}
                    style={{ width: `${Math.min(usagePct, 100)}%` }}
                  />
                </div>
                {/* User/assistant mix bar */}
                <div className="mt-2.5 flex h-2 overflow-hidden rounded-full bg-ink-700/40" role="img" aria-label={`${stats.userMessages} user messages, ${stats.assistantMessages} assistant messages`}>
                  <div className="bg-teal-bright" style={{ width: `${spanPct}%` }} aria-hidden="true" />
                  <div className="bg-violet-frost" style={{ width: `${100 - spanPct}%` }} aria-hidden="true" />
                </div>
                <p className="text-[11px] leading-relaxed text-frost-faint mt-2.5">
                  Auto-compaction kicks in automatically at 85% to summarize and carry over pending tasks without losing context.
                </p>
              </section>

              {/* Tool breakdown */}
              {toolEntries.length > 0 && (
                <section className="glass-soft rounded-[18px] border border-line p-4">
                  <h3 className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-frost-faint">
                    Tool invocation breakdown
                  </h3>
                  <div className="mt-3 space-y-2.5">
                    {toolEntries.map(([toolName, count]) => {
                      const barWidth = Math.round((count / maxToolCount) * 100);
                      return (
                        <div key={toolName} className="flex items-center gap-3 text-[12px]">
                          <span className="font-mono text-frost w-36 shrink-0 truncate" title={toolName}>{toolName}</span>
                          <div className="h-2 flex-1 overflow-hidden rounded-full bg-surface-inset">
                            <div className="h-full rounded-full bg-teal-bright transition-all" style={{ width: `${barWidth}%` }} />
                          </div>
                          <span className="font-mono tabular-nums text-frost-faint w-8 text-right">{count}</span>
                        </div>
                      );
                    })}
                  </div>
                </section>
              )}
            </>
          ) : null}
        </div>

        <div className="flex items-center justify-end border-t border-line bg-panel-soft/40 px-6 py-3">
          <Button
            type="button"
            variant="teal"
            size="sm"
            onClick={onClose}
            className="rounded-[12px] px-4 font-medium"
          >
            Done
          </Button>
        </div>
      </div>
    </div>
  );
}

function MetricCard({ value, label, hint, tone, icon }: { value: string; label: string; hint: string; tone: "teal" | "violet" | "amber"; icon: React.ReactNode }) {
  const toneClass =
    tone === "teal" ? "text-teal-bright" : tone === "violet" ? "text-violet-frost" : "text-amber-hint";
  const tintClass =
    tone === "teal" ? "bg-teal-bright/10" : tone === "violet" ? "bg-violet-frost/10" : "bg-amber-hint/10";
  return (
    <Card className="glass-soft rounded-[16px] border border-line p-3.5 shadow-sm">
      <div className={`grid h-7 w-7 place-items-center rounded-[10px] ${tintClass} ${toneClass}`}>{icon}</div>
      <div className="mt-2.5 text-[13.5px] font-semibold tabular-nums text-frost">{value}</div>
      <div className="mt-0.5 text-[10.5px] uppercase tracking-[0.1em] text-frost-faint">{label}</div>
      <div className="mt-0.5 text-[10.5px] text-frost-faint">{hint}</div>
    </Card>
  );
}

function TurnsGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M4 2h8a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1Z" />
      <path d="M5.5 9.5h5" />
    </svg>
  );
}

function WindowGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="2.5" y="3.5" width="11" height="9" rx="2" />
      <path d="M6 9.5h4" />
    </svg>
  );
}

function ToolGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m5.5 4-4 4 4 4M10.5 4l4 4-4 4M9.5 2l-3 12" />
    </svg>
  );
}

function ClockGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="8" cy="8" r="6" />
      <path d="M8 4v4l2.5 2" />
    </svg>
  );
}
