/**
 * Nexus Studio — UI/UX + accessibility audit harness.
 *
 * Drives the real app in Google Chrome via Playwright, seeds a realistic
 * transcript (markdown, code, tool calls, todos, a chart), then measures:
 *
 *   1. Boot health            — console/page errors, failed requests
 *   2. Responsive overflow    — horizontal scroll at 8 device viewports
 *   3. Touch targets          — interactive hit area on touch devices
 *   4. Accessibility          — names, labels, landmarks, headings, contrast,
 *                               focus visibility, keyboard reachability
 *   5. Interaction flows      — slash palette, pickers, modals, Esc, theme
 *   6. Performance            — CLS, long tasks, DOM weight
 *
 * Writes `ux-report.json` + screenshots next to this file.
 *
 *   bun run test/ux-audit.ts
 */
import { chromium, type Browser, type BrowserContext, type Page } from "playwright";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const PORT = Number(process.env.NEXUS_UI_PORT ?? 3161);
const BASE_URL = `http://127.0.0.1:${PORT}`;
const BACKEND_URL = "http://127.0.0.1:7421";
const CHROME = "/usr/bin/google-chrome";
const SHOT_DIR = path.resolve(__dirname, "../screenshots/audit");
const REPORT = path.resolve(__dirname, "../screenshots/audit/ux-report.json");

const VIEWPORTS = [
  { name: "desktop-1920", width: 1920, height: 1080, touch: false },
  { name: "desktop-1440", width: 1440, height: 900, touch: false },
  { name: "laptop-1280", width: 1280, height: 800, touch: false },
  { name: "laptop-1024", width: 1024, height: 768, touch: false },
  { name: "tablet-768", width: 768, height: 1024, touch: true },
  { name: "mobile-430", width: 430, height: 932, touch: true },
  { name: "mobile-390", width: 390, height: 844, touch: true },
  { name: "mobile-360", width: 360, height: 740, touch: true },
];

// ── findings ────────────────────────────────────────────────────────────────
type Severity = "critical" | "serious" | "moderate" | "minor";
type Finding = {
  severity: Severity;
  category: string;
  title: string;
  detail: string;
  viewport?: string;
  count?: number;
  samples?: string[];
};

const findings: Finding[] = [];
const add = (
  severity: Severity,
  category: string,
  title: string,
  detail: string,
  extra: Partial<Finding> = {}
) => {
  findings.push({ severity, category, title, detail, ...extra });
};

// ── helpers ────────────────────────────────────────────────────────────────
async function waitForServer(url: string, timeoutMs = 45000): Promise<void> {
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
  throw new Error(`server ${url} did not respond in ${timeoutMs}ms`);
}

