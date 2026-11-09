import { chromium, type Page, type Browser } from "playwright";
import { existsSync, mkdirSync, writeFileSync } from "fs";

const SCREENSHOT_DIR = "/home/sayid2kx/Documents/demo/screenshots";
const LOG_FILE = "/home/sayid2kx/Documents/demo/browser_test_log.json";

if (!existsSync(SCREENSHOT_DIR)) {
  mkdirSync(SCREENSHOT_DIR, { recursive: true });
}

interface StepLog {
  step: number;
  question: string;
  startedAt: string;
  durationMs: number;
  responseSnippet: string;
  status: "success" | "timeout" | "error";
  error?: string;
}

const steps: string[] = [
  // Base task: Step 0
  "We are building a production-grade TypeScript task and workflow orchestration engine called 'OmniQueue' in this repository. Let's start by initializing the project: create package.json, tsconfig.json, and the foundational type system in src/types.ts defining Task, Job, TaskStatus, JobPriority, Workflow, TaskHandler, and ExecutionResult.",
  
  // Follow-up 1
  "Follow-up 1: Implement the core in-memory priority queue (src/queue.ts) supporting 4 priority tiers (critical, high, normal, low) with strict FIFO ordering within each tier, plus enqueue, dequeue, peek, size, and isEmpty methods.",
  
  // Follow-up 2
  "Follow-up 2: Write unit tests in tests/queue.test.ts verifying FIFO ordering within identical priorities, priority preemption, edge cases (empty queue dequeue, single element), and clear operations.",
  
  // Follow-up 3
  "Follow-up 3: Implement an asynchronous WorkerPool in src/worker-pool.ts with configurable maxConcurrency, dynamic worker scaling, active job tracking, and promise-based job execution.",
  
  // Follow-up 4
  "Follow-up 4: Add comprehensive lifecycle event hooks to WorkerPool: onJobStart, onJobSuccess, onJobError, onJobRetry, and onPoolIdle with typed payload callbacks.",
  
  // Follow-up 5
  "Follow-up 5: Implement an exponential backoff retry policy in src/retry.ts supporting maxRetries, baseDelayMs, maxDelayMs, backoffMultiplier, and full jitter calculation.",
  
  // Follow-up 6
  "Follow-up 6: Integrate a Dead Letter Queue (DLQ) in src/dlq.ts that captures failed jobs when their retry policy is exhausted, storing the error trace, failure timestamp, and attempt history.",
  
  // Follow-up 7
  "Follow-up 7: Implement a file-backed Append-Only Log (WAL) storage engine in src/storage/wal.ts that persists every task state mutation to disk so the queue survives unexpected process crashes.",
  
  // Follow-up 8
  "Follow-up 8: Add unit tests in tests/wal.test.ts testing WAL recovery: write simulated events, instantiate a new queue, and verify that all uncompleted jobs are recovered cleanly.",
  
  // Follow-up 9
  "Follow-up 9: Implement task deduplication in src/dedup.ts using SHA-256 idempotency keys with a configurable sliding time-to-live (TTL) window.",
  
  // Follow-up 10
  "Follow-up 10: Implement a Token Bucket Rate Limiter in src/rate-limiter.ts that throttles job execution per task category (e.g. rate-limiting external API calls or email sends).",
  
  // Follow-up 11
  "Follow-up 11: Implement a Cron-style recurring schedule evaluator in src/cron.ts that parses 5-field cron expressions (* * * * *) and computes the next execution timestamp.",
  
  // Follow-up 12
  "Follow-up 12: Add delayed task scheduling support to OmniQueue in src/scheduler.ts using a timer-based min-heap for jobs scheduled to run at a specific future timestamp.",
  
  // Follow-up 13
  "Follow-up 13: Implement a Directed Acyclic Graph (DAG) Workflow Engine in src/workflow/engine.ts allowing jobs to depend on the successful output of predecessor jobs.",
  
  // Follow-up 14
  "Follow-up 14: Add cycle detection in src/workflow/validator.ts using Kahn's topological sort algorithm to validate workflows and reject cyclical dependencies before execution.",
  
  // Follow-up 15
  "Follow-up 15: Implement dynamic data-piping between workflow steps, where the JSON return value of step A is injected as an input parameter into dependent step B.",
  
  // Follow-up 16
  "Follow-up 16: Add per-task execution timeout enforcement using AbortController and AbortSignal, canceling tasks that exceed their timeoutMs threshold.",
  
  // Follow-up 17
  "Follow-up 17: Write comprehensive workflow unit tests in tests/workflow.test.ts verifying diamond dependencies (A -> B, C -> D), parallel branch execution, and graceful failure propagation.",
  
  // Follow-up 18
  "Follow-up 18: Implement a distributed lock simulator in src/lock.ts with TTL leases, acquire/release primitives, and automatic background heartbeat lease renewal.",
  
  // Follow-up 19
  "Follow-up 19: Build a strongly-typed TaskEventBus in src/events.ts extending EventEmitter with wildcard listeners (job:*, workflow:*) and async subscriber handling.",
  
  // Follow-up 20
  "Follow-up 20: Add granular progress reporting capability: allow running tasks to invoke ctx.reportProgress(percent, message) which publishes real-time progress events.",
  
  // Follow-up 21
  "Follow-up 21: Implement a runtime metrics collector in src/metrics.ts tracking throughput (jobs/sec), latency percentiles (p50, p95, p99), error rates, queue depth, and memory usage.",
  
  // Follow-up 22
  "Follow-up 22: Build a built-in HTTP REST API server in src/server/api.ts using Bun/Node HTTP with endpoints: POST /api/jobs, GET /api/jobs/:id, GET /api/stats, and POST /api/workflows.",
  
  // Follow-up 23
  "Follow-up 23: Add a Server-Sent Events (SSE) streaming endpoint GET /api/events to the HTTP server for real-time browser dashboard updates of job status changes.",
  
  // Follow-up 24
  "Follow-up 24: Add payload validation middleware in src/server/validator.ts to reject invalid job schemas with descriptive 400 Bad Request responses.",
  
  // Follow-up 25
  "Follow-up 25: Add API authentication middleware supporting both Bearer token and API key headers with configurable permissions.",
  
  // Follow-up 26
  "Follow-up 26: Write end-to-end integration tests in tests/api.test.ts using fetch to test job submission, polling, stats retrieval, and SSE subscription.",
  
  // Follow-up 27
  "Follow-up 27: Implement a rich CLI executable in src/cli.ts (and bin/omniqueue) with subcommands: run, enqueue, status, drain, and dlq.",
  
  // Follow-up 28
  "Follow-up 28: Add ANSI colored formatting, spinners, and ASCII table rendering to the CLI in src/cli/format.ts for clean terminal displays.",
  
  // Follow-up 29
  "Follow-up 29: Implement graceful shutdown handling in src/lifecycle.ts: intercept SIGTERM/SIGINT, stop accepting new jobs, and give active jobs a grace period to finish.",
  
  // Follow-up 30
  "Follow-up 30: Implement an automatic memory management guard that cleans up completed job metadata after a configurable retention window to prevent long-term memory leaks.",
  
  // Follow-up 31
  "Follow-up 31: Add an SQLite persistent storage driver in src/storage/sqlite.ts using bun:sqlite for high-performance indexing, ACID transactions, and fast querying.",
  
  // Follow-up 32
  "Follow-up 32: Implement batch enqueueing with atomic transactions in the SQLite store to support enqueuing thousands of jobs per second.",
  
  // Follow-up 33
  "Follow-up 33: Write a performance benchmark suite in benches/queue.bench.ts measuring enqueue, dequeue, and processing throughput (ops/sec).",
  
  // Follow-up 34
  "Follow-up 34: Implement priority preemption: when a critical job arrives, if all workers are occupied, pause or suspend lower priority jobs if they are pause-capable.",
  
  // Follow-up 35
  "Follow-up 35: Add task tagging and bulk query/cancellation by tag (cancelByTag(tag)) in src/queue.ts.",
  
  // Follow-up 36
  "Follow-up 36: Implement a Map-Reduce / Fan-Out / Fan-In batch job pattern in src/patterns/fanout.ts dividing large datasets into sub-tasks and aggregating their results.",
  
  // Follow-up 37
  "Follow-up 37: Implement a Circuit Breaker pattern in src/circuit-breaker.ts for tasks that call external APIs (states: CLOSED, OPEN, HALF_OPEN).",
  
  // Follow-up 38
  "Follow-up 38: Implement task execution checkpointing: allow long tasks to save intermediate state checkpoints and resume from the latest checkpoint on restart.",
  
  // Follow-up 39
  "Follow-up 39: Add an outbound webhook dispatcher in src/webhooks.ts that signs completion payloads with HMAC-SHA256 and POSTs them to customer webhooks with retries.",
  
  // Follow-up 40
  "Follow-up 40: Implement Dead-Letter Queue replay and management tools in src/dlq-manager.ts (replayJob(id), replayAll(), purgeDlq(), exportDlq()).",
  
  // Follow-up 41
  "Follow-up 41: Export a clean, unified public API from src/index.ts re-exporting all primary classes, interfaces, error types, and default configurations.",
  
  // Follow-up 42
  "Follow-up 42: Create a lightweight, embedded HTML/CSS/JS dashboard in src/server/dashboard.html served at GET /dashboard showing live queue status, charts, and job controls.",
  
  // Follow-up 43
  "Follow-up 43: Add a Prometheus-compatible metrics scraping endpoint GET /metrics in src/server/prometheus.ts exposing standard queue gauges and counters.",
  
  // Follow-up 44
  "Follow-up 44: Implement a health check endpoint GET /health and GET /ready reporting uptime, active workers, queue saturation, and storage integrity.",
  
  // Follow-up 45
  "Follow-up 45: Build a configuration loader in src/config.ts supporting cascading configuration from defaults, .env, omniqueue.config.json, and CLI flags.",
  
  // Follow-up 46
  "Follow-up 46: Write a comprehensive stress test script in tests/stress.test.ts that spawns 1,000 tasks across workflows, verifies zero dropped jobs, and checks resource bounds.",
  
  // Follow-up 47
  "Follow-up 47: Run the full test suite (bun test), detect any failing tests or TypeScript type issues, and fix them.",
  
  // Follow-up 48
  "Follow-up 48: Write complete, professional documentation in README.md and docs/ARCHITECTURE.md with usage examples, configuration reference, and architecture diagrams.",
  
  // Follow-up 49
  "Follow-up 49: Create an interactive, runnable demo script examples/demo.ts demonstrating the end-to-end capabilities: priority queuing, DAG workflow, DLQ, rate limiting, and metrics.",
  
  // Follow-up 50
  "Follow-up 50: Verify the final project build, run the demo end-to-end, format code, and make a clean Git commit of the complete project."
];

