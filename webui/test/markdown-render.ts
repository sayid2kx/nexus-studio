/**
 * Regression: a valid GFM table must render as a <table>, not as raw
 * pipe text. `repairCompactPipeTables` used to split a valid delimiter
 * row, which made remark-gfm reject the whole block.
 *
 *   bun run test/markdown-render.ts
 */
import { chromium } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const PORT = Number(process.env.NEXUS_UI_PORT ?? 3164);
const BASE_URL = `http://127.0.0.1:${PORT}`;
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit/visual");

const RICH_MD = `| Microservice | Language | RPS Throughput | P99 Latency | Status |
| :--- | :--- | :--- | :--- | :--- |
| Core SSE Bus | Rust | 145,000 | 0.8ms | Healthy |
| UI Renderer | TypeScript | 32,000 | 1.2ms | Healthy |
| Telemetry Relay | Go | 88,000 | 1.0ms | Healthy |
| Session Vault | Rust | 54,000 | 0.9ms | Healthy |
`;

async function waitForServer(url: string, timeoutMs = 45000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(url);
      if (res.status < 500) return;
    } catch {
      /* retry */
    }
    await new Promise((r) => setTimeout(r, 400));
  }
  throw new Error(`server ${url} did not respond`);
}

async function main() {
  fs.mkdirSync(SHOT_DIR, { recursive: true });
  const backend: ChildProcess = spawn("cargo", ["run", "--quiet", "--bin", "nexus-server"], {
    cwd: path.resolve(__dirname, "../.."),
    stdio: "pipe",
  });
  const web: ChildProcess = spawn("bun", ["run", "next", "start", "-p", String(PORT)], {
    cwd: path.resolve(__dirname, ".."),
    stdio: "pipe",
  });

  let browser = null;
  try {
    await waitForServer("http://127.0.0.1:7421/api/health", 60000);
    await waitForServer(BASE_URL, 60000);

    browser = await chromium.launch({
      executablePath: "/usr/bin/google-chrome",
      headless: true,
      args: ["--no-sandbox", "--disable-setuid-sandbox", "--force-color-profile=srgb"],
    });
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await ctx.newPage();
    await page.goto(BASE_URL, { waitUntil: "domcontentloaded" });
    await page.waitForFunction(() => typeof (window as any).__nexus !== "undefined", { timeout: 20000 });
    await page.waitForTimeout(1000);

    await page.evaluate((md) => {
      const w = window as any;
      const st = w.__nexus.getState();
      const base = st.session ?? {
        sessionId: "md-session",
        sessionTitle: "Table render",
        model: "gemini-flash-lite-latest",
        modelName: "Gemini Flash Lite Latest",
        mode: "code",
        modeName: "Coding",
        tokensUsed: 100,
        contextWindow: 1048576,
        busy: false,
        planRunning: false,
        autoMode: true,
        hasApiKey: true,
        cwd: "/workspace",
        historyBefore: 0,
        historyHasMore: false,
        history: [],
      };
      w.__nexus.setState({
        session: {
          ...base,
          history: [
            {
              type: "message",
              id: "md1",
              role: "assistant",
              content: md,
              timestamp: "2026-11-16T10:00:00Z",
              isStreaming: false,
              toolCalls: [],
              attachments: [],
            },
          ],
        },
      });
    }, RICH_MD);

    await page.waitForTimeout(1200);
    await page.screenshot({ path: path.join(SHOT_DIR, "markdown-table.png") });

    const result = await page.evaluate(() => {
      const table = document.querySelector("#transcript-scroll table");
      const text = (document.querySelector("#transcript-scroll")?.textContent ?? "").trim();
      return {
        hasTable: !!table,
        columns: table ? table.querySelectorAll("thead th").length : 0,
        bodyRows: table ? table.querySelectorAll("tbody tr").length : 0,
        leakedPipes: text.includes("|---"),
        text: text.slice(0, 120).replace(/\s+/g, " "),
      };
    });

    console.log("renders as <table> :", result.hasTable);
    console.log("columns            :", result.columns);
    console.log("body rows          :", result.bodyRows);
    console.log("raw '|---' leaked  :", result.leakedPipes);
    console.log("text               :", result.text);

    const ok = result.hasTable && result.columns === 5 && result.bodyRows === 4 && !result.leakedPipes;
    if (!ok) {
      console.error("\n✗ FAIL: the markdown table did not render as a table");
      process.exitCode = 1;
    } else {
      console.log("\n✓ PASS: the markdown table renders as a 5×4 table");
    }
  } finally {
    if (browser) await browser.close();
    web.kill("SIGTERM");
    backend.kill("SIGTERM");
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
