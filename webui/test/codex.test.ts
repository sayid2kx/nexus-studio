import { describe, expect, test } from "bun:test";
import { isHtmlPrompt, extractHtmlArtifact, extractTitle, buildSandboxHtml } from "../lib/codex";

describe("isHtmlPrompt", () => {
  test("detects prompt asking to generate an HTML page", () => {
    expect(isHtmlPrompt("generate a HTML page from the given data")).toBe(true);
    expect(isHtmlPrompt("generate an html page from this link")).toBe(true);
    expect(isHtmlPrompt("To show information properway from this chat in an HTML page")).toBe(true);
    expect(isHtmlPrompt("Show the financial report in an HTML page with charts")).toBe(true);
    expect(isHtmlPrompt("Create an interactive web page for clinical triage")).toBe(true);
    expect(isHtmlPrompt("Build a website dashboard")).toBe(true);
  });

  test("returns false for standard non-HTML questions", () => {
    expect(isHtmlPrompt("What is the capital of France?")).toBe(false);
    expect(isHtmlPrompt("Explain rust async executors in detail")).toBe(false);
    expect(isHtmlPrompt("Write a python script to parse CSV")).toBe(false);
  });
});

describe("extractHtmlArtifact", () => {
  test("extracts fenced HTML code block with title", () => {
    const markdown = `
Here is the financial model you requested:

\`\`\`html
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <title>SaaS Financial Valuation Dashboard</title>
  <style>body { background: #0b0f19; color: #fff; }</style>
</head>
<body>
  <h1>Executive Summary</h1>
  <p>Q4 Recurring Revenue</p>
</body>
</html>
\`\`\`

You can review the assumptions above.
`;

    const artifact = extractHtmlArtifact(markdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.title).toBe("SaaS Financial Valuation Dashboard");
    expect(artifact!.code).toContain("<!DOCTYPE html>");
    expect(artifact!.code).toContain("Executive Summary");
  });

  test("extracts fallback <h1> title when <title> tag is absent", () => {
    const markdown = `
\`\`\`html
<div class="card">
  <h1>Patient Triage Status</h1>
  <p>Vitals normal</p>
</div>
\`\`\`
`;
    const artifact = extractHtmlArtifact(markdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.title).toBe("Patient Triage Status");
  });

  test("extracts streaming unclosed HTML block", () => {
    const streamingMarkdown = "```html\n<!DOCTYPE html>\n<html>\n<head><title>Live Dashboard</title></head>\n<body>Streaming content";
    const artifact = extractHtmlArtifact(streamingMarkdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.title).toBe("Live Dashboard");
    expect(artifact!.isComplete).toBe(false);
  });
});

describe("buildSandboxHtml", () => {
  test("injects error monitoring script into head", () => {
    const raw = `<!DOCTYPE html><html><head><title>Test</title></head><body><h1>Hello</h1></body></html>`;
    const sandboxed = buildSandboxHtml(raw);
    expect(sandboxed).toContain("nexus-codex-error");
    expect(sandboxed).toContain("<head>");
    expect(sandboxed).toContain("</head>");
  });
});
