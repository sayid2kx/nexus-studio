// Canonical visual payload types mirrored from `src/render/schema.rs`.

export type ChartType = "bar" | "line" | "area" | "pie" | "donut";

export interface ChartSeriesSpec {
  name: string;
  color?: string;
  values: number[];
}

export interface ChartSpec {
  version?: 1;
  type?: ChartType;
  title?: string;
  subtitle?: string;
  xAxis?: string;
  yAxis?: string;
  labels?: string[];
  series?: ChartSeriesSpec[];
  data?: Array<Record<string, unknown>>;
}

export interface KpiItemSpec {
  label: string;
  value: string | number;
  change?: string;
  positive?: boolean;
  subtitle?: string;
  sparkline?: number[];
}

export interface FinanceSpec {
  revenue?: number;
  growth?: number;
  margin?: number;
  discount?: number;
  terminal?: number;
}

export type RenderOutcome = "ok" | "parse" | "shape" | "runtime";

export interface RenderTelemetryEvent {
  provider: string;
  model: string;
  kind: string;
  outcome: RenderOutcome;
  ms: number;
}
