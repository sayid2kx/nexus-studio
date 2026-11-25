"use client";

import { memo, useEffect, useMemo } from "react";
import { Activity } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { parseLooseJson } from "@/lib/loose-json";
import { reportRenderOutcome } from "@/lib/telemetry";

export interface MetricItem {
  label: string;
  value: string | number;
  change?: string;
  positive?: boolean;
  subtitle?: string;
  sparkline?: number[];
}

interface MetricCardsProps {
  code: string;
}

export const MetricCards = memo(function MetricCards({ code }: MetricCardsProps) {
  const parsed = useMemo<{ items: MetricItem[]; error?: string }>(() => {
    const res = parseLooseJson<unknown>(code);
    if (!res.ok) {
      return { items: [], error: res.error };
    }
    const obj = res.value;
    if (Array.isArray(obj)) return { items: obj as MetricItem[] };
    if (obj && typeof obj === "object") {
      const rec = obj as Record<string, unknown>;
      if (Array.isArray(rec.metrics)) return { items: rec.metrics as MetricItem[] };
      return {
        items: Object.entries(rec).map(([k, v]) => ({
          label: k,
          value: typeof v === "object" ? JSON.stringify(v) : String(v),
        })),
      };
    }
    return { items: [], error: "KPI JSON must be an array or object." };
  }, [code]);

  const metrics = parsed.items;

  useEffect(() => {
    reportRenderOutcome("kpi", metrics.length > 0 ? "ok" : parsed.error ? "parse" : "shape");
  }, [code, metrics.length, parsed.error]);

  return (
    <BlockShell
      kind="kpi"
      title={`Key metrics (${metrics.length})`}
      icon={<Activity className="h-3.5 w-3.5 text-live" />}
      state={metrics.length > 0 ? "ready" : "error"}
      error={parsed.error ?? (metrics.length === 0 ? "No KPI metrics found." : undefined)}
      source={code}
    >
      <div className="grid grid-cols-1 gap-3 p-4 @sm:grid-cols-2 @xl:grid-cols-3">
        {metrics.map((item, idx) => {
          const isPos = item.positive ?? (item.change ? !item.change.startsWith("-") : true);
          return (
            <div
              key={idx}
              className="group relative overflow-hidden rounded-xl border border-line bg-surface-2/40 p-3.5 transition hover:border-line-strong"
            >
              <div className="flex items-start justify-between gap-2">
                <span className="text-[11px] font-medium text-fg-subtle truncate">
                  {item.label}
                </span>
                {item.change && (
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10.5px] font-mono tabular-nums ${
                      isPos ? "bg-ok-soft text-ok" : "bg-err-soft text-err"
                    }`}
                  >
                    {item.change}
                  </span>
                )}
              </div>

              <div className="mt-2 flex items-baseline justify-between gap-3">
                <span className="font-mono text-2xl font-semibold text-fg tabular-nums">
                  {String(item.value)}
                </span>

                {item.sparkline && item.sparkline.length > 1 && (
                  <div className="w-20 h-7 shrink-0">
                    <Sparkline points={item.sparkline} label={item.label} isPositive={isPos} />
                  </div>
                )}
              </div>

              {item.subtitle && (
                <p className="mt-1 text-[11px] text-fg-subtle truncate">
                  {item.subtitle}
                </p>
              )}
            </div>
          );
        })}
      </div>
    </BlockShell>
  );
});

function Sparkline({
  points,
  label,
  isPositive,
}: {
  points: number[];
  label: string;
  isPositive: boolean;
}) {
  const width = 80;
  const height = 28;
  const max = Math.max(...points);
  const min = Math.min(...points);
  const range = max - min || 1;

  const coords = points.map((p, idx) => {
    const x = (idx / (points.length - 1)) * (width - 4) + 2;
    const y = height - 3 - ((p - min) / range) * (height - 6);
    return `${x},${y}`;
  });

  const pathD = `M ${coords.join(" L ")}`;
  const color = isPositive ? "var(--ok, #70C392)" : "var(--err, #E5807A)";

  return (
    <svg
      width={width}
      height={height}
      role="img"
      aria-label={`${label} trend sparkline`}
      className="overflow-visible select-none"
    >
      <path
        d={pathD}
        fill="none"
        stroke={color}
        strokeWidth={1.75}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
