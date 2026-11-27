import { describe, expect, test } from "bun:test";
import {
  fallbackModelFor,
  findRetryPrompt,
  inferToastTone,
  parseNoOutputTurn,
  parseSystemNotice,
  parseUserTurn,
} from "../lib/errors";

describe("parseSystemNotice", () => {
  test("parses Gemini HTTP 503 high demand JSON error cleanly", () => {
    const raw = `**Error:** Gemini request failed: HTTP 503 — {
  "error": {
    "code": 503,
    "message": "This model is currently experiencing high demand. Spikes in demand are usually temporary. Please try again later.",
    "status": "UNAVAILABLE"
  }
}`;
    const parsed = parseSystemNotice(raw);
    expect(parsed.kind).toBe("error");
    expect(parsed.category).toBe("high_demand");
    expect(parsed.title).toBe("Model is in high demand");
    expect(parsed.badge).toBe("HTTP 503");
    expect(parsed.summary).toContain("currently experiencing high demand");
    expect(parsed.summary).not.toContain('"status"');
    expect(parsed.rawDetails).toContain('"UNAVAILABLE"');
    expect(parsed.retryable).toBe(true);
    expect(parsed.suggestModelSwitch).toBe(true);
  });

  test("parses HTTP 429 rate limit / quota error", () => {
    const raw = `**Error:** Gemini request failed: HTTP 429 — {"error":{"code":429,"message":"You exceeded your current quota.","status":"RESOURCE_EXHAUSTED"}}`;
    const parsed = parseSystemNotice(raw);
    expect(parsed.kind).toBe("error");
    expect(parsed.category).toBe("rate_limit");
    expect(parsed.title).toBe("Rate limit or quota reached");
    expect(parsed.badge).toBe("HTTP 429");
    expect(parsed.retryable).toBe(true);
    expect(parsed.suggestModelSwitch).toBe(true);
  });

  test("parses missing GEMINI_API_KEY notice as non-retryable auth card with markdown", () => {
    const raw = `**GEMINI_API_KEY not found.** Set your API key in \`.env\` or run:

\`\`\`bash
export GEMINI_API_KEY="your-key-here"
\`\`\``;
    const parsed = parseSystemNotice(raw);
    expect(parsed.kind).toBe("error");
    expect(parsed.category).toBe("auth");
    expect(parsed.title).toBe("Gemini API key not configured");
    expect(parsed.markdownBody).toContain("export GEMINI_API_KEY");
    expect(parsed.retryable).toBe(false);
  });

  test("parses context limit error and suggests compaction", () => {
    const raw = `**Error:** Gemini request failed: HTTP 400 — {"error":{"code":400,"message":"The input token count exceeds the maximum number of tokens allowed.","status":"INVALID_ARGUMENT"}}`;
    const parsed = parseSystemNotice(raw);
    expect(parsed.kind).toBe("error");
    expect(parsed.category).toBe("context_limit");
    expect(parsed.suggestCompact).toBe(true);
  });

  test("parses network/stream interruption error", () => {
    const parsed = parseSystemNotice("**Error:** Gemini stream error: connection reset by peer");
    expect(parsed.kind).toBe("error");
    expect(parsed.category).toBe("network");
    expect(parsed.badge).toBe("Network");
    expect(parsed.retryable).toBe(true);
  });

  test("keeps short status notices as compact pills and multi-line outputs as rich cards", () => {
    const pill = parseSystemNotice("⏹ Response stopped.");
    expect(pill.kind).toBe("pill");
    expect(pill.pillText).toBe("⏹ Response stopped.");

    const cleanPill = parseSystemNotice("✓ **Compaction complete**");
    expect(cleanPill.kind).toBe("pill");
    expect(cleanPill.pillText).toBe("✓ Compaction complete");

    const rich = parseSystemNotice("**`cargo test`** · exit 0\n```text\nok\n```");
    expect(rich.kind).toBe("rich");
  });

  test("parses context warnings cleanly", () => {
    const warn = parseSystemNotice("⚠️ **Context is 82% full** (820k / 1M tokens). Run `/compact` to free space.");
    expect(warn.kind).toBe("warning");
    expect(warn.title).toBe("Context is 82% full");
    expect(warn.suggestCompact).toBe(true);
  });
});