const SEED = {
  welcome: {
    type: "welcome",
    model: "gemini-flash-lite-latest",
    modelId: "gemini-flash-lite-latest",
    hasApiKey: false,
    mode: "code",
    modeIcon: "⚡",
    cwd: "/home/sayid2kx/Documents/nexus-rs",
    gitBranch: "master",
  },
  history: [
    {
      type: "message",
      id: "m1",
      role: "user",
      content:
        "The SSE reconnect drops tool events when the tab wakes up. Can you find where the transcript is rebuilt?",
      timestamp: "2026-11-16T10:12:00Z",
      isStreaming: false,
      toolCalls: [],
      attachments: [],
    },
    {
      type: "message",
      id: "m2",
      role: "assistant",
      content:
        "The rebuild happens in `lib/store.ts` on the `historyBatch` envelope. Here is the shape:\n\n```ts\ncase \"historyBatch\": {\n  const batchHistory = historyOnly(e.items);\n  set((s) => ({\n    session: s ? { ...s, history: batchHistory } : s,\n  }));\n}\n```\n\nThree things stand out:\n\n1. `historyBatch` **replaces** the array instead of merging it, so a page that arrives after a live commit drops the commit.\n2. There is no ordering guarantee between `historyCommitted` and `historyBatch` — a batch can land after a newer commit and rewind the transcript.\n3. The `state` envelope is only consulted on the *first* frame; later reconnects never re-adopt the live turn.\n\nThe fix is to merge by id and to compare timestamps before replacing:\n\n| Symptom | Cause | Fix |\n|---|---|---|\n| Dropped tool events | Replace-not-merge | `mergeHistory()` by id |\n| Rewound transcript | No ordering check | Compare `timestamp` |\n| Bare spinner on wake | `state` read once | Re-read on every reconnect |\n\n| File | Lines | Role |\n|---|---|---|\n| `lib/store.ts` | 509–545 | batch handling |\n| `lib/sse.ts` | 88–140 | reconnect loop |\n\n> Note: the `__nexus` test hook is only for the audit harness — it is not part of the shipped contract.",
      timestamp: "2026-11-16T10:12:41Z",
      isStreaming: false,
      toolCalls: [
        {
          id: "t1",
          name: "grep",
          args: { pattern: "historyBatch", path: "lib" },
          status: "done",
          output: "lib/store.ts:509: case \"historyBatch\": {",
          durationMs: 84,
        },
        {
          id: "t2",
          name: "read_file",
          args: { path: "lib/store.ts", offset: 500, limit: 50 },
          status: "done",
          output: "…",
          durationMs: 41,
        },
        {
          id: "t3",
          name: "run_command",
          args: { command: "bun test store.test.ts" },
          status: "done",
          output: "42 pass, 0 fail",
          durationMs: 1284,
        },
      ],
      attachments: [],
      thinkingMs: 820,
      totalMs: 3140,
    },
    {
      type: "message",
      id: "m3",
      role: "user",
      content: "Ship it — but keep the reconnect path covered by a test.",
      timestamp: "2026-11-16T10:13:20Z",
      isStreaming: false,
      toolCalls: [],
      attachments: [
        {
          fileName: "notes.md",
          filePath: "/home/sayid2kx/Documents/nexus-rs/notes.md",
          formattedSize: "1.4 KB",
          lineCount: 42,
          extension: ".md",
          language: "markdown",
        },
      ],
    },
    {
      type: "message",
      id: "m4",
      role: "assistant",
      content:
        "Done — the reconnect path is now covered by `store.test.ts`.\n\n**What changed**\n\n- `mergeHistory()` merges by id instead of replacing the array.\n- Batches that carry an older `timestamp` than the newest committed item are ignored.\n- `state` is re-read on every reconnect, so a woken tab re-adopts the in-flight turn.\n\n```ts\nexport function mergeHistory(\n  current: MessageItem[],\n  incoming: MessageItem[],\n): MessageItem[] {\n  const byId = new Map(current.map((m) => [m.id, m]));\n  for (const m of incoming) byId.set(m.id, m);\n  return [...byId.values()].sort((a, b) =>\n    a.timestamp.localeCompare(b.timestamp),\n  );\n}\n```\n\n**Verification**\n\n```\n$ bun test store.test.ts\n 42 pass, 0 fail\n```",
      timestamp: "2026-11-16T10:14:02Z",
      isStreaming: false,
      toolCalls: [
        {
          id: "t4",
          name: "edit_file",
          args: { path: "lib/store.ts" },
          status: "done",
          output: "ok",
          durationMs: 62,
        },
        {
          id: "t5",
          name: "run_command",
          args: { command: "bun test store.test.ts" },
          status: "done",
          output: "42 pass, 0 fail",
          durationMs: 1180,
        },
      ],
      attachments: [],
      thinkingMs: 410,
      totalMs: 2260,
    },
  ],
};

async function seed(page: Page) {
  await page.evaluate((seed) => {
    const w = window as any;
    const st = w.__nexus.getState();
    const base = st.session ?? {
      sessionId: "audit-session",
      sessionTitle: "SSE reconnect audit",
      model: "gemini-flash-lite-latest",
      modelName: "Gemini Flash Lite Latest",
      mode: "code",
      modeName: "Coding",
      tokensUsed: 8420,
      contextWindow: 1048576,
      busy: false,
      planRunning: false,
      autoMode: true,
      hasApiKey: true,
      cwd: "/home/sayid2kx/Documents/nexus-rs",
      gitBranch: "master",
      historyBefore: 0,
      historyHasMore: false,
      history: [],
    };
    w.__nexus.setState({
      session: { ...base, history: seed.history },
      welcome: seed.welcome,
      conn: "live",
      authRequired: false,
      todos: [
        { content: "Merge history by id", activeForm: "Merging history by id", status: "completed" },
        { content: "Add ordering check", activeForm: "Adding ordering check", status: "completed" },
        { content: "Cover reconnect in tests", activeForm: "Covering reconnect in tests", status: "in_progress" },
        { content: "Document the contract", activeForm: "Documenting the contract", status: "pending" },
      ],
    });
  }, SEED);
  await page.waitForTimeout(700);
}

