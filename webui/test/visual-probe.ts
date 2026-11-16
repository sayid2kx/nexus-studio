/**
 * Visual bug probe — renders each app surface in LIGHT mode and reports
 * the effective contrast of its own text, so hardcoded-dark surfaces with
 * light-theme text tokens are caught.
 *
 *   bun run test/visual-probe.ts
 */
import { chromium, type Browser } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const PORT = Number(process.env.NEXUS_UI_PORT ?? 3162);
const BASE_URL = `http://127.0.0.1:${PORT}`;
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit/visual");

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

const PROBE = () => {
  const parse = (c: string) => {
    const m = c.match(/rgba?\(([^)]+)\)/);
    if (!m) return null;
    const p = m[1].split(",").map((x) => parseFloat(x));
    return { r: p[0] ?? 0, g: p[1] ?? 0, b: p[2] ?? 0, a: p[3] === undefined ? 1 : p[3] };
  };
  const lum = (c: { r: number; g: number; b: number }) => {
    const f = (v: number) => {
      v /= 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  };
  const bgOf = (el: Element) => {
    let cur: Element | null = el;
    while (cur) {
      const cs = getComputedStyle(cur);
      const c = parse(cs.backgroundColor);
      if (c && c.a > 0.5) return { r: c.r, g: c.g, b: c.b };
      cur = cur.parentElement;
    }
    return null;
  };
  const out: any[] = [];
  for (const el of Array.from(document.querySelectorAll<HTMLElement>("p,span,div,button,li,label,td,th,code"))) {
    if (el.children.length > 0) continue;
    const text = (el.textContent ?? "").trim();
    if (!text || text.length < 3) continue;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === "hidden" || cs.opacity === "0") continue;
    // Gradient wordmarks paint via background-clip:text — the visible colour
    // is the gradient, not `color`.
    if (cs.webkitBackgroundClip === "text" || cs.backgroundClip === "text") continue;
    const fg = parse(cs.color);
    if (!fg || fg.a < 0.5) continue;
    const bg = bgOf(el);
    if (!fg || !bg) continue;
    const l1 = lum(fg);
    const l2 = lum(bg);
    const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    const size = parseFloat(cs.fontSize);
    const bold = Number(cs.fontWeight) >= 700;
    const min = size >= 24 || (size >= 18.66 && bold) ? 3 : 4.5;
    if (ratio < min) {
      out.push({
        ratio: Number(ratio.toFixed(2)),
        min,
        color: cs.color,
        bg: `rgb(${Math.round(bg.r)},${Math.round(bg.g)},${Math.round(bg.b)})`,
        size: Math.round(size * 10) / 10,
        text: text.slice(0, 48),
        cls: (el.className?.toString?.() ?? "").slice(0, 80),
      });
    }
  }
  return out;
};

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

  let browser: Browser | null = null;
  try {
    await waitForServer("http://127.0.0.1:7421/api/health", 60000);
    await waitForServer(BASE_URL, 60000);

    browser = await chromium.launch({
      executablePath: "/usr/bin/google-chrome",
      headless: true,
      args: ["--no-sandbox", "--disable-setuid-sandbox", "--force-color-profile=srgb"],
    });
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
    const page = await ctx.newPage();
    await page.goto(BASE_URL, { waitUntil: "domcontentloaded" });
    await page.waitForFunction(() => typeof (window as any).__nexus !== "undefined", { timeout: 20000 });

    const WELCOME = {
      type: "welcome",
      model: "gemini-flash-lite-latest",
      modelId: "gemini-flash-lite-latest",
      hasApiKey: true,
      mode: "code",
      modeIcon: "⚡",
      cwd: "/home/sayid2kx/Documents/nexus-rs",
      gitBranch: "master",
      contextFile: "AGENTS.md",
    };
    const CODEX_HTML = `<!DOCTYPE html><html><body style="font-family:system-ui;padding:24px"><h1>Sample Canvas</h1><p>Preview body.</p></body></html>`;

    const report: any = {};
    for (const theme of ["light", "dark"] as const) {
      await page.evaluate(
        ([t, w]) => {
          document.documentElement.setAttribute("data-theme", t as string);
          localStorage.setItem("nexus-theme", t as string);
          const win = window as any;
          win.__nexus.setState({ welcome: w });
        },
        [theme, WELCOME] as const
      );
      await page.waitForTimeout(700);

      const surfaces: Array<[string, () => Promise<void>]> = [
        [
          `${theme}-welcome`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.setState({ session: null }));
            await page.waitForTimeout(500);
          },
        ],
        [
          `${theme}-connecting`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.setState({ welcome: null }));
            await page.waitForTimeout(500);
            await page.screenshot({ path: path.join(SHOT_DIR, `${theme}-connecting.png`) });
            await page.evaluate((w) => (window as any).__nexus.setState({ welcome: w }), WELCOME);
            await page.waitForTimeout(300);
          },
        ],
        [
          `${theme}-codex-card`,
          async () => {
            await page.evaluate(
              (html) => {
                const win = window as any;
                const st = win.__nexus.getState();
                st.setCodexCode(html, "Sample Canvas", "html", true);
              },
              CODEX_HTML
            );
            await page.waitForTimeout(900);
          },
        ],
        [
          `${theme}-file-explorer`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.getState().setFileExplorerOpen(true));
            await page.waitForTimeout(700);
          },
        ],
        [
          `${theme}-transcript-search`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.getState().setFileExplorerOpen(false));
            await page.waitForTimeout(300);
            await page.evaluate(() => (window as any).__nexus.getState().setSearchBarOpen(true));
            await page.waitForTimeout(500);
          },
        ],
        [
          `${theme}-permission-gate`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.getState().setSearchBarOpen(false));
            await page.waitForTimeout(300);
            await page.evaluate(() =>
              (window as any).__nexus.setState({
                permission: {
                  id: "perm-1",
                  tool: "run_command",
                  action: "destructive",
                  target: "cargo test --bin nexus-server",
                  preview: "Running unit test harness for nexus-server binary…",
                },
              })
            );
            await page.waitForTimeout(600);
          },
        ],
        [
          `${theme}-question-sheet`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.setState({ permission: null }));
            await page.waitForTimeout(300);
            await page.evaluate(() =>
              (window as any).__nexus.setState({
                question: {
                  id: "q-1",
                  header: "Deployment target",
                  question: "Where should this land?",
                  options: ["Staging", "Production", "Canary"],
                  multi: false,
                },
              })
            );
            await page.waitForTimeout(600);
          },
        ],
        [
          `${theme}-shortcuts-modal`,
          async () => {
            await page.evaluate(() => (window as any).__nexus.setState({ question: null }));
            await page.waitForTimeout(300);
            await page.evaluate(() => (window as any).__nexus.getState().setShortcutsModalOpen(true));
            await page.waitForTimeout(600);
          },
        ],
      ];

      for (const [name, open] of surfaces) {
        await open();
        await page.screenshot({ path: path.join(SHOT_DIR, `${name}.png`) });
        const issues = await page.evaluate(PROBE);
        report[name] = issues;
        console.log(`\n── ${name} ── ${issues.length} contrast issue(s)`);
        for (const i of issues.slice(0, 8)) {
          console.log(
            `   ${i.ratio}:1 (needs ${i.min}) ${i.color} on ${i.bg} ${i.size}px "${i.text}"  .${i.cls.slice(0, 55)}`
          );
        }
      }
    }

    fs.writeFileSync(path.join(SHOT_DIR, "contrast.json"), JSON.stringify(report, null, 2));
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
