import { describe, expect, test, beforeEach } from "bun:test";
import { renderMermaid, resetMermaidRuntimeForTests, themeVars, type MermaidLike } from "../lib/mermaid-runtime";

describe("mermaid-runtime", () => {
  beforeEach(() => {
    resetMermaidRuntimeForTests();
  });

  test("serializes concurrent renders and recovers after an error", async () => {
    let active = 0;
    let maxActive = 0;
    let initCalls = 0;

    const fakeMermaid: MermaidLike = {
      initialize() {
        initCalls += 1;
      },
      async render(id, text) {
        active += 1;
        maxActive = Math.max(maxActive, active);
        await new Promise((r) => setTimeout(r, 10));
        active -= 1;
        if (text.includes("BAD")) {
          throw new Error(`syntax error in ${id}`);
        }
        return { svg: `<svg data-id="${id}">${text}</svg>` };
      },
    };

    const p1 = renderMermaid("flowchart TD\nA-->B", "dark", async () => fakeMermaid);
    const p2 = renderMermaid("BAD_SYNTAX", "dark", async () => fakeMermaid);
    const p3 = renderMermaid("flowchart TD\nC-->D", "dark", async () => fakeMermaid);

    const [r1, r2, r3] = await Promise.allSettled([p1, p2, p3]);
    expect(maxActive).toBe(1);
    expect(initCalls).toBe(1);
    expect(r1.status).toBe("fulfilled");
    expect(r2.status).toBe("rejected");
    expect(r3.status).toBe("fulfilled");
  });

  test("re-initializes and updates SVG fill colors when theme changes", async () => {
    let currentFill = "#006E9A";
    const fakeMermaid: MermaidLike = {
      initialize(cfg) {
        const vars = cfg.themeVariables as Record<string, string>;
        currentFill = vars.primaryColor;
      },
      async render(_id, text) {
        return { svg: `<svg fill="${currentFill}">${text}</svg>` };
      },
    };

    const lightSvg = await renderMermaid("graph LR\nA-->B", "light", async () => fakeMermaid);
    const darkSvg = await renderMermaid("graph LR\nA-->B", "dark", async () => fakeMermaid);
    expect(lightSvg).toContain(themeVars("light").primaryColor);
    expect(darkSvg).toContain(themeVars("dark").primaryColor);
    expect(lightSvg).not.toBe(darkSvg);
  });

  test("caches identical theme+code renders and respects LRU(50)", async () => {
    let renderCalls = 0;
    const fakeMermaid: MermaidLike = {
      initialize() {},
      async render(_id, text) {
        renderCalls += 1;
        return { svg: `<svg>${text}</svg>` };
      },
    };

    await renderMermaid("graph TD\nX-->Y", "light", async () => fakeMermaid);
    await renderMermaid("graph TD\nX-->Y", "light", async () => fakeMermaid);
    expect(renderCalls).toBe(1);

    // Fill cache past 50 entries to evict the oldest ("graph TD\nX-->Y")
    for (let i = 0; i < 50; i++) {
      await renderMermaid(`graph TD\nN${i}-->M${i}`, "light", async () => fakeMermaid);
    }
    expect(renderCalls).toBe(51);

    await renderMermaid("graph TD\nX-->Y", "light", async () => fakeMermaid);
    expect(renderCalls).toBe(52);
  });
});
