/**
 * Services runner — start the workspace once, use both clients by keyword:
 *
 *   bun run services          # backend + web UI, detached; terminal returns
 *   # web:  http://localhost:3000
 *   # term: type `nexus` in any terminal (interactive TUI, same session)
 *   bun run services:status   # what is running, managed by whom
 *   bun run services:stop     # stop what `services` started
 *
 * Unlike `bun run studio`, no client is attached here: quitting the TUI or
 * closing the browser never stops the services, and closing this terminal
 * does not either (children run under `setsid` as session leaders, with
 * output in `~/.nexus-cli/logs/services-<ts>.log`). Ownership and PIDs live
 * in `~/.nexus-cli/run/services.json`; a backend that was already running
 * is reused and deliberately left alone by `stop`.
 */
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  backendAddrFromUrl,
  backendPortFromUrl,
  backendUp,
  freeWebPort,
  portFree,
  resolveAuthToken,
  sleep,
  waitHealthy,
} from "./_lib.ts";

const rootDir = `${import.meta.dir}/..`;
const webDir = `${rootDir}/webui`;
const serverBin = `${rootDir}/target/debug/nexus-server`;
const BACKEND_URL = (process.env.NEXUS_BACKEND_URL ?? "http://127.0.0.1:7421").replace(/\/+$/, "");
const BACKEND_PORT = backendPortFromUrl(BACKEND_URL);
const BACKEND_ADDR = process.env.NEXUS_WEB_ADDR ?? backendAddrFromUrl(BACKEND_URL);

const runDir = path.join(os.homedir(), ".nexus-cli", "run");
const statePath = path.join(runDir, "services.json");
const logDir = path.join(os.homedir(), ".nexus-cli", "logs");

type Entry = { pid: number | null; owned: boolean; url: string; startedAt: string };
type State = { backend: Entry | null; web: Entry | null; logPath: string | null };

// ── state ────────────────────────────────────────────────────────────────
function readState(): State | null {
  try {
    const parsed = JSON.parse(fs.readFileSync(statePath, "utf-8")) as State;
    if (parsed && typeof parsed === "object" && "backend" in parsed && "web" in parsed) {
      return { backend: parsed.backend ?? null, web: parsed.web ?? null, logPath: parsed.logPath ?? null };
    }
  } catch {}
  return null;
}

function writeState(state: State) {
  fs.mkdirSync(runDir, { recursive: true, mode: 0o700 });
  const tmp = `${statePath}.tmp-${process.pid}`;
  fs.writeFileSync(tmp, JSON.stringify(state, null, 2) + "\n", { mode: 0o600 });
  fs.renameSync(tmp, statePath);
}

function clearState() {
  try {
    fs.unlinkSync(statePath);
  } catch {}
}

// ── process helpers ──────────────────────────────────────────────────────
function pidAlive(pid: number | null): boolean {
  if (!pid) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (err) {
    return (err as NodeJS.ErrnoException).code === "EPERM";
  }
}

/** Refuse to signal a recycled PID: the recorded process must still look
 *  like the thing we started (checked via /proc cmdline when available). */
function pidLooksLike(pid: number, needles: string[]): boolean {
  try {
    const cmdline = fs.readFileSync(`/proc/${pid}/cmdline`, "utf-8").replace(/\0/g, " ");
    if (!cmdline.trim()) return true; // kernel thread / unreadable — do not block
    return needles.some((needle) => cmdline.includes(needle));
  } catch {
    return true;
  }
}

function signalEntry(entry: Entry, group: boolean, signal: NodeJS.Signals, needles: string[]) {
  if (!entry.owned || !entry.pid || !pidAlive(entry.pid)) return false;
  if (!pidLooksLike(entry.pid, needles)) {
    console.log(`  ⚠️   pid ${entry.pid} no longer looks like this service — leaving it alone`);
    return false;
  }
  try {
    if (group) process.kill(-entry.pid, signal);
    else process.kill(entry.pid, signal);
  } catch {
    try {
      process.kill(entry.pid, signal);
    } catch {}
  }
  return true;
}

async function waitDead(pid: number | null, timeoutMs = 5_000): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (pidAlive(pid)) {
    if (Date.now() >= deadline) return false;
    await sleep(200);
  }
  return true;
}

type Proc = ReturnType<typeof Bun.spawn>;

/**
 * Spawn a daemon: own session (setsid), stdio into the log file, and
 * `unref()` so this script exits while the child keeps running.
 */
function spawnDaemon(cmd: string[], cwd: string, env: Record<string, string>, logPath: string): Proc {
  const setsid = Bun.which("setsid");
  const fullCmd = setsid ? [setsid, ...cmd] : cmd;
  const fd = fs.openSync(logPath, "a", 0o600);
  try {
    const proc = Bun.spawn(fullCmd, { cwd, env, stdin: "ignore", stdout: fd, stderr: fd });
    proc.unref?.();
    return proc;
  } finally {
    fs.closeSync(fd);
  }
}

