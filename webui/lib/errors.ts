// Pure classification & formatting for backend error messages, empty/stopped
// model outputs, system notices, and toast severity.

export type ErrorCategory =
  | "high_demand"
  | "rate_limit"
  | "auth"
  | "context_limit"
  | "network"
  | "invalid_request"
  | "generic";

export interface ParsedSystemNotice {
  kind: "error" | "warning" | "rich" | "pill";
  category?: ErrorCategory;
  title?: string;
  badge?: string;
  summary?: string;
  hint?: string;
  markdownBody?: string;
  rawDetails?: string;
  retryable?: boolean;
  suggestModelSwitch?: boolean;
  suggestCompact?: boolean;
  /** Short plain text for `pill` notices */
  pillText?: string;
}

export interface ParsedNoOutput {
  title: string;
  badge?: string;
  summary: string;
  hint: string;
  rawDetails?: string;
  retryable: boolean;
  suggestModelSwitch: boolean;
}

export type ToastTone = "error" | "success" | "info";

interface ExtractedApiError {
  code?: number;
  status?: string;
  message?: string;
  prettyJson?: string;
}

/** Extract JSON `{ error: { code, message, status } }` embedded in an error string. */
function extractEmbeddedApiError(raw: string): ExtractedApiError | null {
  const firstBrace = raw.indexOf("{");
  const lastBrace = raw.lastIndexOf("}");
  if (firstBrace < 0 || lastBrace <= firstBrace) return null;

  const candidate = raw.slice(firstBrace, lastBrace + 1);
  try {
    const parsed = JSON.parse(candidate) as {
      error?: { code?: unknown; message?: unknown; status?: unknown };
      code?: unknown;
      message?: unknown;
      status?: unknown;
    };
    const obj = parsed?.error && typeof parsed.error === "object" ? parsed.error : parsed;
    const code = typeof obj?.code === "number" ? obj.code : undefined;
    const status = typeof obj?.status === "string" ? obj.status : undefined;
    const message = typeof obj?.message === "string" ? obj.message.trim() : undefined;
    return {
      code,
      status,
      message,
      prettyJson: JSON.stringify(parsed, null, 2),
    };
  } catch {
    return null;
  }
}

function extractHttpStatus(raw: string, embedded?: ExtractedApiError | null): number | undefined {
  if (embedded?.code && embedded.code >= 400 && embedded.code < 600) {
    return embedded.code;
  }
  const m = raw.match(/\bHTTP\s+(\d{3})\b/i);
  if (m) return Number(m[1]);
  return undefined;
}

function stripPrefixes(raw: string): string {
  return raw
    .replace(/^\s*(?:⚠️|❌|🛑)?\s*\*\*Error:\*\*\s*/i, "")
    .replace(/^\s*(?:⚠️|❌|🛑)\s*/u, "")
    .trim();
}

function stripMarkdownEmphasis(text: string): string {
  return text.replace(/^\*\*|\*\*$/g, "").replace(/\*\*/g, "").trim();
}

