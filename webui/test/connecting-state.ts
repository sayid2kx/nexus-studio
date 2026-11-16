/**
 * Focused check: with the event stream blocked (backend never delivers a
 * session or welcome payload), the transcript must NOT be a blank void —
 * it shows the connecting hero.
 *
 *   bun run test/connecting-state.ts
 */
import { chromium } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const PORT = Number(process.env.NEXUS_UI_PORT ?? 3163);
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
    await page.waitForTimeout(1200);

    // The app boots against the live backend; now drop the session payload
    // (the state a reconnect or a session reset can produce) and confirm the
    // transcript shows the connecting hero instead of a blank void.
    await page.evaluate(() => {
      const w = window as any;
      w.__nexus.setState({ session: null, welcome: null });
    });
    await page.waitForTimeout(800);

    const state = await page.evaluate(() => {
      const w = window as any;
      const st = w.__nexus.getState();
      return {
        hasSession: st.session !== null,
        hasWelcome: st.welcome !== null,
        text: (document.querySelector("#transcript-scroll")?.textContent ?? "").trim().slice(0, 220),
      };
    });

    await page.screenshot({ path: path.join(SHOT_DIR, "connecting-blocked-stream.png") });

    console.log("session present :", state.hasSession);
    console.log("welcome present :", state.hasWelcome);
    console.log("transcript text :", state.text.replace(/\s+/g, " "));

    if (state.text.length < 20) {
      console.error("\n✗ FAIL: transcript is a blank void with no stream payload");
      process.exitCode = 1;
    } else if (!/Connecting to Nexus/i.test(state.text)) {
      console.error("\n✗ FAIL: transcript does not show the connecting hero");
      process.exitCode = 1;
    } else {
      console.log("\n✓ PASS: transcript shows the connecting hero (never a blank void)");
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
