const webDir = `${import.meta.dir}/../webui`;
const backend = Bun.spawn(["cargo", "run", "--quiet", "--bin", "nexus-server"], {
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
});
const web = Bun.spawn(["bun", "run", "dev"], {
  cwd: webDir,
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
