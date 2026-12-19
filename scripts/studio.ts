/**
 * Studio runner — ONE command for the whole workspace: `bun run studio`.
 *
 * - Reuses the Rust backend (127.0.0.1:7421) if it is already answering,
 *   otherwise builds + spawns `nexus-server` (with a shared auth token).
 * - Starts the Next.js web UI in watch mode on the first free port of
 *   [3000, 3100, 3200, 3300, 3400, 3500] and prints its URL. Its output
 *   is piped (never inherited) so it cannot corrupt the TUI screen.
 * - Builds + attaches `nexus-tui` in the foreground. Browser and
 *   terminal share one session, so both surfaces can be used at once.
 * - Quitting the TUI (Ctrl+C inside it) stops everything this command
 *   started; a backend that was already running is left alone.
 *
 * Extra args after `--` are forwarded to `nexus-tui`.
 */
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import os from "node:os";

const rootDir = `${import.meta.dir}/..`;
const webDir = `${rootDir}/webui`;
const BACKEND_URL = process.env.NEXUS_BACKEND_URL ?? "http://127.0.0.1:7421";
const WEB_PORTS = [3000, 3100, 3200, 3300, 3400, 3500];

// ── shared auth token (same resolution as scripts/dev.ts) ──────────────
let token = process.env.NEXUS_AUTH_TOKEN;
if (!token) {
  try {
    const tokenPath = path.join(os.homedir(), ".nexus-cli", "auth_token");
    if (fs.existsSync(tokenPath)) {
      token = fs.readFileSync(tokenPath, "utf-8").trim();
    }
  } catch {}
}
if (!token) {
  token = crypto.randomUUID().replace(/-/g, "");
  try {
    const dir = path.join(os.homedir(), ".nexus-cli");
    if (!fs.existsSync(dir)) fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
    fs.writeFileSync(path.join(dir, "auth_token"), token, { mode: 0o600 });
  } catch {}
}

// Only inject the auth token when WE spawn the backend: an already-running
// backend expects the file token, and the web server reads the same file.
const alreadyUp = await backendUp();
const env = {
  ...process.env,
  ...(alreadyUp ? {} : { NEXUS_AUTH_TOKEN: token, NEXT_PUBLIC_NEXUS_TOKEN: token }),
};

const webPort = await freeWebPort();
const webUrl = `http://localhost:${webPort}`;

// ── build the two Rust binaries we spawn directly ──────────────────────
// Direct binaries (vs `cargo run`) keep one process per child, so
// shutdown kills exactly what we started — no orphaned wrappers.
for (const bin of ["nexus-server", "nexus-tui"]) {
  if (alreadyUp && bin === "nexus-server") continue; // reused as-is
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

// ── backend ─────────────────────────────────────────────────────────────
const backend = alreadyUp
  ? null
  : Bun.spawn([`${rootDir}/target/debug/nexus-server`], {
      cwd: rootDir,
      env,
      stdin: "inherit",
      stdout: "inherit",
      stderr: "inherit",
    });

console.log("");
console.log(`  🦀  Backend  ${alreadyUp ? "running" : "starting"}  ${BACKEND_URL}`);
console.log(`  🌐  Web UI   ${webUrl}`);
console.log(`  ⌨️   TUI       ${alreadyUp ? "attaching" : "starts once the backend is healthy"}`);
console.log("");

// ── web UI (piped output; drained so the pipe never fills) ─────────────
// `setsid` puts Next's process tree in its own group so shutdown can
// reap the dev server itself, not just the `bun run` wrapper.
const useSetsid = Bun.which("setsid") !== null;
const webCmd = useSetsid
  ? ["setsid", "bun", "run", "dev", "-p", String(webPort)]
  : ["bun", "run", "dev", "-p", String(webPort)];
const web = Bun.spawn(webCmd, {
  cwd: webDir,
  env,
  stdin: "ignore",
  stdout: "pipe",
  stderr: "pipe",
});

let tuiLive = false;
let webReadyResolve: () => void = () => {};
const webReady = new Promise<void>((resolve) => {
  webReadyResolve = resolve;
});
let webUrlSeen = false;

async function drainWeb(stream: ReadableStream<Uint8Array> | null) {
  if (!stream) return;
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
      if (!tuiLive) console.log(`  🌐  ${line}`);
      if (!webUrlSeen && line.includes("localhost:")) {
        webUrlSeen = true;
        webReadyResolve();
      }
    }
  }
}
const webDrains = Promise.all([drainWeb(web.stdout), drainWeb(web.stderr)]);

// ── shutdown ─────────────────────────────────────────────────────────────
let stopping = false;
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
process.on("SIGINT", stopChildren);
process.on("SIGTERM", stopChildren);

// ── wait for web + backend, then attach the TUI ─────────────────────────
const ready = await Promise.race([
  webReady.then(() => "ready" as const),
  web.exited.then(() => "exited" as const),
  sleep(60_000).then(() => "timeout" as const),
]);
if (ready === "exited") {
  console.error("  ✖  Web UI exited before becoming ready");
  stopChildren();
  await backend?.exited;
  process.exit(1);
}
if (!alreadyUp) {
  const healthy = await waitHealthy(120_000);
  if (!healthy) {
    console.error("  ✖  Backend did not become healthy; see its logs above");
    stopChildren();
    await Promise.all([web.exited, backend?.exited]);
    process.exit(1);
  }
}

console.log(`  ⌨️   Nexus TUI attached — Web UI: ${webUrl} (Ctrl+C in the TUI quits everything)`);
console.log("");

const separator = process.argv.indexOf("--");
const tuiArgs = separator >= 0 ? process.argv.slice(separator + 1) : [];
const tui = Bun.spawn([`${rootDir}/target/debug/nexus-tui`, ...tuiArgs], {
  cwd: rootDir,
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
});
tuiLive = true;

const tuiExit = await tui.exited;
tuiLive = false;
stopChildren();
// Race the drain/exit waits: a Next grandchild that inherited the
// output pipe can keep `reader.read()` pending after the server died.
// Shutdown must never hang on that — children are already signalled.
await Promise.race([
  Promise.all([webDrains.catch(() => {}), web.exited, backend?.exited]),
  sleep(3_000),
]);
process.exit(tuiExit ?? 0);

// ── helpers ──────────────────────────────────────────────────────────────
function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function backendUp(): Promise<boolean> {
  try {
    const res = await fetch(`${BACKEND_URL}/api/health`, {
      signal: AbortSignal.timeout(800),
    });
    return res.ok;
  } catch {
    return false;
  }
}

async function waitHealthy(timeoutMs: number): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await backendUp()) return true;
    await sleep(500);
  }
  return false;
}

function portFree(port: number): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = net.connect(port, "127.0.0.1");
    socket.once("connect", () => {
      socket.destroy();
      resolve(false);
    });
    socket.once("error", () => resolve(true));
  });
}

async function freeWebPort(): Promise<number> {
  for (const port of WEB_PORTS) {
    if (await portFree(port)) return port;
  }
  return WEB_PORTS[0];
}
