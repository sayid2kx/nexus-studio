import fs from "node:fs";
import path from "node:path";
import os from "node:os";

const webDir = `${import.meta.dir}/../webui`;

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

const env = {
  ...process.env,
  NEXUS_AUTH_TOKEN: token,
  NEXT_PUBLIC_NEXUS_TOKEN: token,
};

const backend = Bun.spawn(["cargo", "run", "--quiet", "--bin", "nexus-server"], {
  env,
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
});
const web = Bun.spawn(["bun", "run", "dev"], {
  cwd: webDir,
  env,
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
});

let stopping = false;
let interrupted = false;
function stopChildren() {
  if (stopping) return;
  stopping = true;
  backend.kill();
  web.kill();
}

process.on("SIGINT", () => {
  interrupted = true;
  stopChildren();
});
process.on("SIGTERM", () => {
  interrupted = true;
  stopChildren();
});

const firstExit = await Promise.race([
  backend.exited.then((code) => ({ child: "backend", code })),
  web.exited.then((code) => ({ child: "web", code })),
]);
if (!stopping) {
  stopping = true;
  if (firstExit.child === "backend") web.kill();
  else backend.kill();
}
await Promise.all([backend.exited, web.exited]);
if (!interrupted) process.exitCode = firstExit.code ?? 1;
