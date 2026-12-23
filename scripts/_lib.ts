/**
 * Shared helpers for the root runners (`scripts/studio.ts`, `scripts/dev.ts`):
 * auth-token resolution, backend health probes, and web-port selection.
 * One implementation so the two harnesses cannot drift apart.
 */
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

export const WEB_PORTS = [3000, 3100, 3200, 3300, 3400, 3500];

export function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/**
 * Resolve or create the shared auth token at `~/.nexus-cli/auth_token`
 * (the same file the server writes and the web UI reads). The directory
 * and file are tightened to 0700/0600 best-effort: this token guards a
 * local API that can run shell commands with the user's privileges.
 */
export function resolveAuthToken(): string {
  const dir = path.join(os.homedir(), ".nexus-cli");
  const tokenPath = path.join(dir, "auth_token");
  let token = process.env.NEXUS_AUTH_TOKEN;
  if (!token) {
    try {
      if (fs.existsSync(tokenPath)) {
        token = fs.readFileSync(tokenPath, "utf-8").trim() || undefined;
      }
    } catch {}
  }
  if (!token) {
    token = crypto.randomUUID().replace(/-/g, "");
    try {
      fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
      fs.writeFileSync(tokenPath, token, { mode: 0o600 });
    } catch {}
  }
  try {
    fs.chmodSync(dir, 0o700);
  } catch {}
  try {
    fs.chmodSync(tokenPath, 0o600);
  } catch {}
  return token;
}

export async function backendUp(backendUrl: string): Promise<boolean> {
  try {
    const res = await fetch(`${backendUrl}/api/health`, {
      signal: AbortSignal.timeout(800),
    });
    return res.ok;
  } catch {
    return false;
  }
}

export async function waitHealthy(
  backendUrl: string,
  timeoutMs: number,
  intervalMs = 500,
): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await backendUp(backendUrl)) return true;
    await sleep(intervalMs);
  }
  return false;
}

export function portFree(port: number, host = "127.0.0.1"): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = net.connect(port, host);
    socket.once("connect", () => {
      socket.destroy();
      resolve(false);
    });
    socket.once("error", () => resolve(true));
  });
}

export async function freeWebPort(ports: readonly number[] = WEB_PORTS): Promise<number> {
  for (const port of ports) {
    if (await portFree(port)) return port;
  }
  return ports[0] ?? 3000;
}

/** `host:port` bind address for the server, derived from a backend URL. */
export function backendAddrFromUrl(backendUrl: string): string {
  try {
    const url = new URL(backendUrl);
    const host = url.hostname.includes(":") ? `[${url.hostname}]` : url.hostname;
    const port = url.port || (url.protocol === "https:" ? "443" : "7421");
    return `${host}:${port}`;
  } catch {
    return "127.0.0.1:7421";
  }
}

export function backendPortFromUrl(backendUrl: string): number {
  try {
    const url = new URL(backendUrl);
    if (url.port) return Number(url.port);
    return url.protocol === "https:" ? 443 : 7421;
  } catch {
    return 7421;
  }
}