function freshLogPath(): string {
  fs.mkdirSync(logDir, { recursive: true, mode: 0o700 });
  const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
  return path.join(logDir, `services-${stamp}.log`);
}

function fail(message: string): never {
  console.error(`  ✖  ${message}`);
  process.exit(1);
}

// ── start ────────────────────────────────────────────────────────────────
async function start() {
  const token = resolveAuthToken();
  if (!fs.existsSync(path.join(webDir, "node_modules"))) {
    fail("webui/node_modules is missing — run `cd webui && bun install` first");
  }

  const prev = readState();
  const alreadyUp = await backendUp(BACKEND_URL);
  if (!alreadyUp && !(await portFree(BACKEND_PORT))) {
    fail(
      `port ${BACKEND_PORT} is already in use, but nothing healthy answers at ${BACKEND_URL}.\n` +
        `     Stop the other process, or point NEXUS_BACKEND_URL/NEXUS_WEB_ADDR elsewhere.`,
    );
  }

  // Build the server (unless reusing one) plus the two terminal binaries, so
  // bare `nexus` can find its sibling `nexus-tui` right away.
  const bins = alreadyUp ? ["nexus-tui", "nexus"] : ["nexus-server", "nexus-tui", "nexus"];
  if (!Bun.which("cargo")) {
    for (const bin of bins) {
      if (!fs.existsSync(`${rootDir}/target/debug/${bin}`)) {
        fail(`cargo not found and target/debug/${bin} does not exist — install Rust first`);
      }
    }
    console.log("  ⚠️   cargo not found — reusing the existing binaries");
  } else {
    const args = ["build", "--quiet", ...bins.flatMap((bin) => ["--bin", bin])];
    const built = Bun.spawnSync(["cargo", ...args], { cwd: rootDir, stdout: "inherit", stderr: "inherit" });
    if (!built.success) fail(`cargo ${args.join(" ")} failed`);
  }

  let logPath = prev?.logPath ?? null;
  const ensureLog = () => (logPath ??= freshLogPath());

  // ── backend ──
  let backend: Entry;
  let spawnedBackend = false;
  if (alreadyUp) {
    backend =
      prev?.backend && pidAlive(prev.backend.pid)
        ? prev.backend
        : { pid: null, owned: false, url: BACKEND_URL, startedAt: prev?.backend?.startedAt ?? new Date().toISOString() };
  } else {
    const env = { ...process.env, NEXUS_AUTH_TOKEN: token, NEXUS_WEB_ADDR: BACKEND_ADDR };
    let proc: Proc;
    try {
      proc = spawnDaemon([serverBin], rootDir, env, ensureLog());
    } catch (err) {
      fail(`could not spawn ${serverBin}: ${err}`);
    }
    spawnedBackend = true;
    let exitedEarly = false;
    void proc.exited.then(() => {
      exitedEarly = true;
    });
    const healthy = await waitHealthy(BACKEND_URL, 90_000).then((ok) => ok && !exitedEarly);
    if (!healthy) {
      try {
        process.kill(proc.pid, "SIGKILL");
      } catch {}
      fail(`backend did not become healthy within 90s — see ${logPath}`);
    }
    backend = { pid: proc.pid, owned: true, url: BACKEND_URL, startedAt: new Date().toISOString() };
  }

  // ── web UI ──
  let web: Entry;
  const prevWebPort = prev?.web ? Number(new URL(prev.web.url).port || 3000) : null;
  if (prev?.web?.pid && pidAlive(prev.web.pid) && prevWebPort && !(await portFree(prevWebPort))) {
    web = prev.web; // already running from an earlier `services start`
  } else {
    const webPort = await freeWebPort();
    const webUrl = `http://localhost:${webPort}`;
    // Inject the token only when we just spawned the backend (it writes the
    // same token file on boot); a reused backend expects the file token.
    const env = { ...process.env, ...(spawnedBackend ? { NEXT_PUBLIC_NEXUS_TOKEN: token } : {}) };
    let proc: Proc;
    try {
      proc = spawnDaemon(["bun", "run", "dev", "-p", String(webPort)], webDir, env, ensureLog());
    } catch (err) {
      fail(`could not spawn the web UI: ${err}`);
    }
    let exitedEarly = false;
    void proc.exited.then(() => {
      exitedEarly = true;
    });
    // Ready = Next announces its URL in the log (same signal `studio` uses)
    // AND the port is actually listening (the banner precedes the bind).
    const deadline = Date.now() + 60_000;
    let ready = false;
    while (Date.now() < deadline && !exitedEarly) {
      let announced = false;
      try {
        announced = fs.readFileSync(logPath!, "utf-8").includes(`localhost:${webPort}`);
      } catch {}
      if (announced && !(await portFree(webPort))) {
        ready = true;
        break;
      }
      await sleep(500);
    }
    if (!ready) {
      try {
        process.kill(-proc.pid, "SIGTERM");
      } catch {
        try {
          proc.kill();
        } catch {}
      }
      if (spawnedBackend && backend.pid) {
        try {
          process.kill(backend.pid, "SIGTERM");
        } catch {}
      }
      fail(`web UI did not become ready within 60s — see ${logPath}`);
    }
    web = { pid: proc.pid, owned: true, url: webUrl, startedAt: new Date().toISOString() };
  }

  writeState({ backend, web, logPath });

  console.log("");
  console.log(
    `  🦀  Backend   ${BACKEND_URL}  ${backend.owned ? `running (pid ${backend.pid})` : "already running (not managed)"}`,
  );
  console.log(`  🌐  Web UI    ${web.url}${web.pid ? `  (pid ${web.pid})` : ""}`);
  console.log(`  ⌨️   Terminal  type \`nexus\` in any terminal for the interactive TUI`);
  if (logPath) console.log(`  📄  Logs      ${logPath}`);
  console.log(`  ⏹️   Stop      bun run services:stop`);
  console.log("");
}

