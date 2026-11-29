/**
 * Codex Canvas utilities: multi-language extraction, title parsing, prompt routing,
 * repair of incomplete/streaming HTML, and preview sandboxing.
 */

export interface ProjectFile {
  name: string;
  path: string;
  language: string;
  content: string;
}

export interface CodexArtifact {
  code: string;
  title: string;
  language: string;
  isComplete: boolean;
  canPreview: boolean;
  isProject?: boolean;
  projectType?: "html" | "nextjs" | "django" | "react" | "python" | "rust" | "fullstack" | "generic";
  files?: ProjectFile[];
}

export interface CodexVersion {
  id: string;
  version: number;
  title: string;
  code: string;
  language?: string;
  canPreview?: boolean;
  isProject?: boolean;
  projectType?: CodexArtifact["projectType"];
  files?: ProjectFile[];
  timestamp: number;
}

/** Check if user prompt is requesting an HTML page / Codex Canvas view. */
export function isHtmlPrompt(prompt: string): boolean {
  if (!prompt || typeof prompt !== "string") return false;
  const q = prompt.toLowerCase().trim();

  const patterns = [
    /generate\s+(?:an?|the)?\s*html\s+page/i,
    /html\s+page\s+from/i,
    /show\s+(?:the\s+)?information\s+(?:in\s+a\s+proper\s*way|properway)?\s*in\s+(?:an?|the)?\s*html\s+page/i,
    /to\s+show\s+information\s+(?:in\s+a\s+proper\s*way|properway)?\s*from\s+this\s+chat\s+in\s+an?\s*html\s+page/i,
    /(?:in|into|as)\s+(?:an?\s+)?html(?:\s+page)?\b/i,
    /(?:in|on)\s+(?:the\s+)?(?:canvas|codex)\b/i,
    /create\s+(?:an?|the)?\s*(?:interactive\s+)?(?:html|web)\s+page/i,
    /build\s+(?:an?|the)?\s*(?:interactive\s+)?(?:html|web)\s+page/i,
    /make\s+(?:an?|the)?\s*(?:interactive\s+)?(?:html|web)\s+page/i,
    /(?:design|create|build)\s+(?:a\s+)?website/i,
    /interactive\s+dashboard\s+(?:in|using)\s+html/i,
    /interactive\s+(?:visualizer|guide|comparison|breakdown|explainer|stepper)/i,
    /\b(?:codex|canvas|artifact)\b/i,
    /render\s+(?:this\s+)?(?:as|in)\s+html/i,
    /visualize\s+(?:this\s+)?(?:in|as)\s+html/i,
    /visualize\s+.*?\s+(?:in|using|with|as)\s+html/i,
    /^(?:\/canvas|\/html)\b/i,
  ];

  return patterns.some((p) => p.test(q));
}