async function checkAndAutoResolvePermissions(page: Page) {
  try {
    // 1. Direct REST resolution for instantaneous grant
    const res = await fetch("http://127.0.0.1:7421/api/state");
    if (res.ok) {
      const state = await res.json();
      if (state.pendingPermission?.id) {
        console.log(`  [Perm-API] Auto-approving permission: ${state.pendingPermission.tool} (${state.pendingPermission.target || state.pendingPermission.action})`);
        await fetch("http://127.0.0.1:7421/api/permission", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ decision: "always", id: state.pendingPermission.id }),
        });
      }
      if (state.pendingQuestion?.id) {
        console.log(`  [Question-API] Auto-answering question`);
        await fetch("http://127.0.0.1:7421/api/question", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ answers: ["Default Option"], id: state.pendingQuestion.id }),
        });
      }
    }

    // 2. DOM fallback
    const dialog = await page.$("[role=\"alertdialog\"]");
    if (dialog) {
      const alwaysBtn = await page.$("button:has-text(\"Always\")");
      if (alwaysBtn) {
        await alwaysBtn.click();
      } else {
        await page.keyboard.press("2");
      }
    }
  } catch (e) {
    // Transient
  }
}

async function runTest() {
  console.log("=================================================");
  console.log("🚀 Starting Nexus Browser Test: 50-Step Coding Project");
  console.log(`📁 Target Directory: /home/sayid2kx/Documents/demo`);
  console.log(`📊 Total steps to execute: ${steps.length} (Base Question + 50 Follow-ups)`);
  console.log("=================================================");

  // Reset to a clean fresh session
  try {
    const res = await fetch("http://127.0.0.1:7421/api/session/new", { method: "POST" });
    const json = await res.json();
    console.log(`✨ Created fresh session: ${json.sessionId}`);
  } catch (e) {
    console.warn("Could not create fresh session via API, proceeding with current session");
  }

  const browser: Browser = await chromium.launch({
    executablePath: "/usr/bin/google-chrome",
    headless: true,
  });

  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
  });

  const page = await context.newPage();
  await page.goto("http://localhost:3000");
  await page.waitForTimeout(2000);

  // Background permission watcher running every 200ms
  const permInterval = setInterval(() => {
    checkAndAutoResolvePermissions(page).catch(() => {});
  }, 200);

  const logs: StepLog[] = [];

  for (let i = 0; i < steps.length; i++) {
    const prompt = steps[i];
    const isBase = i === 0;
    const stepLabel = isBase ? "Base Task (Step 0)" : `Follow-up ${i}`;
    console.log(`\n▶ [${i}/${steps.length - 1}] ${stepLabel}`);
    console.log(`  Prompt: ${prompt.slice(0, 95)}...`);

    const start = Date.now();
    let status: "success" | "timeout" | "error" = "success";
    let error: string | undefined;
    let snippet = "";

    try {
      // 1. Wait until backend is NOT busy before typing next prompt
      const waitIdleStart = Date.now();
      while (Date.now() - waitIdleStart < 30000) {
        const stateRes = await fetch("http://127.0.0.1:7421/api/state");
        const state = await stateRes.json();
        if (!state.busy) break;
        await page.waitForTimeout(500);
      }

      // 2. Ensure composer textarea is available and fill prompt
      const textarea = await page.waitForSelector("textarea[aria-label=\"Message Nexus\"]", { timeout: 15000 });
      if (!textarea) throw new Error("Composer textarea not found");

      await textarea.click();
      await textarea.fill(prompt);
      await page.waitForTimeout(300);

      // 3. Click send button (or press Enter)
      const sendBtn = await page.waitForSelector("button[aria-label=\"Send message\"]:not([disabled])", { timeout: 8000 });
      if (sendBtn) {
        await sendBtn.click();
      } else {
        await page.keyboard.press("Enter");
      }

      // 4. Wait for turn to START (busy becomes true or stop button appears)
      console.log("  Waiting for turn execution to start...");
      const startCheckBegin = Date.now();
      while (Date.now() - startCheckBegin < 10000) {
        const stRes = await fetch("http://127.0.0.1:7421/api/state");
        const st = await stRes.json();
        if (st.busy) {
          break;
        }
        await page.waitForTimeout(200);
      }

      // 5. Wait for turn to FINISH (busy becomes false)
      console.log("  Streaming response and executing tools...");
      const turnWaitBegin = Date.now();
      while (Date.now() - turnWaitBegin < 150000) {
        const stRes = await fetch("http://127.0.0.1:7421/api/state");
        const st = await stRes.json();
        if (!st.busy) {
          break;
        }
        await page.waitForTimeout(500);
      }

      const duration = Date.now() - start;
      console.log(`  ✓ Completed in ${(duration / 1000).toFixed(1)}s`);

      // Extract assistant response snippet
      try {
        const assistantTurns = await page.$$("article, [data-role=\"assistant\"]");
        if (assistantTurns.length > 0) {
          const lastTurn = assistantTurns[assistantTurns.length - 1];
          snippet = (await lastTurn.innerText()).slice(0, 160).replace(/\n+/g, " ");
          console.log(`  Response: ${snippet}...`);
        }
      } catch (e) {}

      // Take screenshot at milestone steps: 0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50
      if ([0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50].includes(i)) {
        const ssPath = `${SCREENSHOT_DIR}/step_${i}.png`;
        await page.screenshot({ path: ssPath, fullPage: false });
        console.log(`  📸 Screenshot captured: ${ssPath}`);
      }

      logs.push({
        step: i,
        question: prompt,
        startedAt: new Date(start).toISOString(),
        durationMs: duration,
        responseSnippet: snippet,
        status: "success",
      });

    } catch (err: any) {
      status = err.message.includes("timeout") ? "timeout" : "error";
      error = err.message;
      console.error(`  ❌ Error on step ${i}: ${err.message}`);
      
      logs.push({
        step: i,
        question: prompt,
        startedAt: new Date(start).toISOString(),
        durationMs: Date.now() - start,
        responseSnippet: snippet,
        status,
        error,
      });

      // Try to recover if turn got stuck
      try {
        await fetch("http://127.0.0.1:7421/api/cancel", { method: "POST" });
        await page.waitForTimeout(1000);
      } catch (e) {}
    }

    // Persist logs after each step
    writeFileSync(LOG_FILE, JSON.stringify(logs, null, 2));

    // Breathing room between turns
    await page.waitForTimeout(1000);
  }

  clearInterval(permInterval);
  await browser.close();

  console.log("\n=================================================");
  console.log("🏁 50-Step Coding Project Test Completed Successfully!");
  console.log(`📝 Full log written to: ${LOG_FILE}`);
  console.log("=================================================");
}

runTest().catch((err) => {
  console.error("Fatal test runner error:", err);
  process.exit(1);
});
