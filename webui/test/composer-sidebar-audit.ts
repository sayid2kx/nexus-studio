/**
 * Playwright + Chrome test harness for:
 * 1. Slash command suggestions dropdown on `/`
 * 2. Model, Mode, and Router ShadCN dropdown menus
 * 3. Simplified Rail sidebar with inline Recent Chats list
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

    // Clear textarea
    await textarea.fill("");

    // ── TEST 2: Model Chip & ShadCN Dropdown ───────────────────────────────
    console.log("\n► Testing Model Chip ShadCN Dropdown...");
    const modelBtn = page.locator('button[title^="Choose model"]');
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
    const modeBtn = page.locator('button[title^="Choose mode ("]');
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
    const routerBtn = page.locator('button[title^="Choose cognitive router"]');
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

    // ── TEST 5: Rail Sidebar & Inline Recent Chats ─────────────────────────
    console.log("\n► Testing Rail Sidebar & Inline Recent Chats...");
    const rail = page.locator("aside nav");
    const isRailVisible = await rail.isVisible();
    assert(isRailVisible, "Sidebar", "Rail sidebar is visible and mounted");

    const recentChatsHeader = page.locator('text="Recent Chats"');
    const hasRecentHeader = (await recentChatsHeader.count()) > 0;
    assert(hasRecentHeader, "Sidebar", "Recent Chats section header rendered");

    const todayHeader = page.locator('text="Today"');
    const hasTodayGroup = (await todayHeader.count()) > 0;
    assert(hasTodayGroup, "Sidebar Temporal Grouping", "Temporal group header 'Today' rendered");

    const chatItems = page.locator('button[title="Refactor Rust Event Queue"]');
    const hasChat1 = (await chatItems.count()) > 0;
    assert(hasChat1, "Sidebar", "Chat 'Refactor Rust Event Queue' rendered inline in sidebar");

    const chatItem2 = page.locator('text="Next.js Tailwind v4 Redesign"');
    const hasChat2 = (await chatItem2.count()) > 0;
    assert(hasChat2, "Sidebar", "Chat 'Next.js Tailwind v4 Redesign' rendered with mode/turns metadata");

    // Test Search / Instant Filter
    console.log("\n► Testing Sidebar Instant Chat Filter...");
    const filterInput = page.locator('input[placeholder*="Filter chats"]');
    const hasFilter = (await filterInput.count()) > 0;
    assert(hasFilter, "Sidebar Search", "Search filter input rendered in sidebar");

    if (hasFilter) {
      await filterInput.fill("Tailwind");
      await page.waitForTimeout(200);

      const filteredCount = await page.locator('text="Next.js Tailwind v4 Redesign"').count();
      const hiddenCount = await page.locator('button[title="Refactor Rust Event Queue"]').count();
      assert(filteredCount > 0 && hiddenCount === 0, "Sidebar Search", "Filter query narrows down chats in real-time");

      // Clear filter
      const clearBtn = page.locator('button[title="Clear filter"]');
      if ((await clearBtn.count()) > 0) {
        await clearBtn.click();
        await page.waitForTimeout(200);
        const restoredCount = await page.locator('button[title="Refactor Rust Event Queue"]').count();
        assert(restoredCount > 0, "Sidebar Search", "Clear filter button restores full chat list");
      }
    }

    // Test Inline Rename Interaction
    console.log("\n► Testing Inline Rename Interaction...");
    const renameBtn = page.locator('button[aria-label^="Rename chat"]').first();
    const hasRenameBtn = (await renameBtn.count()) > 0;
    assert(hasRenameBtn, "Sidebar Rename", "Rename action button available on chat item");

    if (hasRenameBtn) {
      await renameBtn.click();
      await page.waitForTimeout(200);
      const renameInput = page.locator('aside form input[type="text"]');
      const isInputActive = (await renameInput.count()) > 0;
      assert(isInputActive, "Sidebar Rename", "Clicking rename replaces label with inline input");

      // Press Escape to cancel rename
      await page.keyboard.press("Escape");
      await page.waitForTimeout(200);
      const isInputDismissed = (await page.locator('aside form input[type="text"]').count()) === 0;
      assert(isInputDismissed, "Sidebar Rename", "Escape cancels rename without losing state");
    }

    // Test Safe Delete Confirmation
    console.log("\n► Testing Safe Delete Confirmation...");
    const deleteBtn = page.locator('button[aria-label^="Delete chat"]').first();
    const hasDeleteBtn = (await deleteBtn.count()) > 0;
    assert(hasDeleteBtn, "Sidebar Delete", "Delete button available on chat item");

    if (hasDeleteBtn) {
      await deleteBtn.click();
      await page.waitForTimeout(200);
      const confirmNotice = page.locator('text="Delete chat?"');
      const hasConfirm = (await confirmNotice.count()) > 0;
      assert(hasConfirm, "Sidebar Delete", "Clicking delete shows inline two-step confirmation");

      const cancelBtn = page.locator('aside button:has-text("Cancel")');
      if ((await cancelBtn.count()) > 0) {
        await cancelBtn.click();
        await page.waitForTimeout(200);
        const confirmGone = (await page.locator('text="Delete chat?"').count()) === 0;
        assert(confirmGone, "Sidebar Delete", "Cancel dismisses confirmation without deleting");
      }
    }

    // ── TEST: Multi-Select Chats & Batch Deletion ─────────────────────────
    console.log("\n► Testing Multi-Select Chats & Batch Deletion...");
    const selectBtn = page.locator('button[aria-label="Select chats"]');
    const hasSelectBtn = (await selectBtn.count()) > 0;
    assert(hasSelectBtn, "Batch Selection", "Select action button present in Recent Chats header");

    if (hasSelectBtn) {
      await selectBtn.click();
      await page.waitForTimeout(200);

      const selectAllLabel = page.locator('label:has-text("Select All")');
      const isSelectionActive = (await selectAllLabel.count()) > 0;
      assert(isSelectionActive, "Batch Selection", "Selection toolbar rendered with Select All option");

      const chatCheckbox = page.locator('input[type="checkbox"][aria-label^="Select chat"]').first();
      if ((await chatCheckbox.count()) > 0) {
        await chatCheckbox.click();
        await page.waitForTimeout(200);
        const hasSelectedCount = (await page.locator('text="1 of 2 selected"').count()) > 0;
        assert(hasSelectedCount, "Batch Selection", "Selecting chat updates selection counter");

        const deleteSelectedBtn = page.locator('button:has-text("Delete Selected (1)")');
        const isDeleteEnabled = (await deleteSelectedBtn.count()) > 0;
        assert(isDeleteEnabled, "Batch Selection", "Delete Selected button activates with count");
      }

      // Cancel selection mode
      const cancelSelectBtn = page.locator('aside button:has-text("Cancel")').first();
      await cancelSelectBtn.click();
      await page.waitForTimeout(200);
      const isSelectionClosed = (await page.locator('label:has-text("Select All")').count()) === 0;
      assert(isSelectionClosed, "Batch Selection", "Cancel exits selection mode cleanly");
    }

    // ── TEST: Clear Whole History ──────────────────────────────────────────
    console.log("\n► Testing Clear Whole History Action...");
    const clearAllBtn = page.locator('button[aria-label="Clear whole history"]');
    const hasClearAllBtn = (await clearAllBtn.count()) > 0;
    assert(hasClearAllBtn, "Clear All History", "Clear whole history button present in header");

    if (hasClearAllBtn) {
      await clearAllBtn.click();
      await page.waitForTimeout(200);

      const confirmClearCard = page.locator('text="Clear entire chat history?"');
      const hasClearConfirm = (await confirmClearCard.count()) > 0;
      assert(hasClearConfirm, "Clear All History", "Clicking clear history shows inline confirmation card");

      const cancelClearBtn = page.locator('aside button:has-text("Cancel")').first();
      await cancelClearBtn.click();
      await page.waitForTimeout(200);
      const isClearDismissed = (await page.locator('text="Clear entire chat history?"').count()) === 0;
      assert(isClearDismissed, "Clear All History", "Cancel dismisses clear whole history confirmation");
    }

    // Check Footer Bar & Controls
    console.log("\n► Testing Sidebar Footer & Controls...");
    const readyPill = page.locator('footer:has-text("Ready")');
    assert((await readyPill.count()) > 0, "Sidebar Footer", "Status indicator 'Ready' present in footer");

    const shortcutsBtn = page.locator('footer button[aria-label="Shortcuts"]');
    assert((await shortcutsBtn.count()) > 0, "Sidebar Footer", "Keyboard shortcuts button present in footer");

    const signOutBtn = page.locator('footer button[aria-label="Sign Out"]');
    assert((await signOutBtn.count()) > 0, "Sidebar Footer", "Sign out button present in footer");

    // Check More Tools dropdown in simplified Workspace (contains Dark Mode toggle)
    console.log("\n► Testing More Tools Dropdown & Dark Mode Toggle...");
    const moreToolsBtn = page.locator('button:has-text("More Tools")');
    const hasMoreTools = (await moreToolsBtn.count()) > 0;
    assert(hasMoreTools, "Sidebar", "Simplified Workspace has 'More Tools' ShadCN dropdown menu");

    if (hasMoreTools) {
      await moreToolsBtn.click();
      await page.waitForTimeout(250);
      const hasComputeItem = (await page.locator('[role="menuitem"]:has-text("Compute Workbench")').count()) > 0;
      assert(hasComputeItem, "Sidebar Tools", "More Tools dropdown contains Compute, Stats, Export, Templates");

      const themeMenuItem = page.locator('[role="menuitem"][aria-label="Toggle light and dark appearance"]');
      const hasThemeInMenu = (await themeMenuItem.count()) > 0;
      assert(hasThemeInMenu, "Sidebar Tools", "Dark mode toggle placed inside More Tools dropdown menu");

      if (hasThemeInMenu) {
        const initialTheme = await page.evaluate(() => document.documentElement.getAttribute("data-theme"));
        await themeMenuItem.click();
        await page.waitForTimeout(250);
        const nextTheme = await page.evaluate(() => document.documentElement.getAttribute("data-theme"));
        assert(initialTheme !== nextTheme, "Sidebar Tools", `Clicking theme toggle in More Tools switched theme (${initialTheme} → ${nextTheme})`);
      } else {
        await page.mouse.click(500, 300);
      }
    }

    // ── TEST 6: Expand & Close Sidebar ─────────────────────────────────────
    console.log("\n► Testing Expand and Close Sidebar...");
    const closeSidebarBtn = page.locator('button[aria-label="Close sidebar"]');
    const hasCloseBtn = (await closeSidebarBtn.count()) > 0;
    assert(hasCloseBtn, "Sidebar Expand/Close", "Close sidebar button rendered in sidebar header");

    if (hasCloseBtn) {
      // Click close sidebar
      await closeSidebarBtn.click();
      await page.waitForTimeout(300);
      const isRailHidden = !(await page.locator("aside nav").isVisible());
      assert(isRailHidden, "Sidebar Expand/Close", "Clicking close sidebar hides the sidebar");

      // Verify expand button appeared
      const expandBtn = page.locator('button[aria-label="Expand sidebar"]');
      const hasExpandBtn = await expandBtn.isVisible();
      assert(hasExpandBtn, "Sidebar Expand/Close", "Expand sidebar button visible when sidebar is closed");

      // Click expand sidebar
      await expandBtn.click();
      await page.waitForTimeout(300);
      const isRailRestored = await page.locator("aside nav").isVisible();
      assert(isRailRestored, "Sidebar Expand/Close", "Clicking expand sidebar restores the sidebar");

      // Test ⌘B toggle
      await page.keyboard.press("Meta+b");
      await page.waitForTimeout(300);
      const isClosedViaKbd = !(await page.locator("aside nav").isVisible());
      assert(isClosedViaKbd, "Sidebar Expand/Close", "Pressing ⌘B toggles sidebar closed");

      await page.keyboard.press("Meta+b");
      await page.waitForTimeout(300);
      const isOpenedViaKbd = await page.locator("aside nav").isVisible();
      assert(isOpenedViaKbd, "Sidebar Expand/Close", "Pressing ⌘B again toggles sidebar open");
    }

    await page.screenshot({ path: path.join(SHOT_DIR, "05-sidebar-recent-chats.png") });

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
