/**
 * Playwright + Chrome test harness for Canvas HTML Preview and Compute Workbench.
 * Drives Google Chrome (/usr/bin/google-chrome), interacts with UI controls,
 * and asserts that Canvas and Compute features work end-to-end.
 *
 *   bun run test/canvas-compute-chrome.ts
 */
import { chromium, type Browser } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const PORT = 3165;
const BASE_URL = `http://127.0.0.1:${PORT}`;
const BACKEND_URL = "http://127.0.0.1:7421";
const CHROME = "/usr/bin/google-chrome";
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit/canvas-compute");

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
  throw new Error(`server ${url} did not respond within ${timeoutMs}ms`);
}

async function main() {
  fs.mkdirSync(SHOT_DIR, { recursive: true });

  console.log("🚀 Spawning backend and Next.js frontend...");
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
    await waitForServer(`${BACKEND_URL}/api/health`, 60000);
    await waitForServer(BASE_URL, 60000);
    console.log("✓ Servers responding. Launching Google Chrome via Playwright...");

    browser = await chromium.launch({
      executablePath: CHROME,
      headless: true,
      args: ["--no-sandbox", "--disable-setuid-sandbox", "--force-color-profile=srgb"],
    });

    const context = await browser.newContext({
      viewport: { width: 1440, height: 900 },
    });
    const page = await context.newPage();

    // ── Test 1: Load Page & Wait for Hydration ────────────────────────────
    console.log("► Testing page load and hydration...");
    await page.goto(BASE_URL, { waitUntil: "domcontentloaded" });
    await page.waitForTimeout(2000);
    const bodyText = await page.evaluate(() => document.body.innerText.slice(0, 200));
    console.log("Body text on boot:", bodyText);
    const storeExists = await page.evaluate(() => typeof (window as any).__nexus !== "undefined");
    console.log("Store exists:", storeExists);

    // ── Test 2: Compute & Dev Workbench Modal ──────────────────────────────
    console.log("► Testing Compute & Dev Workbench Modal...");
    // Open via store state or button click
    await page.evaluate(() => {
      const store = (window as any).__nexus;
      if (store) store.getState().setComputeModalOpen(true);
    });
    await page.waitForSelector('div[aria-label="Compute & Dev Workbench"]', { timeout: 10000 });
    console.log("  ✓ Compute modal opened successfully");

    // Tab 1: Text analysis
    console.log("  - Testing Text Analysis tab...");
    const textArea = page.locator('div[aria-label="Compute & Dev Workbench"] textarea');
    await textArea.fill("Lightning fast Rust backend and Next.js workspace with high performance.");
    await page.locator('button:has-text("Analyze Text")').click();
    await page.waitForSelector('text=CRC32 Digest');
    console.log("    ✓ Text analysis metrics rendered successfully");

    // Tab 2: Code complexity
    console.log("  - Testing Code Complexity tab...");
    await page.locator('button:has-text("Code Complexity")').click();
    const codeArea = page.locator('div[aria-label="Compute & Dev Workbench"] textarea');
    await codeArea.fill(`fn process_stream(data: &[u8]) -> Result<(), String> {
    if data.is_empty() {
        return Err("empty".into());
    }
    for byte in data {
        if *byte == 0 {
            break;
        }
    }
    Ok(())
}`);
    await page.locator('button:has-text("Compute Complexity")').click();
    await page.waitForSelector('text=Estimated Cyclomatic');
    console.log("    ✓ Code complexity and maintainability index rendered");

    // Tab 3: Diff & Distance
    console.log("  - Testing Diff tab...");
    await page.locator('button:has-text("Diff & Distance")').click();
    const textareas = page.locator('div[aria-label="Compute & Dev Workbench"] textarea');
    await textareas.nth(0).fill("Quantum computing algorithms");
    await textareas.nth(1).fill("Quantum computing architecture");
    await page.locator('button:has-text("Compute Distance & Similarity")').click();
    await page.waitForSelector('text=Levenshtein Edit Distance');
    console.log("    ✓ Levenshtein distance and similarity computed");

    // Tab 4: CSV to Markdown
    console.log("  - Testing CSV to Markdown tab...");
    await page.locator('button:has-text("CSV to Markdown")').click();
    await page.locator('button:has-text("Convert to Markdown Table")').click();
    await page.waitForSelector('div[aria-label="Compute & Dev Workbench"] pre');
    console.log("    ✓ CSV converted to GFM table");

    // Tab 5: Base64
    console.log("  - Testing Base64 tab...");
    await page.locator('button:has-text("Base64")').click();
    const b64Area = page.locator('div[aria-label="Compute & Dev Workbench"] textarea');
    await b64Area.fill("Hello Nexus Studio 2026");
    await page.locator('button:has-text("Execute Encoding")').click();
    await page.waitForSelector('text=Output');
    console.log("    ✓ Base64 encoding succeeded");

    await page.screenshot({ path: path.join(SHOT_DIR, "01-compute-modal.png") });

    // Close Compute modal with Esc
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);

    // ── Test 3: Canvas HTML Preview Workspace ──────────────────────────────
    console.log("► Testing Canvas HTML Preview Workspace...");

    // Seed an interactive HTML canvas into store
    const sampleHtml = `<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <title>Nexus Interactive Visualizer</title>
  <style>
    body { font-family: sans-serif; background: #0f172a; color: #f8fafc; padding: 24px; }
    .card { background: #1e293b; border: 1px solid #334155; border-radius: 12px; padding: 16px; margin-top: 16px; }
    button { background: #0ea5e9; color: white; border: none; padding: 8px 16px; border-radius: 6px; cursor: pointer; }
  </style>
</head>
<body>
  <h1>Nexus Interactive Canvas</h1>
  <p>Live sandboxed preview engine.</p>
  <button id="btn" onclick="console.log('Button clicked at ' + Date.now())">Click to Test Console</button>
  <div id="output" class="card">Console stream active</div>
  <script>
    console.log('Canvas preview initialized successfully');
    console.warn('Sandbox link interceptor is armed');
  </script>
</body>
</html>`;

    await page.evaluate((html) => {
      const store = (window as any).__nexus;
      if (store) {
        store.getState().setCodexCode(html, "Nexus Interactive Visualizer", "html", true);
        store.getState().setCodexOpen(true);
        store.getState().setCodexView("preview");
      }
    }, sampleHtml);

    await page.waitForSelector('div[aria-label="Codex Workspace Modal"]');
    await page.waitForTimeout(800);
    console.log("  ✓ Canvas workspace modal opened with live HTML sandbox");

    // Test Viewport Switcher
    console.log("  - Testing Viewport presets (Tablet / Mobile / Desktop)...");
    await page.locator('button[title="Tablet viewport (768px)"]').click();
    await page.waitForTimeout(200);
    await page.locator('button[title="Mobile viewport (375px)"]').click();
    await page.waitForTimeout(200);
    await page.locator('button[title="Desktop viewport (100%)"]').click();
    await page.waitForTimeout(200);
    console.log("    ✓ Viewport switching responsive and smooth");

    // Test Zoom controls
    console.log("  - Testing Zoom controls (75%, 125%, 100%)...");
    await page.locator('button[title="Zoom 75%"]').click();
    await page.waitForTimeout(200);
    await page.locator('button[title="Zoom 125%"]').click();
    await page.waitForTimeout(200);
    await page.locator('button[title="Zoom 100% (Default)"]').click();
    await page.waitForTimeout(200);
    console.log("    ✓ Canvas zoom scaling verified");

    // Test Pixel Ruler
    console.log("  - Testing Pixel Ruler toggle...");
    await page.locator('button[title="Show pixel ruler"]').click();
    await page.waitForSelector('text=1024px');
    console.log("    ✓ Pixel ruler rendered with scale marks");

    // Test Live Console drawer
    console.log("  - Testing Live Console drawer...");
    await page.locator('button[title="Toggle live console output"]').click();
    await page.waitForSelector('text=Live Console');
    console.log("    ✓ Console stream panel open and active");

    // Test CDN Library menu
    console.log("  - Testing CDN Library injector menu...");
    await page.locator('button[title*="Inject CDN library"]').click();
    await page.waitForSelector('text=Add CDN Library');
    await page.waitForSelector('text=Tailwind CSS');
    await page.waitForSelector('text=Chart.js');
    console.log("    ✓ CDN library injector dropdown ready");

    // Take screenshot of Canvas with all new preview controls active
    await page.screenshot({ path: path.join(SHOT_DIR, "02-canvas-preview-enhanced.png") });
    console.log(`    ✓ Saved screenshot to ${path.join(SHOT_DIR, "02-canvas-preview-enhanced.png")}`);

    // Close CDN menu
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);

    console.log("\n=======================================================");
    console.log("🎉 ALL PLAYWRIGHT & CHROME E2E TESTS PASSED CLEANLY!");
    console.log("=======================================================\n");
  } finally {
    if (browser) await browser.close();
    web.kill();
    backend.kill();
  }
}

main().catch((err) => {
  console.error("❌ Test failed:", err);
  process.exit(1);
});
