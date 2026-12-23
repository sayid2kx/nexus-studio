/**
 * Studio runner — ONE command for the whole workspace: `bun run studio`.
 *
 * - Reuses the Rust backend (`NEXUS_BACKEND_URL`, default
 *   `http://127.0.0.1:7421`) if it is already answering, otherwise builds +
 *   spawns `nexus-server` itself (with a shared auth token and a
 *   `NEXUS_WEB_ADDR` derived from the backend URL).
 * - Waits for the backend to become healthy *before* starting the web UI,
 *   so the browser never opens onto a dead backend.
 * - Starts the Next.js web UI in watch mode on the first free port of
 *   [3000, 3100, 3200, 3300, 3400, 3500]. Backend and web output are piped
 *   to a log file (`~/.nexus-cli/logs/studio-<ts>.log`, mode 0600) and
 *   echoed to the console only until the TUI attaches — afterwards they
 *   can never corrupt the TUI screen.
 * - Supervises the backend: if it dies while the TUI is attached it is
 *   restarted with backoff (bounded); the TUI's own SSE reconnect rides
 *   over the gap.
 * - Builds + attaches `nexus-tui` in the foreground. Browser and terminal
 *   share one session, so both surfaces can be used at once.
 * - Quitting the TUI stops everything this command started; a backend
 *   that was already running is left alone (unless it dies, in which case
 *   a replacement is spawned and then owned by this runner). First
 *   Ctrl+C/SIGTERM stops gracefully, a second exits immediately.
 *
 * Extra args after `--` are forwarded to `nexus-tui`.
 */
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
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
const tuiBin = `${rootDir}/target/debug/nexus-tui`;
const BACKEND_URL = (process.env.NEXUS_BACKEND_URL ?? "http://127.0.0.1:7421").replace(/\/+$/, "");
const BACKEND_PORT = backendPortFromUrl(BACKEND_URL);
const BACKEND_ADDR = process.env.NEXUS_WEB_ADDR ?? backendAddrFromUrl(BACKEND_URL);
const MAX_BACKEND_RESTARTS = 5;

// ── log file (both children's output lands here; mode 0600 because the
// backend's boot banner prints the auth token) ──────────────────────────
const logDir = path.join(os.homedir(), ".nexus-cli", "logs");
try {
  fs.mkdirSync(logDir, { recursive: true, mode: 0o700 });
} catch {}
const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const logPath = path.join(logDir, `studio-${stamp}.log`);
const logStream = fs.createWriteStream(logPath, { flags: "a", mode: 0o600 });

let tuiLive = false;
function logLine(prefix: string, line: string) {
  try {
    logStream.write(`${new Date().toISOString()} ${prefix} ${line}\n`);
  } catch {}
  if (!tuiLive) console.log(`  ${prefix}  ${line}`);
}

const drains: Promise<void>[] = [];
function drain(
  stream: ReadableStream<Uint8Array> | null,
  prefix: string,
  onLine?: (line: string) => void,
) {
  if (!stream) return;
  const task = (async () => {
    const reader = stream.getReader();
    const decoder = new TextDecoder();
    let buf = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      buf += decoder.decode(value, { stream: true });
      let nl: number;
      while ((nl = buf.indexOf("\n")) >= 0) {
        const line = buf.slice(0, nl);
        buf = buf.slice(nl + 1);
        logLine(prefix, line);
        onLine?.(line);
      }
    }
    if (buf) logLine(prefix, buf);
  })();
  drains.push(task.catch(() => {}));
}

// ── preflight ────────────────────────────────────────────────────────────
const token = resolveAuthToken();
if (!fs.existsSync(path.join(webDir, "node_modules"))) {
  console.error("  ✖  webui/node_modules is missing — run `cd webui && bun install` first");
  process.exit(1);
}

const alreadyUp = await backendUp(BACKEND_URL);
const backendPortBusy = !alreadyUp && !(await portFree(BACKEND_PORT));
if (backendPortBusy) {
  console.error(
    `  ✖  port ${BACKEND_PORT} is already in use, but nothing healthy answers at ${BACKEND_URL}.\n` +
      `     Stop the other process, or point NEXUS_BACKEND_URL/NEXUS_WEB_ADDR elsewhere.`,
  );
  process.exit(1);
}

// Only inject the auth token when WE spawn the backend: an already-running
// backend expects the file token, and the web server reads the same file.
const webEnv = {
  ...process.env,
  ...(alreadyUp ? {} : { NEXT_PUBLIC_NEXUS_TOKEN: token }),
};
const backendEnv = {
  ...process.env,
  NEXUS_AUTH_TOKEN: token,
  NEXUS_WEB_ADDR: BACKEND_ADDR,
};

