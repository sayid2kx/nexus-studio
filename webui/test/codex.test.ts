import { describe, expect, test } from "bun:test";
import {
  isHtmlPrompt,
  isCodingPrompt,
  extractHtmlArtifact,
  extractCodexArtifact,
  repairHtmlForPreview,
  buildSandboxHtml,
  getFileExtension,
  getLanguageDisplayName,
  injectLibraryIntoHtml,
  POPULAR_CDN_LIBRARIES,
} from "../lib/codex";

describe("isHtmlPrompt", () => {
  test("detects prompt asking to generate an HTML page", () => {
    expect(isHtmlPrompt("generate a HTML page from the given data")).toBe(true);
    expect(isHtmlPrompt("generate an html page from this link")).toBe(true);
    expect(isHtmlPrompt("To show information properway from this chat in an HTML page")).toBe(true);
    expect(isHtmlPrompt("Show the financial report in an HTML page with charts")).toBe(true);
    expect(isHtmlPrompt("Create an interactive web page for clinical triage")).toBe(true);
    expect(isHtmlPrompt("Build a website dashboard")).toBe(true);
    expect(isHtmlPrompt("show difference between let and var in an html page")).toBe(true);
    expect(isHtmlPrompt("explain JavaScript classes in canvas")).toBe(true);
    expect(isHtmlPrompt("create an interactive visualizer for event loop")).toBe(true);
    expect(isHtmlPrompt("/canvas JavaScript classes with examples")).toBe(true);
  });

  test("returns false for standard non-HTML questions", () => {
    expect(isHtmlPrompt("What is the capital of France?")).toBe(false);
    expect(isHtmlPrompt("Explain rust async executors in detail")).toBe(false);
    expect(isHtmlPrompt("Write a python script to parse CSV")).toBe(false);
  });
});

describe("isCodingPrompt", () => {
  test("detects coding queries across languages", () => {
    expect(isCodingPrompt("write a python script to parse CSV")).toBe(true);
    expect(isCodingPrompt("implement binary search tree in rust")).toBe(true);
    expect(isCodingPrompt("create a typescript interface for user profile")).toBe(true);
    expect(isCodingPrompt("build an api in golang using gin")).toBe(true);
    expect(isCodingPrompt("show difference between let and var in an html page")).toBe(true);
  });

  test("returns false for general trivia questions", () => {
    expect(isCodingPrompt("What is the population of Tokyo?")).toBe(false);
    expect(isCodingPrompt("Who was Napoleon Bonaparte?")).toBe(false);
  });
});

