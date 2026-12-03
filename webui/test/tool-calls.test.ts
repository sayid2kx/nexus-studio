import { describe, expect, test } from "bun:test";
import {
  isInlineCodeCommand,
  normalizeVerificationLanguage,
  parseRunCodeOutput,
  parseToolArgs,
  shouldAutoExpandToolCall,
} from "../lib/tool-calls";

describe("parseToolArgs", () => {
  test("returns object args directly and parses JSON string args", () => {
    expect(parseToolArgs({ language: "python", code: "print(42)" })).toEqual({
      language: "python",
      code: "print(42)",
    });
    expect(parseToolArgs('{"language":"cpp","code":"int main(){}"}')).toEqual({
      language: "cpp",
      code: "int main(){}",
    });
  });

  test("returns empty object for null, invalid JSON, or arrays", () => {
    expect(parseToolArgs(null)).toEqual({});
    expect(parseToolArgs("not-json")).toEqual({});
    expect(parseToolArgs([1, 2, 3])).toEqual({});
  });
});

describe("normalizeVerificationLanguage", () => {
  test("defaults run_code to python and normalizes aliases", () => {
    expect(normalizeVerificationLanguage(undefined)).toBe("python");
    expect(normalizeVerificationLanguage("")).toBe("python");
    expect(normalizeVerificationLanguage("py")).toBe("python");
    expect(normalizeVerificationLanguage("python3")).toBe("python");
    expect(normalizeVerificationLanguage("bash")).toBe("bash");
  });
});

describe("shouldAutoExpandToolCall", () => {
  test("auto-expands run_code and calc_eval even when done", () => {
    expect(
      shouldAutoExpandToolCall({
        name: "run_code",
        args: { language: "python", code: "print(2 + 2)" },
        status: "done",
      }),
    ).toBe(true);

    expect(
      shouldAutoExpandToolCall({
        name: "calc_eval",
        args: { expression: "2 + 2 * 10" },
        status: "done",
      }),
    ).toBe(true);
  });

  test("auto-expands inline Python run_command calls but keeps standard shell/read calls collapsed unless error/awaiting", () => {
    expect(isInlineCodeCommand("python3 -c 'print(sum(range(100)))'")).toBe(true);
    expect(isInlineCodeCommand("python -c 'print(42)'")).toBe(true);
    expect(isInlineCodeCommand("cargo test")).toBe(false);
    expect(isInlineCodeCommand("bun run build")).toBe(false);

    expect(
      shouldAutoExpandToolCall({
        name: "run_command",
        args: { command: "python3 -c 'print(12 * 13)'" },
        status: "done",
      }),
    ).toBe(true);

    expect(
      shouldAutoExpandToolCall({
        name: "run_command",
        args: { command: "git status" },
        status: "done",
      }),
    ).toBe(false);

    expect(
      shouldAutoExpandToolCall({
        name: "read_file",
        args: { path: "src/main.rs" },
        status: "error",
      }),
    ).toBe(true);
  });
});

describe("parseRunCodeOutput", () => {
  test("parses structured run_code stdout, stderr, runtime, and exit status", () => {
    const raw = [
      "Language: python (python3)",
      "Exit code: 0",
      "",
      "--- stdout ---",
      "12586269025",
      "verified",
    ].join("\n");

    expect(parseRunCodeOutput(raw)).toEqual({
      structured: true,
      runtime: "python (python3)",
      statusText: "Exit code: 0",
      isFailure: false,
      stdout: "12586269025\nverified",
      stderr: "",
      note: "",
    });
  });

  test("flags non-zero exit code and preserves stderr", () => {
    const raw = [
      "Language: python (python3)",
      "Exit code: 1",
      "",
      "--- stderr ---",
      "NameError: name 'missing_symbol' is not defined",
    ].join("\n");

    const parsed = parseRunCodeOutput(raw);
    expect(parsed.structured).toBe(true);
    if (parsed.structured) {
      expect(parsed.isFailure).toBe(true);
      expect(parsed.stderr).toContain("missing_symbol");
    }
  });

  test("falls back to raw when output is not a run_code report", () => {
    expect(parseRunCodeOutput("plain output")).toEqual({
      structured: false,
      raw: "plain output",
    });
  });
});
