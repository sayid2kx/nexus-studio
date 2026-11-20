"use client";

import { memo, useMemo, useState } from "react";
import { InteractiveChart } from "./InteractiveChart";
import type { ChartData } from "./InteractiveChart";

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

    if (code) {
      try {
        const obj = JSON.parse(code);
        if (typeof obj.revenue === "number") rev = obj.revenue;
        if (typeof obj.growth === "number") growth = obj.growth;
        if (typeof obj.margin === "number") margin = obj.margin;
        if (typeof obj.discount === "number") discount = obj.discount;
        if (typeof obj.terminal === "number") terminal = obj.terminal;
      } catch {}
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
    title: "5-Year Revenue & Free Cash Flow Forecast ($M)",
    labels: projections.years,
    series: [
      { name: "Projected Revenue", color: "#007aff", values: projections.revs },
      { name: "Free Cash Flow", color: "#34c759", values: projections.fcfs },
    ],
  };

  return (
    <div className="my-5 overflow-hidden rounded-[22px] border border-line bg-surface-glass-card shadow-lift backdrop-blur-xl">
      {/* Header */}
      <div className="flex items-center justify-between border-b border-line bg-panel-soft/70 px-5 py-3">
        <div className="flex items-center gap-2.5">
          <span className="grid h-8 w-8 place-items-center rounded-[12px] bg-teal-bright/12 text-[16px] text-teal-bright">
            💹
          </span>
          <div>
            <h3 className="text-[15px] font-semibold text-frost">
              {title || "Dynamic DCF & Financial Scenario Simulator"}
            </h3>
            <p className="text-[11px] text-frost-dim">
              Adjust growth assumptions and margins to test valuation sensitivity in real time.
            </p>
          </div>
        </div>
      </div>

      {/* KPI Headline Cards */}
      <div className="grid grid-cols-2 gap-2.5 p-5 sm:grid-cols-4 border-b border-line/60 bg-panel-soft/30">
        <div className="glass-soft rounded-[14px] border border-line p-3 shadow-sm">
          <p className="text-[10.5px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
            Enterprise Value
          </p>
          <p className="mt-2 font-mono text-[21px] font-bold text-teal-bright tabular-nums">
            ${formatCurrency(projections.enterpriseValue)}
          </p>
          <span className="text-[10px] text-mint">DCF Valuation</span>
        </div>

        <div className="glass-soft rounded-[14px] border border-line p-3 shadow-sm">
          <p className="text-[10.5px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
            5-Yr Cash Flow
          </p>
          <p className="mt-2 font-mono text-[21px] font-bold text-frost tabular-nums">
            ${formatCurrency(projections.fcfs.reduce((a, b) => a + b, 0))}
          </p>
          <span className="text-[10px] text-frost-dim">Cumulative FCF</span>
        </div>

        <div className="glass-soft rounded-[14px] border border-line p-3 shadow-sm">
          <p className="text-[10.5px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
            Year 5 Revenue
          </p>
          <p className="mt-2 font-mono text-[21px] font-bold text-frost tabular-nums">
            ${formatCurrency(projections.revs[4])}
          </p>
          <span className="text-[10px] text-mint">
            +{(projections.revs[4] / revenue).toFixed(1)}x Expansion
          </span>
        </div>

        <div className="glass-soft rounded-[14px] border border-line p-3 shadow-sm">
          <p className="text-[10.5px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
            PV of Cash Flows
          </p>
          <p className="mt-2 font-mono text-[21px] font-bold text-frost tabular-nums">
            ${formatCurrency(projections.sumPvFcf)}
          </p>
          <span className="text-[10px] text-frost-dim">
            @{discountRate}% WACC
          </span>
        </div>
      </div>

      {/* Interactive Sliders Control Panel */}
      <div className="grid grid-cols-1 gap-3.5 p-5 sm:grid-cols-3 border-b border-line/60">
        <div>
          <div className="flex justify-between text-[11.5px] font-medium">
            <span className="text-frost-dim">Base Revenue</span>
            <span className="font-mono text-frost">${revenue}M</span>
          </div>
          <input
            type="range"
            min={1}
            max={100}
            step={1}
            value={revenue}
            onChange={(e) => setRevenue(Number(e.target.value))}
            className="mt-2 w-full accent-teal-core cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-[11.5px] font-medium">
            <span className="text-frost-dim">Annual Revenue Growth</span>
            <span className="font-mono text-teal-bright">+{growthRate}% YoY</span>
          </div>
          <input
            type="range"
            min={5}
            max={75}
            step={1}
            value={growthRate}
            onChange={(e) => setGrowthRate(Number(e.target.value))}
            className="mt-2 w-full accent-teal-core cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-[11.5px] font-medium">
            <span className="text-frost-dim">Operating FCF Margin</span>
            <span className="font-mono text-frost">{margin}%</span>
          </div>
          <input
            type="range"
            min={5}
            max={45}
            step={1}
            value={margin}
            onChange={(e) => setMargin(Number(e.target.value))}
            className="mt-2 w-full accent-teal-core cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-[11.5px] font-medium">
            <span className="text-frost-dim">Discount Rate (WACC)</span>
            <span className="font-mono text-frost">{discountRate}%</span>
          </div>
          <input
            type="range"
            min={6}
            max={18}
            step={0.5}
            value={discountRate}
            onChange={(e) => setDiscountRate(Number(e.target.value))}
            className="mt-2 w-full accent-teal-core cursor-pointer"
          />
        </div>

        <div>
          <div className="flex justify-between text-[11.5px] font-medium">
            <span className="text-frost-dim">Terminal Growth</span>
            <span className="font-mono text-frost">{terminalGrowth}%</span>
          </div>
          <input
            type="range"
            min={1.5}
            max={5}
            step={0.5}
            value={terminalGrowth}
            onChange={(e) => setTerminalGrowth(Number(e.target.value))}
            className="mt-2 w-full accent-teal-core cursor-pointer"
          />
        </div>

        <div className="flex items-center justify-end">
          <button
            type="button"
            onClick={() => {
              setRevenue(initialParams.rev);
              setGrowthRate(initialParams.growth);
              setMargin(initialParams.margin);
              setDiscountRate(initialParams.discount);
              setTerminalGrowth(initialParams.terminal);
            }}
            className="spring-press rounded-[11px] border border-line bg-panel-soft px-3.5 py-2 text-[11.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-[0.98]"
          >
            Reset Assumptions
          </button>
        </div>
      </div>

      {/* Projection Chart */}
      <div className="px-5 py-4">
        <InteractiveChart initialData={chartData} />
      </div>
    </div>
  );
});

function formatCurrency(val: number): string {
  if (val >= 1_000) return (val / 1_000).toFixed(1) + "B";
  return val.toFixed(1) + "M";
}
