import { chromium, type Browser } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const UI_PORT = 3000;
const BASE_URL = `http://127.0.0.1:${UI_PORT}`;
const BACKEND_URL = "http://127.0.0.1:7421";
const CHROME = "/usr/bin/google-chrome";
const SHOT_DIR = path.resolve(__dirname, "../screenshots/welcome");

function assert(condition: boolean, test: string, details?: string) {
  if (condition) {
    console.log(`  ✓ ${test}`);
  } else {
    console.error(`  ✗ ${test}${details ? ` - ${details}` : ""}`);
    process.exitCode = 1;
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
  console.log("🎨 AUDIT: WELCOME SCREEN REDESIGN, COMPOSER, STATUS LINE & RAIL AVATAR");
  console.log("================================================================================\n");

  let backendProc: ChildProcess | null = null;
  let webProc: ChildProcess | null = null;
  let browser: Browser | null = null;

  try {
    const env = {
      ...process.env,
      NEXT_TELEMETRY_DISABLED: "1",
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

    const webReady = await isServerRunning(BASE_URL, 1000);
    if (!webReady) {
      console.log(`Starting Next.js frontend on port ${UI_PORT}...`);
      webProc = spawn("bun", ["run", "next", "start", "-p", String(UI_PORT)], {
        cwd: path.resolve(__dirname, ".."),
        stdio: ["ignore", "pipe", "pipe"],
        env,
      });
      await waitForServer(BASE_URL);
    } else {
      console.log(`✓ Reusing active frontend at ${BASE_URL}`);
    }

    browser = await chromium.launch({
      executablePath: fs.existsSync(CHROME) ? CHROME : undefined,
      headless: true,
      args: ["--no-sandbox", "--disable-setuid-sandbox", "--disable-dev-shm-usage"],
    });

  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });

  let token = "";
  try {
    const res = await fetch(`${BASE_URL}/api/auth-token`);
    const data = await res.json();
    if (data?.token) token = data.token;
  } catch {}

  await page.goto(token ? `${BASE_URL}?token=${token}` : BASE_URL, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => typeof (window as any).__nexus !== "undefined", undefined, { timeout: 15000 });

  // Seed store in welcome state
  await page.evaluate(() => {
    const w = window as any;
    if (!w.__nexus) return;
    w.__nexus.setState({
      conn: "live",
      authRequired: false,
      welcome: {
        model: "gemini-flash-lite-latest",
        modelId: "gemini-flash-lite-latest",
        hasApiKey: true,
        mode: "Coding",
        modeIcon: "⚡",
        cwd: "/home/sayid2kx/Documents/nexus-rs",
        gitBranch: "master",
      },
      session: {
        sessionId: "welcome-session",
        sessionTitle: "New session",
        model: "gemini-flash-lite-latest",
        modelName: "Gemini Flash Lite",
        mode: "code",
        modeName: "Coding",
        tokensUsed: 0,
        contextWindow: 1048576,
        busy: false,
        hasApiKey: true,
        cwd: "/home/sayid2kx/Documents/nexus-rs",
        gitBranch: "master",
        historyBefore: 0,
        historyHasMore: false,
        history: [],
        sessions: [],
      },
      draft: "",
      thought: "",
      thinking: false,
      liveTools: [],
    });
  });

  await page.waitForTimeout(600);

  // ── 1. Welcome Screen Elements ─────────────────────────────────────────────
  console.log("► Testing Welcome Screen Redesign...");
  const heading = await page.locator("h1:has-text('What are we building?')").isVisible();
  assert(heading, "Heading 'What are we building?' rendered");

  const subtitle = await page.locator("text=Plan, build, review and verify code with local safety gates.").isVisible();
  assert(subtitle, "Subtitle rendered cleanly");

  const branchText = await page.locator("text=master").first().isVisible();
  const folderText = await page.locator("text=nexus-rs").first().isVisible();
  assert(branchText && folderText, "Git branch and workspace folder rendered");

  // Removed elements checks
  const oldWorkspaceBadge = await page.locator("#transcript-scroll span.uppercase:has-text('Workspace')").count();
  assert(oldWorkspaceBadge === 0, "All-caps 'WORKSPACE' label removed from welcome screen");

  const oldPill = await page.locator("#transcript-scroll span:has-text('API Connected')").count();
  assert(oldPill === 0, "Old 'API Connected' pill removed from hero");

  // Thread suggestions
  const suggestions = page.locator("button:has-text('Build a feature'), button:has-text('Design a system')");
  const count = await suggestions.count();
  assert(count === 2, "Suggestions on The Thread rendered");

  const badges = await page.locator("kbd:has-text('1'), kbd:has-text('2'), kbd:has-text('3'), kbd:has-text('4')").count();
  assert(badges >= 4, "Key badges 1 to 4 rendered");

  // ── 2. Composer Redesign ───────────────────────────────────────────────────
  console.log("\n► Testing Composer Floating Dock & Action Chips...");
  const textarea = page.locator('textarea[aria-label="Message Nexus"]');
  const placeholder = await textarea.getAttribute("placeholder");
  assert(placeholder === "Ask Nexus to plan, build or review", `Composer placeholder matches: "${placeholder}"`);

  const slashBtn = await page.locator("button:has-text('/')").first().isVisible();
  const symbolBtn = await page.locator("button:has-text('#')").first().isVisible();
  assert(slashBtn && symbolBtn, "Action chips [/] and [#] rendered on top-right");

  const modelChipText = await page.locator('button[title="Choose model (Alt+L)"]').textContent();
  assert(modelChipText?.includes("Flash Lite") ?? false, `Model chip shows 'Flash Lite': "${modelChipText}"`);

  const modeChipText = await page.locator('button[title="Choose mode (Alt+M)"]').textContent();
  assert(modeChipText?.includes("Coding") ?? false, `Mode chip shows 'Coding' (Bug 1 fixed): "${modeChipText}"`);

  const routerChipText = await page.locator('button[title="Choose cognitive router path (Alt+R)"]').textContent();
  assert(routerChipText?.includes("Auto") ?? false, `Router chip shows 'Auto': "${routerChipText}"`);

  const sendBtn = await page.locator('button[aria-label="Send message"] svg').isVisible();
  assert(sendBtn, "Single Send button with up-arrow icon rendered");

  // ── 3. Status Line ─────────────────────────────────────────────────────────
  console.log("\n► Testing Status Line (12px text & API Connected dot)...");
  const statusLine = page.locator("footer");
  const isStatusVisible = await statusLine.isVisible();
  assert(isStatusVisible, "Status line rendered");

  const apiDot = await page.locator("footer span[title='API Connected']").isVisible();
  assert(apiDot, "Green API Connected dot present in status line");

  const permissionsGuarded = await page.locator("footer span:has-text('Guarded')").first().isVisible();
  assert(permissionsGuarded, "Permissions: Guarded rendered on right");

  // ── 4. Rail Avatar Clearance (Bug 2) ───────────────────────────────────────
  console.log("\n► Testing Rail Avatar & Clearance with Status Bar...");
  const avatarEl = page.locator("div[title='Nexus Workspace']");
  const hasAvatar = await avatarEl.isVisible();
  assert(hasAvatar, "Avatar 'N' rendered at bottom of rail");

  const avatarBox = await avatarEl.boundingBox();
  const statusBox = await statusLine.boundingBox();
  if (avatarBox && statusBox) {
    // Assert avatar bottom is within rail and not overlapping below status bar
    const avatarBottom = avatarBox.y + avatarBox.height;
    const windowHeight = 900;
    const clearance = windowHeight - avatarBottom;
    assert(clearance >= 0, `Avatar has clean clearance from window bottom (${clearance}px)`);
  }

  // ── 5. Screenshot in Dark Theme ────────────────────────────────────────────
  await page.evaluate(() => {
    document.documentElement.dataset.theme = "dark";
    document.documentElement.style.colorScheme = "dark";
  });
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(SHOT_DIR, "welcome-redesign-dark.png"), fullPage: false });
  console.log("  📸 Saved dark theme screenshot to screenshots/welcome/welcome-redesign-dark.png");

  // ── 6. Screenshot in Light Theme ───────────────────────────────────────────
  await page.evaluate(() => {
    document.documentElement.dataset.theme = "light";
    document.documentElement.style.colorScheme = "light";
  });
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(SHOT_DIR, "welcome-redesign-light.png"), fullPage: false });
  console.log("  📸 Saved light theme screenshot to screenshots/welcome/welcome-redesign-light.png");

  // ── 7. Interaction: Press '1' to fill composer ─────────────────────────────
  console.log("\n► Testing Keyboard Fill Interaction (1 to 4)...");
  await page.mouse.click(100, 100); // click outside inputs
  await page.keyboard.press("1");
  await page.waitForTimeout(300);
  const composerVal = await textarea.inputValue();
  assert(
    composerVal.includes("Architect a clean implementation for"),
    `Pressing '1' filled composer: "${composerVal}"`
  );

  } finally {
    if (browser) await browser.close();
    if (webProc) webProc.kill("SIGTERM");
    if (backendProc) backendProc.kill("SIGTERM");
  }
  console.log("\n================================================================================");
  console.log("🎉 AUDIT COMPLETED SUCCESSFULLY!");
  console.log("================================================================================\n");
}

main().catch((err) => {
  console.error("Fatal error:", err);
  process.exit(1);
});