/** Classify a `Role::System` message into a UI presentation model. */
export function parseSystemNotice(content: string): ParsedSystemNotice {
  const trimmed = content.trim();
  const lower = trimmed.toLowerCase();

  const isHardErrorPrefix =
    /^\*\*Error:\*\*/i.test(trimmed) ||
    lower.includes("gemini_api_key not found") ||
    lower.includes("gemini_api_key not set");

  const isNamedFailure =
    /^⚠️\s*\*\*[^*]+\b(?:error|failed|errored)\b[^*]*\*\*/i.test(trimmed) ||
    /^⚠️\s*(?:failed to|calculation error|context distillation failed)/i.test(trimmed);

  const isWarning = trimmed.startsWith("⚠️") && !isHardErrorPrefix && !isNamedFailure;

  if (isHardErrorPrefix || isNamedFailure) {
    return buildErrorNotice(trimmed, isHardErrorPrefix);
  }

  if (isWarning) {
    const cleanTitleMatch = trimmed.match(/^⚠️\s*\*\*([^*]+)\*\*/);
    const title = cleanTitleMatch ? cleanTitleMatch[1].replace(/[:—\-\s]+$/, "").trim() : "Attention";
    const suggestCompact = /\/compact/i.test(trimmed);
    const suggestRetryGo = /\/go/i.test(trimmed);
    return {
      kind: "warning",
      title,
      markdownBody: trimmed.replace(/^⚠️\s*/, "").trim(),
      suggestCompact,
      hint: suggestRetryGo ? "Use /go to resume when ready." : undefined,
    };
  }

  // Multi-line or markdown-rich system outputs (e.g. /doctor, /help, /tree, `! cmd`)
  const hasCodeFence = trimmed.includes("```");
  const isMultiline = trimmed.includes("\n");
  if (hasCodeFence || isMultiline || trimmed.length > 160) {
    return {
      kind: "rich",
      markdownBody: trimmed,
    };
  }

  return {
    kind: "pill",
    pillText: stripMarkdownEmphasis(trimmed),
  };
}

