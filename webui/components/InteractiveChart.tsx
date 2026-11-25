"use client";

import { memo, useEffect, useMemo, useRef, useState } from "react";
import { BarChart3, Download, FileSpreadsheet, Image as ImageIcon } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { reportRenderOutcome } from "@/lib/telemetry";
import {
  downsampleChartData,
  formatCompact,
  formatFull,
  getAvailableChartTypes,
  parseChartData,
  type ChartData,
  type ChartSeries,
  type ChartViewType,
} from "@/lib/chart";

export type { ChartSeries, ChartData, ChartViewType };
export { parseChartData };

interface InteractiveChartProps {
  code?: string;
  language?: string;
  initialData?: ChartData;
  embedded?: boolean;
}

const PALETTE = [
  "#5EC6EC", // Cool Tide (Primary)
  "#EBBC63", // Warm Brass (Threshold / Secondary)
  "#70C392", // Mint / Ok
  "#E5807A", // Coral / Err
  "#8E959E", // Neutral graphite 1
  "#626973", // Neutral graphite 2
  "#474D56", // Neutral graphite 3
  "#A3AAB4", // Neutral graphite 4
];

function deriveDefaultView(language?: string, dataType?: ChartData["type"]): ChartViewType {
  if (language?.includes("hbar")) return "hbar";
  if (language?.includes("stacked")) return "stacked";
  if (language?.includes("scatter")) return "scatter";
  if (language?.includes("combo")) return "combo";
  if (language?.includes("line")) return "line";
  if (language?.includes("area")) return "area";
  if (language?.includes("donut") || language?.includes("pie")) return "donut";
  if (language?.includes("bar")) return "bar";
  if (dataType === "pie" || dataType === "donut") return "donut";
  if (
    dataType === "hbar" ||
    dataType === "stacked" ||
    dataType === "line" ||
    dataType === "area" ||
    dataType === "scatter" ||
    dataType === "combo"
  ) {
    return dataType;
  }
  return "bar";
}

