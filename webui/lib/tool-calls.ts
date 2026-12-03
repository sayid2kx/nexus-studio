import type { ToolCallEntry } from "@/types/wire";

export function parseToolArgs(raw: unknown): Record<string, unknown> {
  if (!raw) return {};
  if (typeof raw === "string") {
    try {
      const parsed: unknown = JSON.parse(raw);
      return parsed && typeof parsed === "object" && !Array.isArray(parsed)
        ? (parsed as Record<string, unknown>)
        : {};
    } catch {
      return {};
    }
  }
  return typeof raw === "object" && !Array.isArray(raw)
    ? (raw as Record<string, unknown>)
    : {};
}

export function normalizeVerificationLanguage(raw: unknown): string {
  if (typeof raw !== "string") return "python";
  const norm = raw.trim().toLowerCase();
  if (!norm || norm === "py" || norm === "python3") return "python";
  if (norm === "c++" || norm === "cxx" || norm === "cc") return "cpp";
  if (norm === "js" || norm === "node" || norm === "nodejs" || norm === "bun" || norm === "mjs") {
    return "javascript";
  }
  return norm;
}

export function isInlineCodeCommand(command: string): boolean {
  const trimmed = command.trim();
  if (!trimmed) return false;
  return /(?:^|\s|&&|\|\||;)python3?\s+(?:-c\b|<<)/.test(trimmed);
}

export function shouldAutoExpandToolCall(
  c: Pick<ToolCallEntry, "name" | "args" | "status">,
): boolean {
  if (c.status === "error" || c.status === "awaiting") return true;
  if (c.name === "run_code" || c.name === "calc_eval") return true;
  if (c.name === "run_command") {
    const args = parseToolArgs(c.args);
    return typeof args.command === "string" && isInlineCodeCommand(args.command);
  }
  return false;
}

export interface ParsedRunCodeOutput {
  structured: true;
  runtime: string;
  statusText: string;
  isFailure: boolean;
  stdout: string;
  stderr: string;
  note: string;
}

export type RunCodeOutputView =
  | ParsedRunCodeOutput
  | { structured: false; raw: string };

const SECTION_MARKER = /^--- (stdout|stderr|note) ---$/;

export function parseRunCodeOutput(output: string): RunCodeOutputView {
  const normalized = output.replace(/\r\n/g, "\n");
  const lines = normalized.split("\n");
  const firstLine = lines[0]?.trim() ?? "";
  if (!firstLine.startsWith("Language: ")) {
    return { structured: false, raw: output };
  }

  const runtime = firstLine.slice("Language: ".length).trim();
  const statusText = (lines[1] ?? "").trim();
  const isFailure =
    /^TIMED OUT/i.test(statusText) ||
    /^Aborted/i.test(statusText) ||
    (/^Exit code:\s*(-?\d+)/i.test(statusText) &&
      Number(statusText.match(/^Exit code:\s*(-?\d+)/i)?.[1]) !== 0);

  const buckets: Record<"stdout" | "stderr" | "note", string[]> = {
    stdout: [],
    stderr: [],
    note: [],
  };
  let active: "stdout" | "stderr" | "note" | null = null;
  const extraHeaderLines: string[] = [];

  for (let i = 2; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    const match = line.match(SECTION_MARKER);
    if (match) {
      active = match[1] as "stdout" | "stderr" | "note";
      continue;
    }
    if (active) {
      buckets[active].push(line);
    } else if (line.trim()) {
      extraHeaderLines.push(line);
    }
  }

  if (extraHeaderLines.length > 0 && buckets.stdout.length === 0 && buckets.stderr.length === 0) {
    return { structured: false, raw: output };
  }

  return {
    structured: true,
    runtime,
    statusText,
    isFailure,
    stdout: buckets.stdout.join("\n").trimEnd(),
    stderr: buckets.stderr.join("\n").trimEnd(),
    note: buckets.note.join("\n").trim(),
  };
}
