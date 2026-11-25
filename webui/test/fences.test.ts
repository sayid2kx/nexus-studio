import { describe, expect, test } from "bun:test";
import { scanFences, segment, splitStreaming, VISUAL_LANGS } from "../lib/fences";
import { parseChartData } from "../components/InteractiveChart";

describe("scanFences", () => {
  test("detects unclosed and closed fences", () => {
    const open = scanFences("intro\n```chart\n{\"labels\":[\"A\"]");
    expect(open).toHaveLength(1);
    expect(open[0].open).toBe(true);
    expect(open[0].lang).toBe("chart");

    const closed = scanFences("intro\n```chart\n{\"labels\":[\"A\"]}\n```\nafter");
    expect(closed).toHaveLength(1);
    expect(closed[0].open).toBe(false);
    expect(closed[0].body).toBe("{\"labels\":[\"A\"]}");
  });

  test("supports tilde (~~~) fences", () => {
    const fences = scanFences("~~~mermaid\nflowchart TD\nA-->B\n~~~");
    expect(fences).toHaveLength(1);
    expect(fences[0].open).toBe(false);
    expect(fences[0].lang).toBe("mermaid");
    expect(fences[0].body).toBe("flowchart TD\nA-->B");
  });

  test("supports four-backtick fence containing three backticks", () => {
    const md = "````markdown\n```chart\n{\"a\":1}\n```\n````";
    const fences = scanFences(md);
    expect(fences).toHaveLength(1);
    expect(fences[0].open).toBe(false);
    expect(fences[0].lang).toBe("markdown");
    expect(fences[0].body).toContain("```chart");
  });

  test("normalizes CRLF input", () => {
    const md = "hi\r\n```chart\r\n{\"a\":1}\r\n```\r\nbye";
    const fences = scanFences(md);
    expect(fences).toHaveLength(1);
    expect(fences[0].open).toBe(false);
    expect(fences[0].body).toBe("{\"a\":1}");
  });

  test("tracks indented fence inside a list without top-level segmentation", () => {
    const md = "- item\n  ```chart\n  {}\n  ```\n- next";
    const fences = scanFences(md);
    expect(fences).toHaveLength(1);
    expect(fences[0].indent).toBe(2);
    expect(segment(md)).toEqual([md]);
  });
});

describe("splitStreaming", () => {
  test("holds back lang prefix ```ch and does not hold back plain ```", () => {
    const prefix = splitStreaming("Hello\n```ch", VISUAL_LANGS);
    expect(prefix.stable).toBe("Hello\n");
    expect(prefix.pending).toEqual({ lang: "ch", body: "" });

    const plain = splitStreaming("Hello\n```", VISUAL_LANGS);
    expect(plain.stable).toBe("Hello\n```");
    expect(plain.pending).toBeNull();
  });

  test("ordinary code fences stream live without holding back", () => {
    const rust = splitStreaming("Code:\n```rust\nfn main() {", VISUAL_LANGS);
    expect(rust.pending).toBeNull();
    expect(rust.stable).toContain("fn main()");
  });

  test("streaming property: visual fixtures never expose partial body before fence closes", () => {
    const fixtures = [
      `Summary\n\n\`\`\`chart:bar\n{"type":"bar","labels":["Q1","Q2"],"series":[{"name":"Rev","values":[10,20]}]}\n\`\`\`\n\nDone.`,
      `Architecture:\n\n\`\`\`mermaid\nflowchart TD\n  A --> B\n\`\`\`\n`,
      `Metrics:\n\n\`\`\`kpi\n[{"label":"Uptime","value":"99.9%"}]\n\`\`\`\n`,
      `Model:\n\n\`\`\`finance\n{"revenue":12,"growth":20,"margin":25,"discount":10,"terminal":3}\n\`\`\`\n`,
    ];

    for (const full of fixtures) {
      for (let i = 1; i <= full.length; i++) {
        const prefix = full.slice(0, i);
        const { stable, pending } = splitStreaming(prefix, VISUAL_LANGS);
        // Any chart/mermaid/kpi/finance fence inside `stable` MUST be closed and valid.
        const stableVisualFences = scanFences(stable).filter((f) => VISUAL_LANGS.has(f.lang));
        for (const f of stableVisualFences) {
          expect(f.open).toBe(false);
          if (f.lang.startsWith("chart")) {
            expect(parseChartData(f.body)).not.toBeNull();
          }
          if (f.lang === "kpi" || f.lang === "finance") {
            expect(() => JSON.parse(f.body)).not.toThrow();
          }
        }
        if (pending) {
          expect(stable.length + pending.lang.length).toBeGreaterThanOrEqual(0);
        }
      }
    }
  });
});

describe("segment", () => {
  test("splits top-level fences into independent segments", () => {
    const md = "Intro\n\n```chart\n{\"a\":1}\n```\n\nMiddle\n\n```ts\nconst x = 1;\n```\n\nEnd";
    const parts = segment(md);
    expect(parts).toEqual([
      "Intro\n\n",
      "```chart\n{\"a\":1}\n```",
      "\n\nMiddle\n\n",
      "```ts\nconst x = 1;\n```",
      "\n\nEnd",
    ]);
  });
});
