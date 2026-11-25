"use client";

import { memo, useMemo, useState } from "react";
import { TrendingUp, RotateCcw, Copy, AlertTriangle } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { InteractiveChart } from "./InteractiveChart";
import type { ChartData } from "./InteractiveChart";
import { Button } from "@/components/ui/button";
import { parseLooseJson } from "@/lib/loose-json";
import { computeDcf, DCF_PRESETS, MIN_SPREAD, sensitivityGrid } from "@/lib/dcf";
import { pushToast } from "@/lib/store";

interface FinancialModelProps {
  code?: string;
  title?: string;
}

export const FinancialModel = memo(function FinancialModel({
  code,
  title,
}: FinancialModelProps) {
  const initialParams = useMemo(() => {
    let rev = 10;
    let growth = 25;
    let margin = 20;
    let discount = 10;
    let terminal = 3;

    if (code && code.trim()) {
      const res = parseLooseJson<Record<string, unknown>>(code);
      if (res.ok && res.value && typeof res.value === "object") {
        const obj = res.value;
        if (typeof obj.revenue === "number") rev = obj.revenue;
        if (typeof obj.growth === "number") growth = obj.growth;
        if (typeof obj.margin === "number") margin = obj.margin;
        if (typeof obj.discount === "number") discount = obj.discount;
        if (typeof obj.terminal === "number") terminal = obj.terminal;
      }
    }
    return { rev, growth, margin, discount, terminal };
  }, [code]);

  const [revenue, setRevenue] = useState<number>(initialParams.rev);
  const [growthRate, setGrowthRate] = useState<number>(initialParams.growth);
  const [margin, setMargin] = useState<number>(initialParams.margin);
  const [discountRate, setDiscountRate] = useState<number>(initialParams.discount);
  const [terminalGrowth, setTerminalGrowth] = useState<number>(initialParams.terminal);

  const dcf = useMemo(
    () =>
      computeDcf({
        revenue,
        growth: growthRate,
        margin,
        discount: discountRate,
        terminal: terminalGrowth,
        years: 5,
      }),
    [revenue, growthRate, margin, discountRate, terminalGrowth],
  );

  const waccSteps = useMemo(
    () => [
      Math.max(4, discountRate - 2),
      Math.max(4, discountRate - 1),
      discountRate,
      discountRate + 1,
      discountRate + 2,
    ],
    [discountRate],
  );
  const terminalSteps = useMemo(
    () => [1.5, 2.0, 2.5, 3.0, 3.5],
    [],
  );
  const grid = useMemo(
    () =>
      sensitivityGrid(
        { revenue, growth: growthRate, margin, discount: discountRate, terminal: terminalGrowth },
        waccSteps,
        terminalSteps,
      ),
    [revenue, growthRate, margin, discountRate, terminalGrowth, waccSteps, terminalSteps],
  );

  const chartData: ChartData = {
    version: 1,
    type: "bar",
    title: "5-Year revenue and free cash flow forecast ($M)",
    xAxis: "Projection Year",
    yAxis: "$M",
    labels: dcf.rows.map((r) => r.label),
    series: [
      {
        name: "Projected revenue",
        color: "#5EC6EC",
        values: dcf.rows.map((r) => Math.round(r.revenue * 10) / 10),
      },
      {
        name: "Free cash flow",
        color: "#70C392",
        values: dcf.rows.map((r) => Math.round(r.fcf * 10) / 10),
      },
    ],
  };

  const resetAssumptions = () => {
    setRevenue(initialParams.rev);
    setGrowthRate(initialParams.growth);
    setMargin(initialParams.margin);
    setDiscountRate(initialParams.discount);
    setTerminalGrowth(initialParams.terminal);
  };

  const applyPreset = (preset: "bear" | "base" | "bull") => {
    const p = DCF_PRESETS[preset];
    if (p.growth !== undefined) setGrowthRate(p.growth);
    if (p.margin !== undefined) setMargin(p.margin);
    if (p.discount !== undefined) setDiscountRate(p.discount);
    if (p.terminal !== undefined) setTerminalGrowth(p.terminal);
  };

  const copyAssumptionsJson = () => {
    const json = JSON.stringify(
      {
        revenue,
        growth: growthRate,
        margin,
        discount: discountRate,
        terminal: terminalGrowth,
      },
      null,
      2,
    );
    void navigator.clipboard.writeText(json).then(() => {
      pushToast("Copied DCF assumptions JSON");
    }).catch(() => {
      pushToast("Clipboard unavailable");
    });
  };

  const cumulativeFcf = dcf.rows.reduce((a, r) => a + r.fcf, 0);
  const year5Rev = dcf.rows[dcf.rows.length - 1]?.revenue ?? 0;

  return (
    <BlockShell
      kind="finance"
      title={title || "Dynamic DCF and financial scenario simulator"}
      subtitle="Illustrative model, not financial advice."
      icon={<TrendingUp className="h-3.5 w-3.5 text-live" />}
      state="ready"
      source={code}
      headerExtra={
        <div className="flex items-center rounded-lg border border-line bg-surface-3 p-0.5 text-[11px] font-medium">
          {(["bear", "base", "bull"] as const).map((preset) => (
            <button
              key={preset}
              type="button"
              onClick={() => applyPreset(preset)}
              className="rounded-md px-2 py-0.5 capitalize text-fg-muted hover:bg-surface-1 hover:text-fg transition"
            >
              {preset}
            </button>
          ))}
        </div>
      }
      actions={[
        {
          id: "copy-json",
          label: "Copy assumptions as JSON",
          icon: <Copy className="h-3.5 w-3.5" />,
          run: copyAssumptionsJson,
        },
        {
          id: "reset",
          label: "Reset assumptions",
          icon: <RotateCcw className="h-3.5 w-3.5" />,
          run: resetAssumptions,
        },
      ]}
    >
      {dcf.clamped && (
        <div className="flex items-center gap-2 border-b border-attn/30 bg-attn-soft px-4 py-2 text-[11px] text-attn">
          <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
          <span>
            Terminal growth clamped to {dcf.effectiveTerminal.toFixed(1)}% to preserve at least{" "}
            {MIN_SPREAD} percentage point spread below WACC ({discountRate}%).
          </span>
        </div>
      )}

      {/* KPI Headline Cards */}
      <div className="grid grid-cols-2 gap-2.5 p-4 @lg:grid-cols-4 border-b border-line bg-surface-2/30">
        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">Enterprise value</p>
          <p className="mt-1 font-mono text-xl font-semibold text-live tabular-nums">
            ${formatCurrency(dcf.enterpriseValue)}
          </p>
          <span className="text-[10px] text-ok">DCF valuation</span>
        </div>

        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">5-Yr cash flow</p>
          <p className="mt-1 font-mono text-xl font-semibold text-fg tabular-nums">
            ${formatCurrency(cumulativeFcf)}
          </p>
          <span className="text-[10px] text-fg-subtle">Cumulative FCF</span>
        </div>

        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">Year 5 revenue</p>
          <p className="mt-1 font-mono text-xl font-semibold text-fg tabular-nums">
            ${formatCurrency(year5Rev)}
          </p>
          <span className="text-[10px] text-ok">
            +{(revenue > 0 ? year5Rev / revenue : 0).toFixed(1)}x expansion
          </span>
        </div>

        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">PV of cash flows</p>
          <p className="mt-1 font-mono text-xl font-semibold text-fg tabular-nums">
            ${formatCurrency(dcf.sumPvFcf)}
          </p>
          <span className="text-[10px] text-fg-subtle">@{discountRate}% WACC</span>
        </div>
      </div>

      {/* Interactive Sliders Control Panel */}
      <div className="grid grid-cols-1 gap-3.5 p-4 @md:grid-cols-3 border-b border-line">
        <div>
          <div className="flex justify-between text-xs font-medium">
            <span className="text-fg-muted">Base revenue</span>
            <span className="font-mono text-fg">${revenue}M</span>
          </div>
          <input
            type="range"
            min={1}
            max={100}
            step={1}
            value={revenue}
            onChange={(e) => setRevenue(Number(e.target.value))}
            className="mt-2 w-full accent-live cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-xs font-medium">
            <span className="text-fg-muted">Annual revenue growth</span>
            <span className="font-mono text-live">+{growthRate}% YoY</span>
          </div>
          <input
            type="range"
            min={5}
            max={75}
            step={1}
            value={growthRate}
            onChange={(e) => setGrowthRate(Number(e.target.value))}
            className="mt-2 w-full accent-live cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-xs font-medium">
            <span className="text-fg-muted">Operating FCF margin</span>
            <span className="font-mono text-fg">{margin}%</span>
          </div>
          <input
            type="range"
            min={5}
            max={45}
            step={1}
            value={margin}
            onChange={(e) => setMargin(Number(e.target.value))}
            className="mt-2 w-full accent-live cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-xs font-medium">
            <span className="text-fg-muted">Discount rate (WACC)</span>
            <span className="font-mono text-fg">{discountRate}%</span>
          </div>
          <input
            type="range"
            min={6}
            max={18}
            step={0.5}
            value={discountRate}
            onChange={(e) => setDiscountRate(Number(e.target.value))}
            className="mt-2 w-full accent-live cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-xs font-medium">
            <span className="text-fg-muted">Terminal growth</span>
            <span className="font-mono text-fg">{terminalGrowth}%</span>
          </div>
          <input
            type="range"
            min={1.5}
            max={5}
            step={0.5}
            value={terminalGrowth}
            onChange={(e) => setTerminalGrowth(Number(e.target.value))}
            className="mt-2 w-full accent-live cursor-pointer"
          />
        </div>

        <div className="flex items-center justify-end gap-2">
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={copyAssumptionsJson}
            className="gap-1.5 text-xs"
          >
            <Copy className="h-3 w-3" />
            <span>Copy JSON</span>
          </Button>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={resetAssumptions}
            className="gap-1.5 text-xs"
          >
            <RotateCcw className="h-3 w-3" />
            <span>Reset</span>
          </Button>
        </div>
      </div>

      {/* Projection Chart */}
      <div className="p-4 border-b border-line">
        <InteractiveChart initialData={chartData} embedded />
      </div>

      {/* WACC x Terminal Growth Sensitivity Grid */}
      <div className="p-4">
        <div className="mb-2 flex items-center justify-between text-xs">
          <span className="font-semibold text-fg">Valuation sensitivity matrix ($M)</span>
          <span className="font-mono text-[10.5px] text-fg-subtle">
            WACC (rows) × Terminal growth (cols)
          </span>
        </div>
        <div className="overflow-x-auto rounded-lg border border-line">
          <table className="w-full text-right font-mono text-[11px] tabular-nums">
            <thead className="border-b border-line bg-surface-2 text-fg-subtle">
              <tr>
                <th className="px-2.5 py-1.5 text-left">WACC \ g</th>
                {terminalSteps.map((g) => (
                  <th key={g} className="px-2.5 py-1.5">
                    {g.toFixed(1)}%
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {waccSteps.map((w, rIdx) => (
                <tr key={w}>
                  <td className="bg-surface-2/40 px-2.5 py-1.5 text-left font-medium text-fg">
                    {w.toFixed(1)}%
                  </td>
                  {terminalSteps.map((g, cIdx) => {
                    const isBaseCell =
                      Math.abs(w - discountRate) < 0.01 &&
                      Math.abs(g - dcf.effectiveTerminal) < 0.01;
                    return (
                      <td
                        key={`${w}-${g}`}
                        className={`px-2.5 py-1.5 ${
                          isBaseCell
                            ? "bg-live-soft font-semibold text-live"
                            : "text-fg-muted"
                        }`}
                      >
                        ${formatCurrency(grid[rIdx][cIdx])}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="mt-2 text-[10.5px] text-fg-subtle">
          Illustrative model, not financial advice. Terminal spread floor: {MIN_SPREAD}pp.
        </p>
      </div>
    </BlockShell>
  );
});

function formatCurrency(val: number): string {
  if (val >= 1_000) return (val / 1_000).toFixed(1) + "B";
  return val.toFixed(1) + "M";
}
