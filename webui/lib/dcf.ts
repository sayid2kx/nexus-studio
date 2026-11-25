export interface DcfInput {
  revenue: number;
  growth: number;
  margin: number;
  discount: number;
  terminal: number;
  years?: number;
}

export interface DcfRow {
  year: number;
  label: string;
  revenue: number;
  fcf: number;
  pv: number;
}

export interface DcfResult {
  rows: DcfRow[];
  sumPvFcf: number;
  terminalValue: number;
  pvTerminal: number;
  enterpriseValue: number;
  effectiveTerminal: number;
  clamped: boolean;
}

export const MIN_SPREAD = 1; // percentage points between WACC and terminal growth

export const DCF_PRESETS: Record<"bear" | "base" | "bull", Partial<DcfInput>> = {
  bear: { growth: 12, margin: 14, discount: 12, terminal: 2 },
  base: { growth: 25, margin: 20, discount: 10, terminal: 3 },
  bull: { growth: 40, margin: 28, discount: 9, terminal: 3.5 },
};

/**
 * Compute a multi-year DCF valuation with spread clamping (`discount - terminal >= MIN_SPREAD`).
 */
export function computeDcf(input: DcfInput): DcfResult {
  const years = Math.max(1, Math.round(input.years ?? 5));
  const safeRevenue = Number.isFinite(input.revenue) ? Math.max(0, input.revenue) : 0;
  const safeDiscount = Number.isFinite(input.discount) ? Math.max(MIN_SPREAD, input.discount) : 10;
  const rawTerminal = Number.isFinite(input.terminal) ? input.terminal : 3;

  const clamped = rawTerminal > safeDiscount - MIN_SPREAD;
  const effectiveTerminal = clamped ? safeDiscount - MIN_SPREAD : rawTerminal;

  const r = safeDiscount / 100;
  const g = effectiveTerminal / 100;
  const gr = (Number.isFinite(input.growth) ? input.growth : 0) / 100;
  const m = (Number.isFinite(input.margin) ? input.margin : 0) / 100;

  let curRev = safeRevenue;
  let sumPvFcf = 0;
  const rows: DcfRow[] = [];

  for (let t = 1; t <= years; t += 1) {
    curRev = curRev * (1 + gr);
    const fcf = curRev * m;
    const pv = fcf / Math.pow(1 + r, t);
    sumPvFcf += pv;
    rows.push({
      year: t,
      label: `Year ${t}`,
      revenue: curRev,
      fcf,
      pv,
    });
  }

  const lastFcf = rows[rows.length - 1]?.fcf ?? 0;
  const terminalValue = (lastFcf * (1 + g)) / (r - g);
  const pvTerminal = terminalValue / Math.pow(1 + r, years);
  const enterpriseValue = sumPvFcf + pvTerminal;

  return {
    rows,
    sumPvFcf,
    terminalValue,
    pvTerminal,
    enterpriseValue,
    effectiveTerminal,
    clamped,
  };
}

/** WACC x terminal-growth sensitivity matrix (Enterprise Value in $M). */
export function sensitivityGrid(
  base: DcfInput,
  waccs: number[],
  terminalRates: number[],
): number[][] {
  return waccs.map((w) =>
    terminalRates.map((g) => computeDcf({ ...base, discount: w, terminal: g }).enterpriseValue),
  );
}
