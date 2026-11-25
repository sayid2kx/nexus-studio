import { describe, expect, test } from "bun:test";
import {
  downsampleChartData,
  getAvailableChartTypes,
  MAX_RENDER_POINTS,
  parseChartData,
} from "../lib/chart";

describe("parseChartData", () => {
  test("parses format A with explicit labels and series", () => {
    const raw = JSON.stringify({
      type: "bar",
      title: "Quarterly Revenue",
      labels: ["Q1", "Q2", "Q3", "Q4"],
      series: [
        { name: "2024", values: [10, 15, 20, 25] },
        { name: "2025", values: [14, 18, 24, 32] },
      ],
    });

    const parsed = parseChartData(raw);
    expect(parsed).not.toBeNull();
    expect(parsed?.title).toBe("Quarterly Revenue");
    expect(parsed?.labels).toEqual(["Q1", "Q2", "Q3", "Q4"]);
    expect(parsed?.series.length).toBe(2);
    expect(parsed?.series[0]?.name).toBe("2024");
    expect(parsed?.series[0]?.values).toEqual([10, 15, 20, 25]);
  });

  test("parses format B with object data array", () => {
    const raw = JSON.stringify({
      title: "Product Profitability",
      data: [
        { product: "Nexus Cloud", revenue: 120, cost: 70 },
        { product: "Nexus Core", revenue: 95, cost: 40 },
        { product: "Nexus Studio", revenue: 180, cost: 90 },
      ],
    });

    const parsed = parseChartData(raw);
    expect(parsed).not.toBeNull();
    expect(parsed?.labels).toEqual(["Nexus Cloud", "Nexus Core", "Nexus Studio"]);
    expect(parsed?.series.length).toBe(2);
    expect(parsed?.series.map((s) => s.name)).toEqual(["revenue", "cost"]);
    expect(parsed?.series[0]?.values).toEqual([120, 95, 180]);
  });

  test("returns null on malformed or non-chart JSON", () => {
    expect(parseChartData("not a json string")).toBeNull();
    expect(parseChartData(JSON.stringify({ hello: "world" }))).toBeNull();
  });

  test("hides donut for negative values or multi-series and area for single points", () => {
    const multi = getAvailableChartTypes(["A", "B"], [
      { name: "S1", values: [10, 20] },
      { name: "S2", values: [5, 15] },
    ]);
    expect(multi).not.toContain("donut");
    expect(multi).toContain("area");
    expect(multi).toContain("stacked");
    expect(multi).toContain("combo");
    expect(multi).toContain("hbar");
    expect(multi).toContain("scatter");

    const negative = getAvailableChartTypes(["A", "B"], [{ name: "Net", values: [10, -5] }]);
    expect(negative).not.toContain("donut");

    const single = getAvailableChartTypes(["Only"], [{ name: "Val", values: [42] }]);
    expect(single).toContain("donut");
    expect(single).not.toContain("area");
  });

  test("downsamples 1000-point series to <= MAX_RENDER_POINTS preserving endpoints", () => {
    const labels = Array.from({ length: 1000 }, (_, i) => `P${i}`);
    const values = Array.from({ length: 1000 }, (_, i) => Math.sin(i / 15) * 100 + i);
    const { data, originalCount } = downsampleChartData({
      version: 1,
      type: "line",
      labels,
      series: [{ name: "Signal", values }],
    });
    expect(originalCount).toBe(1000);
    expect(data.labels.length).toBeLessThanOrEqual(MAX_RENDER_POINTS);
    expect(data.labels[0]).toBe("P0");
    expect(data.labels[data.labels.length - 1]).toBe("P999");
  });
});
