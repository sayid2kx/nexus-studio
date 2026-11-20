/**
 * Root dev runner — one command to run the whole project: `bun run dev`.
 *
 * - If the Rust backend (127.0.0.1:7421) is already answering, it is reused
 *   as-is; otherwise it is spawned (with a shared auth token).
 * - Starts the Next.js web UI in watch mode, on the first free port of
 *   [3000, 3100, 3200, 3300, 3400, 3500] and prints the URL to browse.
 * - Ctrl+C / SIGTERM stops everything it started.
 */
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import os from "node:os";

const webDir = `${import.meta.dir}/../webui`;
const BACKEND_URL = process.env.NEXUS_BACKEND_URL ?? "http://127.0.0.1:7421";

// Resolve or create token for local session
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

const WEB_PORTS = [3000, 3100, 3200, 3300, 3400, 3500];

async function backendUp(): Promise<boolean> {
  try {
    const res = await fetch(`${BACKEND_URL}/api/health`, { signal: AbortSignal.timeout(800) });
    return res.ok;
  } catch {
    return false;
  }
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

const alreadyUp = await backendUp();
const webPort = await freeWebPort();
const webUrl = `http://localhost:${webPort}`;

// Only inject the auth token when WE spawn the backend: an already-running
// backend expects the file token, and the web server reads the same file.
const env = {
  ...process.env,
  ...(alreadyUp ? {} : { NEXUS_AUTH_TOKEN: token, NEXT_PUBLIC_NEXUS_TOKEN: token }),
};

const backend = alreadyUp
  ? null
  : Bun.spawn(["cargo", "run", "--quiet", "--bin", "nexus-server"], {
      env,
      stdin: "inherit",
      stdout: "inherit",
      stderr: "inherit",
    });

console.log("");
console.log(`  🦀  Backend  ${alreadyUp ? "running" : "starting"}  ${BACKEND_URL}`);
console.log(`  🌐  Web UI   ${webUrl}`);
console.log("");

// Spawn the web dev server with stdin detached — Next 16 otherwise intercepts
// with a "known security vulnerability" advisory when running under a TTY,
// which would stop `next dev` and kill the whole dev run.
const web = Bun.spawn(["bun", "run", "dev", "-p", String(webPort)], {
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
  web.kill();
}
process.on("SIGINT", stopChildren);
process.on("SIGTERM", stopChildren);

const webExit = await web.exited;
stopChildren();
await backend?.exited;
process.exitCode = webExit ?? 1;
