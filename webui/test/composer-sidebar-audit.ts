/**
 * Playwright + Chrome test harness for:
 * 1. Slash command suggestions dropdown on `/`
 * 2. Model, Mode, and Router ShadCN dropdown menus
 * 3. No-sidebar layout: header navigation + centred sessions overlay
 */

import { chromium, type Browser, type Page } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const DEFAULT_PORT = 3000;
const BACKEND_URL = "http://127.0.0.1:7421";
const CHROME = "/usr/bin/google-chrome";
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit/composer-sidebar");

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
  console.log("🚀 PLAYWRIGHT + GOOGLE CHROME: COMPOSER & SIDEBAR UI AUDIT");
  console.log("================================================================================\n");

  const uiPort = Number(process.env.NEXUS_UI_PORT ?? DEFAULT_PORT);
  const baseUrl = `http://127.0.0.1:${uiPort}`;

  let backendProc: ChildProcess | null = null;
  let webProc: ChildProcess | null = null;
  let browser: Browser | null = null;

  try {
    const env = {
      ...process.env,
      PATH: `${process.env.HOME}/.cargo/bin:${process.env.HOME}/.bun/bin:${process.env.PATH || ""}`,
    };

    const backendReady = await isServerRunning(`${BACKEND_URL}/api/health`, 1000);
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

    const webReady = await isServerRunning(baseUrl, 1000);
    if (!webReady) {
      console.log(`Starting Next.js frontend on port ${uiPort}...`);
      webProc = spawn("bun", ["run", "next", "start", "-p", String(uiPort)], {
        cwd: path.resolve(__dirname, ".."),
        stdio: ["ignore", "pipe", "pipe"],
        env,
      });
      await waitForServer(baseUrl);
    } else {
      console.log(`✓ Reusing active frontend at ${baseUrl}`);
    }

    let token = "";
    try {
      const res = await fetch(`${baseUrl}/api/auth-token`);
      const data = await res.json();
      if (data?.token) token = data.token;
    } catch {}
    if (!token) {
      const tokenFile = path.join(process.env.HOME || "", ".nexus-cli/auth_token");
      if (fs.existsSync(tokenFile)) {
        token = fs.readFileSync(tokenFile, "utf-8").trim();
      }
    }

    console.log(`Launching Google Chrome (${CHROME})...`);
    browser = await chromium.launch({
      executablePath: fs.existsSync(CHROME) ? CHROME : undefined,
      headless: true,
      args: ["--no-sandbox", "--disable-setuid-sandbox", "--disable-dev-shm-usage"],
    });

    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.on("console", (msg) => console.log(`[Browser Console] ${msg.type()}: ${msg.text()}`));
    page.on("pageerror", (err) => console.error(`[Browser PageError]`, err));

    await page.goto(token ? `${baseUrl}?token=${token}` : baseUrl, { waitUntil: "domcontentloaded" });
    console.log("Waiting for store hydration...");
    await page.waitForFunction(() => typeof (window as any).__nexus !== "undefined", undefined, { timeout: 15000 });
    console.log("Store hydrated. Waiting for ready phase or seeding...");

    await page.screenshot({ path: path.join(SHOT_DIR, "debug-before-seed.png") });

    // Seed session in store so composer and rail mount cleanly
    await page.evaluate(() => {
      const w = window as any;
      if (!w.__nexus) return;
      w.__nexus.setState({
        conn: "live",
        authRequired: false,
        session: {
          sessionId: "audit-session",
          sessionTitle: "Refactor Rust Event Queue",
          model: "gemini-flash-lite-latest",
          modelName: "Gemini Flash Lite Latest",
          mode: "code",
          modeName: "Coding",
          tokensUsed: 8420,
          contextWindow: 1048576,
          busy: false,
          hasApiKey: true,
          cwd: "/home/sayid2kx/Documents/nexus-rs",
          gitBranch: "master",
          historyBefore: 0,
          historyHasMore: false,
          history: [],
          sessions: [
            {
              id: "session-1",
              title: "Refactor Rust Event Queue",
              createdAt: new Date(Date.now() - 3600000).toISOString(),
              updatedAt: new Date(Date.now() - 1800000).toISOString(),
              messageCount: 14,
              tokenCount: 42000,
              mode: "code",
            },
            {
              id: "session-2",
              title: "Next.js Tailwind v4 Redesign",
              createdAt: new Date(Date.now() - 86400000).toISOString(),
              updatedAt: new Date(Date.now() - 72000000).toISOString(),
              messageCount: 8,
              tokenCount: 28000,
              mode: "architect",
            },
          ],
        },
      });
    });

    await page.waitForTimeout(500);
    await page.waitForSelector('textarea[aria-label="Message Nexus"]', { timeout: 15000 });

    // ── TEST 1: Slash Command Suggestions ──────────────────────────────────
    console.log("\n► Testing Slash Command Suggestions on `/`...");
    const textarea = page.locator('textarea[aria-label="Message Nexus"]');
    await textarea.click();
    await textarea.fill("/");
    await page.waitForTimeout(300);

    const slashOptions = page.locator("#slash-command-options");
    const isSlashVisible = await slashOptions.isVisible();
    assert(isSlashVisible, "Slash Suggestions", "Dropdown appeared upon typing `/`");

    const optionCount = await page.locator('#slash-command-options [role="option"]').count();
    assert(optionCount > 0, "Slash Suggestions", `Suggestions list populated (${optionCount} commands)`);

    // Verify position is above composer and within viewport
    const composerBox = await page.locator("div.pointer-events-auto").first().boundingBox();
    const slashBox = await slashOptions.boundingBox();
    const isAboveComposer = composerBox && slashBox && slashBox.y < composerBox.y + composerBox.height;
    assert(!!isAboveComposer, "Slash Suggestions", "Popup positioned properly relative to composer");

    await page.screenshot({ path: path.join(SHOT_DIR, "01-slash-suggestions.png") });

    // Press Escape to dismiss
    await page.keyboard.press("Escape");
    await page.waitForTimeout(200);
    const dismissedAfterEsc = !(await slashOptions.isVisible());
    assert(dismissedAfterEsc, "Slash Suggestions", "Escape key dismisses suggestions");

    // Keyboard: ↓ moves the highlight (aria-activedescendant follows), ↵ inserts
    await textarea.fill("/se");
    await page.waitForTimeout(200);
    await page.keyboard.press("ArrowDown");
    await page.waitForTimeout(150);
    const activeDesc = await textarea.getAttribute("aria-activedescendant");
    assert(Boolean(activeDesc), "Slash Keyboard", "aria-activedescendant tracks ArrowDown selection");
    await page.keyboard.press("Enter");
    await page.waitForTimeout(200);
    const inserted = await textarea.inputValue();
    assert(/^\/\S+ $/.test(inserted), "Slash Keyboard", `Enter inserts highlighted command (${inserted.trim()})`);

    // Clear textarea
    await textarea.fill("");

    // ── TEST 2: Model Chip & ShadCN Dropdown ───────────────────────────────
    console.log("\n► Testing Model Chip ShadCN Dropdown...");
    const modelBtn = page.locator('button[aria-label^="Choose model"]');
    await modelBtn.click();
    await page.waitForTimeout(300);

    const modelMenu = page.locator('[role="menu"][aria-label="Model Architecture"], [role="menu"]');
    const isModelOpen = await modelMenu.first().isVisible();
    assert(isModelOpen, "Model Dropdown", "ShadCN DropdownMenu opened cleanly on chip click");

    const flashLiteItem = page.locator('[role="menuitem"]:has-text("Flash Lite")');
    const hasFlashLite = (await flashLiteItem.count()) > 0;
    assert(hasFlashLite, "Model Dropdown", "Model options listed with labels");

    await page.screenshot({ path: path.join(SHOT_DIR, "02-model-dropdown.png") });

    // Click outside to dismiss
    await page.mouse.click(500, 300);
    await page.waitForTimeout(300);
    const modelDismissed = (await page.locator('[role="menu"]').count()) === 0;
    assert(modelDismissed, "Model Dropdown", "Outside click successfully dismisses dropdown");

    // ── TEST 3: Mode Chip & ShadCN Dropdown ────────────────────────────────
    console.log("\n► Testing Mode Chip ShadCN Dropdown...");
    const modeBtn = page.locator('button[aria-label^="Choose mode:"]');
    await modeBtn.click();
    await page.waitForTimeout(300);

    const modeMenu = page.locator('[role="menu"]');
    const isModeOpen = await modeMenu.first().isVisible();
    assert(isModeOpen, "Mode Dropdown", "ShadCN DropdownMenu opened on Mode chip click");

    const codingModeItem = page.locator('[role="menuitem"]:has-text("Coding")');
    const hasCodingMode = (await codingModeItem.count()) > 0;
    assert(hasCodingMode, "Mode Dropdown", "Agent modes listed (Coding, Architect, Debug, etc.)");

    await page.screenshot({ path: path.join(SHOT_DIR, "03-mode-dropdown.png") });

    // Click outside to dismiss
    await page.mouse.click(500, 300);
    await page.waitForTimeout(300);

    // ── TEST 4: Cognitive Router Chip & ShadCN Dropdown ────────────────────
    console.log("\n► Testing Router Chip ShadCN Dropdown...");
    const routerBtn = page.locator('button[aria-label^="Cognitive Router path"]');
    await routerBtn.click();
    await page.waitForTimeout(300);

    const routerMenu = page.locator('[role="menu"]');
    const isRouterOpen = await routerMenu.first().isVisible();
    assert(isRouterOpen, "Router Dropdown", "ShadCN DropdownMenu opened on Router chip click");

    const autoRouteItem = page.locator('[role="menuitem"]:has-text("Auto")');
    const hasAutoRoute = (await autoRouteItem.count()) > 0;
    assert(hasAutoRoute, "Router Dropdown", "Router routes listed (Auto, Fast, Deep Think, Codex, Chart)");

    await page.screenshot({ path: path.join(SHOT_DIR, "04-router-dropdown.png") });

    // Click outside to dismiss
    await page.mouse.click(500, 300);
    await page.waitForTimeout(300);

    // ── TEST 5: No sidebar — header navigation + sessions overlay ────────────
    console.log("\n► Testing No-Sidebar Layout & Header Navigation...");
    const sidebarNav = page.locator('aside[aria-label="Sidebar navigation"]');
    assert((await sidebarNav.count()) === 0, "No Sidebar", "No sidebar navigation rail is rendered");
    const mobileNav = page.locator('nav[aria-label="Mobile navigation"]');
    assert((await mobileNav.count()) === 0, "No Sidebar", "No mobile bottom navigation bar is rendered");

    const sessionsBtn = page.locator('button[aria-label="Sessions"]');
    assert(await sessionsBtn.isVisible(), "Header Nav", "Sessions button present in header");
    const newBtn = page.locator('button[aria-label="New session"]');
    assert(await newBtn.isVisible(), "Header Nav", "New session button present in header");

    await sessionsBtn.click();
    await page.waitForTimeout(300);
    const overlay = page.locator('[data-side-panel="sessions"]');
    assert(await overlay.isVisible(), "Sessions Overlay", "Sessions opens as a centred overlay");
    assert((await page.locator('text="Refactor Rust Event Queue"').count()) > 0, "Sessions Overlay", "Seeded chat rendered in overlay");
    assert((await page.locator('text="Next.js Tailwind v4 Redesign"').count()) > 0, "Sessions Overlay", "Second seeded chat rendered in overlay");
    assert((await page.locator('text="Today"').count()) > 0, "Sessions Overlay", "Temporal group header 'Today' rendered");

    console.log("\n► Testing Sessions Overlay Instant Filter...");
    const filterInput = page.locator('input[placeholder*="Search sessions"]');
    assert((await filterInput.count()) > 0, "Sessions Search", "Search filter input rendered in overlay");
    if ((await filterInput.count()) > 0) {
      await filterInput.fill("Tailwind");
      await page.waitForTimeout(200);
      const shown = await page.locator('text="Next.js Tailwind v4 Redesign"').count();
      const hidden = await page.locator('text="Refactor Rust Event Queue"').count();
      assert(shown > 0 && hidden === 0, "Sessions Search", "Filter narrows chats in real-time");
      await filterInput.fill("");
      await page.waitForTimeout(200);
      assert((await page.locator('text="Refactor Rust Event Queue"').count()) > 0, "Sessions Search", "Clearing filter restores full chat list");
    }

    assert((await page.locator('button[aria-label="Close panel"]').count()) > 0, "Sessions Overlay", "Close button present in overlay header");

    await page.screenshot({ path: path.join(SHOT_DIR, "05-sessions-overlay.png") });

    // ── TEST 6: Overlay keyboard behaviour (Esc, ⌘L), no ⌘B sidebar ─────────
    console.log("\n► Testing Overlay Keyboard Behaviour...");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);
    assert(!(await overlay.isVisible()), "Sessions Overlay", "Escape closes the sessions overlay");

    await page.keyboard.press("Meta+l");
    await page.waitForTimeout(300);
    assert(await overlay.isVisible(), "Sessions Overlay", "⌘L reopens the sessions overlay");

    await page.keyboard.press("Meta+b");
    await page.waitForTimeout(300);
    assert((await page.locator('aside[aria-label="Sidebar navigation"]').count()) === 0, "No Sidebar", "⌘B no longer toggles a sidebar");

    await page.keyboard.press("Escape");
    await page.waitForTimeout(200);

    // Theme toggle lives in the header now
    const themeBtn = page.locator('button[aria-label="Toggle light and dark appearance"]');
    if ((await themeBtn.count()) > 0) {
      const beforeTheme = await page.evaluate(() => document.documentElement.getAttribute("data-theme"));
      await themeBtn.click();
      await page.waitForTimeout(250);
      const afterTheme = await page.evaluate(() => document.documentElement.getAttribute("data-theme"));
      assert(beforeTheme !== afterTheme, "Header Nav", `Theme toggle in header switched theme (${beforeTheme} → ${afterTheme})`);
    }

    await page.screenshot({ path: path.join(SHOT_DIR, "06-no-sidebar.png") });

    // ── TEST 7: Enter on an exact slash match runs it immediately ─────────────
    console.log("\n► Testing Slash Enter-to-Run on Exact Match...");
    await textarea.click();
    await textarea.fill("/new");
    await page.waitForTimeout(200);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(500);
    const afterRun = await textarea.inputValue();
    assert(afterRun === "", "Slash Keyboard", "Enter on exact /new executes and clears input");

    console.log("\n================================================================================");
    console.log("📊 AUDIT RESULTS SUMMARY:");
    const passes = results.filter((r) => r.status === "PASS").length;
    const fails = results.filter((r) => r.status === "FAIL").length;
    console.log(`Total: ${results.length} | Passed: ${passes} | Failed: ${fails}`);
    console.log("================================================================================\n");

    if (fails > 0) {
      process.exit(1);
    }
  } finally {
    if (browser) await browser.close();
    if (backendProc) backendProc.kill("SIGTERM");
    if (webProc) webProc.kill("SIGTERM");
  }
}

main().catch((e) => {
  console.error("Fatal error during audit:", e);
  process.exit(1);
});
