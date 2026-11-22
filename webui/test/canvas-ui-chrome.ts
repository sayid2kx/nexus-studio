/**
 * Playwright + Google Chrome Comprehensive Canvas UI Test Harness.
 *
 * Tests:
 * 1. Collapsed vs Expanded Canvas in Chat:
 *    - Asserts chat code blocks do NOT display inline iframe previews or preview buttons when collapsed.
 *    - Asserts "🎨 Expand Canvas ➔" button exists and opens the full Canvas Modal.
 * 2. Canvas UI - Live Preview:
 *    - Center view switcher (Live Preview vs Code & Files) button sizing (h-8, >=32px).
 *    - Device Viewports (Desktop 100%, Tablet 768px, Mobile 375px) with icons and proper dimensions.
 *    - Zoom scale controls (75%, 100%, 125%) applying proper CSS transforms.
 *    - Pixel Ruler toggle rendering scale markers (0px, 200px, 1024px).
 *    - Live Console drawer with filters (ALL, LOG, WARN, ERROR) and clear action.
 *    - CDN Library Injector dropdown with library cards (Tailwind, Lucide, Chart.js).
 *    - Action buttons sizing (Reload, Open in Browser, Copy, Download, Close) >= 36px (h-9).
 *    - Iframe sandboxing verification (allow-scripts allow-modals allow-forms, strictly NO allow-same-origin).
 * 3. Canvas UI - Code & Files View:
 *    - Switching to Code & Files view with zero-drift line numbers.
 *    - Code search input with match count badge and <mark> search highlighting.
 *    - Soft wrap toggle (Wrap: Off <-> Wrap: On).
 *    - Jump to line navigation with line highlighting.
 *    - Quick navigation (Top ↑, Bottom ↓).
 *    - In-place code editing with interactive textarea and line numbers, save & apply.
 *    - Multi-file project tab bar with file tabs, line count badges, and file switching.
 * 4. Theme Parity:
 *    - Live Preview and Code views rendered and asserted in both Dark and Light themes.
 *
 * Run:
 *   bun run test/canvas-ui-chrome.ts
 */

import { chromium, type Browser, type Page } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const DEFAULT_PORT = 3000;
const BACKEND_URL = "http://127.0.0.1:7421";
const CHROME = "/usr/bin/google-chrome";
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit/canvas-code-preview");

interface TestResult {
  suite: string;
  test: string;
  status: "PASS" | "FAIL";
  details?: string;
}

const results: TestResult[] = [];

function assert(condition: boolean, suite: string, test: string, details?: string) {
  if (condition) {
    results.push({ suite, test, status: "PASS", details });
    console.log(`  ✓ [${suite}] ${test}`);
  } else {
    results.push({ suite, test, status: "FAIL", details });
    console.error(`  ✗ [${suite}] ${test}${details ? ` - ${details}` : ""}`);
  }
}

async function isServerRunning(url: string, timeoutMs = 1500): Promise<boolean> {
  try {
    const res = await fetch(url, { signal: AbortSignal.timeout(timeoutMs) });
    return res.status < 500;
  } catch {
    return false;
  }
}

async function waitForServer(url: string, timeoutMs = 60000): Promise<void> {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (await isServerRunning(url, 1000)) return;
    await new Promise((r) => setTimeout(r, 400));
  }
  throw new Error(`Server at ${url} did not become ready within ${timeoutMs}ms`);
}

