import { describe, expect, test } from "bun:test";
import { parseLooseJson } from "../lib/loose-json";
import { parseChartData } from "../lib/chart";

describe("parseLooseJson", () => {
  test("parses strict JSON directly", () => {
    const res = parseLooseJson<{ a: number }>('{"a": 1}');
    expect(res).toEqual({ ok: true, value: { a: 1 } });
  });

  test("tolerates comments, trailing commas, single quotes, and unquoted keys", () => {
    const raw = `{
      // line comment
      type: 'line',
      labels: ['Q1', 'Q2',],
      /* block comment */
      series: [{ name: 'Revenue', values: [10, 20,], },],
    }`;
    const res = parseLooseJson<{ type: string; labels: string[] }>(raw);
    expect(res.ok).toBe(true);
    if (res.ok) {
      expect(res.value.type).toBe("line");
      expect(res.value.labels).toEqual(["Q1", "Q2"]);
    }

    const chart = parseChartData(raw);
    expect(chart).not.toBeNull();
    expect(chart?.type).toBe("line");
    expect(chart?.series[0]?.values).toEqual([10, 20]);
  });

  test("returns ok:false only when both strict and tolerant parsing fail", () => {
    const res = parseLooseJson("{ totally broken :: [");
    expect(res.ok).toBe(false);
    if (!res.ok) {
      expect(res.error.length).toBeGreaterThan(0);
    }
  });
});
