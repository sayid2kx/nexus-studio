"use client";

import { useEffect, useRef, type RefObject } from "react";

export const MAX_CONSOLE_LOGS = 500;
const MAX_TEXT_LEN = 2000;
const MAX_URL_LEN = 2048;

export type ConsoleLevel = "log" | "info" | "warn" | "error";

export type SandboxEvent =
  | {
      type: "console";
      level: ConsoleLevel;
      args: string[];
      text: string;
      timestamp: number;
    }
  | {
      type: "error";
      message: string;
      lineno?: number;
    }
  | {
      type: "navigation";
      href: string;
    };

const LEVELS = new Set<string>(["log", "info", "warn", "error"]);

/**
 * Validate and normalize a sandboxed iframe `MessageEvent`.
 * Uses strict `ev.source === expectedSource` identity matching rather than `ev.origin`
 * because `sandbox="allow-scripts"` (without `allow-same-origin`) reports origin `"null"`.
 */
export function parseSandboxMessage(
  ev: { source: unknown; data: unknown },
  expectedSource: unknown,
): SandboxEvent | null {
  if (!expectedSource || ev.source !== expectedSource) return null;
  const d = ev.data as Record<string, unknown> | null | undefined;
  if (!d || typeof d !== "object") return null;

  switch (d.type) {
    case "nexus-codex-console": {
      const level = (
        typeof d.level === "string" && LEVELS.has(d.level) ? d.level : "log"
      ) as ConsoleLevel;
      const rawArgs = Array.isArray(d.args)
        ? d.args.map((a) => String(a ?? "").slice(0, MAX_TEXT_LEN))
        : [String(d.text ?? d.message ?? d.args ?? "").slice(0, MAX_TEXT_LEN)];
      const text = rawArgs.join(" ").slice(0, MAX_TEXT_LEN);
      const timestamp = typeof d.timestamp === "number" ? d.timestamp : Date.now();
      return { type: "console", level, args: rawArgs, text, timestamp };
    }
    case "nexus-codex-error": {
      const message = String(d.message ?? "Script error").slice(0, MAX_TEXT_LEN);
      const lineno = typeof d.lineno === "number" ? d.lineno : undefined;
      return { type: "error", message, lineno };
    }
    case "nexus-codex-navigation": {
      const href = String(d.href ?? "").slice(0, MAX_URL_LEN);
      return { type: "navigation", href };
    }
    default:
      return null;
  }
}

export function appendCappedLog<T>(prev: T[], next: T, cap = MAX_CONSOLE_LOGS): T[] {
  if (prev.length < cap) return [...prev, next];
  return [...prev.slice(prev.length - (cap - 1)), next];
}

export function useSandboxBridge(
  iframe: RefObject<HTMLIFrameElement | null>,
  on: (e: SandboxEvent) => void,
): void {
  const onRef = useRef(on);
  useEffect(() => {
    onRef.current = on;
  }, [on]);

  useEffect(() => {
    const handler = (ev: MessageEvent) => {
      const parsed = parseSandboxMessage(ev, iframe.current?.contentWindow);
      if (parsed) onRef.current(parsed);
    };
    window.addEventListener("message", handler);
    return () => window.removeEventListener("message", handler);
  }, [iframe]);
}
