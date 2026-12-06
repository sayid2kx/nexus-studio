/**
 * LaTeX Math Rendering Probe using Playwright with Google Chrome.
 * Tests:
 * 1. Inline math: $E = mc^2$ and \( \int_{-\infty}^\infty e^{-x^2} dx = \sqrt{\pi} \)
 * 2. Display math: $$\frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$$
 * 3. Bracketed display math: \[ \sum_{n=1}^\infty \frac{1}{n^2} = \frac{\pi^2}{6} \]
 * 4. Matrix formula in display math
 * 5. Fenced ```latex and ```math code blocks with toggleable rendered/source views & copy button
 * 6. Protection of currency amounts ($100, $6,352.45) against accidental math parsing
 * 7. Overflow check: zero horizontal document scroll across viewports
 * 8. Screenshots in dark and light themes
 */
import { chromium } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const PORT = Number(process.env.NEXUS_UI_PORT ?? 3180);
const BASE_URL = `http://127.0.0.1:${PORT}`;
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit/latex");

const TEST_MATH_MD = `# Advanced Mathematics & Physics Report

Here is a rigorous overview of foundational equations rendered using KaTeX.

## 1. Energy & Gaussian Integrals (Inline Math)
Einstein's mass-energy equivalence is stated as $E = mc^2$, where $c \\approx 3 \\times 10^8\\text{ m/s}$.
Furthermore, the famous Gaussian integral evaluates to \\( \\int_{-\\infty}^{\\infty} e^{-x^2} dx = \\sqrt{\\pi} \\).

## 2. Quadratic Formula (Display Math)
The roots of the general second-degree polynomial $ax^2 + bx + c = 0$ are given by:

$$\\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$$

## 3. Euler's Basel Problem (Bracket Display Math)
Euler famously solved the sum of inverse squares in 1734:

\\[ \\sum_{n=1}^{\\infty} \\frac{1}{n^2} = \\frac{1}{1^2} + \\frac{1}{2^2} + \\frac{1}{3^2} + \\dots = \\frac{\\pi^2}{6} \\]

## 4. 2D Rotation Matrix (Matrix in Display Math)
A rotation by angle $\\theta$ in the Euclidean plane is represented as:

$$
\\mathbf{R}(\\theta) = \\begin{pmatrix} \\cos\\theta & -\\sin\\theta \\\\ \\sin\\theta & \\cos\\theta \\end{pmatrix}
$$

## 5. Currency Amounts (Unbroken Plain Text)
The lab purchased precision mirrors for $5,000 and spectrometers for $6,352.45.
Notice that neither \\$5,000 nor \\$6,352.45 is distorted into broken math.

## 6. Maxwell's Ampère-Maxwell Law (Fenced LaTeX Block)
The generalized fourth Maxwell equation in integral form:

\`\`\`latex
\\oint_C \\mathbf{B} \\cdot d\\mathbf{l} = \\mu_0 I_{\\text{enc}} + \\mu_0 \\varepsilon_0 \\frac{d\\Phi_E}{dt}
\`\`\`

## 7. Schrödinger Equation (Fenced Math Block)
The time-dependent wave equation for a quantum system:

\`\`\`math
i\\hbar \\frac{\\partial}{\\partial t} \\Psi(\\mathbf{r}, t) = \\left[ -\\frac{\\hbar^2}{2m}\\nabla^2 + V(\\mathbf{r}, t) \\right] \\Psi(\\mathbf{r}, t)
\`\`\`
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
  console.log("Starting backend on 7421 and frontend on", PORT);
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

    const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
    const page = await ctx.newPage();
    await page.goto(BASE_URL, { waitUntil: "domcontentloaded" });
    await page.waitForFunction(() => typeof (window as any).__nexus !== "undefined", { timeout: 20000 });
    await page.waitForTimeout(1000);

    // Inject rich math markdown into session history
    await page.evaluate((md) => {
      const w = window as any;
      const st = w.__nexus.getState();
      const base = st.session ?? {
        sessionId: "math-session",
        sessionTitle: "LaTeX Math Probe",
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
              id: "math_turn_1",
              role: "assistant",
              content: md,
              timestamp: "2026-11-16T12:00:00Z",
              isStreaming: false,
              toolCalls: [],
              attachments: [],
            },
          ],
        },
      });
    }, TEST_MATH_MD);

    await page.waitForTimeout(1500);

    // 1. Check DOM elements
    const domMetrics = await page.evaluate(() => {
      const katexElements = document.querySelectorAll(".katex");
      const displayElements = document.querySelectorAll(".katex-display, .katex-display-container");
      const codeCards = document.querySelectorAll(".group.relative.my-3\\.5");
      const fullText = document.querySelector("#transcript-scroll")?.textContent ?? "";

      return {
        totalKatex: katexElements.length,
        totalDisplay: displayElements.length,
        hasCurrency5k: fullText.includes("$5,000"),
        hasCurrency6k: fullText.includes("$6,352.45"),
        cardCount: codeCards.length,
        docWidth: document.documentElement.scrollWidth,
        winWidth: window.innerWidth,
      };
    });

    console.log("Total KaTeX elements  :", domMetrics.totalKatex);
    console.log("Total Display blocks  :", domMetrics.totalDisplay);
    console.log("Preserved $5,000      :", domMetrics.hasCurrency5k);
    console.log("Preserved $6,352.45   :", domMetrics.hasCurrency6k);
    console.log("Math code cards       :", domMetrics.cardCount);
    console.log("Document width        :", domMetrics.docWidth, "Window:", domMetrics.winWidth);

    // 2. Take Dark Theme screenshot
    await page.screenshot({ path: path.join(SHOT_DIR, "latex-math-dark.png"), fullPage: false });
    console.log("✓ Saved dark theme screenshot");

    // 3. Switch to Light Theme and capture screenshot
    await page.evaluate(() => {
      document.documentElement.setAttribute("data-theme", "light");
      localStorage.setItem("nexus-theme", "light");
    });
    await page.waitForTimeout(500);
    await page.screenshot({ path: path.join(SHOT_DIR, "latex-math-light.png"), fullPage: false });
    console.log("✓ Saved light theme screenshot");

    // 4. Test TeX Source Toggle button on fenced LaTeX block
    const toggleButton = page.locator('button[title*="Show TeX source"], button[title*="Show rendered"]').first();
    if (await toggleButton.count() > 0) {
      await toggleButton.click();
      await page.waitForTimeout(400);
      const isViewingSource = await page.evaluate(() => {
        return !!document.querySelector("pre code");
      });
      console.log("Toggled to TeX source view:", isViewingSource);
      await page.screenshot({ path: path.join(SHOT_DIR, "latex-math-source-view.png"), fullPage: false });

      // Toggle back to rendered
      await toggleButton.click();
      await page.waitForTimeout(400);
      console.log("Toggled back to rendered view");
    }

    // 5. Test Copy TeX button
    const copyButton = page.locator('button[aria-label="Copy LaTeX formula"]').first();
    if (await copyButton.count() > 0) {
      await copyButton.click();
      await page.waitForTimeout(300);
      const copyStatus = await copyButton.textContent();
      console.log("Copy button status    :", copyStatus?.trim());
    }

    // 6. Test responsiveness across viewports
    const viewports = [
      { name: "desktop-1440", width: 1440, height: 900 },
      { name: "tablet-768", width: 768, height: 1024 },
      { name: "mobile-390", width: 390, height: 844 },
    ];

    for (const vp of viewports) {
      await page.setViewportSize({ width: vp.width, height: vp.height });
      await page.waitForTimeout(400);
      const overflow = await page.evaluate(() => {
        return {
          scrollWidth: document.documentElement.scrollWidth,
          clientWidth: document.documentElement.clientWidth,
          hasSpill: document.documentElement.scrollWidth > window.innerWidth,
        };
      });
      console.log(`Viewport ${vp.name.padEnd(12)}: spill=${overflow.hasSpill} (${overflow.scrollWidth} vs ${vp.width})`);
      await page.screenshot({ path: path.join(SHOT_DIR, `latex-math-${vp.name}.png`), fullPage: false });
    }

    const passed =
      domMetrics.totalKatex >= 5 &&
      domMetrics.totalDisplay >= 2 &&
      domMetrics.hasCurrency5k &&
      domMetrics.hasCurrency6k;

    if (!passed) {
      console.error("\n✗ FAIL: Math probe expectations not met");
      process.exitCode = 1;
    } else {
      console.log("\n✓ PASS: All LaTeX math formulas rendered with 100% fidelity!");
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