// Direct binaries (vs `cargo run`) keep one process per child, so
// shutdown kills exactly what we started — no orphaned wrappers.
const cargo = Bun.which("cargo");
for (const bin of ["nexus-server", "nexus-tui"]) {
  if (alreadyUp && bin === "nexus-server") continue; // reused as-is
  const binPath = `${rootDir}/target/debug/${bin}`;
  if (!cargo) {
    if (fs.existsSync(binPath)) {
      console.log(`  ⚠️   cargo not found — reusing the existing ${bin} binary`);
      continue;
    }
    console.error(`  ✖  cargo not found and ${binPath} does not exist — install Rust first`);
    process.exit(1);
  }
  const built = Bun.spawnSync(["cargo", "build", "--quiet", "--bin", bin], {
    cwd: rootDir,
    stdout: "inherit",
    stderr: "inherit",
  });
  if (!built.success) {
    console.error(`  ✖  cargo build --bin ${bin} failed`);
    process.exit(1);
  }
}

// Warn when reusing a backend that predates the current binary: the
// running process would silently serve old code after a rebuild.
function warnIfReusedBackendIsStale() {
  try {
    const ss = Bun.spawnSync(["ss", "-ltnp"]).stdout;
    const text = new TextDecoder().decode(ss);
    let pid: string | undefined;
    for (const line of text.split("\n")) {
      if (!line.includes(`:${BACKEND_PORT} `) && !line.includes(`:${BACKEND_PORT}\t`)) continue;
      pid = line.match(/pid=(\d+)/)?.[1];
      if (pid) break;
    }
    if (!pid || !fs.existsSync(serverBin)) return;
    const started = fs.statSync(`/proc/${pid}`).mtimeMs;
    const built = fs.statSync(serverBin).mtimeMs;
    if (built > started + 2000) {
      console.log(
        `  ⚠️   The running backend (pid ${pid}) is older than the built binary —\n` +
          `      restart it to pick up new code (it is reused as-is for now).`,
      );
    }
  } catch {}
}

// ── backend (supervised) ─────────────────────────────────────────────────
type Proc = ReturnType<typeof Bun.spawn>;
let backend: Proc | null = null;
let backendRestarts = 0;
let backendDead = false;
let stopping = false;

function spawnBackend(): Proc {
  const proc = Bun.spawn([serverBin], {
    cwd: rootDir,
    env: backendEnv,
    stdin: "ignore",
    stdout: "pipe",
    stderr: "pipe",
  });
  backend = proc;
  drain(proc.stdout, "🦀");
  drain(proc.stderr, "🦀");
  return proc;
}

async function watchBackend() {
  // Reused backend: poll until it dies, then take over as its owner.
  if (!backend) {
    while (!stopping) {
      if (!(await backendUp(BACKEND_URL))) {
        if (!fs.existsSync(serverBin)) {
          backendDead = true;
          return;
        }
        logLine("🦀", "the reused backend stopped — starting a replacement");
        try {
          spawnBackend();
        } catch {
          backendDead = true;
          return;
        }
        break;
      }
      await sleep(2000);
    }
  }
  while (!stopping && backend) {
    const proc = backend;
    const code = await proc.exited;
    if (stopping) return;
    logLine("🦀", `backend exited (code ${code})`);
    if (backendRestarts >= MAX_BACKEND_RESTARTS) {
      backendDead = true;
      logLine(
        "🦀",
        `backend stayed down after ${MAX_BACKEND_RESTARTS} restarts — the TUI will sit disconnected; Ctrl+C stops everything`,
      );
      return;
    }
    const backoff = Math.min(1000 * 2 ** backendRestarts, 15_000);
    await sleep(backoff);
    if (stopping) return;
    if (!fs.existsSync(serverBin)) {
      backendDead = true;
      return;
    }
    try {
      spawnBackend();
    } catch {
      backendDead = true;
      return;
    }
    backendRestarts++;
    logLine("🦀", `backend restarted (attempt ${backendRestarts}/${MAX_BACKEND_RESTARTS})`);
  }
}

// ── web UI state ─────────────────────────────────────────────────────────
const webPort = await freeWebPort();
const webUrl = `http://localhost:${webPort}`;
let web: Proc | undefined;
let webExitCode: number | null = null;
let webUrlSeen = false;
let webReadyResolve: () => void = () => {};
const webReady = new Promise<void>((resolve) => {
  webReadyResolve = resolve;
});

// ── shutdown ─────────────────────────────────────────────────────────────
function killGroup(proc: { pid: number; kill: () => void }) {
  try {
    process.kill(-proc.pid, "SIGTERM");
  } catch {
    try {
      proc.kill();
    } catch {}
  }
}
function stopChildren() {
  if (stopping) return;
  stopping = true;
  if (web) killGroup(web as unknown as { pid: number; kill: () => void });
  backend?.kill();
}
// First signal: stop gracefully, then force-exit after a grace period so a
// hung wait can never swallow Ctrl+C forever. Second signal: exit now.
let signalCount = 0;
function onSignal(code: number) {
  signalCount++;
  if (signalCount >= 2) process.exit(code);
  stopChildren();
  setTimeout(() => process.exit(code), 3000);
}
process.on("SIGINT", () => onSignal(130));
process.on("SIGTERM", () => onSignal(143));
process.on("SIGHUP", () => onSignal(129));

