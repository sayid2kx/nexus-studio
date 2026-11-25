import { describe, expect, test } from "bun:test";
import { appendCappedLog, MAX_CONSOLE_LOGS, parseSandboxMessage } from "../lib/useSandboxBridge";
import { buildSandboxHtml } from "../lib/codex";

describe("sandbox bridge", () => {
  const iframeWin = { id: "iframe-window" };
  const parentWin = { id: "parent-window" };

  test("ignores spoofed postMessage events whose source is not the iframe", () => {
    expect(
      parseSandboxMessage(
        { source: parentWin, data: { type: "nexus-codex-console", level: "log", args: ["spoof"] } },
        iframeWin,
      ),
    ).toBeNull();

    expect(
      parseSandboxMessage(
        { source: null, data: { type: "nexus-codex-error", message: "boom" } },
        iframeWin,
      ),
    ).toBeNull();
  });

  test("accepts and coerces valid console, error, and navigation messages", () => {
    const c = parseSandboxMessage(
      {
        source: iframeWin,
        data: { type: "nexus-codex-console", level: "warn", args: ["hello", 42], timestamp: 123 },
      },
      iframeWin,
    );
    expect(c).toEqual({
      type: "console",
      level: "warn",
      args: ["hello", "42"],
      text: "hello 42",
      timestamp: 123,
    });

    const err = parseSandboxMessage(
      { source: iframeWin, data: { type: "nexus-codex-error", message: "RefError", lineno: 7 } },
      iframeWin,
    );
    expect(err).toEqual({ type: "error", message: "RefError", lineno: 7 });

    const nav = parseSandboxMessage(
      { source: iframeWin, data: { type: "nexus-codex-navigation", href: "https://example.com" } },
      iframeWin,
    );
    expect(nav).toEqual({ type: "navigation", href: "https://example.com" });
  });

  test("truncates payloads to 2000 chars and unknown log levels default to log", () => {
    const huge = "x".repeat(5000);
    const ev = parseSandboxMessage(
      { source: iframeWin, data: { type: "nexus-codex-console", level: "bogus", text: huge } },
      iframeWin,
    );
    expect(ev?.type).toBe("console");
    if (ev?.type === "console") {
      expect(ev.level).toBe("log");
      expect(ev.text.length).toBe(2000);
    }
  });

  test("caps stored console logs at MAX_CONSOLE_LOGS (500)", () => {
    let logs: number[] = [];
    for (let i = 0; i < MAX_CONSOLE_LOGS + 25; i++) {
      logs = appendCappedLog(logs, i);
    }
    expect(logs.length).toBe(500);
    expect(logs[0]).toBe(25);
    expect(logs[499]).toBe(524);
  });

  test("buildSandboxHtml injects strict CSP meta without allow-same-origin assumptions", () => {
    const html = buildSandboxHtml("<!DOCTYPE html><html><head></head><body>Hi</body></html>");
    expect(html).toContain('http-equiv="Content-Security-Policy"');
    expect(html).toContain("connect-src 'none'");
  });
});
