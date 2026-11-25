"use client";

import { memo, useMemo, useState } from "react";
import { TrendingUp, RotateCcw } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { InteractiveChart } from "./InteractiveChart";
import type { ChartData } from "./InteractiveChart";
import { Button } from "@/components/ui/button";
import { parseLooseJson } from "@/lib/loose-json";

interface FinancialModelProps {
  code?: string;
  title?: string;
}

export const FinancialModel = memo(function FinancialModel({
  code,
  title,
}: FinancialModelProps) {
  // Parse optional initial parameters from code block or use sane defaults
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

  // Compute 5-year projections dynamically
  const projections = useMemo(() => {
    const years = ["Year 1", "Year 2", "Year 3", "Year 4", "Year 5"];
    let curRev = revenue;
    const revs: number[] = [];
    const fcfs: number[] = [];
    const pvFcfs: number[] = [];

    for (let i = 0; i < 5; i += 1) {
      curRev = curRev * (1 + growthRate / 100);
      const fcf = curRev * (margin / 100);
      const pv = fcf / Math.pow(1 + discountRate / 100, i + 1);

      revs.push(Math.round(curRev * 10) / 10);
      fcfs.push(Math.round(fcf * 10) / 10);
      pvFcfs.push(Math.round(pv * 10) / 10);
    }

    const sumPvFcf = pvFcfs.reduce((a, b) => a + b, 0);
    const terminalValue =
      (fcfs[4] * (1 + terminalGrowth / 100)) /
      Math.max(0.01, discountRate / 100 - terminalGrowth / 100);
    const pvTerminal = terminalValue / Math.pow(1 + discountRate / 100, 5);
    const enterpriseValue = sumPvFcf + pvTerminal;

    return {
      years,
      revs,
      fcfs,
      pvFcfs,
      sumPvFcf,
      terminalValue,
      pvTerminal,
      enterpriseValue,
    };
  }, [revenue, growthRate, margin, discountRate, terminalGrowth]);

  const chartData: ChartData = {
    type: "bar",
    title: "5-Year revenue and free cash flow forecast ($M)",
    labels: projections.years,
    series: [
      { name: "Projected revenue", color: "#5EC6EC", values: projections.revs },
      { name: "Free cash flow", color: "#70C392", values: projections.fcfs },
    ],
  };

  const resetAssumptions = () => {
    setRevenue(initialParams.rev);
    setGrowthRate(initialParams.growth);
    setMargin(initialParams.margin);
    setDiscountRate(initialParams.discount);
    setTerminalGrowth(initialParams.terminal);
  };

  return (
    <BlockShell
      kind="finance"
      title={title || "Dynamic DCF and financial scenario simulator"}
      subtitle="Adjust growth assumptions and margins to test valuation sensitivity in real time."
      icon={<TrendingUp className="h-3.5 w-3.5 text-live" />}
      state="ready"
      source={code}
      actions={[
        {
          id: "reset",
          label: "Reset assumptions",
          icon: <RotateCcw className="h-3.5 w-3.5" />,
          run: resetAssumptions,
        },
      ]}
    >
      {/* KPI Headline Cards */}
      <div className="grid grid-cols-2 gap-2.5 p-4 @lg:grid-cols-4 border-b border-line bg-surface-2/30">
        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">
            Enterprise value
          </p>
          <p className="mt-1 font-mono text-xl font-semibold text-live tabular-nums">
            ${formatCurrency(projections.enterpriseValue)}
          </p>
          <span className="text-[10px] text-ok">DCF valuation</span>
        </div>

        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">
            5-Yr cash flow
          </p>
          <p className="mt-1 font-mono text-xl font-semibold text-fg tabular-nums">
            ${formatCurrency(projections.fcfs.reduce((a, b) => a + b, 0))}
          </p>
          <span className="text-[10px] text-fg-subtle">Cumulative FCF</span>
        </div>

        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">
            Year 5 revenue
          </p>
          <p className="mt-1 font-mono text-xl font-semibold text-fg tabular-nums">
            ${formatCurrency(projections.revs[4])}
          </p>
          <span className="text-[10px] text-ok">
            +{(projections.revs[4] / revenue).toFixed(1)}x expansion
          </span>
        </div>

        <div className="rounded-lg border border-line bg-surface-1 p-3 shadow-sm">
          <p className="text-[11px] font-medium text-fg-subtle">
            PV of cash flows
          </p>
          <p className="mt-1 font-mono text-xl font-semibold text-fg tabular-nums">
            ${formatCurrency(projections.sumPvFcf)}
          </p>
          <span className="text-[10px] text-fg-subtle">
            @{discountRate}% WACC
          </span>
        </div>
      </div>

      {/* Interactive Sliders Control Panel */}
      <div className="grid grid-cols-1 gap-3.5 p-4 sm:grid-cols-3 border-b border-line">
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

        <div className="flex items-center justify-end">
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => {
              setRevenue(initialParams.rev);
              setGrowthRate(initialParams.growth);
              setMargin(initialParams.margin);
              setDiscountRate(initialParams.discount);
              setTerminalGrowth(initialParams.terminal);
            }}
            className="gap-1.5 text-xs"
          >
            <RotateCcw className="h-3 w-3" />
            <span>Reset assumptions</span>
          </Button>
        </div>
      </div>

      {/* Projection Chart */}
      <div className="p-4">
        <InteractiveChart initialData={chartData} embedded />
      </div>
    </BlockShell>
  );
});

function formatCurrency(val: number): string {
  if (val >= 1_000) return (val / 1_000).toFixed(1) + "B";
  return val.toFixed(1) + "M";
}