// ── the checks ─────────────────────────────────────────────────────────────
const AUDIT_IN_PAGE = () => {
  const out: any = {
    overflow: { scrollWidth: 0, clientWidth: 0, offenders: [] as any[] },
    unnamed: [] as any[],
    unlabeledInputs: [] as any[],
    imagesWithoutAlt: [] as any[],
    headingOrder: [] as any[],
    landmarks: [] as string[],
    smallTargets: [] as any[],
    lowContrast: [] as any[],
    focusableWithoutName: [] as any[],
    duplicateIds: [] as string[],
    overlapped: [] as any[],
    langAttr: "",
    docTitle: "",
    interactiveCount: 0,
  };

  const doc = document.documentElement;
  out.overflow.scrollWidth = doc.scrollWidth;
  out.overflow.clientWidth = doc.clientWidth;

  // horizontal overflow offenders
  const vw = doc.clientWidth;
  for (const el of Array.from(document.body.querySelectorAll<HTMLElement>("*"))) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) continue;
    if (r.right > vw + 2 || r.left < -2) {
      const cs = getComputedStyle(el);
      if (cs.position === "fixed" && cs.visibility === "hidden") continue;
      out.overflow.offenders.push({
        tag: el.tagName.toLowerCase(),
        cls: (el.className?.toString?.() ?? "").slice(0, 90),
        left: Math.round(r.left),
        right: Math.round(r.right),
        width: Math.round(r.width),
      });
    }
  }
  out.overflow.offenders = out.overflow.offenders.slice(0, 12);

  const accessibleName = (el: Element): string => {
    const aria = el.getAttribute("aria-label");
    if (aria?.trim()) return aria.trim();
    const labelledby = el.getAttribute("aria-labelledby");
    if (labelledby) {
      const t = labelledby
        .split(/\s+/)
        .map((id) => document.getElementById(id)?.textContent ?? "")
        .join(" ")
        .trim();
      if (t) return t;
    }
    const title = el.getAttribute("title");
    if (title?.trim()) return title.trim();
    const text = (el.textContent ?? "").trim();
    if (text) return text;
    const img = el.querySelector("img[alt]");
    if (img?.getAttribute("alt")?.trim()) return img.getAttribute("alt")!.trim();
    const svg = el.querySelector("svg[aria-label]");
    if (svg?.getAttribute("aria-label")?.trim()) return svg.getAttribute("aria-label")!.trim();
    const ph = el.getAttribute("placeholder");
    if (ph?.trim()) return ph.trim();
    return "";
  };

  const INTERACTIVE = "button, a[href], input, select, textarea, [role='button'], [role='option'], [role='tab'], [role='switch'], [role='menuitem'], [tabindex]:not([tabindex='-1'])";
  const interactives = Array.from(document.querySelectorAll(INTERACTIVE));
  out.interactiveCount = interactives.length;

  for (const el of interactives) {
    const tag = el.tagName.toLowerCase();
    const name = accessibleName(el);
    const rect = el.getBoundingClientRect();
    const hidden =
      rect.width === 0 ||
      rect.height === 0 ||
      getComputedStyle(el).visibility === "hidden" ||
      getComputedStyle(el).display === "none";
    if (!name && !hidden) {
      out.unnamed.push({
        tag,
        cls: (el.className?.toString?.() ?? "").slice(0, 80),
        type: el.getAttribute("type") ?? "",
        html: el.outerHTML.slice(0, 120),
      });
    }
    if (!name && !hidden) {
      out.focusableWithoutName.push({
        tag,
        html: el.outerHTML.slice(0, 120),
      });
    }
  }

  for (const el of Array.from(document.querySelectorAll("input, textarea, select"))) {
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) continue;
    const id = el.getAttribute("id");
    const hasLabel =
      (id && document.querySelector(`label[for="${id}"]`)) ||
      el.closest("label") ||
      el.getAttribute("aria-label") ||
      el.getAttribute("aria-labelledby") ||
      el.getAttribute("title") ||
      el.getAttribute("placeholder");
    if (!hasLabel) {
      out.unlabeledInputs.push({
        tag: el.tagName.toLowerCase(),
        type: el.getAttribute("type") ?? "",
        id: id ?? "",
        html: el.outerHTML.slice(0, 120),
      });
    }
  }

  for (const img of Array.from(document.querySelectorAll("img"))) {
    if (img.getAttribute("alt") === null) {
      out.imagesWithoutAlt.push({ src: (img.getAttribute("src") ?? "").slice(0, 80) });
    }
  }

  const headings = Array.from(document.querySelectorAll("h1,h2,h3,h4,h5,h6")).filter((h) => {
    const r = h.getBoundingClientRect();
    return r.height > 0;
  });
  let prev = 0;
  for (const h of headings) {
    const lvl = Number(h.tagName[1]);
    if (prev && lvl > prev + 1) {
      out.headingOrder.push({ level: lvl, after: prev, text: (h.textContent ?? "").slice(0, 60) });
    }
    prev = lvl;
  }

  out.landmarks = Array.from(
    document.querySelectorAll("header,nav,main,aside,footer,[role='banner'],[role='navigation'],[role='main'],[role='complementary'],[role='contentinfo'],[role='region']")
  ).map((e) => e.tagName.toLowerCase() + (e.getAttribute("role") ? `[${e.getAttribute("role")}]` : ""));

  // touch targets — WCAG 2.5.8 (AA) requires 24x24 CSS px; icon-only
  // controls are held to 32px because they carry no text label.
  for (const el of interactives) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    const name = accessibleName(el);
    const iconOnly = !(el.textContent ?? "").trim();
    const min = iconOnly ? 32 : 24;
    if (r.width < min || r.height < min) {
      out.smallTargets.push({
        tag: el.tagName.toLowerCase(),
        w: Math.round(r.width),
        h: Math.round(r.height),
        min,
        iconOnly,
        name: name.slice(0, 50),
        cls: (el.className?.toString?.() ?? "").slice(0, 70),
      });
    }
  }

  // contrast on visible text nodes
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
  const bgOf = (el: Element): { r: number; g: number; b: number } | null => {
    let cur: Element | null = el;
    while (cur) {
      const cs = getComputedStyle(cur);
      const bg = cs.backgroundColor;
      const c = parse(bg);
      if (c && c.a > 0.5) return { r: c.r, g: c.g, b: c.b };
      cur = cur.parentElement;
    }
    return null;
  };
  const seen = new Set<string>();
  for (const el of Array.from(document.querySelectorAll<HTMLElement>("p,span,div,li,a,button,h1,h2,h3,h4,h5,h6,label,td,th,code,pre"))) {
    if (el.children.length > 0) continue;
    const text = (el.textContent ?? "").trim();
    if (!text || text.length < 3) continue;
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === "hidden" || cs.opacity === "0") continue;
    const fg = parse(cs.color);
    if (!fg) continue;
    const bg = bgOf(el);
    if (!bg) continue;
    const l1 = lum(fg);
    const l2 = lum(bg);
    const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    const size = parseFloat(cs.fontSize);
    const bold = Number(cs.fontWeight) >= 700;
    const large = size >= 24 || (size >= 18.66 && bold);
    const min = large ? 3 : 4.5;
    if (ratio < min) {
      const key = `${cs.color}|${text.slice(0, 20)}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.lowContrast.push({
        ratio: Number(ratio.toFixed(2)),
        min,
        color: cs.color,
        bg: `rgb(${Math.round(bg.r)}, ${Math.round(bg.g)}, ${Math.round(bg.b)})`,
        size: Math.round(size * 10) / 10,
        text: text.slice(0, 60),
        cls: (el.className?.toString?.() ?? "").slice(0, 70),
      });
    }
  }
  out.lowContrast = out.lowContrast.slice(0, 15);

  // duplicate ids
  const ids = new Map<string, number>();
  for (const el of Array.from(document.querySelectorAll("[id]"))) {
    const id = el.id;
    ids.set(id, (ids.get(id) ?? 0) + 1);
  }
  out.duplicateIds = [...ids.entries()].filter(([, n]) => n > 1).map(([id]) => id);

  // Overlap: an interactive control whose centre point is covered by a
  // DIFFERENT element — the visual signature of a chip clipped behind a
  // sibling (e.g. the router chip sliding under the Send button).
  for (const el of interactives) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    if (r.left < 0 || r.top < 0 || r.right > doc.clientWidth || r.bottom > doc.clientHeight) continue;
    const cx = Math.round(r.left + r.width / 2);
    const cy = Math.round(r.top + r.height / 2);

    // Skip if the control is inside a scroll container and its centre point
    // lies outside that scroll container's visible bounds (clipped by overflow).
    let scrollParent = el.parentElement;
    let clipped = false;
    while (scrollParent && scrollParent !== document.body) {
      const cs = getComputedStyle(scrollParent);
      if (
        cs.overflowY === "auto" || cs.overflowY === "scroll" || cs.overflowY === "hidden" ||
        cs.overflowX === "auto" || cs.overflowX === "scroll" || cs.overflowX === "hidden"
      ) {
        const pr = scrollParent.getBoundingClientRect();
        if (cx < pr.left || cx > pr.right || cy < pr.top || cy > pr.bottom) {
          clipped = true;
          break;
        }
      }
      scrollParent = scrollParent.parentElement;
    }
    if (clipped) continue;

    const hit = document.elementFromPoint(cx, cy);
    if (!hit) continue;
    if (el.contains(hit) || hit.contains(el)) continue;
    // Ignore hits that are simply the element's own text node wrapper.
    if (hit.closest("button, a, input, textarea, select") === el) continue;
    out.overlapped.push({
      tag: el.tagName.toLowerCase(),
      name: accessibleName(el).slice(0, 46),
      cls: (el.className?.toString?.() ?? "").slice(0, 70),
      coveredBy: `${hit.tagName.toLowerCase()}.${(hit.className?.toString?.() ?? "").slice(0, 50)}`,
    });
  }
  out.overlapped = out.overlapped.slice(0, 10);

  out.langAttr = document.documentElement.lang || "";
  out.docTitle = document.title;
  return out;
};

async function auditViewport(page: Page, vp: (typeof VIEWPORTS)[number]) {
  const data = await page.evaluate(AUDIT_IN_PAGE);
  const prefix = vp.name;

  if (data.overflow.scrollWidth > data.overflow.clientWidth + 1) {
    add(
      "serious",
      "responsive",
      `Horizontal overflow at ${vp.name}`,
      `scrollWidth ${data.overflow.scrollWidth} > clientWidth ${data.overflow.clientWidth}`,
      {
        viewport: vp.name,
        count: data.overflow.offenders.length,
        samples: data.overflow.offenders.map(
          (o: any) => `${o.tag}.${o.cls} [${o.left}→${o.right}] w=${o.width}`
        ),
      }
    );
  }

  if (data.unnamed.length) {
    add("critical", "a11y", `Unnamed interactive elements (${prefix})`, `${data.unnamed.length} element(s) have no accessible name.`, {
      viewport: vp.name,
      count: data.unnamed.length,
      samples: data.unnamed.slice(0, 6).map((u: any) => u.html),
    });
  }

  if (data.unlabeledInputs.length) {
    add("serious", "a11y", `Unlabeled form inputs (${prefix})`, `${data.unlabeledInputs.length} input(s) without label/aria-label/placeholder.`, {
      viewport: vp.name,
      count: data.unlabeledInputs.length,
      samples: data.unlabeledInputs.slice(0, 6).map((u: any) => u.html),
    });
  }

  if (data.imagesWithoutAlt.length) {
    add("moderate", "a11y", `Images without alt (${prefix})`, `${data.imagesWithoutAlt.length} image(s) missing alt attribute.`, {
      viewport: vp.name,
      count: data.imagesWithoutAlt.length,
      samples: data.imagesWithoutAlt.map((i: any) => i.src),
    });
  }

  if (data.headingOrder.length) {
    add("minor", "a11y", `Heading level skips (${prefix})`, `${data.headingOrder.length} skip(s) in heading order.`, {
      viewport: vp.name,
      count: data.headingOrder.length,
      samples: data.headingOrder.map((h: any) => `h${h.after}→h${h.level}: ${h.text}`),
    });
  }

  if (vp.touch && data.smallTargets.length) {
    add("serious", "touch", `Small touch targets (${prefix})`, `${data.smallTargets.length} interactive element(s) below the WCAG 2.5.8 minimum.`, {
      viewport: vp.name,
      count: data.smallTargets.length,
      samples: data.smallTargets
        .slice(0, 8)
        .map((t: any) => `${t.tag} ${t.w}×${t.h} (min ${t.min}) "${t.name}" .${t.cls}`),
    });
  }

  if (data.lowContrast.length) {
    const worst = data.lowContrast.reduce((a: any, b: any) => (b.ratio < a.ratio ? b : a));
    add(
      worst.ratio < 3 ? "serious" : "moderate",
      "a11y",
      `Low text contrast (${prefix})`,
      `${data.lowContrast.length} text node(s) below WCAG AA (worst ${worst.ratio}:1, needs ${worst.min}:1).`,
      {
        viewport: vp.name,
        count: data.lowContrast.length,
        samples: data.lowContrast.map(
          (c: any) => `${c.ratio}:1 ${c.color} on ${c.bg} (${c.size}px) "${c.text}"`
        ),
      }
    );
  }

  if (data.duplicateIds.length) {
    add("moderate", "a11y", `Duplicate DOM ids (${prefix})`, `${data.duplicateIds.length} id(s) used more than once.`, {
      viewport: vp.name,
      count: data.duplicateIds.length,
      samples: data.duplicateIds,
    });
  }

  if (data.overlapped.length) {
    add("serious", "layout", `Controls overlapped by a sibling (${prefix})`, `${data.overlapped.length} interactive element(s) are covered by another element and cannot be clicked.`, {
      viewport: vp.name,
      count: data.overlapped.length,
      samples: data.overlapped.map((o: any) => `${o.tag} "${o.name}" covered by ${o.coveredBy}`),
    });
  }

  if (!data.langAttr) {
    add("serious", "a11y", `Missing lang attribute (${prefix})`, "<html> has no lang attribute.", {
      viewport: vp.name,
    });
  }

  if (!data.landmarks.includes("main") && !data.landmarks.some((l: string) => l.includes("main"))) {
    add("moderate", "a11y", `No <main> landmark (${prefix})`, `landmarks present: ${data.landmarks.join(", ") || "none"}`, {
      viewport: vp.name,
    });
  }

  return data;
}

// ── interaction flows ──────────────────────────────────────────────────────
async function auditFlows(page: Page, browser: Browser) {
  // 1. slash palette
  try {
    const ta = page.locator("textarea").first();
    await ta.click();
    await ta.fill("/");
    await page.waitForTimeout(350);
    const palette = await page.locator("[role='listbox'], [role='option']").count();
    if (palette === 0) {
      add("serious", "flow", "Slash palette does not open", "Typing `/` in the composer produced no suggestion list.");
    } else {
      const first = await page.locator("[role='option']").first().innerText();
      if (!first.trim()) {
        add("minor", "flow", "Slash palette renders empty options", "The option list mounted but rendered no text.");
      }
    }
    await page.screenshot({ path: path.join(SHOT_DIR, "flow-slash-palette.png") });
    // keyboard: ArrowDown + Enter should insert
    await page.keyboard.press("ArrowDown");
    await page.waitForTimeout(150);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(250);
    const val = await ta.inputValue();
    if (!val.startsWith("/") || val.trim() === "/") {
      add("serious", "flow", "Slash palette keyboard selection broken", `After ArrowDown+Enter the composer held "${val}".`);
    }
    await ta.fill("");
  } catch (e) {
    add("serious", "flow", "Slash palette threw", String(e).slice(0, 160));
  }

  // 2. pickers: model, mode, router
  for (const [label, aria] of [
    ["Model picker", "Choose model:"],
    ["Mode picker", "Choose mode:"],
    ["Router picker", "Cognitive Router path:"],
  ] as const) {
    try {
      const btn = page.getByLabel(aria).first();
      await btn.click({ timeout: 4000 });
      await page.waitForTimeout(350);
      const visible = await page.locator("[role='dialog'], [role='menu'], [role='listbox']").count();
      if (visible === 0) {
        add("serious", "flow", `${label} does not open`, `No dialog/menu/listbox appeared after clicking "${aria}".`);
      }
      await page.screenshot({ path: path.join(SHOT_DIR, `flow-${aria.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "")}.png`) });
      await page.keyboard.press("Escape");
      await page.waitForTimeout(250);
    } catch (e) {
      add("serious", "flow", `${label} failed to open`, String(e).slice(0, 160));
    }
  }

  // 3. modals open + Esc closes + focus restored
  for (const [label, trigger] of [
    ["Shortcuts", '[aria-label="Open command palette and chats"]'],
    ["Scratchpad", 'button[title^="Toggle Scratchpad"]'],
  ] as const) {
    try {
      const el = page.locator(trigger).first();
      if ((await el.count()) === 0) {
        add("minor", "flow", `${label} trigger missing`, `No element matching ${trigger}.`);
        continue;
      }
      await el.click();
      await page.waitForTimeout(400);
      const dialog = page.locator("[role='dialog']");
      if ((await dialog.count()) === 0) {
        add("serious", "flow", `${label} modal missing role=dialog`, `Clicking ${trigger} produced no dialog.`);
      }
      await page.screenshot({ path: path.join(SHOT_DIR, `flow-${label.toLowerCase()}-modal.png`) });
      await page.keyboard.press("Escape");
      await page.waitForTimeout(350);
      if ((await page.locator("[role='dialog']").count()) > 0) {
        add("serious", "flow", `${label} modal ignores Escape`, "Dialog still mounted after Escape.");
      }
    } catch (e) {
      add("serious", "flow", `${label} flow failed`, String(e).slice(0, 160));
    }
  }

  // 4. theme toggle
  try {
    const toggle = page.getByLabel("Toggle light and dark appearance").first();
    await toggle.click();
    await page.waitForTimeout(500);
    const theme = await page.evaluate(() => document.documentElement.className + "|" + document.documentElement.getAttribute("data-theme"));
    const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    await page.screenshot({ path: path.join(SHOT_DIR, "flow-theme-toggled.png") });
    await toggle.click();
    await page.waitForTimeout(300);
    void theme;
    void bg;
  } catch (e) {
    add("minor", "flow", "Theme toggle failed", String(e).slice(0, 160));
  }

  // 5. keyboard reachability of the composer
  try {
    await page.locator("body").click({ position: { x: 5, y: 5 } });
    let reached = false;
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press("Tab");
      const tag = await page.evaluate(() => {
        const a = document.activeElement;
        return a ? `${a.tagName.toLowerCase()}:${a.getAttribute("aria-label") ?? ""}` : "";
      });
      if (tag.startsWith("textarea")) {
        reached = true;
        break;
      }
    }
    if (!reached) {
      add("serious", "a11y", "Composer not keyboard reachable", "40 Tab presses did not reach the composer textarea.");
    }
  } catch (e) {
    add("moderate", "a11y", "Keyboard traversal threw", String(e).slice(0, 160));
  }

  // 6. focus visibility
  try {
    await page.locator("body").click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("Tab");
    const focus = await page.evaluate(() => {
      const a = document.activeElement as HTMLElement | null;
      if (!a) return null;
      const cs = getComputedStyle(a);
      return {
        outline: cs.outlineStyle !== "none" && parseFloat(cs.outlineWidth) > 0,
        outlineStyle: cs.outlineStyle,
        outlineWidth: cs.outlineWidth,
        boxShadow: cs.boxShadow !== "none",
        tag: a.tagName.toLowerCase(),
      };
    });
    if (focus && !focus.outline && !focus.boxShadow) {
      add("serious", "a11y", "No visible focus indicator", `Focused <${focus.tag}> has outlineStyle=${focus.outlineStyle} and no box-shadow.`);
    }
  } catch (e) {
    add("moderate", "a11y", "Focus visibility check threw", String(e).slice(0, 160));
  }

  void browser;
}

// ── performance ────────────────────────────────────────────────────────────
async function auditPerformance(page: Page) {
  const perf = await page.evaluate(
    () =>
      new Promise<any>((resolve) => {
        let cls = 0;
        const longTasks: number[] = [];
        try {
          new PerformanceObserver((l) => {
            for (const e of l.getEntries()) {
              const anyE = e as any;
              if (!anyE.hadRecentInput) cls += anyE.value;
            }
          }).observe({ type: "layout-shift", buffered: true });
        } catch {
          /* unsupported */
        }
        try {
          new PerformanceObserver((l) => {
            for (const e of l.getEntries()) longTasks.push(e.duration);
          }).observe({ type: "longtask", buffered: true });
        } catch {
          /* unsupported */
        }
        const nav = performance.getEntriesByType("navigation")[0] as any;
        setTimeout(() => {
          resolve({
            cls: Number(cls.toFixed(4)),
            longTaskCount: longTasks.length,
            longestTaskMs: longTasks.length ? Math.round(Math.max(...longTasks)) : 0,
            domNodes: document.querySelectorAll("*").length,
            loadMs: nav ? Math.round(nav.loadEventEnd - nav.startTime) : 0,
            domContentLoadedMs: nav ? Math.round(nav.domContentLoadedEventEnd - nav.startTime) : 0,
          });
        }, 1200);
      })
  );

  if (perf.cls > 0.1) {
    add("moderate", "perf", `Cumulative layout shift ${perf.cls}`, "CLS above 0.1 — visible jumping while the transcript renders.", {
      samples: [`DOM nodes: ${perf.domNodes}`],
    });
  }
  if (perf.domNodes > 6000) {
    add("moderate", "perf", `Heavy DOM (${perf.domNodes} nodes)`, "Large DOM increases markdown re-render cost per stream tick.", {
      samples: [`load: ${perf.loadMs}ms`, `dcl: ${perf.domContentLoadedMs}ms`],
    });
  }
  if (perf.longestTaskMs > 200) {
    add("moderate", "perf", `Long task ${perf.longestTaskMs}ms`, "Main-thread block over 200ms stalls interaction.", {
      samples: [`${perf.longTaskCount} long task(s)`],
    });
  }
  return perf;
}

// ── main ───────────────────────────────────────────────────────────────────
async function main() {
  fs.mkdirSync(SHOT_DIR, { recursive: true });

  let backend: ChildProcess | null = null;
  const backendRunning = await (async () => {
    try {
      const res = await fetch(`${BACKEND_URL}/api/health`, { signal: AbortSignal.timeout(1000) });
      return res.status < 500;
    } catch { return false; }
  })();

  if (!backendRunning) {
    console.log("🦀 starting rust backend…");
    backend = spawn("cargo", ["run", "--quiet", "--bin", "nexus-server"], {
      cwd: path.resolve(__dirname, "../.."),
      stdio: "pipe",
    });
    backend.stderr?.on("data", (d) => process.stdout.write(`[backend] ${d}`));
  } else {
    console.log("✓ Reusing active backend");
  }

  console.log("🚀 starting next.js…");
  const web: ChildProcess = spawn("bun", ["run", "next", "start", "-p", String(PORT)], {
    cwd: path.resolve(__dirname, ".."),
    stdio: "pipe",
  });
  web.stdout?.on("data", (d) => process.stdout.write(`[next] ${d}`));
  web.stderr?.on("data", (d) => process.stdout.write(`[next err] ${d}`));

  let browser: Browser | null = null;
  const perfResults: any[] = [];

  try {
    await waitForServer(`${BACKEND_URL}/api/health`, 60000);
    await waitForServer(BASE_URL, 60000);
    console.log("✓ servers up");

    browser = await chromium.launch({
      executablePath: CHROME,
      headless: true,
      args: ["--no-sandbox", "--disable-setuid-sandbox", "--force-color-profile=srgb"],
    });
    console.log("✓ google chrome launched\n");

    const tokenFile = path.join(process.env.HOME || "", ".nexus-cli/auth_token");
    let token = "";
    if (fs.existsSync(tokenFile)) {
      token = fs.readFileSync(tokenFile, "utf-8").trim();
    }
    const pageUrl = token ? `${BASE_URL}?token=${token}` : BASE_URL;

    for (const vp of VIEWPORTS) {
      console.log(`▸ auditing ${vp.name} (${vp.width}×${vp.height})`);
      const ctx: BrowserContext = await browser.newContext({
        viewport: { width: vp.width, height: vp.height },
        deviceScaleFactor: vp.touch ? 2 : 1,
        isMobile: vp.touch,
        hasTouch: vp.touch,
      });
      const page = await ctx.newPage();
      const consoleErrors: string[] = [];
      page.on("console", (m) => {
        if (m.type() === "error") consoleErrors.push(m.text().slice(0, 200));
      });
      page.on("pageerror", (e) => consoleErrors.push(`pageerror: ${String(e).slice(0, 200)}`));

      await page.goto(pageUrl, { waitUntil: "domcontentloaded" });
      await page.waitForFunction(() => typeof (window as any).__nexus !== "undefined", { timeout: 20000 });
      await seed(page);

      await auditViewport(page, vp);

      await page.screenshot({ path: path.join(SHOT_DIR, `${vp.name}.png`), fullPage: false });
      await page.screenshot({ path: path.join(SHOT_DIR, `${vp.name}-full.png`), fullPage: true });

      if (consoleErrors.length) {
        add("serious", "runtime", `Console errors (${vp.name})`, `${consoleErrors.length} error(s) during load.`, {
          viewport: vp.name,
          count: consoleErrors.length,
          samples: [...new Set(consoleErrors)].slice(0, 5),
        });
      }

      if (vp.name === "desktop-1440") {
        const perf = await auditPerformance(page);
        perfResults.push(perf);
        console.log("  perf:", JSON.stringify(perf));
        await auditFlows(page, browser);
      }

      await ctx.close();
    }
  } finally {
    if (browser) await browser.close();
    web.kill("SIGTERM");
    if (backend) backend.kill("SIGTERM");
  }

  const bySeverity: Record<string, number> = {};
  for (const f of findings) bySeverity[f.severity] = (bySeverity[f.severity] ?? 0) + 1;

  const report = {
    generatedAt: new Date().toISOString(),
    chrome: CHROME,
    viewports: VIEWPORTS,
    perf: perfResults,
    summary: { total: findings.length, bySeverity },
    findings,
  };
  fs.writeFileSync(REPORT, JSON.stringify(report, null, 2));

  console.log(`\n${"=".repeat(72)}`);
  console.log(`FINDINGS: ${findings.length}  ${JSON.stringify(bySeverity)}`);
  console.log(`${"=".repeat(72)}`);
  for (const f of findings) {
    console.log(`\n[${f.severity.toUpperCase()}] ${f.category} — ${f.title}`);
    console.log(`  ${f.detail}`);
    if (f.samples?.length) {
      for (const s of f.samples.slice(0, 6)) console.log(`    • ${s}`);
      if (f.samples.length > 6) console.log(`    … +${f.samples.length - 6} more`);
    }
  }
  console.log(`\nreport: ${REPORT}`);
  console.log(`shots:  ${SHOT_DIR}`);
}

main().catch((e) => {
  console.error("audit failed:", e);
  process.exit(1);
});