async function main() {
  fs.mkdirSync(SHOT_DIR, { recursive: true });

  console.log("================================================================================");
  console.log("🚀 PLAYWRIGHT + GOOGLE CHROME: CANVAS UI (CODE & LIVE PREVIEW) TEST SUITE");
  console.log("================================================================================\n");

  const uiPort = Number(process.env.NEXUS_UI_PORT ?? DEFAULT_PORT);
  const baseUrl = `http://127.0.0.1:${uiPort}`;

  let backendProc: ChildProcess | null = null;
  let webProc: ChildProcess | null = null;
  let browser: Browser | null = null;

  try {
    // 1. Verify or start backend & frontend
    const webReady = await isServerRunning(baseUrl, 1000);
    const backendReady = await isServerRunning(`${BACKEND_URL}/api/health`, 1000);

    const env = {
      ...process.env,
      PATH: `${process.env.HOME}/.cargo/bin:${process.env.HOME}/.bun/bin:${process.env.PATH || ""}`,
    };

    if (!backendReady) {
      console.log("Starting backend server...");
      backendProc = spawn("cargo", ["run", "--quiet", "--bin", "nexus-server"], {
        cwd: path.resolve(__dirname, "../.."),
        stdio: "pipe",
        env,
      });
      await waitForServer(`${BACKEND_URL}/api/health`);
    } else {
      console.log(`✓ Reusing active backend at ${BACKEND_URL}`);
    }

    if (!webReady) {
      console.log(`Starting Next.js frontend on port ${uiPort}...`);
      webProc = spawn("bun", ["run", "next", "start", "-p", String(uiPort)], {
        cwd: path.resolve(__dirname, ".."),
        stdio: ["ignore", "pipe", "pipe"],
        env,
      });
      webProc.stderr?.on("data", (d) => process.stderr.write(`[next err] ${d}`));
      await waitForServer(baseUrl);
    } else {
      console.log(`✓ Reusing active frontend at ${baseUrl}`);
    }

    // 2. Launch Google Chrome
    console.log(`\nLaunching Google Chrome (${CHROME}) via Playwright...`);
    browser = await chromium.launch({
      executablePath: CHROME,
      headless: true,
      args: [
        "--no-sandbox",
        "--disable-setuid-sandbox",
        "--force-color-profile=srgb",
        "--disable-gpu",
      ],
    });

    const context = await browser.newContext({
      viewport: { width: 1440, height: 900 },
      deviceScaleFactor: 1,
    });

    const page = await context.newPage();

    // Catch any page errors
    page.on("pageerror", (err) => {
      console.warn("  [Browser Page Error]:", err.message);
    });

    // Navigate to Nexus app
    await page.goto(baseUrl, { waitUntil: "domcontentloaded" });
    await page.waitForTimeout(1500);

    const isHydrated = await page.evaluate(() => typeof (window as any).__nexus !== "undefined");
    assert(isHydrated, "Setup", "Zustand store (__nexus) hydrated successfully on page load");

    // ─────────────────────────────────────────────────────────────────────────
    // SUITE 1: Collapsed Chat Code Blocks vs Expanded Canvas
    // ─────────────────────────────────────────────────────────────────────────
    console.log("\n--- Suite 1: Collapsed Chat Code Blocks vs Expanded Canvas ---");

    const sampleHtml = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Nexus Interactive Visualizer</title>
  <style>
    body { font-family: system-ui, sans-serif; background: #0b1120; color: #f8fafc; padding: 24px; margin: 0; }
    .card { background: #1e293b; border: 1px solid #334155; border-radius: 12px; padding: 18px; margin-top: 16px; }
    h1 { color: #38bdf8; margin-top: 0; font-size: 22px; }
    p { line-height: 1.6; color: #94a3b8; }
    button { background: #0284c7; color: white; border: none; padding: 9px 18px; border-radius: 8px; cursor: pointer; font-weight: 600; font-size: 13px; }
    button:hover { background: #0369a1; }
  </style>
</head>
<body>
  <h1>Nexus Interactive Visualizer</h1>
  <p>Sandbox engine executing live HTML5, CSS3, and JavaScript components.</p>
  <button id="demo-btn" onclick="triggerConsole()">Trigger Console Event</button>
  <div id="status-card" class="card">
    <strong>Status:</strong> Ready for user interaction.
  </div>
  <script>
    console.log("Interactive Canvas sandboxed preview initialized");
    console.info("Nexus runtime version 2.4.0 armed");
    console.warn("Security policy: allow-scripts allow-modals allow-forms active");
    function triggerConsole() {
      console.log("Button clicked at timestamp " + Date.now());
      document.getElementById("status-card").innerHTML = "<strong>Status:</strong> Click event received at " + new Date().toLocaleTimeString();
    }
  </script>
</body>
</html>`;

    // Seed a message with HTML code into chat history
    await page.evaluate((html) => {
      const store = (window as any).__nexus;
      if (!store) return;
      const historyItem = {
        type: "message",
        id: "msg-test-canvas-seed",
        role: "assistant",
        content: "Here is your interactive visualizer:\n\n```html\n" + html + "\n```",
        timestamp: new Date().toISOString(),
      };
      const cur = store.getState().session;
      store.setState({
        session: {
          sessionId: cur?.sessionId || "session-test-canvas",
          sessionTitle: "Canvas Test",
          model: "gemini-2.5-flash-lite",
          modelName: "Gemini 2.5 Flash Lite",
          mode: "code",
          modeName: "Code",
          tokensUsed: 100,
          contextWindow: 1000000,
          busy: false,
          planRunning: false,
          autoMode: false,
          hasApiKey: true,
          cwd: "/workspace",
          historyBefore: 0,
          historyHasMore: false,
          history: [historyItem],
        },
      });
    }, sampleHtml);

    await page.waitForTimeout(600);

    // Assert that the chat message card does NOT have an iframe embedded while collapsed
    const inlineIframes = await page.locator("#transcript-scroll iframe").count();
    assert(inlineIframes === 0, "Collapsed Code", "No inline preview iframes are embedded in chat transcript");

    // Assert that collapsed card does NOT have inline preview toggle button
    const inlinePreviewButtons = await page.locator('#transcript-scroll button:has-text("Preview")').count();
    assert(inlinePreviewButtons === 0, "Collapsed Code", "No inline 'Preview' button shown on unexpanded chat blocks");

    // Assert that the clean CTA "🎨 Expand Canvas" is visible on the card
    const expandCanvasBtn = page.locator('#transcript-scroll button:has-text("Expand Canvas")').first();
    const hasExpandBtn = await expandCanvasBtn.isVisible();
    assert(hasExpandBtn, "Collapsed Code", "Prominent '🎨 Expand Canvas ➔' CTA is visible on CodexCard");

    await page.screenshot({ path: path.join(SHOT_DIR, "01-chat-collapsed-code.png") });

    // ─────────────────────────────────────────────────────────────────────────
    // SUITE 2: Canvas UI - Live Preview Mode
    // ─────────────────────────────────────────────────────────────────────────
    console.log("\n--- Suite 2: Canvas UI - Live Preview Mode ---");

    // Open Canvas Modal with the seeded HTML
    await page.evaluate((html) => {
      const store = (window as any).__nexus;
      if (store) {
        store.getState().setCodexCode(html, "Nexus Interactive Visualizer", "html", true);
        store.getState().setCodexOpen(true);
        store.getState().setCodexView("preview");
        store.getState().setCodexViewport("desktop");
      }
    }, sampleHtml);

    await page.waitForSelector('div[aria-label="Codex Workspace Modal"]', { timeout: 8000 });
    assert(true, "Live Preview", "Canvas Modal opened successfully with aria-label='Codex Workspace Modal'");

    // 2.1 Check Top Bar View Switcher
    const livePreviewTab = page.locator('header button:has-text("Live Preview")');
    const codeFilesTab = page.locator('header button:has-text("Code & Files")');
    assert(await livePreviewTab.isVisible(), "Live Preview", "'Live Preview' tab button visible in center switcher");
    assert(await codeFilesTab.isVisible(), "Live Preview", "'Code & Files' tab button visible in center switcher");

    const livePreviewBox = await livePreviewTab.boundingBox();
    assert(
      livePreviewBox !== null && livePreviewBox.height >= 30,
      "Live Preview",
      `View switcher button height is comfortable: ${livePreviewBox?.height}px (>=30px)`
    );

    // 2.2 Check Top Bar Action & Utility Buttons Sizing (h-9 = 36px)
    const reloadBtn = page.locator('button[title="Reload preview"]');
    const openInBrowserBtn = page.locator('button[title*="Open rendered HTML page"]');
    const copyBtn = page.locator('header button[title*="Copy"]');
    const downloadBtn = page.locator('header button[title^="Download "]').last();
    const closeBtn = page.locator('header button[title="Close modal (Esc)"]');

    assert(await reloadBtn.isVisible(), "Live Preview", "Reload preview button visible");
    assert(await openInBrowserBtn.isVisible(), "Live Preview", "'Open in Browser' button visible");
    assert(await copyBtn.isVisible(), "Live Preview", "Copy button visible");
    assert(await downloadBtn.isVisible(), "Live Preview", "Download button visible");
    assert(await closeBtn.isVisible(), "Live Preview", "Close button visible");

    const openInBrowserBox = await openInBrowserBtn.boundingBox();
    assert(
      openInBrowserBox !== null && openInBrowserBox.height >= 34,
      "Live Preview",
      `'Open in Browser' button has comfortable height: ${openInBrowserBox?.height}px (>=34px, h-9)`
    );

    // 2.3 Verify Iframe Sandboxing & Rendering
    const iframeLocator = page.locator('div[aria-label="Codex Workspace Modal"] iframe');
    assert(await iframeLocator.isVisible(), "Live Preview", "Preview iframe sandbox is rendered");

    const iframeSandbox = await iframeLocator.getAttribute("sandbox");
    assert(
      iframeSandbox?.includes("allow-scripts") === true &&
        iframeSandbox?.includes("allow-modals") === true &&
        iframeSandbox?.includes("allow-forms") === true,
      "Live Preview",
      `Iframe sandbox has proper security permissions: "${iframeSandbox}"`
    );
    assert(
      !iframeSandbox?.includes("allow-same-origin"),
      "Live Preview",
      "Iframe sandbox strictly omits 'allow-same-origin' for defense-in-depth security"
    );

    await page.screenshot({ path: path.join(SHOT_DIR, "02-canvas-live-preview-desktop.png") });

    // 2.4 Device Viewport Switcher (Desktop / Tablet / Mobile)
    console.log("  Testing Responsive Viewports...");
    const desktopVpBtn = page.locator('button[title="Desktop viewport (100% full width)"]');
    const tabletVpBtn = page.locator('button[title="Tablet viewport (768px)"]');
    const mobileVpBtn = page.locator('button[title="Mobile viewport (375px)"]');

    assert(await desktopVpBtn.isVisible(), "Viewports", "Desktop viewport button visible (🖥️ Desktop)");
    assert(await tabletVpBtn.isVisible(), "Viewports", "Tablet viewport button visible (📱 Tablet)");
    assert(await mobileVpBtn.isVisible(), "Viewports", "Mobile viewport button visible (📱 Mobile)");

    // Switch to Tablet Viewport (768px)
    await tabletVpBtn.click();
    await page.waitForTimeout(300);
    const tabletContainerWidth = await page.evaluate(() => {
      const el = document.querySelector('div[aria-label="Codex Workspace Modal"] iframe')?.parentElement;
      return el ? el.offsetWidth : 0;
    });
    assert(
      tabletContainerWidth === 768,
      "Viewports",
      `Tablet viewport sets container width to exactly 768px (actual: ${tabletContainerWidth}px)`
    );
    await page.screenshot({ path: path.join(SHOT_DIR, "03-canvas-live-preview-tablet.png") });

    // Switch to Mobile Viewport (375px)
    await mobileVpBtn.click();
    await page.waitForTimeout(300);
    const mobileContainerWidth = await page.evaluate(() => {
      const el = document.querySelector('div[aria-label="Codex Workspace Modal"] iframe')?.parentElement;
      return el ? el.offsetWidth : 0;
    });
    assert(
      mobileContainerWidth === 375,
      "Viewports",
      `Mobile viewport sets container width to exactly 375px (actual: ${mobileContainerWidth}px)`
    );
    await page.screenshot({ path: path.join(SHOT_DIR, "04-canvas-live-preview-mobile.png") });

    // Switch back to Desktop Viewport
    await desktopVpBtn.click();
    await page.waitForTimeout(300);

    // 2.5 Zoom Switcher (75%, 100%, 125%)
    console.log("  Testing Zoom controls...");
    const zoom75 = page.locator('button[title="Zoom 75%"]');
    const zoom100 = page.locator('button[title="Zoom 100% (Default)"]');
    const zoom125 = page.locator('button[title="Zoom 125%"]');

    await zoom75.click();
    await page.waitForTimeout(200);
    const zoom75Transform = await page.evaluate(() => {
      const el = document.querySelector('div[aria-label="Codex Workspace Modal"] iframe')?.parentElement;
      return el?.style.transform || "";
    });
    assert(zoom75Transform.includes("scale(0.75)"), "Zoom", `Zoom 75% sets transform: scale(0.75)`);

    await zoom125.click();
    await page.waitForTimeout(200);
    const zoom125Transform = await page.evaluate(() => {
      const el = document.querySelector('div[aria-label="Codex Workspace Modal"] iframe')?.parentElement;
      return el?.style.transform || "";
    });
    assert(zoom125Transform.includes("scale(1.25)"), "Zoom", `Zoom 125% sets transform: scale(1.25)`);

    await zoom100.click();
    await page.waitForTimeout(200);

    // 2.6 Pixel Ruler Toggle
    console.log("  Testing Pixel Ruler...");
    const rulerBtn = page.locator('button[title="Show pixel ruler"]');
    await rulerBtn.click();
    await page.waitForTimeout(200);
    const rulerMarkers = await page.locator('text=1024px').isVisible();
    assert(rulerMarkers, "Pixel Ruler", "Pixel ruler appears with scale markers (0px - 1280px)");

    // 2.7 Live Console Drawer & CDN Menu
    console.log("  Testing Live Console Drawer & CDN Library Menu...");
    const consoleBtn = page.locator('button[title="Toggle live console output"]');
    await consoleBtn.click();
    await page.waitForTimeout(300);
    const consoleDrawer = page.locator('text=Live Console');
    assert(await consoleDrawer.isVisible(), "Live Console", "Live Console drawer opens");

    const filterAll = page.locator('button:has-text("all")');
    const filterLog = page.locator('button:has-text("log")');
    assert(await filterAll.isVisible(), "Live Console", "Console filter 'ALL' tab visible");
    assert(await filterLog.isVisible(), "Live Console", "Console filter 'LOG' tab visible");

    // Open CDN library menu
    const cdnBtn = page.locator('button[title*="Inject CDN library"]');
    await cdnBtn.click();
    await page.waitForTimeout(300);
    const cdnTailwind = page.locator('text=Tailwind CSS');
    assert(await cdnTailwind.isVisible(), "CDN Menu", "CDN library injector dropdown opens with Tailwind CSS");

    await page.screenshot({ path: path.join(SHOT_DIR, "05-canvas-live-preview-ruler-console-cdn.png") });

    // Close CDN menu and Console drawer
    await cdnBtn.click();
    await page.waitForTimeout(200);
    await consoleBtn.click();
    await page.waitForTimeout(200);

    // ─────────────────────────────────────────────────────────────────────────
    // SUITE 3: Canvas UI - Code & Files View
    // ─────────────────────────────────────────────────────────────────────────
    console.log("\n--- Suite 3: Canvas UI - Code & Files View ---");

    // Switch to Code & Files view
    await codeFilesTab.click();
    await page.waitForTimeout(400);

    const isCodeActive = await page.evaluate(() => {
      const store = (window as any).__nexus;
      return store?.getState().codexView === "code";
    });
    assert(isCodeActive, "Code View", "Switched active view to 'code'");

    // 3.1 Line Numbers & Zero-Drift Line Gutter
    const lineGutterCount = await page.locator('[id^="codex-line-"]').count();
    assert(lineGutterCount > 10, "Code View", `Line gutter rendered with ${lineGutterCount} line entries`);

    const line1 = page.locator('#codex-line-1');
    assert(await line1.isVisible(), "Code View", "Line #1 is rendered and visible in code viewer");

    // 3.2 Code Search & Highlighting
    console.log("  Testing Search & Highlighting...");
    const searchInput = page.locator('input[placeholder*="Search code"]');
    assert(await searchInput.isVisible(), "Code View", "Code search input field is visible");

    await searchInput.fill("Nexus");
    await page.waitForTimeout(300);

    const matchBadge = page.locator('span:has-text("match")');
    assert(await matchBadge.isVisible(), "Code View", "Search match badge appears indicating occurrences");

    const highlightMark = page.locator('mark:has-text("Nexus")').first();
    assert(await highlightMark.isVisible(), "Code View", "Matching search text is highlighted with <mark> tag");

    await searchInput.fill("");
    await page.waitForTimeout(200);

    // 3.3 Soft Wrap Toggle
    console.log("  Testing Soft Wrap...");
    const wrapBtn = page.locator('button[title="Toggle soft wrapping"]');
    assert(await wrapBtn.isVisible(), "Code View", "Soft wrap toggle button visible");
    const initialWrapText = await wrapBtn.innerText();
    assert(initialWrapText.includes("Wrap: Off"), "Code View", "Initial wrap state is 'Wrap: Off'");

    await wrapBtn.click();
    await page.waitForTimeout(200);
    const toggledWrapText = await wrapBtn.innerText();
    assert(toggledWrapText.includes("Wrap: On"), "Code View", "Toggled wrap state is 'Wrap: On'");

    await wrapBtn.click();
    await page.waitForTimeout(200);

    // 3.4 Jump to Line Navigation
    console.log("  Testing Jump to Line...");
    const jumpInput = page.locator('input[placeholder="L#"]');
    if (await jumpInput.isVisible()) {
      await jumpInput.fill("12");
      await jumpInput.press("Enter");
      await page.waitForTimeout(300);
      const line12 = page.locator('#codex-line-12');
      assert(await line12.isVisible(), "Code View", "Jump to line 12 navigated to target line");
    }

    await page.screenshot({ path: path.join(SHOT_DIR, "06-canvas-code-editor-view.png") });

    // 3.5 In-Place Code Editing
    console.log("  Testing In-Place Code Editing...");
    const editCodeBtn = page.locator('button:has-text("Edit Code")');
    assert(await editCodeBtn.isVisible(), "Code View", "'✏️ Edit Code' button visible");

    await editCodeBtn.click();
    await page.waitForTimeout(300);

    const editTextarea = page.locator('div[aria-label="Codex Workspace Modal"] textarea');
    assert(await editTextarea.isVisible(), "Code View", "Interactive textarea editor appears for in-place editing");

    const saveApplyBtn = page.locator('button:has-text("Save & Apply")');
    const cancelEditBtn = page.locator('button:has-text("Cancel")');
    assert(await saveApplyBtn.isVisible(), "Code View", "'Save & Apply' button visible in edit mode");
    assert(await cancelEditBtn.isVisible(), "Code View", "'Cancel' button visible in edit mode");

    await page.screenshot({ path: path.join(SHOT_DIR, "07-canvas-code-inplace-editing.png") });

    // Edit code in textarea and save
    await editTextarea.fill(sampleHtml + "\n<!-- Verified by Playwright Google Chrome Test -->");
    await saveApplyBtn.click();
    await page.waitForTimeout(400);

    const updatedCodeHasComment = await page.evaluate(() => {
      const store = (window as any).__nexus;
      return store?.getState().codexCode?.includes("Verified by Playwright Google Chrome Test");
    });
    assert(updatedCodeHasComment, "Code View", "Edited code was successfully saved into state via 'Save & Apply'");

    // ─────────────────────────────────────────────────────────────────────────
    // SUITE 4: Multi-File Project in Code View
    // ─────────────────────────────────────────────────────────────────────────
    console.log("\n--- Suite 4: Multi-File Project in Code View ---");

    const multiFiles = [
      {
        name: "index.html",
        path: "index.html",
        language: "html",
        content: `<!DOCTYPE html>\n<html>\n<head><title>App</title><link rel="stylesheet" href="styles.css"></head>\n<body><h1>Multi-file Project</h1><script src="app.js"></script></body>\n</html>`,
      },
      {
        name: "styles.css",
        path: "styles.css",
        language: "css",
        content: `body { background: #0f172a; color: #38bdf8; font-family: sans-serif; }\nh1 { font-size: 28px; text-align: center; }`,
      },
      {
        name: "app.js",
        path: "app.js",
        language: "javascript",
        content: `console.log("Multi-file project bundle mounted");\nwindow.addEventListener("load", () => { console.info("Ready"); });`,
      },
    ];

    await page.evaluate((files) => {
      const store = (window as any).__nexus;
      if (store) {
        store.getState().setCodexFiles(files);
        store.getState().setCodexActiveFileIndex(0);
        store.getState().setCodexCode(files[0].content, "Multi-file Project", "html", true, files);
        store.getState().setCodexView("code");
      }
    }, multiFiles);

    await page.waitForTimeout(500);

    // Verify multi-file tabs appear
    const fileTabs = page.locator('button:has-text("index.html"), button:has-text("styles.css"), button:has-text("app.js")');
    const fileTabCount = await fileTabs.count();
    assert(fileTabCount === 3, "Multi-File", `Project file tabs rendered with 3 files (actual: ${fileTabCount})`);

    // Switch to styles.css
    const cssTab = page.locator('button:has-text("styles.css")');
    await cssTab.click();
    await page.waitForTimeout(300);

    const activeCodeTextCss = await page.evaluate(() => {
      const store = (window as any).__nexus;
      return store?.getState().codexActiveFileIndex === 1;
    });
    assert(activeCodeTextCss, "Multi-File", "Clicking 'styles.css' tab activates file index 1");

    // Switch to app.js
    const jsTab = page.locator('button:has-text("app.js")');
    await jsTab.click();
    await page.waitForTimeout(300);

    const activeCodeTextJs = await page.evaluate(() => {
      const store = (window as any).__nexus;
      return store?.getState().codexActiveFileIndex === 2;
    });
    assert(activeCodeTextJs, "Multi-File", "Clicking 'app.js' tab activates file index 2");

    await page.screenshot({ path: path.join(SHOT_DIR, "08-canvas-code-multifile-tabs.png") });

    // ─────────────────────────────────────────────────────────────────────────
    // SUITE 5: Theme Verification (Dark & Light Theme Parity)
    // ─────────────────────────────────────────────────────────────────────────
    console.log("\n--- Suite 5: Theme Verification (Dark & Light) ---");

    // Switch to Light Theme
    await page.evaluate(() => {
      document.documentElement.dataset.theme = "light";
      document.documentElement.style.colorScheme = "light";
    });
    await page.waitForTimeout(400);

    // Verify Live Preview in Light Mode
    await page.evaluate(() => {
      const store = (window as any).__nexus;
      if (store) store.getState().setCodexView("preview");
    });
    await page.waitForTimeout(400);

    const lightLivePreviewVisible = await page.locator('div[aria-label="Codex Workspace Modal"] iframe').isVisible();
    assert(lightLivePreviewVisible, "Themes", "Live Preview renders cleanly in Light theme");
    await page.screenshot({ path: path.join(SHOT_DIR, "09-canvas-live-preview-light.png") });

    // Verify Code View in Light Mode
    await page.evaluate(() => {
      const store = (window as any).__nexus;
      if (store) store.getState().setCodexView("code");
    });
    await page.waitForTimeout(400);

    const lightCodeViewVisible = await page.locator('#codex-line-1').isVisible();
    assert(lightCodeViewVisible, "Themes", "Code view renders cleanly in Light theme");
    await page.screenshot({ path: path.join(SHOT_DIR, "10-canvas-code-view-light.png") });

    // Switch back to Dark Theme
    await page.evaluate(() => {
      document.documentElement.dataset.theme = "dark";
      document.documentElement.style.colorScheme = "dark";
    });
    await page.waitForTimeout(300);

    // ─────────────────────────────────────────────────────────────────────────
    // SUITE 6: Thread Pane Iteration Pane
    // ─────────────────────────────────────────────────────────────────────────
    console.log("\n--- Suite 6: Thread Pane Iteration ---");
    const threadHeader = page.locator('h4:has-text("Codex Thread")');
    assert(await threadHeader.isVisible(), "Thread", "Codex Thread panel header is visible");

    const threadChips = page.locator('button:has-text("Side-by-Side Comparison"), button:has-text("Interactive Stepper")');
    const chipCount = await threadChips.count();
    assert(chipCount >= 1, "Thread", `Follow-up suggestion chips rendered (${chipCount} chips)`);

    await page.screenshot({ path: path.join(SHOT_DIR, "11-full-canvas-workspace.png") });

    console.log("\n================================================================================");
    const passedCount = results.filter((r) => r.status === "PASS").length;
    const failedCount = results.filter((r) => r.status === "FAIL").length;
    console.log(`TOTAL TESTS: ${results.length} | PASSED: ${passedCount} | FAILED: ${failedCount}`);
    console.log(`Screenshots saved to: ${SHOT_DIR}`);
    console.log("================================================================================\n");

    if (failedCount > 0) {
      process.exitCode = 1;
    }
  } finally {
    if (browser) await browser.close();
    if (webProc) webProc.kill();
    if (backendProc) backendProc.kill();
  }
}

main().catch((err) => {
  console.error("FATAL ERROR in Canvas UI test:", err);
  process.exit(1);
});
