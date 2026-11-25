import { parseLooseJson } from "./loose-json";

export interface ChartSeries {
  name: string;
  color?: string;
  values: number[];
}

export interface ChartData {
  version?: 1;
  type?: "bar" | "hbar" | "stacked" | "line" | "area" | "scatter" | "combo" | "pie" | "donut";
  title?: string;
  subtitle?: string;
  xAxis?: string;
  yAxis?: string;
  labels: string[];
  series: ChartSeries[];
}

export type ChartViewType =
  | "bar"
  | "hbar"
  | "stacked"
  | "line"
  | "area"
  | "scatter"
  | "combo"
  | "donut"
  | "table";

export const MAX_RENDER_POINTS = 200;

const compactFmt = new Intl.NumberFormat(undefined, {
  notation: "compact",
  maximumFractionDigits: 1,
});

const fullFmt = new Intl.NumberFormat(undefined, {
  maximumFractionDigits: 4,
});

export function formatCompact(num: number): string {
  if (!Number.isFinite(num)) return "0";
  return compactFmt.format(num);
}

export function formatFull(num: number): string {
  if (!Number.isFinite(num)) return "0";
  return fullFmt.format(num);
}

/**
 * Determine which chart view types are valid for the given dataset & visible series.
 * - `donut` is hidden if any value is negative or more than one series is visible.
 * - `area` is hidden if fewer than 2 categories exist.
 */
export function getAvailableChartTypes(
  labels: string[],
  visibleSeries: ChartSeries[],
): ChartViewType[] {
  const hasNegative = visibleSeries.some((s) => s.values.some((v) => v < 0));
  const canDonut = !hasNegative && visibleSeries.length <= 1 && labels.length > 0;
  const canArea = labels.length >= 2;
  const canMulti = visibleSeries.length >= 2;
  const types: ChartViewType[] = ["bar", "hbar", "line"];
  if (canMulti) types.push("stacked", "combo");
  if (canArea) types.push("area");
  types.push("scatter");
  if (canDonut) types.push("donut");
  types.push("table");
  return types;
}

/**
 * Downsample datasets exceeding `maxPoints` using bucketed stride sampling that
 * preserves the first point, last point, and peak/trough bucket representatives.
 */
export function downsampleChartData(
  data: ChartData,
  maxPoints = MAX_RENDER_POINTS,
): { data: ChartData; originalCount: number | null } {
  const n = data.labels.length;
  if (n <= maxPoints || maxPoints < 4) {
    return { data, originalCount: null };
  }

  const indices = new Set<number>([0, n - 1]);
  const bucketCount = Math.max(1, Math.floor((maxPoints - 2) / 2));
  const step = (n - 2) / bucketCount;

  for (let b = 0; b < bucketCount; b += 1) {
    const start = 1 + Math.floor(b * step);
    const end = Math.min(n - 1, 1 + Math.floor((b + 1) * step));
    if (start >= end) continue;
    let minIdx = start;
    let maxIdx = start;
    let minVal = Infinity;
    let maxVal = -Infinity;
    for (let i = start; i < end; i += 1) {
      const sum = data.series.reduce((acc, s) => acc + (s.values[i] ?? 0), 0);
      if (sum < minVal) {
        minVal = sum;
        minIdx = i;
      }
      if (sum > maxVal) {
        maxVal = sum;
        maxIdx = i;
      }
    }
    indices.add(minIdx);
    indices.add(maxIdx);
  }

  const sorted = [...indices].sort((a, b) => a - b).slice(0, maxPoints);
  return {
    originalCount: n,
    data: {
      ...data,
      labels: sorted.map((i) => data.labels[i]),
      series: data.series.map((s) => ({
        ...s,
        values: sorted.map((i) => s.values[i] ?? 0),
      })),
    },
  };
}

export function normalizeChartObject(parsed: unknown): ChartData | null {
  if (!parsed || typeof parsed !== "object") return null;
  const obj = parsed as Record<string, unknown>;

  if (Array.isArray(obj.labels) && Array.isArray(obj.series)) {
    return {
      version: 1,
      type: (obj.type as ChartData["type"]) || "bar",
      title: typeof obj.title === "string" ? obj.title : undefined,
      subtitle: typeof obj.subtitle === "string" ? obj.subtitle : undefined,
      xAxis: typeof obj.xAxis === "string" ? obj.xAxis : undefined,
      yAxis: typeof obj.yAxis === "string" ? obj.yAxis : undefined,
      labels: obj.labels.map(String),
      series: obj.series.map((raw) => {
        const s = (raw ?? {}) as { name?: unknown; color?: unknown; values?: unknown[]; data?: unknown[] };
        const arr = Array.isArray(s.values) ? s.values : Array.isArray(s.data) ? s.data : [];
        return {
          name: typeof s.name === "string" && s.name ? s.name : "Series",
          color: typeof s.color === "string" ? s.color : undefined,
          values: arr.map((v) => {
            const num = Number(v);
            return Number.isFinite(num) ? num : 0;
          }),
        };
      }),
    };
  }

  if (Array.isArray(obj.data) && obj.data.length > 0) {
    const rows = obj.data as Array<Record<string, unknown>>;
    const first = rows[0];
    if (!first || typeof first !== "object") return null;
    const keys = Object.keys(first);
    const labelKey =
      keys.find((k) =>
        ["label", "name", "category", "quarter", "month", "year", "x"].includes(k.toLowerCase()),
      ) || keys[0];

    const seriesKeys = keys.filter((k) => k !== labelKey);
    const labels = rows.map((r) => String(r[labelKey] ?? ""));
    const series = seriesKeys.map((k) => ({
      name: k,
      values: rows.map((r) => {
        const val = Number(r[k]);
        return Number.isFinite(val) ? val : 0;
      }),
    }));

    return {
      version: 1,
      type: (obj.type as ChartData["type"]) || "bar",
      title: typeof obj.title === "string" ? obj.title : undefined,
      subtitle: typeof obj.subtitle === "string" ? obj.subtitle : undefined,
      xAxis: (typeof obj.xAxis === "string" ? obj.xAxis : undefined) || labelKey,
      yAxis: typeof obj.yAxis === "string" ? obj.yAxis : undefined,
      labels,
      series,
    };
  }

  return null;
}

export function parseChartData(raw: string): ChartData | null {
  const res = parseLooseJson<unknown>(raw);
  if (!res.ok) return null;
  return normalizeChartObject(res.value);
}