export const InteractiveChart = memo(function InteractiveChart({
  code,
  language,
  initialData,
  embedded = false,
}: InteractiveChartProps) {
  const rawChartData = useMemo<ChartData | null>(() => {
    if (initialData) return initialData;
    if (!code) return null;
    return parseChartData(code);
  }, [code, initialData]);

  const { data: chartData, originalCount } = useMemo(() => {
    if (!rawChartData) return { data: null, originalCount: null };
    return downsampleChartData(rawChartData);
  }, [rawChartData]);

  const [userView, setUserView] = useState<ChartViewType | null>(null);
  const [hiddenSeries, setHiddenSeries] = useState<Record<string, boolean>>({});
  const [activeCatIdx, setActiveCatIdx] = useState<number | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);

  useEffect(() => {
    if (embedded || !code) return;
    const valid = Boolean(chartData && chartData.labels.length > 0 && chartData.series.length > 0);
    reportRenderOutcome("chart", valid ? "ok" : "shape");
  }, [embedded, code, chartData]);

  if (!chartData || chartData.labels.length === 0 || chartData.series.length === 0) {
    if (embedded) {
      return (
        <div className="my-3 rounded-[16px] border border-line bg-surface-glass-card p-4 text-[12px] text-frost-dim">
          <p className="font-semibold text-ember">Chart data unavailable</p>
          <p className="mt-1 font-mono text-[11px] text-frost-faint">
            Could not parse valid numerical series from chart specification.
          </p>
        </div>
      );
    }
    return (
      <BlockShell
        kind={language || "chart"}
        title="Chart unavailable"
        icon={<BarChart3 className="h-3.5 w-3.5 text-live" />}
        state="error"
        error="Could not parse valid numerical series from chart specification."
        source={code}
      />
    );
  }

  const { title, subtitle, xAxis, yAxis, labels, series } = chartData;
  const coloredSeries = series.map((s, idx) => ({
    ...s,
    color: s.color || PALETTE[idx % PALETTE.length],
  }));
  const visibleSeries = coloredSeries.filter((s) => !hiddenSeries[s.name]);
  const availableTypes = getAvailableChartTypes(labels, visibleSeries);

  const preferredType = userView ?? deriveDefaultView(language, chartData.type);
  const activeType: ChartViewType = availableTypes.includes(preferredType)
    ? preferredType
    : availableTypes[0];

  const toggleSeries = (name: string) => {
    setHiddenSeries((prev) => ({ ...prev, [name]: !prev[name] }));
  };

  const allValues = visibleSeries.flatMap((s) => s.values).filter((v) => Number.isFinite(v));
  const total = allValues.reduce((a, b) => a + b, 0);
  const avg = allValues.length ? total / allValues.length : 0;
  const max = allValues.length ? Math.max(...allValues) : 0;
  const min = allValues.length ? Math.min(...allValues) : 0;

  const effectiveSubtitle = [
    subtitle,
    originalCount !== null
      ? `Downsampled from ${originalCount.toLocaleString()} points to ${labels.length}`
      : null,
  ]
    .filter(Boolean)
    .join(" · ");

  const downloadSvg = () => {
    const svgEl = svgRef.current;
    if (!svgEl) return;
    const serialized = new XMLSerializer().serializeToString(svgEl);
    const blob = new Blob([serialized], { type: "image/svg+xml;charset=utf-8" });
    triggerDownload(blob, `${slugify(title || "chart")}.svg`);
  };

  const downloadPng = () => {
    const svgEl = svgRef.current;
    if (!svgEl) return;
    const rect = svgEl.getBoundingClientRect();
    const w = Math.max(320, Math.round(rect.width || 640));
    const h = Math.max(200, Math.round(rect.height || 260));
    const serialized = new XMLSerializer().serializeToString(svgEl);
    const svgBlob = new Blob([serialized], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(svgBlob);
    const img = new window.Image();
    img.onload = () => {
      const canvas = document.createElement("canvas");
      canvas.width = w * 2;
      canvas.height = h * 2;
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.scale(2, 2);
        ctx.drawImage(img, 0, 0, w, h);
        canvas.toBlob((pngBlob) => {
          if (pngBlob) triggerDownload(pngBlob, `${slugify(title || "chart")}.png`);
        }, "image/png");
      }
      URL.revokeObjectURL(url);
    };
    img.onerror = () => URL.revokeObjectURL(url);
    img.src = url;
  };

  const downloadCsv = () => {
    const sourceData = rawChartData ?? chartData;
    const header = [xAxis || "Category", ...sourceData.series.map((s) => s.name)];
    const rows = sourceData.labels.map((lbl, idx) => [
      lbl,
      ...sourceData.series.map((s) => String(s.values[idx] ?? 0)),
    ]);
    const csv = [header, ...rows]
      .map((r) => r.map((c) => (c.includes(",") || c.includes('"') ? `"${c.replace(/"/g, '""')}"` : c)).join(","))
      .join("\n");
    triggerDownload(new Blob([csv], { type: "text/csv;charset=utf-8" }), `${slugify(title || "chart")}.csv`);
  };

  const viewSwitcher = (
    <div className="flex items-center rounded-lg border border-line bg-surface-3 p-0.5 text-xs font-medium">
      {availableTypes.map((t) => (
        <button
          key={t}
          type="button"
          onClick={() => setUserView(t)}
          className={`rounded-md px-2 py-1 text-xs capitalize transition ${
            activeType === t
              ? "bg-surface-1 text-fg shadow-sm font-medium"
              : "text-fg-muted hover:text-fg"
          }`}
        >
          {t}
        </button>
      ))}
    </div>
  );

  const activeLabel = activeCatIdx !== null ? labels[activeCatIdx] : null;
  const activeReadout =
    activeCatIdx !== null && activeLabel !== null
      ? `${activeLabel}: ${visibleSeries
          .map((s) => `${s.name} ${formatFull(s.values[activeCatIdx] ?? 0)}${yAxis ? ` (${yAxis})` : ""}`)
          .join(", ")}`
      : "";

  const chartBody = (
    <>
      {/* Stats Summary Pill Strip */}
      <div className="flex flex-wrap items-center gap-3 border-b border-line/60 bg-surface-2/40 px-4 py-1.5 text-[11px]">
        <div className="flex items-center gap-1.5 text-fg-muted">
          <span className="font-medium text-fg-subtle">Total:</span>
          <span className="font-semibold text-fg font-mono tabular-nums">{formatCompact(total)}</span>
        </div>
        <span className="text-line-strong">·</span>
        <div className="flex items-center gap-1.5 text-fg-muted">
          <span className="font-medium text-fg-subtle">Avg:</span>
          <span className="font-semibold text-fg font-mono tabular-nums">{formatCompact(avg)}</span>
        </div>
        <span className="text-line-strong">·</span>
        <div className="flex items-center gap-1.5 text-fg-muted">
          <span className="font-medium text-fg-subtle">Peak:</span>
          <span className="font-semibold text-live font-mono tabular-nums">{formatCompact(max)}</span>
        </div>
        <span className="text-line-strong">·</span>
        <div className="flex items-center gap-1.5 text-fg-muted">
          <span className="font-medium text-fg-subtle">Low:</span>
          <span className="font-semibold text-fg font-mono tabular-nums">{formatCompact(min)}</span>
        </div>
        {yAxis && (
          <>
            <span className="text-line-strong">·</span>
            <span className="font-mono text-[10.5px] text-fg-subtle">{yAxis}</span>
          </>
        )}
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
                  <th className="px-3.5 py-2.5">{xAxis || "Category"}</th>
                  {coloredSeries.map((s) => (
                    <th key={s.name} className="px-3.5 py-2.5 text-right">
                      {s.name}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody className="divide-y divide-line/60 font-mono text-frost-dim">
                {labels.map((lbl, idx) => (
                  <tr key={`${lbl}-${idx}`} className="hover:bg-panel-hover/50">
                    <td className="px-3.5 py-2 font-sans font-medium text-frost">{lbl}</td>
                    {coloredSeries.map((s) => (
                      <td key={s.name} className="px-3.5 py-2 text-right tabular-nums">
                        {formatFull(s.values[idx] ?? 0)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : activeType === "donut" ? (
          <DonutChartRenderer
            svgRef={svgRef}
            labels={labels}
            series={visibleSeries}
            activeCatIdx={activeCatIdx}
            onSelectCategory={setActiveCatIdx}
            yAxis={yAxis}
          />
        ) : (
          <CartesianChartRenderer
            svgRef={svgRef}
            type={activeType}
            labels={labels}
            series={visibleSeries}
            xAxis={xAxis}
            yAxis={yAxis}
            activeCatIdx={activeCatIdx}
            onSelectCategory={setActiveCatIdx}
          />
        )}

        {/* Live accessible readout for keyboard & screen-reader users */}
        <div className="sr-only" aria-live="polite">
          {activeReadout}
        </div>

        {/* Screen Reader Accessible Table Alternative (WCAG AA Compliance) */}
        <table className="sr-only">
          <caption>{title || "Chart data breakdown"}</caption>
          <thead>
            <tr>
              <th scope="col">{xAxis || "Category"}</th>
              {visibleSeries.map((s) => (
                <th key={s.name} scope="col">
                  {s.name}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {labels.map((lbl, i) => (
              <tr key={`${lbl}-${i}`}>
                <th scope="row">{lbl}</th>
                {visibleSeries.map((s) => (
                  <td key={s.name}>{s.values[i] ?? 0}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );

  if (embedded) {
    return (
      <div className="overflow-hidden rounded-xl border border-line bg-surface-1">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line bg-surface-2 px-3.5 py-2">
          <span className="text-xs font-semibold text-fg">{title || "Visualization"}</span>
          {viewSwitcher}
        </div>
        {chartBody}
      </div>
    );
  }

  return (
    <BlockShell
      kind={language || "chart"}
      title={title || "Interactive visualization"}
      subtitle={effectiveSubtitle || undefined}
      icon={<BarChart3 className="h-3.5 w-3.5 text-live" />}
      state="ready"
      source={code}
      headerExtra={viewSwitcher}
      actions={[
        ...(activeType !== "table"
          ? [
              {
                id: "download-svg",
                label: "Download SVG",
                icon: <Download className="h-3.5 w-3.5" />,
                run: downloadSvg,
              },
              {
                id: "download-png",
                label: "Download PNG (2x)",
                icon: <ImageIcon className="h-3.5 w-3.5" />,
                run: downloadPng,
              },
            ]
          : []),
        {
          id: "download-csv",
          label: "Download CSV",
          icon: <FileSpreadsheet className="h-3.5 w-3.5" />,
          run: downloadCsv,
        },
      ]}
    >
      {chartBody}
    </BlockShell>
  );
});

// ─────────────────────────────────────────────────────────────
// Cartesian Renderer (Bar, Line, Area) with ResizeObserver, Axes, Keyboard & Shared Tooltip
// ─────────────────────────────────────────────────────────────

interface CartesianProps {
  svgRef: React.MutableRefObject<SVGSVGElement | null>;
  type: "bar" | "hbar" | "stacked" | "line" | "area" | "scatter" | "combo";
  labels: string[];
  series: ChartSeries[];
  xAxis?: string;
  yAxis?: string;
  activeCatIdx: number | null;
  onSelectCategory: (idx: number | null) => void;
}

function CartesianChartRenderer({
  svgRef,
  type,
  labels,
  series,
  xAxis,
  yAxis,
  activeCatIdx,
  onSelectCategory,
}: CartesianProps) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const [measuredWidth, setMeasuredWidth] = useState(640);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver((entries) => {
      const w = entries[0]?.contentRect?.width;
      if (w && w > 120) setMeasuredWidth(Math.round(w));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const isHorizontal = type === "hbar";
  const width = Math.max(280, measuredWidth);
  const height = isHorizontal
    ? Math.max(220, Math.min(440, labels.length * 36 + 64))
    : width < 420
      ? 240
      : 270;
  const padding = isHorizontal
    ? { top: 18, right: 24, bottom: xAxis ? 42 : 30, left: 112 }
    : {
        top: 20,
        right: 20,
        bottom: xAxis ? 52 : 38,
        left: yAxis ? 58 : 48,
      };

  const plotWidth = Math.max(80, width - padding.left - padding.right);
  const plotHeight = Math.max(80, height - padding.top - padding.bottom);

  const allVals =
    type === "stacked"
      ? labels.map((_, i) =>
          series.reduce((sum, s) => sum + Math.max(0, s.values[i] ?? 0), 0),
        )
      : series.flatMap((s) => s.values);
  const maxVal = allVals.length > 0 ? Math.max(...allVals, 1) : 10;
  const minVal = type === "stacked" ? 0 : Math.min(0, ...allVals);
  const valRange = maxVal - minVal || 1;

  const getY = (val: number) => {
    const ratio = (val - minVal) / valRange;
    return padding.top + plotHeight - ratio * plotHeight;
  };
  const getXFromVal = (val: number) => {
    const ratio = (val - minVal) / valRange;
    return padding.left + ratio * plotWidth;
  };

  const numTicks = height < 250 ? 3 : 4;
  const yTicks = Array.from({ length: numTicks + 1 }, (_, i) => {
    const val = minVal + (valRange * i) / numTicks;
    return { val, y: getY(val), x: getXFromVal(val) };
  });

  const numCategories = labels.length;
  const categoryWidth = plotWidth / Math.max(numCategories, 1);
  const rowHeight = plotHeight / Math.max(numCategories, 1);
  const labelStep = Math.max(1, Math.ceil((numCategories * 54) / plotWidth));
  const rotateLabels = categoryWidth < 52 && labelStep === 1;

  const handleKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (e.key === "ArrowRight" || e.key === "ArrowDown") {
      e.preventDefault();
      const next = (idx + 1) % numCategories;
      onSelectCategory(next);
      const target = wrapRef.current?.querySelector<HTMLElement>(`[data-cat-idx="${next}"]`);
      target?.focus();
    } else if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
      e.preventDefault();
      const prev = (idx - 1 + numCategories) % numCategories;
      onSelectCategory(prev);
      const target = wrapRef.current?.querySelector<HTMLElement>(`[data-cat-idx="${prev}"]`);
      target?.focus();
    } else if (e.key === "Escape") {
      onSelectCategory(null);
    }
  };

  const activeX =
    !isHorizontal && activeCatIdx !== null
      ? padding.left + activeCatIdx * categoryWidth + categoryWidth / 2
      : isHorizontal && activeCatIdx !== null
        ? padding.left + plotWidth / 2
        : null;

  return (
    <div
      ref={wrapRef}
      className="relative w-full"
      onPointerLeave={() => onSelectCategory(null)}
    >
      <svg
        ref={svgRef}
        viewBox={`0 0 ${width} ${height}`}
        width={width}
        height={height}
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

        {isHorizontal ? (
          <>
            {/* X Value Grid lines for horizontal bars */}
            {yTicks.map(({ val, x }, i) => (
              <g key={`hx-${val}-${i}`}>
                <line
                  x1={x}
                  y1={padding.top}
                  x2={x}
                  y2={padding.top + plotHeight}
                  stroke="currentColor"
                  strokeDasharray="3 3"
                  className="text-frost-faint/20"
                />
                <text
                  x={x}
                  y={height - padding.bottom + 14}
                  textAnchor="middle"
                  className="fill-frost-faint font-mono text-[10px]"
                >
                  {formatCompact(val)}
                </text>
              </g>
            ))}

            {/* Y Category Labels */}
            {labels.map((lbl, idx) => {
              const y = padding.top + idx * rowHeight + rowHeight / 2;
              const shortLbl = lbl.length > 15 ? `${lbl.slice(0, 13)}…` : lbl;
              return (
                <text
                  key={`hlbl-${lbl}-${idx}`}
                  x={padding.left - 8}
                  y={y + 3.5}
                  textAnchor="end"
                  className="fill-frost-dim font-sans text-[10.5px] font-medium"
                >
                  {shortLbl}
                </text>
              );
            })}

            {/* Horizontal Bars */}
            {labels.map((_lbl, catIdx) => {
              const numSeries = Math.max(1, series.length);
              const groupH = rowHeight * 0.72;
              const barH = Math.max(4, groupH / numSeries - 2);
              const groupY = padding.top + catIdx * rowHeight + (rowHeight - groupH) / 2;
              const zeroX = getXFromVal(0);

              return (
                <g key={`hbar-${catIdx}`}>
                  {series.map((s, sIdx) => {
                    const val = s.values[catIdx] ?? 0;
                    const valX = getXFromVal(val);
                    const barW = Math.max(2, Math.abs(valX - zeroX));
                    const barX = val >= 0 ? zeroX : valX;
                    const barY = groupY + sIdx * (barH + 2);
                    return (
                      <rect
                        key={`${s.name}-${catIdx}`}
                        x={barX}
                        y={barY}
                        width={barW}
                        height={barH}
                        rx={3}
                        fill={s.color}
                        opacity={activeCatIdx === null || activeCatIdx === catIdx ? 1 : 0.45}
                        className="transition-opacity duration-150"
                      />
                    );
                  })}
                </g>
              );
            })}

            {/* Hit rows */}
            {labels.map((lbl, idx) => (
              <rect
                key={`hhit-${idx}`}
                data-cat-idx={idx}
                tabIndex={idx === 0 || activeCatIdx === idx ? 0 : -1}
                role="button"
                aria-label={`${lbl}: ${series.map((s) => `${s.name} ${formatFull(s.values[idx] ?? 0)}`).join(", ")}`}
                x={padding.left}
                y={padding.top + idx * rowHeight}
                width={plotWidth}
                height={Math.max(1, rowHeight)}
                fill="transparent"
                className="cursor-pointer outline-none focus:stroke-live focus:stroke-1"
                onPointerEnter={() => onSelectCategory(idx)}
                onPointerDown={() => onSelectCategory(idx)}
                onFocus={() => onSelectCategory(idx)}
                onKeyDown={(e) => handleKeyDown(e, idx)}
              />
            ))}
          </>
        ) : (
          <>
            {/* Y Axis Grid lines */}
            {yTicks.map(({ val, y }, i) => (
              <g key={`${val}-${i}`}>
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
                  className="fill-frost-faint font-mono text-[10px]"
                >
                  {formatCompact(val)}
                </text>
              </g>
            ))}

            {/* Y Axis Title */}
            {yAxis && (
              <text
                x={12}
                y={padding.top + plotHeight / 2}
                textAnchor="middle"
                transform={`rotate(-90, 12, ${padding.top + plotHeight / 2})`}
                className="fill-fg-subtle font-sans text-[10.5px] font-medium"
              >
                {yAxis}
              </text>
            )}

            {/* X Axis Labels */}
            {labels.map((lbl, idx) => {
              if (idx % labelStep !== 0 && idx !== numCategories - 1) return null;
              const x = padding.left + idx * categoryWidth + categoryWidth / 2;
              const y = height - padding.bottom + 16;
              const shortLbl = lbl.length > 14 ? `${lbl.slice(0, 12)}…` : lbl;
              return (
                <text
                  key={`${lbl}-${idx}`}
                  x={x}
                  y={y}
                  textAnchor={rotateLabels ? "end" : "middle"}
                  transform={rotateLabels ? `rotate(-28, ${x}, ${y})` : undefined}
                  className="fill-frost-dim font-sans text-[10.5px] font-medium"
                >
                  {shortLbl}
                </text>
              );
            })}

            {/* X Axis Title */}
            {xAxis && (
              <text
                x={padding.left + plotWidth / 2}
                y={height - 4}
                textAnchor="middle"
                className="fill-fg-subtle font-sans text-[10.5px] font-medium"
              >
                {xAxis}
              </text>
            )}

            {/* Active Category Crosshair */}
            {activeX !== null && (
              <line
                x1={activeX}
                y1={padding.top}
                x2={activeX}
                y2={padding.top + plotHeight}
                stroke="currentColor"
                strokeDasharray="2 2"
                className="text-live/60"
              />
            )}

            {/* Render Bars (standard or stacked or combo bar-series) */}
            {(type === "bar" || type === "stacked" || type === "combo") &&
              labels.map((_lbl, catIdx) => {
                if (type === "stacked") {
                  const barWidth = Math.max(8, categoryWidth * 0.56);
                  const barX = padding.left + catIdx * categoryWidth + (categoryWidth - barWidth) / 2;
                  let running = 0;
                  return (
                    <g key={`stacked-${catIdx}`}>
                      {series.map((s) => {
                        const val = Math.max(0, s.values[catIdx] ?? 0);
                        const yBottom = getY(running);
                        running += val;
                        const yTop = getY(running);
                        const barH = Math.max(1, yBottom - yTop);
                        return (
                          <rect
                            key={`${s.name}-${catIdx}`}
                            x={barX}
                            y={yTop}
                            width={barWidth}
                            height={barH}
                            rx={2}
                            fill={s.color}
                            opacity={activeCatIdx === null || activeCatIdx === catIdx ? 1 : 0.45}
                            className="transition-opacity duration-150"
                          />
                        );
                      })}
                    </g>
                  );
                }

                const barSeries = type === "combo" ? series.slice(0, 1) : series;
                const numSeries = Math.max(1, barSeries.length);
                const barGroupWidth = categoryWidth * 0.72;
                const barWidth = Math.max(4, barGroupWidth / numSeries - 3);
                const groupStartX =
                  padding.left +
                  catIdx * categoryWidth +
                  (categoryWidth - barGroupWidth) / 2;

                return (
                  <g key={`bar-group-${catIdx}`}>
                    {barSeries.map((s, sIdx) => {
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
                          opacity={activeCatIdx === null || activeCatIdx === catIdx ? 1 : 0.45}
                          className="transition-opacity duration-150"
                        />
                      );
                    })}
                  </g>
                );
              })}

            {/* Render Area, Line, Scatter, or Combo Overlay Lines */}
            {(type === "line" || type === "area" || type === "scatter" || type === "combo") &&
              (type === "combo" ? series.slice(1) : series).map((s, sIdx) => {
                const points = labels.map((_, i) => {
                  const x = padding.left + i * categoryWidth + categoryWidth / 2;
                  const y = getY(s.values[i] ?? 0);
                  return { x, y };
                });

                if (points.length === 0) return null;

                const pathD = buildSmoothPath(points);
                const zeroY = getY(0);
                const areaD = `${pathD} L ${points[points.length - 1].x} ${zeroY} L ${points[0].x} ${zeroY} Z`;
                const showMarkers = type === "scatter" || points.length <= 45;

                return (
                  <g key={`series-${s.name}`}>
                    {type === "area" && (
                      <path d={areaD} fill={`url(#area-grad-${sIdx})`} className="transition-all" />
                    )}
                    {type !== "scatter" && (
                      <path
                        d={pathD}
                        fill="none"
                        stroke={s.color}
                        strokeWidth={2.4}
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    )}
                    {showMarkers &&
                      points.map((pt, pIdx) => (
                        <circle
                          key={pIdx}
                          cx={pt.x}
                          cy={pt.y}
                          r={
                            type === "scatter"
                              ? activeCatIdx === pIdx
                                ? 6.5
                                : 4.5
                              : activeCatIdx === pIdx
                                ? 5
                                : 3.2
                          }
                          fill={s.color}
                          stroke="#ffffff"
                          strokeWidth={1.5}
                          opacity={activeCatIdx === null || activeCatIdx === pIdx ? 1 : 0.6}
                          className="transition-all"
                        />
                      ))}
                  </g>
                );
              })}

            {/* Invisible per-category hit columns for pointer + keyboard accessibility */}
            {labels.map((lbl, idx) => (
              <rect
                key={`hit-${idx}`}
                data-cat-idx={idx}
                tabIndex={idx === 0 || activeCatIdx === idx ? 0 : -1}
                role="button"
                aria-label={`${lbl}: ${series.map((s) => `${s.name} ${formatFull(s.values[idx] ?? 0)}`).join(", ")}`}
                x={padding.left + idx * categoryWidth}
                y={padding.top}
                width={Math.max(1, categoryWidth)}
                height={plotHeight}
                fill="transparent"
                className="cursor-pointer outline-none focus:stroke-live focus:stroke-1"
                onPointerEnter={() => onSelectCategory(idx)}
                onPointerDown={() => onSelectCategory(idx)}
                onFocus={() => onSelectCategory(idx)}
                onKeyDown={(e) => handleKeyDown(e, idx)}
              />
            ))}
          </>
        )}
      </svg>

      {/* Shared Multi-Series Tooltip */}
      {activeCatIdx !== null && labels[activeCatIdx] !== undefined && activeX !== null && (
        <div
          className="pointer-events-none absolute top-2 z-20 -translate-x-1/2 rounded-[10px] border border-line bg-ink-950/95 px-3 py-2 shadow-xl backdrop-blur-md text-xs"
          style={{
            left: `${Math.min(Math.max(activeX, 76), width - 76)}px`,
          }}
        >
          <div className="text-[10.5px] font-semibold text-frost mb-1">
            {labels[activeCatIdx]}
          </div>
          <div className="space-y-0.5">
            {series.map((s) => (
              <div key={s.name} className="flex items-center justify-between gap-3 text-[11px]">
                <span className="flex items-center gap-1.5 text-fg-muted">
                  <span className="h-2 w-2 rounded-full" style={{ backgroundColor: s.color }} />
                  <span>{s.name}</span>
                </span>
                <span className="font-mono font-semibold text-live tabular-nums">
                  {formatFull(s.values[activeCatIdx] ?? 0)}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

// ─────────────────────────────────────────────────────────────
// Donut / Pie Chart Renderer
// ─────────────────────────────────────────────────────────────

interface DonutProps {
  svgRef: React.MutableRefObject<SVGSVGElement | null>;
  labels: string[];
  series: ChartSeries[];
  activeCatIdx: number | null;
  onSelectCategory: (idx: number | null) => void;
  yAxis?: string;
}

function DonutChartRenderer({
  svgRef,
  labels,
  series,
  activeCatIdx,
  onSelectCategory,
  yAxis,
}: DonutProps) {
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

  const size = 240;
  const center = size / 2;
  const radius = 88;
  const innerRadius = 54;
  const activeSlice = activeCatIdx !== null ? slices[activeCatIdx] : null;

  return (
    <div
      className="flex flex-col items-center justify-center gap-6 @sm:flex-row p-2"
      onPointerLeave={() => onSelectCategory(null)}
    >
      <div className="relative">
        <svg
          ref={svgRef}
          width={size}
          height={size}
          viewBox={`0 0 ${size} ${size}`}
          className="select-none overflow-visible"
        >
          {arcSlices.map((slice, idx) => {
            const d = describeArc(center, center, radius, innerRadius, slice.startAngle, slice.endAngle);
            return (
              <path
                key={`${slice.label}-${idx}`}
                d={d}
                fill={slice.color}
                opacity={activeCatIdx === null || activeCatIdx === idx ? 1 : 0.45}
                tabIndex={0}
                role="button"
                aria-label={`${slice.label}: ${formatFull(slice.value)}`}
                className="cursor-pointer transition-opacity duration-150 outline-none focus:opacity-90"
                onPointerEnter={() => onSelectCategory(idx)}
                onPointerDown={() => onSelectCategory(idx)}
                onFocus={() => onSelectCategory(idx)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowRight") {
                    e.preventDefault();
                    onSelectCategory((idx + 1) % slices.length);
                  } else if (e.key === "ArrowLeft") {
                    e.preventDefault();
                    onSelectCategory((idx - 1 + slices.length) % slices.length);
                  }
                }}
              />
            );
          })}
        </svg>
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center px-6">
          <span className="text-[10px] uppercase tracking-wider text-frost-faint truncate max-w-[96px]">
            {activeSlice ? activeSlice.label : yAxis || "Total"}
          </span>
          <span className="font-mono text-[15px] font-bold text-frost tabular-nums">
            {activeSlice ? formatFull(activeSlice.value) : formatCompact(total)}
          </span>
        </div>
      </div>

      {/* Slices legend */}
      <div className="flex flex-col gap-2 max-w-xs">
        {slices.map((s, idx) => {
          const pct = Math.round((s.value / total) * 100);
          return (
            <button
              key={`${s.label}-${idx}`}
              type="button"
              onPointerEnter={() => onSelectCategory(idx)}
              onClick={() => onSelectCategory(idx)}
              className="flex items-center justify-between gap-4 text-[12px] text-left rounded px-1.5 py-0.5 hover:bg-surface-2"
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="h-2.5 w-2.5 shrink-0 rounded-full" style={{ backgroundColor: s.color }} />
                <span className="truncate font-medium text-frost">{s.label}</span>
              </div>
              <div className="flex items-center gap-2 font-mono tabular-nums">
                <span className="text-frost-dim">{formatFull(s.value)}</span>
                <span className="rounded bg-panel-soft px-1 text-[10px] text-teal-bright font-semibold">
                  {pct}%
                </span>
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────
// Geometry & Export Utilities
// ─────────────────────────────────────────────────────────────

function triggerDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

function slugify(str: string): string {
  return str.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "") || "chart";
}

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