function buildErrorNotice(trimmed: string, isTurnError: boolean): ParsedSystemNotice {
  const embedded = extractEmbeddedApiError(trimmed);
  const httpCode = extractHttpStatus(trimmed, embedded);
  const lower = trimmed.toLowerCase();
  const apiMsg = embedded?.message;
  const apiStatus = embedded?.status;

  // Format clean raw details for the collapsible technical disclosure
  const cleanRaw = stripMarkdownEmphasis(stripPrefixes(trimmed));
  const rawDetails = embedded?.prettyJson
    ? `${cleanRaw.slice(0, cleanRaw.indexOf("{")).trim()}\n\n${embedded.prettyJson}`.trim()
    : cleanRaw;

  // 1. Missing or invalid API key / auth error
  if (
    lower.includes("gemini_api_key") ||
    httpCode === 401 ||
    httpCode === 403 ||
    lower.includes("api_key_invalid") ||
    lower.includes("api key not valid") ||
    lower.includes("permission_denied")
  ) {
    const isMissingKey = lower.includes("gemini_api_key");
    return {
      kind: "error",
      category: "auth",
      title: isMissingKey
        ? "Gemini API key not configured"
        : httpCode === 403
          ? "API access denied"
          : "API authentication failed",
      badge: httpCode ? `HTTP ${httpCode}` : "API Key",
      summary: isMissingKey
        ? undefined
        : apiMsg || "Your Gemini API key was rejected or lacks permission for this request.",
      markdownBody: isMissingKey ? trimmed : undefined,
      hint: isMissingKey
        ? undefined
        : "Verify GEMINI_API_KEY in your .env file and restart the server if changed.",
      rawDetails: isMissingKey ? undefined : rawDetails,
      retryable: false,
    };
  }

  // 2. High demand / overloaded / 503
  if (
    httpCode === 503 ||
    apiStatus === "UNAVAILABLE" ||
    lower.includes("high demand") ||
    lower.includes("service unavailable") ||
    lower.includes("overloaded") ||
    lower.includes("temporarily unavailable")
  ) {
    const mentionsTemporary = Boolean(apiMsg && /temporary/i.test(apiMsg));
    return {
      kind: "error",
      category: "high_demand",
      title: "Model is in high demand",
      badge: httpCode ? `HTTP ${httpCode}` : "High Demand",
      summary:
        apiMsg ||
        "The selected model is currently experiencing a spike in traffic.",
      hint: mentionsTemporary
        ? "Retry in a moment or switch to another model."
        : "Demand spikes are usually temporary. Retry in a moment or switch to another model.",
      rawDetails,
      retryable: isTurnError,
      suggestModelSwitch: isTurnError,
    };
  }

  // 2b. Transient upstream server errors / gateway timeouts (500 / 502 / 504 / INTERNAL / DEADLINE_EXCEEDED)
  if (
    httpCode === 500 ||
    httpCode === 502 ||
    httpCode === 504 ||
    apiStatus === "INTERNAL" ||
    apiStatus === "DEADLINE_EXCEEDED"
  ) {
    const isTimeout = httpCode === 504 || apiStatus === "DEADLINE_EXCEEDED";
    return {
      kind: "error",
      category: isTimeout ? "network" : "high_demand",
      title: isTimeout ? "Model request timed out" : "Temporary model server error",
      badge: httpCode ? `HTTP ${httpCode}` : apiStatus,
      summary:
        apiMsg ||
        (isTimeout
          ? "The upstream model service timed out before finishing the response."
          : "The upstream model service encountered a temporary internal error."),
      hint: "Retry in a moment or switch to another model.",
      rawDetails,
      retryable: isTurnError,
      suggestModelSwitch: isTurnError,
    };
  }

  // 3. Rate limit / quota / 429
  if (
    httpCode === 429 ||
    apiStatus === "RESOURCE_EXHAUSTED" ||
    lower.includes("quota") ||
    lower.includes("rate limit") ||
    lower.includes("too many requests")
  ) {
    return {
      kind: "error",
      category: "rate_limit",
      title: "Rate limit or quota reached",
      badge: httpCode ? `HTTP ${httpCode}` : "Rate Limit",
      summary:
        apiMsg ||
        "Too many requests were sent in a short period or your API quota was exceeded.",
      hint: "Wait a moment before retrying, or switch to Flash Lite to use less quota.",
      rawDetails,
      retryable: isTurnError,
      suggestModelSwitch: isTurnError,
    };
  }

  // 4. Context / token limit exceeded
  if (
    (httpCode === 400 &&
      (lower.includes("token") ||
        lower.includes("context") ||
        lower.includes("exceeds the maximum") ||
        lower.includes("too large"))) ||
    lower.includes("won't fit the context window") ||
    lower.includes("exceed the token budget")
  ) {
    return {
      kind: "error",
      category: "context_limit",
      title: "Context or input limit exceeded",
      badge: httpCode ? `HTTP ${httpCode}` : "Context Limit",
      summary:
        apiMsg ||
        stripMarkdownEmphasis(stripPrefixes(trimmed)),
      hint: "Compact older conversation history to free token headroom, then retry.",
      rawDetails: embedded ? rawDetails : undefined,
      retryable: false,
      suggestCompact: true,
    };
  }

  // 5. Invalid request / 400 / 404
  if (httpCode === 400 || httpCode === 404 || apiStatus === "INVALID_ARGUMENT" || apiStatus === "NOT_FOUND") {
    return {
      kind: "error",
      category: "invalid_request",
      title: httpCode === 404 ? "Model or endpoint not found" : "Request rejected by model API",
      badge: httpCode ? `HTTP ${httpCode}` : apiStatus,
      summary: apiMsg || stripMarkdownEmphasis(stripPrefixes(trimmed)),
      hint:
        httpCode === 404
          ? "Try switching to another model."
          : "Check the technical details below for the exact API validation message.",
      rawDetails,
      retryable: isTurnError,
      suggestModelSwitch: httpCode === 404 && isTurnError,
    };
  }

  // 6. Network / SSE stream failure
  if (
    lower.includes("stream error") ||
    lower.includes("error sending request") ||
    lower.includes("timed out") ||
    lower.includes("timeout") ||
    lower.includes("connection") ||
    lower.includes("broken pipe") ||
    lower.includes("reset by peer") ||
    lower.includes("dns") ||
    lower.includes("unexpected eof")
  ) {
    return {
      kind: "error",
      category: "network",
      title: "Connection to model interrupted",
      badge: "Network",
      summary: "The request or response stream was interrupted before the model finished replying.",
      hint: "Check your internet connection and retry.",
      rawDetails,
      retryable: isTurnError,
    };
  }

  // 7. Generic error / named failure
  const boldTitleMatch = trimmed.match(/^(?:⚠️\s*)?\*\*([^*]+)\*\*/);
  const extractedTitle =
    boldTitleMatch && !/^error:?$/i.test(boldTitleMatch[1].trim())
      ? boldTitleMatch[1].replace(/[:—\-\s]+$/, "").trim()
      : "Request failed";

  const cleanBody = stripMarkdownEmphasis(stripPrefixes(trimmed));
  const summaryText = apiMsg || cleanBody;
  const isLong = summaryText.length > 220 || summaryText.includes("\n");

  return {
    kind: "error",
    category: "generic",
    title: extractedTitle,
    badge: httpCode ? `HTTP ${httpCode}` : undefined,
    summary: isLong ? summaryText.split("\n")[0].slice(0, 220) : summaryText,
    rawDetails: isLong || embedded ? rawDetails : undefined,
    retryable: isTurnError,
  };
}

