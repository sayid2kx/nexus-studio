import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import { scanFences, VISUAL_LANGS } from "../lib/fences";
import { downsampleChartData, MAX_RENDER_POINTS, parseChartData } from "../lib/chart";
import { parseLooseJson } from "../lib/loose-json";
import { computeDcf } from "../lib/dcf";

const FIXTURES_DIR = path.resolve(__dirname, "./fixtures/model-outputs");

describe("golden model output corpus", () => {
  const providers = ["gemini", "openai", "anthropic"];

  for (const provider of providers) {
    test(`parses and normalizes all visual fences for ${provider}`, () => {
      const md = fs.readFileSync(path.join(FIXTURES_DIR, provider, "sample.md"), "utf8");
      const fences = scanFences(md);
      expect(fences.length).toBeGreaterThan(0);

      for (const fence of fences) {
        expect(fence.open).toBe(false);
        expect(VISUAL_LANGS.has(fence.lang)).toBe(true);

        if (fence.lang.startsWith("chart") || fence.lang === "dataviz") {
          const parsed = parseChartData(fence.body);
          expect(parsed).not.toBeNull();
          expect(parsed!.labels.length).toBeGreaterThan(0);
          expect(parsed!.series.length).toBeGreaterThan(0);
          expect(parsed!.version).toBe(1);
        } else if (fence.lang === "kpi") {
          const parsed = parseLooseJson<Array<{ label: string; value: unknown }>>(fence.body);
          expect(parsed.ok).toBe(true);
        } else if (fence.lang === "finance") {
          const parsed = parseLooseJson<{ revenue: number; discount: number; terminal: number }>(fence.body);
          expect(parsed.ok).toBe(true);
          if (parsed.ok) {
            const dcf = computeDcf({
              revenue: parsed.value.revenue,
              growth: 25,
              margin: 20,
              discount: parsed.value.discount,
              terminal: parsed.value.terminal,
            });
            expect(Number.isFinite(dcf.enterpriseValue)).toBe(true);
          }
        } else if (fence.lang === "mermaid") {
          expect(fence.body.trim().length).toBeGreaterThan(10);
        }
      }
    });
  }

  test("downsamples and normalizes 1000-point chart within time budget", () => {
    const start = performance.now();
    const raw = JSON.stringify({
      type: "line",
      labels: Array.from({ length: 1000 }, (_, i) => `L${i}`),
      series: [{ name: "Metric", values: Array.from({ length: 1000 }, (_, i) => i * 1.5) }],
    });
    const parsed = parseChartData(raw)!;
    const { data } = downsampleChartData(parsed);
    const elapsedMs = performance.now() - start;
    expect(data.labels.length).toBeLessThanOrEqual(MAX_RENDER_POINTS);
    expect(elapsedMs).toBeLessThan(100);
  });
});
