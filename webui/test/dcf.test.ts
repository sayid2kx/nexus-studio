import { describe, expect, test } from "bun:test";
import { computeDcf, MIN_SPREAD, sensitivityGrid } from "../lib/dcf";

describe("DCF model (lib/dcf.ts)", () => {
  test("(a) perpetuity identity: with growth=0 and terminal=0, EV equals fcf / r", () => {
    const res = computeDcf({
      revenue: 100,
      growth: 0,
      margin: 20,
      discount: 10,
      terminal: 0,
      years: 5,
    });
    const fcf = 20;
    const r = 0.1;
    expect(res.clamped).toBe(false);
    expect(res.enterpriseValue).toBeCloseTo(fcf / r, 9);
  });

  test("(b) lowering WACC raises Enterprise Value", () => {
    const highWacc = computeDcf({
      revenue: 10,
      growth: 25,
      margin: 20,
      discount: 12,
      terminal: 3,
    });
    const lowWacc = computeDcf({
      revenue: 10,
      growth: 25,
      margin: 20,
      discount: 8,
      terminal: 3,
    });
    expect(lowWacc.enterpriseValue).toBeGreaterThan(highWacc.enterpriseValue);
  });

  test("(c) discount == terminal is clamped to MIN_SPREAD and never returns Infinity or NaN", () => {
    const res = computeDcf({
      revenue: 10,
      growth: 25,
      margin: 20,
      discount: 8,
      terminal: 8,
    });
    expect(res.clamped).toBe(true);
    expect(res.effectiveTerminal).toBe(8 - MIN_SPREAD);
    expect(Number.isFinite(res.enterpriseValue)).toBe(true);
    expect(Number.isNaN(res.enterpriseValue)).toBe(false);
  });

  test("(d) default inputs (10, 25, 20, 10, 3) match pre-refactor projections", () => {
    const res = computeDcf({
      revenue: 10,
      growth: 25,
      margin: 20,
      discount: 10,
      terminal: 3,
      years: 5,
    });
    expect(res.rows.map((r) => Math.round(r.revenue * 10) / 10)).toEqual([
      12.5, 15.6, 19.5, 24.4, 30.5,
    ]);
    expect(res.rows.map((r) => Math.round(r.fcf * 10) / 10)).toEqual([
      2.5, 3.1, 3.9, 4.9, 6.1,
    ]);
    // Pre-refactor unrounded EV (~70.68M) vs 1-decimal EV (70.63M) -> 70.7 / 70.6
    expect(res.enterpriseValue).toBeCloseTo(70.6793, 3);
  });

  test("sensitivityGrid computes WACC x terminal matrix without Infinity", () => {
    const matrix = sensitivityGrid(
      { revenue: 10, growth: 25, margin: 20, discount: 10, terminal: 3 },
      [8, 10, 12],
      [2, 3, 4],
    );
    expect(matrix).toHaveLength(3);
    expect(matrix[0]).toHaveLength(3);
    expect(matrix.flat().every(Number.isFinite)).toBe(true);
  });
});