describe("parseNoOutputTurn", () => {
  test("detects empty response without and with tool calls", () => {
    const noTools = parseNoOutputTurn("", 0);
    expect(noTools?.title).toBe("Model couldn't produce output");
    expect(noTools?.badge).toBe("Empty Response");

    const withTools = parseNoOutputTurn("   ", 2);
    expect(withTools?.title).toBe("Tools ran, but model produced no reply");
    expect(withTools?.badge).toBe("No Output");
  });

  test("detects finishReason early stop markers", () => {
    const safety = parseNoOutputTurn("⚠️ Response stopped early (`finishReason: SAFETY`).", 0);
    expect(safety?.title).toBe("Model couldn't produce output");
    expect(safety?.badge).toBe("SAFETY");
    expect(safety?.suggestModelSwitch).toBe(false);

    const malformed = parseNoOutputTurn("⚠️ Response stopped early (`finishReason: MALFORMED_FUNCTION_CALL`).", 1);
    expect(malformed?.title).toBe("Model couldn't complete a tool call");
    expect(malformed?.suggestModelSwitch).toBe(true);

    const maxTok = parseNoOutputTurn("⚠️ Response stopped early (`finishReason: MAX_TOKENS`).", 0);
    expect(maxTok?.badge).toBe("MAX_TOKENS");
  });

  test("returns null for normal assistant prose", () => {
    expect(parseNoOutputTurn("Here is the fix.", 0)).toBeNull();
  });
});

describe("retry helpers & toast tone", () => {
  test("findRetryPrompt walks backward to triggering user prompt", () => {
    const history = [
      { id: "1", role: "user", content: "first question" },
      { id: "2", role: "assistant", content: "first answer" },
      { id: "3", role: "user", content: "build dashboard" },
      { id: "4", role: "system", content: "**Error:** HTTP 503" },
    ];
    expect(findRetryPrompt(history, "4")).toBe("build dashboard");
    expect(findRetryPrompt([{ id: "1", role: "system", content: "hi" }], "1")).toBeNull();
  });

  test("fallbackModelFor picks alternative model", () => {
    expect(fallbackModelFor("gemini-4-hydrogen").id).toBe("gemini-flash-lite-latest");
    expect(fallbackModelFor("gemini-flash-lite-latest").id).toBe("gemini-flash-latest");
  });

  test("inferToastTone distinguishes success, info, and error messages", () => {
    expect(inferToastTone("✓ Latest code copied to clipboard")).toBe("success");
    expect(inferToastTone("Signed in successfully")).toBe("success");
    expect(inferToastTone("Router: Fast activated")).toBe("info");
    expect(inferToastTone("Compacting session history…")).toBe("info");
    expect(inferToastTone("A turn is already running")).toBe("error");
    expect(inferToastTone("Commit failed: nothing to commit")).toBe("error");
  });

  test("parses transient HTTP 500 and DEADLINE_EXCEEDED errors with retry + model switch", () => {
    const err500 = parseSystemNotice(
      `**Error:** Gemini request failed: HTTP 500 — {"error":{"code":500,"message":"Internal error encountered.","status":"INTERNAL"}}`,
    );
    expect(err500.kind).toBe("error");
    expect(err500.badge).toBe("HTTP 500");
    expect(err500.retryable).toBe(true);
    expect(err500.suggestModelSwitch).toBe(true);

    const errTimeout = parseSystemNotice(
      `**Error:** Gemini request failed: HTTP 504 — {"error":{"code":504,"message":"Deadline expired.","status":"DEADLINE_EXCEEDED"}}`,
    );
    expect(errTimeout.kind).toBe("error");
    expect(errTimeout.category).toBe("network");
    expect(errTimeout.retryable).toBe(true);
    expect(errTimeout.suggestModelSwitch).toBe(true);
  });

  test("parseUserTurn extracts router badges and codex follow-up instructions cleanly", () => {
    expect(parseUserTurn("plain prompt")).toEqual({ body: "plain prompt" });

    expect(parseUserTurn("[Router: Fast Response]\nexplain mutex")).toEqual({
      routeLabel: "Fast Response",
      body: "explain mutex",
    });

    expect(parseUserTurn("[Router: Deep Reasoning]\nrefactor sse pump")).toEqual({
      routeLabel: "Deep Reasoning",
      body: "refactor sse pump",
    });

    const codexWrapped = `[Codex Workspace Directive: Following up on App (html, v2)]
User instruction: Make the sidebar collapsible

CRITICAL CODEX FULL-CODE ENFORCEMENT CONTRACT:
1. You MUST output the entire code file`;
    expect(parseUserTurn(codexWrapped)).toEqual({
      routeLabel: "Codex Follow-up",
      body: "Make the sidebar collapsible",
    });
  });
});