/** Check if user prompt is asking a coding-related question. */
export function isCodingPrompt(prompt: string): boolean {
  if (!prompt || typeof prompt !== "string") return false;
  if (isHtmlPrompt(prompt)) return true;
  const q = prompt.toLowerCase().trim();

  const codingPatterns = [
    /\b(?:code|coding|program|script|function|class|interface|type|algorithm|refactor|debug|compile)\b/i,
    /\b(?:write|create|implement|build|develop|generate|refactor|debug|fix)\s+(?:a\s+|an\s+|the\s+)?(?:code|script|function|class|interface|type|struct|program|algorithm|module|api|component|service|server|scraper)\b/i,
    /\b(?:in|using|with)\s+(?:python|rust|typescript|javascript|golang|go|c\+\+|cpp|csharp|c#|java|kotlin|swift|sql|bash|shell)\b/i,
    /\b(?:python|rust|typescript|javascript|golang|go|c\+\+|csharp|sql|bash)\s+(?:script|code|function|class|interface|type|program|example|service|server|api|backend|frontend)\b/i,
    /\b(?:leetcode|dsa|binary\s+tree|linked\s+list|dynamic\s+programming|sorting\s+algorithm|regex)\b/i,
    /^(?:\/code|\/codex)\b/i,
  ];

  return codingPatterns.some((p) => p.test(q));
}

/** Normalize language identifier to standard canonical name. */
export function normalizeLanguage(lang: string): string {
  const l = (lang || "").toLowerCase().trim();
  switch (l) {
    case "html":
    case "htm":
    case "canvas":
    case "codex":
      return "html";
    case "ts":
    case "tsx":
    case "typescript":
      return "typescript";
    case "js":
    case "jsx":
    case "javascript":
      return "javascript";
    case "py":
    case "python":
      return "python";
    case "rs":
    case "rust":
      return "rust";
    case "go":
    case "golang":
      return "go";
    case "cpp":
    case "c++":
    case "cxx":
    case "cc":
    case "c":
      return "cpp";
    case "cs":
    case "csharp":
    case "c#":
      return "csharp";
    case "java":
      return "java";
    case "kt":
    case "kotlin":
      return "kotlin";
    case "swift":
      return "swift";
    case "sql":
      return "sql";
    case "sh":
    case "bash":
    case "shell":
    case "zsh":
      return "bash";
    case "css":
    case "scss":
    case "sass":
      return "css";
    case "json":
      return "json";
    case "yaml":
    case "yml":
      return "yaml";
    default:
      return l || "text";
  }
}

/** Returns file extension for download based on language. */
export function getFileExtension(language: string): string {
  const norm = normalizeLanguage(language);
  switch (norm) {
    case "html":
      return ".html";
    case "typescript":
      return ".ts";
    case "javascript":
      return ".js";
    case "python":
      return ".py";
    case "rust":
      return ".rs";
    case "go":
      return ".go";
    case "cpp":
      return ".cpp";
    case "csharp":
      return ".cs";
    case "java":
      return ".java";
    case "kotlin":
      return ".kt";
    case "swift":
      return ".swift";
    case "sql":
      return ".sql";
    case "bash":
      return ".sh";
    case "css":
      return ".css";
    case "json":
      return ".json";
    case "yaml":
      return ".yaml";
    default:
      return ".txt";
  }
}

/** Returns human-friendly display name for language. */
export function getLanguageDisplayName(language: string): string {
  const norm = normalizeLanguage(language);
  switch (norm) {
    case "html":
      return "HTML5 / Web";
    case "typescript":
      return "TypeScript";
    case "javascript":
      return "JavaScript";
    case "python":
      return "Python 3";
    case "rust":
      return "Rust";
    case "go":
      return "Go";
    case "cpp":
      return "C++";
    case "csharp":
      return "C#";
    case "java":
      return "Java";
    case "kotlin":
      return "Kotlin";
    case "swift":
      return "Swift";
    case "sql":
      return "SQL";
    case "bash":
      return "Bash Shell";
    case "css":
      return "CSS3";
    case "json":
      return "JSON";
    default:
      return norm ? norm.toUpperCase() : "Code";
  }
}

/** Infer the kind of app represented by an artifact for the Canvas card. */
export function detectCanvasProjectType(code: string, language: string): string {
  const source = code.toLowerCase();
  const lang = normalizeLanguage(language);

  if (/\b(?:arduino|esp32|esp8266|stm32|platformio|micropython|raspberry\s*pi|gpio|microcontroller|embedded firmware|cortex-m|zephyr|nrf52)\b|#!\[no_std\]/.test(source)) {
    return "Embedded";
  }
  if (/\b(?:react[- ]native|expo(?:-router)?|flutter|jetpack compose|androidmanifest\.xml|uikit|swiftui|android app|ios app)\b/.test(source)) {
    return "Mobile";
  }
  if (/\b(?:electron|tauri|wpf|winui|pyqt|pyside|tkinter|appkit|\bnswindow\b|desktop app)\b/.test(source)) {
    return "Desktop";
  }
  if (
    lang === "html" ||
    /\b(?:next\.js|nextjs|react|vue|angular|svelte|astro|vite|django|flask|fastapi|web app|website)\b/.test(source) ||
    /<\s*(?:!doctype\s+html|html|body)\b/i.test(code)
  ) {
    return "Web";
  }
  if (/\b(?:rest api|graphql|web server|http server|backend|service endpoint)\b/.test(source)) {
    return "Backend";
  }
  return "Software";
}

/** Returns brand/syntax accent color for language badge. */
export function getLanguageColor(language: string): string {
  const norm = normalizeLanguage(language);
  switch (norm) {
    case "html":
      return "#00d4aa"; // teal
    case "typescript":
      return "#3178c6"; // ts blue
    case "javascript":
      return "#f7df1e"; // js yellow
    case "python":
      return "#3572A5"; // python blue
    case "rust":
      return "#dea584"; // rust copper
    case "go":
      return "#00ADD8"; // go cyan
    case "cpp":
      return "#f34b7d"; // cpp pink
    case "csharp":
      return "#178600"; // csharp green
    case "java":
      return "#b07219"; // java brown
    case "sql":
      return "#e38c00"; // sql amber
    case "bash":
      return "#89e051"; // bash green
    default:
      return "#64748b"; // slate
  }
}

/**
 * Check if a code string is a complete HTML document or complete interactive web page.
 */
export function isCompleteHtml(code: string): boolean {
  if (!code || typeof code !== "string" || code.length < 40) return false;
  const lower = code.toLowerCase().trim();
  if (lower.startsWith("<!doctype html") || lower.includes("<!doctype html")) return true;
  if (lower.includes("<html") && (lower.includes("<body") || lower.includes("</html") || lower.includes("<script") || lower.includes("<style"))) return true;
  return false;
}

/**
 * Split a multi-file project block (common in Django, Next.js, and full-stack projects)
 * into distinct ProjectFile entries.
 */
export function parseProjectFiles(code: string, defaultLanguage: string): ProjectFile[] {
  if (!code || typeof code !== "string") return [];

  // Match file dividers such as:
  // // File: app/page.tsx
  // # File: mysite/settings.py
  // /* File: package.json */
  // <!-- File: index.html -->
  // === app/page.tsx ===
  // --- path/to/file ---
  // // [File: path/to/file]
  // # [File: path/to/file]
  // ### 1. `manage.py`
  // ### app/page.tsx
  const fileHeaderRegex = /(?:^|\n)(?:\/{2,3}|#|\/\*|<!--|###)\s*(?:\[\s*)?(?:File|file|Path|path)?[:\s-]*`?([a-zA-Z0-9_\-./\\]+\.[a-zA-Z0-9_-]+)`?(?:\s*\])?(?:\s*\*\/|-->)?(?:\s*===|\s*---)?(?:\n|$)/g;

  const matches: Array<{ name: string; path: string; index: number; headerLength: number }> = [];
  let m: RegExpExecArray | null;

  while ((m = fileHeaderRegex.exec(code)) !== null) {
    const rawPath = m[1].trim();
    if (rawPath.includes(".") && !rawPath.startsWith("http") && !/^\d+\.\d+$/.test(rawPath)) {
      const fileName = rawPath.split(/[\/\\]/).pop() || rawPath;
      matches.push({
        name: fileName,
        path: rawPath,
        index: m.index,
        headerLength: m[0].length,
      });
    }
  }

  if (matches.length <= 1) {
    const ext = getFileExtension(defaultLanguage);
    const defaultName = defaultLanguage === "html" ? "index.html" : `main${ext}`;
    return [
      {
        name: matches[0]?.name || defaultName,
        path: matches[0]?.path || defaultName,
        language: defaultLanguage,
        content: code.trim(),
      },
    ];
  }

  const files: ProjectFile[] = [];
  for (let i = 0; i < matches.length; i++) {
    const current = matches[i];
    const startIndex = current.index + current.headerLength;
    const endIndex = i + 1 < matches.length ? matches[i + 1].index : code.length;
    const content = code.slice(startIndex, endIndex).trim();

    const ext = current.name.split(".").pop()?.toLowerCase() || "";
    let lang = defaultLanguage;
    if (["ts", "tsx"].includes(ext)) lang = "typescript";
    else if (["js", "jsx"].includes(ext)) lang = "javascript";
    else if (ext === "py") lang = "python";
    else if (ext === "rs") lang = "rust";
    else if (ext === "go") lang = "go";
    else if (["html", "htm"].includes(ext)) lang = "html";
    else if (ext === "css") lang = "css";
    else if (ext === "json") lang = "json";
    else if (["sh", "bash"].includes(ext)) lang = "bash";
    else if (ext === "sql") lang = "sql";

    files.push({
      name: current.name,
      path: current.path,
      language: lang,
      content,
    });
  }

  return files;
}

export type CanvasDiffResult =
  | { ok: true; code: string; files: ProjectFile[]; changedFiles: string[] }
  | { ok: false; error: string };

interface UnifiedDiffHunk {
  oldStart: number;
  oldCount: number;
  newCount: number;
  oldLines: string[];
  newLines: string[];
}

interface UnifiedDiffFile {
  oldPath: string | null;
  newPath: string | null;
  hunks: UnifiedDiffHunk[];
}

type CanvasTextEdit =
  | { kind: "replace"; path: string; search: string; replacement: string }
  | { kind: "create"; path: string; content: string }
  | { kind: "delete"; path: string };

function safeCanvasPath(value: string): string {
  const path = value.trim().replace(/\\/g, "/").replace(/^\.\//, "").replace(/^[ab]\//, "");
  if (!path || path.startsWith("/") || path.split("/").includes("..")) {
    throw new Error(`Unsafe or empty Canvas file path: ${value || "(empty)"}`);
  }
  return path;
}

function parseCanvasTextEdits(block: string): CanvasTextEdit[] {
  const lines = block.replace(/\r\n?/g, "\n").split("\n");
  const edits: CanvasTextEdit[] = [];
  let path: string | null = null;
  let index = 0;

  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index++;
      continue;
    }
    if (line.startsWith("FILE: ")) {
      path = safeCanvasPath(line.slice(6));
      index++;
      continue;
    }
    if (!path) throw new Error("Each Canvas edit must start with a FILE: path.");

    if (line === "<<<<<<< SEARCH") {
      index++;
      const separator = lines.indexOf("=======", index);
      const end = separator < 0 ? -1 : lines.indexOf(">>>>>>> REPLACE", separator + 1);
      if (separator < 0 || end < 0) throw new Error(`Incomplete SEARCH/REPLACE block for ${path}.`);
      const search = lines.slice(index, separator).join("\n");
      if (!search) throw new Error(`Canvas search text for ${path} cannot be empty.`);
      edits.push({ kind: "replace", path, search, replacement: lines.slice(separator + 1, end).join("\n") });
      index = end + 1;
      continue;
    }
    if (line === "<<<<<<< CREATE") {
      index++;
      const end = lines.indexOf(">>>>>>> CREATE", index);
      if (end < 0) throw new Error(`Incomplete CREATE block for ${path}.`);
      edits.push({ kind: "create", path, content: lines.slice(index, end).join("\n") });
      index = end + 1;
      continue;
    }
    if (line === "<<<<<<< DELETE") {
      if (lines[index + 1] !== ">>>>>>> DELETE") throw new Error(`DELETE block for ${path} must be empty.`);
      edits.push({ kind: "delete", path });
      index += 2;
      continue;
    }
    throw new Error(`Unexpected Canvas edit instruction for ${path}: ${line}`);
  }

  if (edits.length === 0) throw new Error("Canvas edit block contains no operations.");
  return edits;
}

function applyCanvasTextEdits(block: string, baseFiles: ProjectFile[], defaultLanguage: string): CanvasDiffResult {
  const files = baseFiles.map((file) => ({ ...file }));
  const changedFiles: string[] = [];
  for (const edit of parseCanvasTextEdits(block)) {
    const path = safeCanvasPath(edit.path);
    const fileIndex = files.findIndex((file) => file.path.replace(/\\/g, "/") === path);
    if (edit.kind === "create") {
      if (fileIndex >= 0) throw new Error(`Canvas file already exists: ${path}`);
      const name = path.split("/").pop() || path;
      files.push({ name, path, language: languageForPath(path, defaultLanguage), content: edit.content });
      changedFiles.push(path);
      continue;
    }
    if (fileIndex < 0) throw new Error(`Canvas edit target not found: ${path}`);
    if (edit.kind === "delete") {
      files.splice(fileIndex, 1);
      changedFiles.push(path);
      continue;
    }

    const content = files[fileIndex].content;
    const at = content.indexOf(edit.search);
    if (at < 0) throw new Error(`Canvas search text did not match ${path}.`);
    if (content.indexOf(edit.search, at + edit.search.length) >= 0) {
      throw new Error(`Canvas search text is ambiguous in ${path}; include more surrounding context.`);
    }
    files[fileIndex] = {
      ...files[fileIndex],
      content: content.slice(0, at) + edit.replacement + content.slice(at + edit.search.length),
    };
    changedFiles.push(path);
  }

  if (files.length === 0) throw new Error("Canvas edit removed every project file.");
  const code = files.length === 1
    ? files[0].content
    : files.map((file) => `// File: ${file.path}\n${file.content}`).join("\n\n");
  return { ok: true, code, files, changedFiles: [...new Set(changedFiles)] };
}

function diffPath(value: string): string | null {
  const path = value.replace(/\t.*$/, "").trim().replace(/^"|"$/g, "");
  if (path === "/dev/null") return null;
  const normalized = path.replace(/\\/g, "/").replace(/^[ab]\//, "");
  if (!normalized || normalized.startsWith("/") || normalized.split("/").includes("..")) {
    throw new Error(`Unsafe or empty patch path: ${path || "(empty)"}`);
  }
  return normalized;
}

function languageForPath(path: string, fallback: string): string {
  const ext = path.split(".").pop()?.toLowerCase();
  switch (ext) {
    case "html": case "htm": return "html";
    case "tsx": case "ts": return "typescript";
    case "jsx": case "js": case "mjs": return "javascript";
    case "py": return "python";
    case "rs": return "rust";
    case "go": return "go";
    case "css": case "scss": return "css";
    case "json": return "json";
    case "yaml": case "yml": return "yaml";
    default: return normalizeLanguage(fallback);
  }
}

function parseUnifiedDiff(patch: string): UnifiedDiffFile[] {
  const lines = patch.replace(/\r\n?/g, "\n").split("\n");
  const files: UnifiedDiffFile[] = [];
  let index = 0;

  while (index < lines.length) {
    while (index < lines.length && !lines[index].startsWith("--- ")) index++;
    if (index >= lines.length) break;

    const oldHeader = lines[index++].slice(4);
    const newHeader = lines[index];
    if (!newHeader?.startsWith("+++ ")) throw new Error("Patch is missing a +++ file header.");
    index++;

    const file: UnifiedDiffFile = {
      oldPath: diffPath(oldHeader),
      newPath: diffPath(newHeader.slice(4)),
      hunks: [],
    };

    while (index < lines.length && lines[index].startsWith("@@ ")) {
      const header = lines[index++];
      const match = header.match(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/);
      if (!match) throw new Error(`Invalid patch hunk header: ${header}`);
      const oldStart = Number(match[1]);
      const oldCount = match[2] === undefined ? 1 : Number(match[2]);
      const newCount = match[4] === undefined ? 1 : Number(match[4]);
      const oldLines: string[] = [];
      const newLines: string[] = [];
      let oldSeen = 0;
      let newSeen = 0;

      while (oldSeen < oldCount || newSeen < newCount) {
        const line = lines[index++];
        if (line === undefined) throw new Error("Patch ended in the middle of a hunk.");
        if (line.startsWith("\\ No newline at end of file")) continue;
        const marker = line[0];
        const content = line.slice(1);
        if (marker === " ") {
          oldLines.push(content);
          newLines.push(content);
          oldSeen++;
          newSeen++;
        } else if (marker === "-") {
          oldLines.push(content);
          oldSeen++;
        } else if (marker === "+") {
          newLines.push(content);
          newSeen++;
        } else {
          throw new Error("Patch hunk contains a line without a context, addition, or removal marker.");
        }
        if (oldSeen > oldCount || newSeen > newCount) throw new Error("Patch hunk line counts do not match its header.");
      }

      file.hunks.push({ oldStart, oldCount, newCount, oldLines, newLines });
    }

    if (file.hunks.length === 0) throw new Error("Patch file has no hunks.");
    if (file.oldPath === null && file.newPath === null) throw new Error("Patch cannot remove /dev/null.");
    files.push(file);
  }

  if (files.length === 0) throw new Error("No unified diff file sections were found.");
  return files;
}

/** Apply the single fenced unified diff returned by a Canvas follow-up. */
export function applyCanvasDiff(
  response: string,
  baseFiles: ProjectFile[],
  defaultLanguage: string,
): CanvasDiffResult | null {
  const editBlocks = [...response.matchAll(/```canvas-edit\s*\n([\s\S]*?)```/gi)];
  if (editBlocks.length > 0) {
    if (editBlocks.length !== 1) return { ok: false, error: "Canvas updates must contain exactly one canvas-edit block." };
    try {
      return applyCanvasTextEdits(editBlocks[0][1], baseFiles, defaultLanguage);
    } catch (error) {
      return { ok: false, error: error instanceof Error ? error.message : String(error) };
    }
  }
  const matches = [...response.matchAll(/```diff\s*\n([\s\S]*?)```/gi)];
  if (matches.length === 0) return null;
  if (matches.length !== 1) return { ok: false, error: "Canvas updates must contain exactly one diff block." };

  try {
    const updatedFiles = baseFiles.map((file) => ({ ...file }));
    const changedFiles: string[] = [];
    for (const diffFile of parseUnifiedDiff(matches[0][1])) {
      const lookupPath = diffFile.oldPath ?? diffFile.newPath;
      if (!lookupPath) throw new Error("Patch is missing a target file path.");
      let fileIndex = updatedFiles.findIndex((file) => file.path.replace(/\\/g, "/") === lookupPath);
      if (fileIndex < 0) {
        const suffixMatches = updatedFiles
          .map((file, index) => ({ file, index }))
          .filter(({ file }) => file.path.replace(/\\/g, "/").endsWith(`/${lookupPath}`));
        if (suffixMatches.length === 1) fileIndex = suffixMatches[0].index;
      }

      const isNewFile = diffFile.oldPath === null;
      if (fileIndex < 0 && !isNewFile) throw new Error(`Canvas patch target not found: ${lookupPath}`);
      if (fileIndex < 0) {
        const path = diffFile.newPath ?? lookupPath;
        const name = path.split("/").pop() || path;
        updatedFiles.push({ name, path, language: languageForPath(path, defaultLanguage), content: "" });
        fileIndex = updatedFiles.length - 1;
      }

      const current = updatedFiles[fileIndex];
      const lines = isNewFile ? [] : current.content.split("\n");
      let offset = 0;
      for (const hunk of diffFile.hunks) {
        if (hunk.oldLines.length !== hunk.oldCount || hunk.newLines.length !== hunk.newCount) {
          throw new Error("Patch hunk line counts are inconsistent.");
        }
        const start = hunk.oldCount === 0 ? hunk.oldStart : hunk.oldStart - 1;
        const at = Math.max(0, start + offset);
        const actual = lines.slice(at, at + hunk.oldLines.length);
        if (actual.length !== hunk.oldLines.length || actual.some((line, i) => line !== hunk.oldLines[i])) {
          throw new Error(`Patch context did not match ${current.path} near line ${hunk.oldStart}.`);
        }
        lines.splice(at, hunk.oldLines.length, ...hunk.newLines);
        offset += hunk.newLines.length - hunk.oldLines.length;
      }

      if (diffFile.newPath === null) {
        updatedFiles.splice(fileIndex, 1);
      } else {
        const nextPath = diffFile.newPath;
        updatedFiles[fileIndex] = {
          ...current,
          name: nextPath.split("/").pop() || current.name,
          path: nextPath,
          language: languageForPath(nextPath, current.language),
          content: lines.join("\n"),
        };
      }
      changedFiles.push(diffFile.newPath ?? diffFile.oldPath ?? lookupPath);
    }

    if (updatedFiles.length === 0) throw new Error("Canvas patch removed every project file.");
    const code = updatedFiles.length === 1
      ? updatedFiles[0].content
      : updatedFiles.map((file) => `// File: ${file.path}\n${file.content}`).join("\n\n");
    return { ok: true, code, files: updatedFiles, changedFiles };
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : String(error) };
  }
}

export function stripCanvasDiff(response: string): string {
  return response.replace(/```(?:canvas-edit|diff)\s*\n[\s\S]*?```/gi, "").trim();
}

/**
 * Detect if a code block is a full working coding project (Django, Next.js, full-stack, etc.)
 * vs casual code snippets (e.g. 2-3 JavaScript classes explaining a concept).
 */
export function detectProjectType(
  code: string,
  language: string,
  fencedTag?: string
): { isProject: boolean; projectType: CodexArtifact["projectType"] } {
  const normLang = normalizeLanguage(language);
  const lowerTag = (fencedTag || "").toLowerCase();

  if (normLang === "html" || lowerTag === "html" || lowerTag === "canvas") {
    return { isProject: false, projectType: "html" };
  }

  // Django project detection
  if (
    lowerTag === "django" ||
    /from\s+django|import\s+django|django\.conf|DJANGO_SETTINGS_MODULE|models\.Model|manage\.py|urlpatterns\s*=\s*\[/i.test(code)
  ) {
    return { isProject: true, projectType: "django" };
  }

  // Next.js / React project detection
  if (
    lowerTag === "nextjs" ||
    lowerTag === "next" ||
    /from\s+["']next\/|next\.config|app\/page\.tsx|package\.json.*"next"/i.test(code) ||
    ((normLang === "typescript" || normLang === "javascript") &&
      /['"]use client['"]|['"]use server['"]|from\s+["']react["']/i.test(code) &&
      /export\s+default\s+function/i.test(code))
  ) {
    return { isProject: true, projectType: "nextjs" };
  }

  // Multi-file projects (2 or more demarcated files)
  const files = parseProjectFiles(code, normLang);
  if (files.length >= 2 || lowerTag === "project" || lowerTag === "fullstack" || lowerTag === "codex") {
    return { isProject: true, projectType: "fullstack" };
  }

  // Explicit title / service module header (e.g. # Title: ... Service / Engine / App)
  if (
    /^(?:\/\/\s*|#\s*|\/\*\s*)(?:title|project|app)?[:\s-]*.*(?:project|application|system|service|server|fullstack|engine)/im.test(code)
  ) {
    return {
      isProject: true,
      projectType: normLang === "python" ? "python" : normLang === "rust" ? "rust" : "generic",
    };
  }

  // Substantive Rust service/data structure module
  if (normLang === "rust" && /pub\s+struct\s+\w+\s*\{[\s\S]*impl\s+/i.test(code)) {
    return { isProject: true, projectType: "rust" };
  }

  return { isProject: false, projectType: undefined };
}

/**
 * Check if a code snippet represents a full project (used by Markdown.tsx).
 */
export function isProjectCode(code: string, language: string): boolean {
  if (!code || code.length < 50) return false;
  const normLang = normalizeLanguage(language);
  if (normLang === "html") return false;
  return detectProjectType(code, normLang, language).isProject;
}

/**
 * Extract Codex artifact (complete HTML file or full working coding projects).
 * Returns null for casual explanatory code snippets (e.g. 2-3 JavaScript classes explaining syntax).
 * Evaluates all code blocks across the message and selects the largest complete document/project.
 */
export function extractCodexArtifact(text: string): CodexArtifact | null {
  if (!text || typeof text !== "string") return null;

  // 1. Priority A: Check for fenced HTML blocks: ```html ... ```
  // Scan all blocks to find the largest, most complete document (handles 1000+ line documents)
  const fencedHtmlGlobalRegex = /```(?:html|htm|canvas|codex)\s*([\s\S]*?)(?:```|$)/gi;
  let htmlMatch: RegExpExecArray | null;
  let bestHtmlCandidate: { code: string; isComplete: boolean; isDoc: boolean } | null = null;

  while ((htmlMatch = fencedHtmlGlobalRegex.exec(text)) !== null) {
    const rawHtml = htmlMatch[1].trim();
    if (rawHtml.length < 40) continue;
    const isDoc = isCompleteHtml(rawHtml);
    const isComplete = text.slice(htmlMatch.index + 3).includes("```");

    if (
      !bestHtmlCandidate ||
      (isDoc && !bestHtmlCandidate.isDoc) ||
      (isDoc === bestHtmlCandidate.isDoc && rawHtml.length > bestHtmlCandidate.code.length)
    ) {
      bestHtmlCandidate = { code: rawHtml, isComplete, isDoc };
    }
  }

  if (bestHtmlCandidate) {
    const title = extractTitle(bestHtmlCandidate.code);
    return {
      code: bestHtmlCandidate.code,
      title,
      language: "html",
      isComplete: bestHtmlCandidate.isComplete,
      canPreview: true,
      isProject: false,
      projectType: "html",
      files: [{ name: "index.html", path: "index.html", language: "html", content: bestHtmlCandidate.code }],
    };
  }

  // 2. Priority B: Check for raw <!DOCTYPE html> ... </html> or <html> ... </html>
  const rawDocRegex = /(<!DOCTYPE\s+html[\s\S]*?(?:<\/html>|$)|<html[\s\S]*?(?:<\/html>|$))/i;
  const rawMatch = text.match(rawDocRegex);
  if (rawMatch && rawMatch[1] && rawMatch[1].trim().length >= 50) {
    const rawHtml = rawMatch[1].trim();
    const isComplete = /<\/html>/i.test(rawHtml);
    const title = extractTitle(rawHtml);
    return {
      code: rawHtml,
      title,
      language: "html",
      isComplete,
      canPreview: true,
      isProject: false,
      projectType: "html",
      files: [{ name: "index.html", path: "index.html", language: "html", content: rawHtml }],
    };
  }

  // 3. Priority C: Check for Full Working Coding Projects (Django, Next.js, multi-file projects, or explicit project tags)
  // Scan all blocks to select the most comprehensive project block
  const generalFencedRegex = /```([a-zA-Z0-9_+#-]+)\s*([\s\S]*?)(?:```|$)/g;
  let match: RegExpExecArray | null;
  let bestProjectCandidate: {
    code: string;
    lang: string;
    title: string;
    files: ProjectFile[];
    projectType: CodexArtifact["projectType"];
    isComplete: boolean;
  } | null = null;

  while ((match = generalFencedRegex.exec(text)) !== null) {
    const rawLang = match[1].toLowerCase();
    const normLang = normalizeLanguage(rawLang);

    // Skip non-code fences like chart, mermaid, json-data, text
    if (["chart", "chart:bar", "chart:line", "chart:area", "chart:donut", "chart:pie", "mermaid", "dataviz", "diff"].includes(rawLang)) {
      continue;
    }

    const rawCode = (match[2] || "").trim();
    if (rawCode.length < 50) continue;

    // Check project qualifications
    const projectInfo = detectProjectType(rawCode, normLang, rawLang);
    if (projectInfo.isProject) {
      const isComplete = text.slice(match.index + 3).includes("```");
      const title = extractCodeTitle(rawCode, normLang);
      const files = parseProjectFiles(rawCode, normLang);

      if (
        !bestProjectCandidate ||
        files.length > bestProjectCandidate.files.length ||
        (files.length === bestProjectCandidate.files.length && rawCode.length > bestProjectCandidate.code.length)
      ) {
        bestProjectCandidate = {
          code: rawCode,
          lang: normLang,
          title,
          files,
          projectType: projectInfo.projectType,
          isComplete,
        };
      }
    }
  }

  if (bestProjectCandidate) {
    return {
      code: bestProjectCandidate.code,
      title: bestProjectCandidate.title,
      language: bestProjectCandidate.lang,
      isComplete: bestProjectCandidate.isComplete,
      canPreview: false,
      isProject: true,
      projectType: bestProjectCandidate.projectType,
      files: bestProjectCandidate.files,
    };
  }

  return null;
}

/** Backward compatibility alias for HTML extraction. */
export function extractHtmlArtifact(text: string): CodexArtifact | null {
  return extractCodexArtifact(text);
}

/** Extract title from HTML content (<title>, <h1>, or fallback). */
export function extractTitle(html: string): string {
  // Try <title>...</title>
  const titleMatch = html.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
  if (titleMatch && titleMatch[1]) {
    const clean = titleMatch[1].replace(/<[^>]+>/g, "").trim();
    if (clean) return clean;
  }

  // Try <h1>...</h1>
  const h1Match = html.match(/<h1[^>]*>([\s\S]*?)<\/h1>/i);
  if (h1Match && h1Match[1]) {
    const clean = h1Match[1].replace(/<[^>]+>/g, "").trim();
    if (clean && clean.length <= 60) return clean;
  }

  // Try main header or badge
  const badgeMatch = html.match(/class=["'][^"']*(?:badge|header-title|logo-text)[^"']*["'][^>]*>([\s\S]*?)<\//i);
  if (badgeMatch && badgeMatch[1]) {
    const clean = badgeMatch[1].replace(/<[^>]+>/g, "").trim();
    if (clean && clean.length <= 40) return clean;
  }

  return "Interactive Web Canvas";
}

/** Extract descriptive title from non-HTML code (comments, class/function definition). */
export function extractCodeTitle(code: string, language: string): string {
  // 1. Try leading comment title (e.g. // Title: ... or # Title: ...)
  const commentMatch = code.match(/^(?:\/\/\s*|#\s*|\/\*\s*)(?:title|module|task|file|description)?[:\s-]*([A-Za-z0-9_\-\s.]+)(?:\*\/)?$/im);
  if (commentMatch && commentMatch[1]) {
    const clean = commentMatch[1].trim();
    if (clean.length >= 3 && clean.length <= 50) return clean;
  }

  // 2. Try class name (e.g. class UserService, struct OrderManager)
  const classMatch = code.match(/\b(?:class|struct|interface|enum|type)\s+([A-Za-z0-9_]+)/);
  if (classMatch && classMatch[1]) {
    return `${classMatch[1]} (${getLanguageDisplayName(language)})`;
  }

  // 3. Try function name (e.g. fn process_stream, def run_crawler)
  const funcMatch = code.match(/\b(?:def|fn|function|func|public\s+void|const)\s+([A-Za-z0-9_]+)\s*(?:=|\(|<)/);
  if (funcMatch && funcMatch[1] && funcMatch[1] !== "main") {
    return `${funcMatch[1]}() (${getLanguageDisplayName(language)})`;
  }

  return `${getLanguageDisplayName(language)} Module`;
}

/**
 * Repairs incomplete or streaming HTML so that it renders cleanly in the iframe
 * without throwing fatal JavaScript SyntaxErrors or crashing styling.
 */
export function repairHtmlForPreview(rawHtml: string): string {
  let html = rawHtml.trim();
  if (!html) return "";

  // 1. Check if unclosed <script>
  const scriptOpenCount = (html.match(/<script\b[^>]*>/gi) || []).length;
  const scriptCloseCount = (html.match(/<\/script>/gi) || []).length;
  if (scriptOpenCount > scriptCloseCount) {
    // During live streaming, a half-written script tag causes syntax parsing failure
    html += "\n// [Nexus: script block closed safely during live generation]\n</script>";
  }

  // 2. Check if unclosed <style>
  const styleOpenCount = (html.match(/<style\b[^>]*>/gi) || []).length;
  const styleCloseCount = (html.match(/<\/style>/gi) || []).length;
  if (styleOpenCount > styleCloseCount) {
    html += "\n/* [Nexus: style block closed safely] */\n</style>";
  }

  // 3. Check if body / html tags are opened without closing
  if (/<body\b[^>]*>/i.test(html) && !/<\/body>/i.test(html)) {
    html += "\n</body>";
  }
  if (/<html\b[^>]*>/i.test(html) && !/<\/html>/i.test(html)) {
    html += "\n</html>";
  }

  return html;
}

/**
 * Format HTML code to be previewed in a sandboxed iframe.
 * Injects error catcher, auto-repairs unclosed tags, and injects runtime guards safely.
 */
export function buildSandboxHtml(rawHtml: string): string {
  // First auto-repair any unclosed/streaming HTML tags
  let doc = repairHtmlForPreview(rawHtml);

  // If missing DOCTYPE, wrap in complete HTML skeleton
  if (!/<!DOCTYPE/i.test(doc) && !/<html/i.test(doc)) {
    doc = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Interactive Preview</title>
  <style>
    body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; padding: 20px; line-height: 1.6; }
  </style>
</head>
<body>
  ${doc}
</body>
</html>`;
  }

  // Inject a strict Content Security Policy + runtime console/error monitor.
  const allowedHosts = Array.from(
    new Set(POPULAR_CDN_LIBRARIES.map((l) => l.host).filter(Boolean)),
  ).join(" ");
  const cspMeta = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' ${allowedHosts}; style-src 'unsafe-inline' https://cdnjs.cloudflare.com; img-src data: blob:; font-src data: https://cdnjs.cloudflare.com; connect-src 'none';">`;
  const monitorScript = `${cspMeta}
<script>
(function() {
  // Capture console streams
  ['log', 'info', 'warn', 'error'].forEach(function(level) {
    var orig = console[level];
    console[level] = function() {
      try {
        var args = Array.prototype.slice.call(arguments).map(function(item) {
          if (item === null) return 'null';
          if (item === undefined) return 'undefined';
          if (typeof item === 'object') {
            try { return JSON.stringify(item); } catch(_) { return String(item); }
          }
          return String(item);
        });
        window.parent.postMessage({
          type: 'nexus-codex-console',
          level: level,
          args: args,
          timestamp: Date.now()
        }, '*');
      } catch (_) {}
      if (orig) orig.apply(console, arguments);
    };
  });

  // Intercept navigation links
  document.addEventListener('click', function(e) {
    var target = e.target;
    while (target && target.tagName !== 'A') {
      target = target.parentElement;
    }
    if (target && target.href && !target.href.startsWith('javascript:') && !target.href.includes('#')) {
      e.preventDefault();
      try {
        window.parent.postMessage({
          type: 'nexus-codex-navigation',
          href: target.href
        }, '*');
      } catch (_) {}
    }
  }, true);

  window.addEventListener('error', function(e) {
    try {
      window.parent.postMessage({
        type: 'nexus-codex-error',
        message: e.message || 'JavaScript runtime error',
        filename: e.filename || '',
        lineno: e.lineno || 0,
        colno: e.colno || 0
      }, '*');
    } catch (_) {}
  });
  window.addEventListener('unhandledrejection', function(e) {
    try {
      window.parent.postMessage({
        type: 'nexus-codex-error',
        message: e.reason ? (e.reason.message || String(e.reason)) : 'Unhandled Promise Rejection',
        lineno: 0
      }, '*');
    } catch (_) {}
  });
})();
</script>
`;

  if (/<\/head>/i.test(doc)) {
    return doc.replace(/<\/head>/i, `${monitorScript}\n</head>`);
  }
  if (/<body/i.test(doc)) {
    return doc.replace(/<body[^>]*>/i, (m) => `${m}\n${monitorScript}`);
  }
  return monitorScript + "\n" + doc;
}

export interface CdnLibrary {
  name: string;
  category: string;
  host?: string;
  tag: string;
  description: string;
}

export const POPULAR_CDN_LIBRARIES: CdnLibrary[] = [
  {
    name: "Tailwind CSS",
    category: "CSS",
    host: "https://cdn.tailwindcss.com",
    tag: '<script src="https://cdn.tailwindcss.com/3.4.17" crossorigin="anonymous"></script>',
    description: "Utility-first CSS framework (v3.4.17)",
  },
  {
    name: "Font Awesome 6",
    category: "Icons",
    host: "https://cdnjs.cloudflare.com",
    tag: '<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/font-awesome/6.7.2/css/all.min.css" crossorigin="anonymous" referrerpolicy="no-referrer">',
    description: "Vector icons and social logos (v6.7.2)",
  },
  {
    name: "Chart.js",
    category: "Charts",
    host: "https://cdn.jsdelivr.net",
    tag: '<script src="https://cdn.jsdelivr.net/npm/chart.js@4.4.9/dist/chart.umd.min.js" crossorigin="anonymous"></script>',
    description: "Responsive HTML5 charts (v4.4.9)",
  },
  {
    name: "D3.js",
    category: "Data Viz",
    host: "https://cdn.jsdelivr.net",
    tag: '<script src="https://cdn.jsdelivr.net/npm/d3@7.9.0/dist/d3.min.js" crossorigin="anonymous"></script>',
    description: "Data-driven document visualizer (v7.9.0)",
  },
  {
    name: "Canvas Confetti",
    category: "Effects",
    host: "https://cdn.jsdelivr.net",
    tag: '<script src="https://cdn.jsdelivr.net/npm/canvas-confetti@1.9.3/dist/confetti.browser.min.js" crossorigin="anonymous"></script>',
    description: "Celebration confetti animation (v1.9.3)",
  },
  {
    name: "Lucide Icons",
    category: "Icons",
    host: "https://unpkg.com",
    tag: '<script src="https://unpkg.com/lucide@0.475.0/dist/umd/lucide.min.js" crossorigin="anonymous"></script>',
    description: "Clean open-source icon set (v0.475.0)",
  },
];

/** Sync pinned CDN libraries from GET /api/render/config at startup. */
export function syncCdnLibraries(libs: CdnLibrary[]): void {
  if (!Array.isArray(libs) || libs.length === 0) return;
  POPULAR_CDN_LIBRARIES.splice(0, POPULAR_CDN_LIBRARIES.length, ...libs);
}

/** Injects a CDN script or link tag into an HTML document. */
export function injectLibraryIntoHtml(html: string, tag: string): string {
  if (html.includes(tag)) return html;
  if (/<\/head>/i.test(html)) {
    return html.replace(/<\/head>/i, `  ${tag}\n</head>`);
  }
  if (/<body/i.test(html)) {
    return html.replace(/<body[^>]*>/i, (m) => `${m}\n  ${tag}`);
  }
  return `${tag}\n${html}`;
}

/** Opens rendered HTML safely in a new browser tab. */
export function openHtmlInNewTab(html: string): void {
  if (typeof window === "undefined") return;
  const sandboxed = buildSandboxHtml(html);
  const blob = new Blob([sandboxed], { type: "text/html;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  window.open(url, "_blank");
}

