"use client";

import { memo, useMemo } from "react";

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
  const metrics = useMemo<MetricItem[]>(() => {
    try {
      const parsed = JSON.parse(code.trim());
      if (Array.isArray(parsed)) return parsed;
      if (parsed && typeof parsed === "object") {
        if (Array.isArray(parsed.metrics)) return parsed.metrics;
        return Object.entries(parsed).map(([k, v]) => ({
          label: k,
          value: typeof v === "object" ? JSON.stringify(v) : String(v),
        }));
      }
    } catch {}
    return [];
  }, [code]);

  if (metrics.length === 0) {
    return null;
  }

  return (
    <div className="my-4 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
      {metrics.map((item, idx) => {
        const isPos = item.positive ?? (item.change ? !item.change.startsWith("-") : true);
        return (
          <div
            key={idx}
            className="group relative overflow-hidden rounded-[18px] border border-line bg-surface-glass-card p-4 shadow-lift backdrop-blur-xl transition hover:border-line/80"
          >
            <div className="flex items-start justify-between gap-2">
              <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-frost-faint truncate">
                {item.label}
              </span>
              {item.change && (
                <span
                  className={`inline-flex items-center rounded-full px-2 py-0.5 text-[10px] font-semibold tabular-nums ${
                    isPos
                      ? "bg-mint/14 text-mint"
                      : "bg-ember/14 text-ember"
                  }`}
                >
                  {item.change}
                </span>
              )}
            </div>

            <div className="mt-2 flex items-baseline justify-between gap-3">
              <span className="font-display text-[24px] font-semibold text-teal-bright tabular-nums">
                {String(item.value)}
              </span>

              {item.sparkline && item.sparkline.length > 1 && (
                <div className="w-20 h-7 shrink-0">
                  <Sparkline points={item.sparkline} isPositive={isPos} />
                </div>
              )}
            </div>

            {item.subtitle && (
              <p className="mt-1 text-[11px] text-frost-faint truncate">
                {item.subtitle}
              </p>
            )}
          </div>
        );
      })}
    </div>
  );
});

function Sparkline({ points, isPositive }: { points: number[]; isPositive: boolean }) {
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
  const color = isPositive ? "#34c759" : "#ff3b30";

  return (
    <svg width={width} height={height} className="overflow-visible select-none">
      <path
        d={pathD}
        fill="none"
        stroke={color}
        strokeWidth={2}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