describe("extractCodexArtifact (multi-language)", () => {
  test("extracts fenced HTML code block with title and canPreview=true", () => {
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

    const artifact = extractCodexArtifact(markdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.title).toBe("SaaS Financial Valuation Dashboard");
    expect(artifact!.code).toContain("<!DOCTYPE html>");
    expect(artifact!.code).toContain("Executive Summary");
    expect(artifact!.language).toBe("html");
    expect(artifact!.canPreview).toBe(true);
    expect(artifact!.isComplete).toBe(true);
  });

  test("extracts Python code block with canPreview=false", () => {
    const markdown = `
Here is the Python data pipeline:

\`\`\`python
# Title: User Authentication Service
import hashlib

class AuthManager:
    def __init__(self, secret: str):
        self.secret = secret

    def hash_password(self, password: str) -> str:
        return hashlib.sha256((password + self.secret).encode()).hexdigest()
\`\`\`
`;

    const artifact = extractCodexArtifact(markdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.language).toBe("python");
    expect(artifact!.canPreview).toBe(false);
    expect(artifact!.title).toContain("User Authentication Service");
    expect(artifact!.code).toContain("class AuthManager");
  });

  test("extracts Rust code block with canPreview=false", () => {
    const markdown = `
\`\`\`rust
pub struct RateLimiter {
    tokens: u32,
    capacity: u32,
}

impl RateLimiter {
    pub fn new(capacity: u32) -> Self {
        Self { tokens: capacity, capacity }
    }
}
\`\`\`
`;

    const artifact = extractCodexArtifact(markdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.language).toBe("rust");
    expect(artifact!.canPreview).toBe(false);
    expect(artifact!.title).toContain("RateLimiter");
  });

  test("extracts fallback <h1> title when <title> tag is absent in HTML", () => {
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

  test("returns null for explanatory conceptual questions with code examples", () => {
    // Exact user scenario: "explain javaScript classes in detail with examples"
    // Model responds with 2-3 code snippets explaining concepts - should NOT trigger Codex!
    const explanatoryResponse = `
JavaScript classes provide clean syntax for object-oriented programming.

Here is a basic class example:
\`\`\`javascript
class Person {
  constructor(name) {
    this.name = name;
  }
  greet() {
    console.log("Hello, " + this.name);
  }
}
\`\`\`

Here is how inheritance works:
\`\`\`javascript
class Employee extends Person {
  constructor(name, role) {
    super(name);
    this.role = role;
  }
}
\`\`\`

You can instantiate these with the \`new\` keyword.
`;
    const artifact = extractCodexArtifact(explanatoryResponse);
    expect(artifact).toBeNull();
  });

  test("extracts full working Django project with parsed multi-file structure", () => {
    const djangoProjectResponse = `
Here is the full working Django REST API project:

\`\`\`python
// File: manage.py
#!/usr/bin/env python
import os, sys
from django.core.management import execute_from_command_line

if __name__ == "__main__":
    os.environ.setdefault("DJANGO_SETTINGS_MODULE", "mysite.settings")
    execute_from_command_line(sys.argv)

// File: mysite/models.py
from django.db import models

class Task(models.Model):
    title = models.CharField(max_length=200)
    completed = models.BooleanField(default=False)

// File: mysite/urls.py
from django.urls import path
from . import views

urlpatterns = [
    path('api/tasks/', views.task_list),
]
\`\`\`
`;
    const artifact = extractCodexArtifact(djangoProjectResponse);
    expect(artifact).not.toBeNull();
    expect(artifact!.isProject).toBe(true);
    expect(artifact!.projectType).toBe("django");
    expect(artifact!.canPreview).toBe(false);
    expect(artifact!.files).toBeDefined();
    expect(artifact!.files!.length).toBe(3);
    expect(artifact!.files![0].name).toBe("manage.py");
    expect(artifact!.files![1].name).toBe("models.py");
    expect(artifact!.files![2].name).toBe("urls.py");
  });

  test("extracts full Next.js project with parsed files", () => {
    const nextjsResponse = `
Here is the Next.js SaaS dashboard project:

\`\`\`typescript
// File: app/page.tsx
'use client';
import React, { useState } from 'react';
import Link from 'next/link';

export default function DashboardPage() {
  const [active, setActive] = useState(0);
  return <div className="p-8"><h1>SaaS Overview</h1></div>;
}

// File: package.json
{
  "name": "nexus-saas-app",
  "dependencies": {
    "next": "^14.2.0",
    "react": "^18.3.0"
  }
}
\`\`\`
`;
    const artifact = extractCodexArtifact(nextjsResponse);
    expect(artifact).not.toBeNull();
    expect(artifact!.isProject).toBe(true);
    expect(artifact!.projectType).toBe("nextjs");
    expect(artifact!.canPreview).toBe(false);
    expect(artifact!.files).toBeDefined();
    expect(artifact!.files!.length).toBe(2);
    expect(artifact!.files![0].name).toBe("page.tsx");
    expect(artifact!.files![1].name).toBe("package.json");
  });

  test("extracts streaming unclosed HTML block", () => {
    const streamingMarkdown = "```html\n<!DOCTYPE html>\n<html>\n<head><title>Live Dashboard</title></head>\n<body>Streaming content";
    const artifact = extractHtmlArtifact(streamingMarkdown);
    expect(artifact).not.toBeNull();
    expect(artifact!.title).toBe("Live Dashboard");
    expect(artifact!.isComplete).toBe(false);
  });
});

describe("repairHtmlForPreview & buildSandboxHtml", () => {
  test("auto-repairs unclosed script tag to prevent fatal syntax error", () => {
    const unclosedScript = `<!DOCTYPE html><html><head><script>function calculate() { let x = 10;`;
    const repaired = repairHtmlForPreview(unclosedScript);
    expect(repaired).toContain("</script>");
  });

  test("auto-repairs unclosed style tag", () => {
    const unclosedStyle = `<!DOCTYPE html><html><head><style>.card { color: red;`;
    const repaired = repairHtmlForPreview(unclosedStyle);
    expect(repaired).toContain("</style>");
  });

  test("injects error monitoring script into head in buildSandboxHtml", () => {
    const raw = `<!DOCTYPE html><html><head><title>Test</title></head><body><h1>Hello</h1></body></html>`;
    const sandboxed = buildSandboxHtml(raw);
    expect(sandboxed).toContain("nexus-codex-error");
    expect(sandboxed).toContain("<head>");
    expect(sandboxed).toContain("</head>");
  });
});

describe("file extensions and language metadata", () => {
  test("maps extensions correctly", () => {
    expect(getFileExtension("html")).toBe(".html");
    expect(getFileExtension("python")).toBe(".py");
    expect(getFileExtension("rust")).toBe(".rs");
    expect(getFileExtension("typescript")).toBe(".ts");
    expect(getFileExtension("go")).toBe(".go");
  });

  test("maps display names correctly", () => {
    expect(getLanguageDisplayName("python")).toBe("Python 3");
    expect(getLanguageDisplayName("rust")).toBe("Rust");
    expect(getLanguageDisplayName("typescript")).toBe("TypeScript");
    expect(getLanguageDisplayName("html")).toBe("HTML5 / Web");
  });

  test("injects CDN library into head or document properly", () => {
    const raw = `<!DOCTYPE html><html><head><title>Test</title></head><body><h1>Hello</h1></body></html>`;
    const tailwind = POPULAR_CDN_LIBRARIES.find((l) => l.name === "Tailwind CSS")!;
    const injected = injectLibraryIntoHtml(raw, tailwind.tag);
    expect(injected).toContain(tailwind.tag);
    expect(injected).toContain("</head>");
  });
});
