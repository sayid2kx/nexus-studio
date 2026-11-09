"use client";

import { memo, useMemo, useState } from "react";

export interface ChartSeries {
  name: string;
  color?: string;
  values: number[];
}

export interface ChartData {
  type?: "bar" | "line" | "area" | "pie" | "donut";
  title?: string;
  subtitle?: string;
  xAxis?: string;
  yAxis?: string;
  labels: string[];
  series: ChartSeries[];
}

interface InteractiveChartProps {
  code?: string;
  language?: string;
  initialData?: ChartData;
}

const PALETTE = [
  "#007aff", // Apple Blue
  "#00d4aa", // Frost Teal
  "#af52de", // Apple Violet
  "#ff9500", // Apple Amber
  "#ff3b30", // Apple Coral
  "#34c759", // Apple Mint
  "#5856d6", // Apple Indigo
  "#30b0c7", // Apple Cyan
];

export const InteractiveChart = memo(function InteractiveChart({
  code,
  language,
  initialData,
}: InteractiveChartProps) {
  const chartData = useMemo<ChartData | null>(() => {
    if (initialData) return initialData;
    if (!code) return null;
    return parseChartData(code);
  }, [code, initialData]);

  const [activeType, setActiveType] = useState<"bar" | "line" | "area" | "donut" | "table">(
    () => {
      if (language?.includes("line")) return "line";
      if (language?.includes("area")) return "area";
      if (language?.includes("donut") || language?.includes("pie")) return "donut";
      if (language?.includes("bar")) return "bar";
      const t = chartData?.type;
      if (t === "pie") return "donut";
      if (t === "line" || t === "area" || t === "donut") return t;
      return "bar";
    },
  );

  const [hiddenSeries, setHiddenSeries] = useState<Record<string, boolean>>({});
  const [hoveredPoint, setHoveredPoint] = useState<{
    label: string;
    seriesName: string;
    value: number;
    color: string;
    x: number;
    y: number;
  } | null>(null);

  if (!chartData || chartData.labels.length === 0 || chartData.series.length === 0) {
    return (
      <div className="my-3 rounded-[16px] border border-line bg-surface-glass-card p-4 text-[12px] text-frost-dim">
        <p className="font-semibold text-ember">Chart data unavailable</p>
        <p className="mt-1 font-mono text-[11px] text-frost-faint">
          Could not parse valid numerical series from chart specification.
        </p>
      </div>
    );
  }

  const { title, subtitle, labels, series } = chartData;

  // Assign distinct colors from Apple palette
  const coloredSeries = series.map((s, idx) => ({
    ...s,
    color: s.color || PALETTE[idx % PALETTE.length],
  }));

  const visibleSeries = coloredSeries.filter((s) => !hiddenSeries[s.name]);

  const toggleSeries = (name: string) => {
    setHiddenSeries((prev) => ({ ...prev, [name]: !prev[name] }));
  };

  // Compute key stats for summary badges
  const allValues = visibleSeries.flatMap((s) => s.values).filter((v) => !isNaN(v));
  const total = allValues.reduce((a, b) => a + b, 0);
  const avg = allValues.length ? total / allValues.length : 0;
  const max = allValues.length ? Math.max(...allValues) : 0;
  const min = allValues.length ? Math.min(...allValues) : 0;

  return (
    <figure
      className="group relative my-4 overflow-hidden rounded-[20px] border border-line bg-surface-glass-card shadow-lift backdrop-blur-xl transition-all"
      role="region"
      aria-label={`${title || "Data visualization"} chart`}
    >
      {/* Header Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line bg-panel-soft/70 px-4 py-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="grid h-6 w-6 place-items-center rounded-lg bg-teal-core/12 text-[13px] text-teal-bright">
              📊
            </span>
            <figcaption className="truncate text-[13.5px] font-semibold text-frost">
              {title || "Interactive Visualization"}
            </figcaption>
          </div>
          {subtitle && (
            <p className="mt-0.5 truncate text-[11px] text-frost-dim">{subtitle}</p>
          )}
        </div>

        {/* View Mode Switcher Pills */}
        <div className="flex items-center gap-1 rounded-full border border-line bg-panel-soft p-0.5 text-[11px] font-medium">
          <button
            type="button"
            onClick={() => setActiveType("bar")}
            className={`spring-press rounded-full px-2.5 py-1 transition ${
              activeType === "bar"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            Bar
          </button>
          <button
            type="button"
            onClick={() => setActiveType("line")}
            className={`spring-press rounded-full px-2.5 py-1 transition ${
              activeType === "line"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            Line
          </button>
          <button
            type="button"
            onClick={() => setActiveType("area")}
            className={`spring-press rounded-full px-2.5 py-1 transition ${
              activeType === "area"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            Area
          </button>
          <button
            type="button"
            onClick={() => setActiveType("donut")}
            className={`spring-press rounded-full px-2.5 py-1 transition ${
              activeType === "donut"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            Donut
          </button>
          <button
            type="button"
            onClick={() => setActiveType("table")}
            className={`spring-press rounded-full px-2.5 py-1 transition ${
              activeType === "table"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            Table
          </button>
        </div>
      </div>

      {/* Stats Summary Pill Strip */}
      <div className="flex flex-wrap items-center gap-3 border-b border-line/60 bg-ink-900/30 px-4 py-2 text-[11px]">
        <div className="flex items-center gap-1.5 text-frost-dim">
          <span className="font-medium text-frost-faint">Total:</span>
          <span className="font-semibold text-frost tabular-nums">{formatNumber(total)}</span>
        </div>
        <span className="text-frost-faint/50">·</span>
        <div className="flex items-center gap-1.5 text-frost-dim">
          <span className="font-medium text-frost-faint">Avg:</span>
          <span className="font-semibold text-frost tabular-nums">{formatNumber(avg)}</span>
        </div>
        <span className="text-frost-faint/50">·</span>
        <div className="flex items-center gap-1.5 text-frost-dim">
          <span className="font-medium text-frost-faint">Peak:</span>
          <span className="font-semibold text-teal-bright tabular-nums">{formatNumber(max)}</span>
        </div>
        <span className="text-frost-faint/50">·</span>
        <div className="flex items-center gap-1.5 text-frost-dim">
          <span className="font-medium text-frost-faint">Low:</span>
          <span className="font-semibold text-frost tabular-nums">{formatNumber(min)}</span>
        </div>
      </div>

      {/* Legend with Interactive Toggle */}
      {coloredSeries.length > 1 && (
        <div className="flex flex-wrap items-center gap-2 border-b border-line/40 px-4 py-2">
          {coloredSeries.map((s) => {
            const isHidden = hiddenSeries[s.name];
            return (
              <button
                key={s.name}
                type="button"
                onClick={() => toggleSeries(s.name)}
                className={`spring-press flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition ${
                  isHidden
                    ? "border-line bg-panel-soft/40 text-frost-faint line-through opacity-60"
                    : "border-line bg-panel-soft text-frost"
                }`}
                title={`Toggle ${s.name} visibility`}
              >
                <span
                  className="h-2 w-2 rounded-full"
                  style={{ backgroundColor: isHidden ? "#86868b" : s.color }}
                />
                <span>{s.name}</span>
              </button>
            );
          })}
        </div>
      )}

      {/* Main Canvas Area */}
      <div className="relative min-h-[260px] p-4">
        {activeType === "table" ? (
          <div className="overflow-x-auto rounded-[12px] border border-line">
            <table className="w-full text-left text-[12px]">
              <thead className="border-b border-line bg-panel-soft text-frost font-semibold">
                <tr>
                  <th className="px-3.5 py-2.5">Category</th>
                  {coloredSeries.map((s) => (
                    <th key={s.name} className="px-3.5 py-2.5 text-right">
                      {s.name}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody className="divide-y divide-line/60 font-mono text-frost-dim">
                {labels.map((lbl, idx) => (
                  <tr key={lbl} className="hover:bg-panel-hover/50">
                    <td className="px-3.5 py-2 font-sans font-medium text-frost">{lbl}</td>
                    {coloredSeries.map((s) => (
                      <td key={s.name} className="px-3.5 py-2 text-right tabular-nums">
                        {formatNumber(s.values[idx] ?? 0)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : activeType === "donut" ? (
          <DonutChartRenderer
            labels={labels}
            series={visibleSeries}
            onHover={setHoveredPoint}
          />
        ) : (
          <CartesianChartRenderer
            type={activeType}
            labels={labels}
            series={visibleSeries}
            onHover={setHoveredPoint}
          />
        )}

        {/* Floating Tooltip */}
        {hoveredPoint && (
          <div
            className="pointer-events-none absolute z-20 -translate-x-1/2 -translate-y-full rounded-[10px] border border-line bg-ink-950/90 px-3 py-1.5 shadow-2xl backdrop-blur-md transition-all duration-75"
            style={{
              left: `${hoveredPoint.x}px`,
              top: `${hoveredPoint.y - 10}px`,
            }}
          >
            <div className="text-[10px] font-medium text-frost-faint">{hoveredPoint.label}</div>
            <div className="mt-0.5 flex items-center gap-1.5 text-[12px] font-semibold text-frost">
              <span
                className="h-2 w-2 rounded-full"
                style={{ backgroundColor: hoveredPoint.color }}
              />
              <span>{hoveredPoint.seriesName}:</span>
              <span className="font-mono text-teal-bright tabular-nums">
                {formatNumber(hoveredPoint.value)}
              </span>
            </div>
          </div>
        )}

        {/* Screen Reader Accessible Table Alternative (WCAG AA Compliance) */}
        <table className="sr-only">
          <caption>{title || "Chart data breakdown"}</caption>
          <thead>
            <tr>
              <th scope="col">Category</th>
              {visibleSeries.map((s) => (
                <th key={s.name} scope="col">
                  {s.name}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {labels.map((lbl, i) => (
              <tr key={lbl}>
                <th scope="row">{lbl}</th>
                {visibleSeries.map((s) => (
                  <td key={s.name}>{s.values[i] ?? 0}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
});

// ─────────────────────────────────────────────────────────────
// Cartesian Renderer (Bar, Line, Area)
// ─────────────────────────────────────────────────────────────

interface CartesianProps {
  type: "bar" | "line" | "area";
  labels: string[];
  series: ChartSeries[];
  onHover: (
    pt: {
      label: string;
      seriesName: string;
      value: number;
      color: string;
      x: number;
      y: number;
    } | null,
  ) => void;
}

function CartesianChartRenderer({ type, labels, series, onHover }: CartesianProps) {
  const width = 640;
  const height = 260;
  const padding = { top: 20, right: 24, bottom: 36, left: 48 };

  const plotWidth = width - padding.left - padding.right;
  const plotHeight = height - padding.top - padding.bottom;

  const allVals = series.flatMap((s) => s.values);
  const maxVal = allVals.length > 0 ? Math.max(...allVals, 1) : 10;
  const minVal = Math.min(0, ...allVals);
  const valRange = maxVal - minVal || 1;

  const getY = (val: number) => {
    const ratio = (val - minVal) / valRange;
    return padding.top + plotHeight - ratio * plotHeight;
  };

  const numTicks = 4;
  const yTicks = Array.from({ length: numTicks + 1 }, (_, i) => {
    const val = minVal + (valRange * i) / numTicks;
    return { val, y: getY(val) };
  });

  const numCategories = labels.length;
  const categoryWidth = plotWidth / Math.max(numCategories, 1);

  return (
    <div className="relative w-full overflow-hidden" onMouseLeave={() => onHover(null)}>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="w-full h-auto overflow-visible select-none"
        role="img"
        aria-label="Interactive chart graphic"
      >
        <defs>
          {series.map((s, idx) => (
            <linearGradient
              key={`grad-${idx}`}
              id={`area-grad-${idx}`}
              x1="0"
              y1="0"
              x2="0"
              y2="1"
            >
              <stop offset="0%" stopColor={s.color || PALETTE[0]} stopOpacity="0.45" />
              <stop offset="100%" stopColor={s.color || PALETTE[0]} stopOpacity="0.02" />
            </linearGradient>
          ))}
        </defs>

        {/* Y Axis Grid lines */}
        {yTicks.map(({ val, y }) => (
          <g key={val}>
            <line
              x1={padding.left}
              y1={y}
              x2={width - padding.right}
              y2={y}
              stroke="currentColor"
              strokeDasharray="3 3"
              className="text-frost-faint/20"
            />
            <text
              x={padding.left - 8}
              y={y + 3.5}
              textAnchor="end"
              className="fill-frost-faint font-mono text-[9.5px]"
            >
              {formatCompactNumber(val)}
            </text>
          </g>
        ))}

        {/* X Axis Labels */}
        {labels.map((lbl, idx) => {
          const x = padding.left + idx * categoryWidth + categoryWidth / 2;
          return (
            <text
              key={lbl}
              x={x}
              y={height - padding.bottom + 18}
              textAnchor="middle"
              className="fill-frost-dim font-sans text-[10.5px] font-medium"
            >
              {lbl}
            </text>
          );
        })}

        {/* Render Bars */}
        {type === "bar" &&
          labels.map((lbl, catIdx) => {
            const numSeries = series.length;
            const barGroupWidth = categoryWidth * 0.72;
            const barWidth = Math.max(6, barGroupWidth / numSeries - 3);
            const groupStartX =
              padding.left +
              catIdx * categoryWidth +
              (categoryWidth - barGroupWidth) / 2;

            return (
              <g key={`bar-group-${catIdx}`}>
                {series.map((s, sIdx) => {
                  const val = s.values[catIdx] ?? 0;
                  const barX = groupStartX + sIdx * (barWidth + 3);
                  const barY = getY(Math.max(0, val));
                  const zeroY = getY(0);
                  const barHeight = Math.abs(zeroY - barY);

                  return (
                    <rect
                      key={`${s.name}-${catIdx}`}
                      x={barX}
                      y={val >= 0 ? barY : zeroY}
                      width={barWidth}
                      height={Math.max(2, barHeight)}
                      rx={3}
                      fill={s.color}
                      className="cursor-pointer transition-all duration-150 hover:opacity-85 hover:brightness-110"
                      onMouseEnter={(e) => {
                        const rect = e.currentTarget.getBoundingClientRect();
                        const parent = e.currentTarget.closest("svg")?.parentElement?.getBoundingClientRect();
                        if (parent) {
                          onHover({
                            label: lbl,
                            seriesName: s.name,
                            value: val,
                            color: s.color || PALETTE[0],
                            x: rect.left - parent.left + rect.width / 2,
                            y: rect.top - parent.top,
                          });
                        }
                      }}
                    />
                  );
                })}
              </g>
            );
          })}

        {/* Render Area & Line Charts */}
        {(type === "line" || type === "area") &&
          series.map((s, sIdx) => {
            const points = labels.map((_, i) => {
              const x = padding.left + i * categoryWidth + categoryWidth / 2;
              const y = getY(s.values[i] ?? 0);
              return { x, y };
            });

            if (points.length === 0) return null;

            const pathD = buildSmoothPath(points);
            const zeroY = getY(0);
            const areaD = `${pathD} L ${points[points.length - 1].x} ${zeroY} L ${points[0].x} ${zeroY} Z`;

            return (
              <g key={`series-${s.name}`}>
                {type === "area" && (
                  <path d={areaD} fill={`url(#area-grad-${sIdx})`} className="transition-all" />
                )}
                <path
                  d={pathD}
                  fill="none"
                  stroke={s.color}
                  strokeWidth={2.4}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  className="transition-all"
                />
                {points.map((pt, pIdx) => (
                  <circle
                    key={pIdx}
                    cx={pt.x}
                    cy={pt.y}
                    r={3.5}
                    fill={s.color}
                    stroke="#ffffff"
                    strokeWidth={1.5}
                    className="cursor-pointer transition-transform hover:scale-150"
                    onMouseEnter={(e) => {
                      const rect = e.currentTarget.getBoundingClientRect();
                      const parent = e.currentTarget.closest("svg")?.parentElement?.getBoundingClientRect();
                      if (parent) {
                        onHover({
                          label: labels[pIdx],
                          seriesName: s.name,
                          value: s.values[pIdx] ?? 0,
                          color: s.color || PALETTE[0],
                          x: rect.left - parent.left + rect.width / 2,
                          y: rect.top - parent.top,
                        });
                      }
                    }}
                  />
                ))}
              </g>
            );
          })}
      </svg>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────
// Donut / Pie Chart Renderer
// ─────────────────────────────────────────────────────────────

interface DonutProps {
  labels: string[];
  series: ChartSeries[];
  onHover: (
    pt: {
      label: string;
      seriesName: string;
      value: number;
      color: string;
      x: number;
      y: number;
    } | null,
  ) => void;
}

function DonutChartRenderer({ labels, series, onHover }: DonutProps) {
  const slices = labels.map((lbl, idx) => {
    const val = series.reduce((sum, s) => sum + (s.values[idx] || 0), 0);
    const color = PALETTE[idx % PALETTE.length];
    return { label: lbl, value: Math.max(0, val), color };
  });

  const total = slices.reduce((sum, s) => sum + s.value, 0) || 1;
  const arcSlices = useMemo(() => {
    const list: Array<{ label: string; value: number; color: string; startAngle: number; endAngle: number }> = [];
    let angle = 0;
    for (let i = 0; i < slices.length; i += 1) {
      const s = slices[i];
      const sliceAngle = (s.value / total) * 360;
      list.push({
        ...s,
        startAngle: angle,
        endAngle: angle + sliceAngle,
      });
      angle += sliceAngle;
    }
    return list;
  }, [slices, total]);

  const size = 260;
  const center = size / 2;
  const radius = 95;
  const innerRadius = 58;

  return (
    <div className="flex flex-col items-center justify-center gap-6 sm:flex-row p-2" onMouseLeave={() => onHover(null)}>
      <div className="relative">
        <svg
          width={size}
          height={size}
          viewBox={`0 0 ${size} ${size}`}
          className="select-none overflow-visible"
        >
          {arcSlices.map((slice) => {
            const d = describeArc(center, center, radius, innerRadius, slice.startAngle, slice.endAngle);

            return (
              <path
                key={slice.label}
                d={d}
                fill={slice.color}
                className="cursor-pointer transition-all duration-150 hover:opacity-80 hover:brightness-110"
                onMouseEnter={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  const parent = e.currentTarget.closest("svg")?.parentElement?.getBoundingClientRect();
                  if (parent) {
                    onHover({
                      label: slice.label,
                      seriesName: "Share",
                      value: slice.value,
                      color: slice.color,
                      x: rect.left - parent.left + rect.width / 2,
                      y: rect.top - parent.top,
                    });
                  }
                }}
              />
            );
          })}
        </svg>
        {/* Center Readout */}
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
          <span className="text-[10px] uppercase tracking-wider text-frost-faint">Total</span>
          <span className="font-mono text-[16px] font-bold text-frost tabular-nums">
            {formatCompactNumber(total)}
          </span>
        </div>
      </div>

      {/* Slices legend */}
      <div className="flex flex-col gap-2 max-w-xs">
        {slices.map((s) => {
          const pct = Math.round((s.value / total) * 100);
          return (
            <div key={s.label} className="flex items-center justify-between gap-4 text-[12px]">
              <div className="flex items-center gap-2 min-w-0">
                <span className="h-2.5 w-2.5 shrink-0 rounded-full" style={{ backgroundColor: s.color }} />
                <span className="truncate font-medium text-frost">{s.label}</span>
              </div>
              <div className="flex items-center gap-2 font-mono tabular-nums">
                <span className="text-frost-dim">{formatNumber(s.value)}</span>
                <span className="rounded bg-panel-soft px-1 text-[10px] text-teal-bright font-semibold">
                  {pct}%
                </span>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────
// Geometry & Math Utilities
// ─────────────────────────────────────────────────────────────

function buildSmoothPath(points: { x: number; y: number }[]): string {
  if (points.length === 0) return "";
  if (points.length === 1) return `M ${points[0].x} ${points[0].y}`;

  let d = `M ${points[0].x} ${points[0].y}`;
  for (let i = 0; i < points.length - 1; i += 1) {
    const p0 = points[i === 0 ? 0 : i - 1];
    const p1 = points[i];
    const p2 = points[i + 1];
    const p3 = points[i + 2] || p2;

    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = p1.y + (p2.y - p0.y) / 6;
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = p2.y - (p3.y - p1.y) / 6;

    d += ` C ${cp1x} ${cp1y}, ${cp2x} ${cp2y}, ${p2.x} ${p2.y}`;
  }
  return d;
}

function polarToCartesian(centerX: number, centerY: number, radius: number, angleInDegrees: number) {
  const angleInRadians = ((angleInDegrees - 90) * Math.PI) / 180.0;
  return {
    x: centerX + radius * Math.cos(angleInRadians),
    y: centerY + radius * Math.sin(angleInRadians),
  };
}

function describeArc(
  x: number,
  y: number,
  radius: number,
  innerRadius: number,
  startAngle: number,
  endAngle: number,
) {
  // Guard against complete circle 360 overflow
  const delta = endAngle - startAngle;
  const safeEndAngle = delta >= 359.99 ? startAngle + 359.99 : endAngle;

  const start = polarToCartesian(x, y, radius, safeEndAngle);
  const end = polarToCartesian(x, y, radius, startAngle);
  const innerStart = polarToCartesian(x, y, innerRadius, startAngle);
  const innerEnd = polarToCartesian(x, y, innerRadius, safeEndAngle);

  const largeArcFlag = delta <= 180 ? "0" : "1";

  return [
    "M",
    start.x,
    start.y,
    "A",
    radius,
    radius,
    0,
    largeArcFlag,
    0,
    end.x,
    end.y,
    "L",
    innerStart.x,
    innerStart.y,
    "A",
    innerRadius,
    innerRadius,
    0,
    largeArcFlag,
    1,
    innerEnd.x,
    innerEnd.y,
    "Z",
  ].join(" ");
}

function formatNumber(num: number): string {
  if (Math.abs(num) >= 1_000_000) {
    return (num / 1_000_000).toLocaleString(undefined, { maximumFractionDigits: 1 }) + "M";
  }
  if (Math.abs(num) >= 1_000) {
    return (num / 1_000).toLocaleString(undefined, { maximumFractionDigits: 1 }) + "k";
  }
  return num.toLocaleString(undefined, { maximumFractionDigits: 2 });
}

function formatCompactNumber(num: number): string {
  if (Math.abs(num) >= 1_000_000_000) return (num / 1_000_000_000).toFixed(1) + "B";
  if (Math.abs(num) >= 1_000_000) return (num / 1_000_000).toFixed(1) + "M";
  if (Math.abs(num) >= 1_000) return (num / 1_000).toFixed(1) + "k";
  return num.toFixed(0);
}

// ─────────────────────────────────────────────────────────────
// Parsing Helper for Chart Code Blocks
// ─────────────────────────────────────────────────────────────

export function parseChartData(raw: string): ChartData | null {
  const clean = raw.trim();
  try {
    const parsed = JSON.parse(clean);
    if (parsed && typeof parsed === "object") {
      // Format A: { labels: [...], series: [...] }
      if (Array.isArray(parsed.labels) && Array.isArray(parsed.series)) {
        return {
          type: parsed.type || "bar",
          title: parsed.title,
          subtitle: parsed.subtitle,
          xAxis: parsed.xAxis,
          yAxis: parsed.yAxis,
          labels: parsed.labels.map(String),
          series: parsed.series.map((s: { name?: string; values?: number[]; data?: number[] }) => ({
            name: s.name || "Series",
            values: (s.values || s.data || []).map(Number),
          })),
        };
      }

      // Format B: { data: [ { label: "Q1", sales: 100, cost: 80 }, ... ] }
      if (Array.isArray(parsed.data) && parsed.data.length > 0) {
        const rows = parsed.data;
        const keys = Object.keys(rows[0]);
        const labelKey =
          keys.find((k) => ["label", "name", "category", "quarter", "month", "year", "x"].includes(k.toLowerCase())) ||
          keys[0];

        const seriesKeys = keys.filter((k) => k !== labelKey);
        const labels = rows.map((r: Record<string, unknown>) => String(r[labelKey] ?? ""));

        const series = seriesKeys.map((k) => ({
          name: k,
          values: rows.map((r: Record<string, unknown>) => {
            const val = Number(r[k]);
            return isNaN(val) ? 0 : val;
          }),
        }));

        return {
          type: parsed.type || "bar",
          title: parsed.title,
          subtitle: parsed.subtitle,
          xAxis: parsed.xAxis || labelKey,
          yAxis: parsed.yAxis,
          labels,
          series,
        };
      }
    }
  } catch {
    // If not strict JSON, attempt simple key-value extraction
  }

  return null;
}
