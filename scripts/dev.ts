/**
 * Root dev runner — one command to run the whole project: `bun run dev`.
 *
 * - If the Rust backend (127.0.0.1:7421) is already answering, it is reused
 *   as-is; otherwise it is built and spawned directly (one process, so
 *   shutdown leaves no `cargo run` orphans).
 * - Starts the Next.js web UI in watch mode, on the first free port of
 *   [3000, 3100, 3200, 3300, 3400, 3500] and prints the URL to browse.
 * - Whichever child exits first stops the other; Ctrl+C / SIGTERM stops
 *   everything it started (first signal graceful, second immediate).
 */
import fs from "node:fs";
import path from "node:path";
import {
  backendAddrFromUrl,
  backendUp,
  freeWebPort,
  resolveAuthToken,
} from "./_lib.ts";

const rootDir = `${import.meta.dir}/..`;
const webDir = `${rootDir}/webui`;
const serverBin = `${rootDir}/target/debug/nexus-server`;
const BACKEND_URL = (process.env.NEXUS_BACKEND_URL ?? "http://127.0.0.1:7421").replace(/\/+$/, "");

const token = resolveAuthToken();
if (!fs.existsSync(path.join(webDir, "node_modules"))) {
  console.error("  ✖  webui/node_modules is missing — run `cd webui && bun install` first");
  process.exit(1);
}

const alreadyUp = await backendUp(BACKEND_URL);
const webPort = await freeWebPort();
const webUrl = `http://localhost:${webPort}`;

// Only inject the auth token when WE spawn the backend: an already-running
// backend expects the file token, and the web server reads the same file.
const env = {
  ...process.env,
  ...(alreadyUp ? {} : { NEXUS_AUTH_TOKEN: token, NEXT_PUBLIC_NEXUS_TOKEN: token }),
};

let backend: ReturnType<typeof Bun.spawn> | null = null;
if (!alreadyUp) {
  const cargo = Bun.which("cargo");
  if (!cargo) {
    if (!fs.existsSync(serverBin)) {
      console.error("  ✖  cargo not found and no built nexus-server binary — install Rust first");
      process.exit(1);
    }
    console.log("  ⚠️   cargo not found — reusing the existing nexus-server binary");
  } else {
    const built = Bun.spawnSync(["cargo", "build", "--quiet", "--bin", "nexus-server"], {
      cwd: rootDir,
      stdout: "inherit",
      stderr: "inherit",
    });
    if (!built.success) {
      console.error("  ✖  cargo build --bin nexus-server failed");
      process.exit(1);
    }
  }
  backend = Bun.spawn([serverBin], {
    cwd: rootDir,
    env: { ...env, NEXUS_WEB_ADDR: process.env.NEXUS_WEB_ADDR ?? backendAddrFromUrl(BACKEND_URL) },
    stdin: "ignore",
    stdout: "inherit",
    stderr: "inherit",
  });
}

console.log("");
console.log(`  🦀  Backend  ${alreadyUp ? "running" : "starting"}  ${BACKEND_URL}`);
console.log(`  🌐  Web UI   ${webUrl}`);
console.log("");

// Spawn the web dev server with stdin detached — Next 16 otherwise intercepts
// with a "known security vulnerability" advisory when running under a TTY,
// which would stop `next dev` and kill the whole dev run. `setsid` puts
// Next's process tree in its own group so shutdown reaps the dev server
// itself, not just the `bun run` wrapper.
const useSetsid = Bun.which("setsid") !== null;
const webCmd = useSetsid
  ? ["setsid", "bun", "run", "dev", "-p", String(webPort)]
  : ["bun", "run", "dev", "-p", String(webPort)];
const web = Bun.spawn(webCmd, {
  cwd: webDir,
  env,
  stdin: "ignore",
  stdout: "inherit",
  stderr: "inherit",
});

let stopping = false;
function stopChildren() {
  if (stopping) return;
  stopping = true;
  backend?.kill();
  try {
    process.kill(-web.pid, "SIGTERM");
  } catch {
    web.kill();
  }
}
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

// Whichever child exits first stops the run (a dead backend with a live
// web UI — or vice versa — is a failed dev environment, not a partial one).
const firstExit = await Promise.race([
  web.exited.then((code) => ({ who: "web", code })),
  ...(backend ? [backend.exited.then((code) => ({ who: "backend", code }))] : []),
]);
stopChildren();
await Promise.all([web.exited, backend?.exited]);
if (signalCount === 0) {
  console.error(`  ✖  ${firstExit.who === "web" ? "Web UI" : "Backend"} exited (code ${firstExit.code})`);
}
process.exitCode = signalCount > 0 ? 130 : (firstExit.code ?? 1);
