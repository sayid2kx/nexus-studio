import { describe, expect, test } from "bun:test";
import { parseChartData } from "../components/InteractiveChart";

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
});