function fail(message: string): never {
  const code = signalCount > 0 ? 130 : 1;
  console.error(`  ✖  ${message}`);
  stopChildren();
  process.exit(code);
}

// ── start the backend and wait for health BEFORE the web UI ─────────────
if (!alreadyUp) {
  let proc: Proc;
  try {
    proc = spawnBackend();
  } catch (err) {
    fail(`could not spawn ${serverBin}: ${err}`);
  }
  const outcome = await Promise.race([
    waitHealthy(BACKEND_URL, 90_000).then((ok) => (ok ? "healthy" : "timeout") as const),
    proc.exited.then(() => "exited" as const),
  ]);
  if (outcome === "exited") {
    fail(`backend exited before becoming healthy — see ${logPath}`);
  }
  if (outcome === "timeout") {
    fail(`backend did not become healthy within 90s — see ${logPath}`);
  }
} else {
  warnIfReusedBackendIsStale();
}

console.log("");
console.log(`  🦀  Backend  ${alreadyUp ? "running (reused)" : "ready"}  ${BACKEND_URL}`);
console.log(`  🌐  Web UI   ${webUrl}`);
console.log(`  📄  Logs     ${logPath}`);
console.log("");

// ── web UI (own process group via setsid so shutdown reaps Next itself) ─
const useSetsid = Bun.which("setsid") !== null;
const webCmd = useSetsid
  ? ["setsid", "bun", "run", "dev", "-p", String(webPort)]
  : ["bun", "run", "dev", "-p", String(webPort)];
try {
  web = Bun.spawn(webCmd, {
    cwd: webDir,
    env: webEnv,
    stdin: "ignore",
    stdout: "pipe",
    stderr: "pipe",
  });
} catch (err) {
  fail(`could not spawn the web UI: ${err}`);
}
drain(web.stdout, "🌐", (line) => {
  if (!webUrlSeen && line.includes("localhost:")) {
    webUrlSeen = true;
    webReadyResolve();
  }
});
drain(web.stderr, "🌐", (line) => {
  if (!webUrlSeen && line.includes("localhost:")) {
    webUrlSeen = true;
    webReadyResolve();
  }
});
web.exited.then((code) => {
  if (!stopping) {
    webExitCode = code;
    logLine("🌐", `web UI exited early (code ${code})`);
  }
});

const ready = await Promise.race([
  webReady.then(() => "ready" as const),
  web.exited.then(() => "exited" as const),
  sleep(60_000).then(() => "timeout" as const),
]);
if (ready === "exited") fail("Web UI exited before becoming ready — see the log above");
if (ready === "timeout") fail(`Web UI did not become ready within 60s — see ${logPath}`);

// Supervise the backend from here on (restart-on-crash while the TUI runs).
void watchBackend();

console.log(`  ⌨️   Nexus TUI attached — Web UI: ${webUrl} (Ctrl+C in the TUI quits everything)`);
console.log("");

const separator = process.argv.indexOf("--");
const tuiArgs = separator >= 0 ? process.argv.slice(separator + 1) : [];
let tui: Proc;
try {
  tui = Bun.spawn([tuiBin, ...tuiArgs], {
    cwd: rootDir,
    stdin: "inherit",
    stdout: "inherit",
    stderr: "inherit",
  });
} catch (err) {
  fail(`could not spawn ${tuiBin}: ${err}`);
}
tuiLive = true;

const tuiExit = await tui.exited;
tuiLive = false;
stopChildren();
// Race the drain/exit waits: a Next grandchild that inherited the output
// pipe can keep `reader.read()` pending after the server died. Shutdown
// must never hang on that — children are already signalled.
await Promise.race([
  Promise.all(drains),
  sleep(3_000),
]);

if (tuiExit) console.error(`  ✖  nexus-tui exited with code ${tuiExit}`);
if (webExitCode !== null) {
  console.error(`  ⚠️   Web UI exited early (code ${webExitCode}) — details in ${logPath}`);
}
if (backendDead) {
  console.error(`  ⚠️   Backend stopped responding — details in ${logPath}`);
}
if (backendRestarts > 0) {
  console.log(`  ♻️   Backend was restarted ${backendRestarts}× during the session`);
}
console.log(`  📄  Logs: ${logPath}`);
await new Promise<void>((resolve) => logStream.end(() => resolve()));
process.exit(tuiExit ?? 0);