/**
 * Detect when an Assistant turn failed to produce visible output (empty text,
 * or backend `⚠️ Response stopped early (`finishReason: ...`)`).
 */
export function parseNoOutputTurn(content: string, toolCallsCount: number): ParsedNoOutput | null {
  const trimmed = content.trim();

  if (!trimmed) {
    if (toolCallsCount > 0) {
      return {
        title: "Tools ran, but model produced no reply",
        badge: "No Output",
        summary: "The tool calls completed, but the model finished without writing a final response.",
        hint: "Retry to ask the model for a response, or switch models if this repeats.",
        retryable: true,
        suggestModelSwitch: true,
      };
    }
    return {
      title: "Model couldn't produce output",
      badge: "Empty Response",
      summary: "The model completed the turn without returning any text.",
      hint: "Retry the prompt or switch to another model.",
      retryable: true,
      suggestModelSwitch: true,
    };
  }

  const stoppedMatch = trimmed.match(
    /^⚠️\s*Response stopped early\s*\(`?finishReason:\s*([^`)]+)`?\)\.?$/i,
  );
  if (!stoppedMatch) return null;

  const reason = stoppedMatch[1].trim();
  const upper = reason.toUpperCase();

  if (
    upper.includes("SAFETY") ||
    upper.includes("PROHIBITED") ||
    upper.includes("BLOCKLIST") ||
    upper.includes("SPII") ||
    upper.startsWith("PROMPT_BLOCKED")
  ) {
    return {
      title: "Model couldn't produce output",
      badge: reason,
      summary: "Safety or content filters blocked generation for this turn.",
      hint: "Try rephrasing your prompt or narrowing attached context.",
      retryable: true,
      suggestModelSwitch: false,
    };
  }

  if (upper === "RECITATION") {
    return {
      title: "Response stopped by recitation filter",
      badge: "RECITATION",
      summary: "The model stopped because output matched protected source text too closely.",
      hint: "Ask the model to summarize or explain in original wording.",
      retryable: true,
      suggestModelSwitch: false,
    };
  }

  if (upper === "MALFORMED_FUNCTION_CALL") {
    return {
      title: "Model couldn't complete a tool call",
      badge: "MALFORMED_FUNCTION_CALL",
      summary: "The model produced an invalid tool call and stopped before answering.",
      hint: "Retrying usually resolves this; you can also switch models if it persists.",
      retryable: true,
      suggestModelSwitch: true,
    };
  }

  if (upper === "MAX_TOKENS") {
    return {
      title: "Model hit output limit before replying",
      badge: "MAX_TOKENS",
      summary: "The token budget was exhausted (often during reasoning) before visible output began.",
      hint: "Retry, break the prompt into smaller parts, or switch to Fast route.",
      retryable: true,
      suggestModelSwitch: true,
    };
  }

  return {
    title: "Model couldn't produce output",
    badge: reason,
    summary: `Generation stopped early (${reason}) before any response text was returned.`,
    hint: "Retry the prompt or switch to another model.",
    retryable: true,
    suggestModelSwitch: true,
  };
}

/** Infer visual tone for `pushToast` callers that pass only a message string. */
export function inferToastTone(message: string): ToastTone {
  const trimmed = message.trim();
  const lower = trimmed.toLowerCase();

  if (
    trimmed.startsWith("✓") ||
    lower.includes("copied") ||
    lower.includes("saved") ||
    lower.includes("downloaded") ||
    lower.includes("committed") ||
    lower.includes("restored") ||
    lower.includes("signed in") ||
    lower.includes("opened ") ||
    lower.includes("injected") ||
    lower.includes("activated") ||
    lower.includes("inserted") ||
    lower.includes("attached") ||
    lower.includes("cleared") ||
    lower.includes("already present") ||
    lower.includes("compacting")
  ) {
    return trimmed.startsWith("✓") || lower.includes("signed in") || lower.includes("committed") || lower.includes("restored")
      ? "success"
      : "info";
  }

  if (
    lower.includes("error") ||
    lower.includes("failed") ||
    lower.includes("unavailable") ||
    lower.includes("busy") ||
    lower.includes("unauthorized") ||
    lower.includes("invalid") ||
    lower.includes("could not") ||
    lower.includes("cannot") ||
    lower.includes("denied") ||
    lower.includes("please enter") ||
    lower.includes("is empty") ||
    /\bhttp\s+[45]\d{2}\b/i.test(trimmed) ||
    lower.includes("already running")
  ) {
    return "error";
  }

  return "info";
}

export interface FallbackModel {
  id: string;
  label: string;
  fullName: string;
}

/** Suggest an alternative model when the current one hits high demand, rate limits, or fails to output. */
export function fallbackModelFor(currentModelId?: string): FallbackModel {
  if (currentModelId === "gemini-flash-lite-latest") {
    return {
      id: "gemini-flash-latest",
      label: "Try Flash Latest",
      fullName: "Gemini Flash Latest",
    };
  }
  return {
    id: "gemini-flash-lite-latest",
    label: "Try Flash Lite",
    fullName: "Gemini Flash Lite Latest",
  };
}

export interface ParsedUserTurn {
  routeLabel?: string;
  body: string;
}

/**
 * Strip internal studio prompt prefixes (`[Router: ...]` or `[Codex Workspace Directive: ...]`)
 * so the transcript renders the clean user prompt with a subtle badge.
 */
export function parseUserTurn(content: string): ParsedUserTurn {
  const trimmed = content.trimStart();
  const routerMatch = trimmed.match(/^\[Router:\s*([^\]\n]+)\]\s*\n?([\s\S]*)$/);
  if (routerMatch) {
    const label = routerMatch[1].trim();
    const rest = routerMatch[2].trimStart();
    return {
      routeLabel: label,
      body: rest || content,
    };
  }

  if (trimmed.startsWith("[Codex Workspace Directive:")) {
    const marker = "\nUser instruction:";
    const startIdx = trimmed.indexOf(marker);
    if (startIdx >= 0) {
      let body = trimmed.slice(startIdx + marker.length);
      const contractIdx = body.indexOf("\n\nCRITICAL CODEX");
      if (contractIdx >= 0) {
        body = body.slice(0, contractIdx);
      }
      const cleanBody = body.trim();
      if (cleanBody) {
        return {
          routeLabel: "Codex Follow-up",
          body: cleanBody,
        };
      }
    }
  }

  return { body: content };
}

/** Walk backward from a failed/empty message to find the user prompt that triggered it. */
export function findRetryPrompt(
  history: ReadonlyArray<{ id: string; role: string; content: string }>,
  messageId: string,
): string | null {
  const idx = history.findIndex((m) => m.id === messageId);
  const start = idx >= 0 ? idx : history.length - 1;
  for (let i = start; i >= 0; i -= 1) {
    const m = history[i];
    if (m.role !== "user") continue;
    const text = m.content.trim();
    if (!text) continue;
    if (text.startsWith("🔁 /redo")) return "/redo";
    if (text.startsWith("🧭 /go") || /^🧭 task \d+\/\d+:/i.test(text)) return "/go";
    return m.content;
  }
  return null;
}