// ── stop ─────────────────────────────────────────────────────────────────
async function stop() {
  const state = readState();
  if (!state) {
    if (await backendUp(BACKEND_URL)) {
      console.log(`  ℹ️   No services state at ${statePath} — the backend at ${BACKEND_URL} was not started by \`services\`, leaving it alone.`);
    } else {
      console.log("  ℹ️   No services are running (no state file).");
    }
    return;
  }

  // Web first (it depends on the backend), backend last.
  if (state.web) {
    if (!state.web.owned) {
      console.log(`  🌐  Web UI was not started by services — leaving ${state.web.url} alone`);
    } else if (signalEntry(state.web, true, "SIGTERM", ["next", "bun", "dev"])) {
      if (!(await waitDead(state.web.pid))) signalEntry(state.web, true, "SIGKILL", ["next", "bun", "dev"]);
      console.log(`  🌐  Web UI stopped (${state.web.url})`);
    } else {
      console.log("  🌐  Web UI already stopped");
    }
  }
  if (state.backend) {
    if (!state.backend.owned) {
      console.log(`  🦀  Backend was already running before \`services\` — leaving ${BACKEND_URL} alone`);
    } else if (signalEntry(state.backend, false, "SIGTERM", ["nexus-server"])) {
      if (!(await waitDead(state.backend.pid))) signalEntry(state.backend, false, "SIGKILL", ["nexus-server"]);
      console.log(`  🦀  Backend stopped (${BACKEND_URL})`);
    } else {
      console.log("  🦀  Backend already stopped");
    }
  }
  clearState();
}

// ── status ───────────────────────────────────────────────────────────────
async function status() {
  const state = readState();
  const up = await backendUp(BACKEND_URL);
  console.log("");
  if (state?.backend) {
    console.log(
      `  🦀  Backend   ${state.backend.url} — ${up ? "healthy" : "not responding"} ` +
        `(pid ${state.backend.pid ?? "—"} ${pidAlive(state.backend.pid) ? "alive" : "not running"}, ${state.backend.owned ? "managed by services" : "reused, not managed"})`,
    );
  } else {
    console.log(`  🦀  Backend   ${BACKEND_URL} — ${up ? "healthy (not managed by services)" : "not running"}`);
  }
  if (state?.web) {
    const port = new URL(state.web.url).port || "3000";
    const listening = !(await portFree(Number(port)));
    console.log(
      `  🌐  Web UI    ${state.web.url} — ${pidAlive(state.web.pid) && listening ? "running" : "not running"} ` +
        `(pid ${state.web.pid ?? "—"}, ${state.web.owned ? "managed by services" : "not managed"})`,
    );
  } else {
    console.log(`  🌐  Web UI    not managed by services (start with \`bun run services\`)`);
  }
  if (state?.logPath) console.log(`  📄  Logs      ${state.logPath}`);
  console.log("");
}

// ── dispatch ─────────────────────────────────────────────────────────────
const command = process.argv[2] ?? "start";
if (command === "start") {
  await start();
} else if (command === "stop") {
  await stop();
} else if (command === "status") {
  await status();
} else if (command === "help" || command === "--help" || command === "-h") {
  console.log("Usage: bun run services [start|stop|status]\n\n  start   backend + web UI detached (default)\n  stop    stop what start began (a reused backend is left alone)\n  status  report backend/web state");
} else {
  console.error(`Unknown command "${command}" — usage: bun run services [start|stop|status]`);
  process.exit(2);
}
