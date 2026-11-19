"use client";

// OpenAI Codex / Canvas Modal Workspace with Threaded Follow-up Iteration.
// Supports complete HTML live preview, multi-file projects (Django, Next.js, etc.),
// zero-drift syntax-highlighted code editor for 1000+ lines with active search highlighting,
// in-place code editing with instant live-preview reactivity, version history, and thread pane.

import { useEffect, useMemo, useRef, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import {
  buildSandboxHtml,
  getFileExtension,
  getLanguageDisplayName,
  getLanguageColor,
  normalizeLanguage,
  type ProjectFile,
  POPULAR_CDN_LIBRARIES,
  injectLibraryIntoHtml,
  type CdnLibrary,
} from "@/lib/codex";
import Spinner from "@/components/Spinner";

export function CodexModal() {
  const codexOpen = useNexus((s) => s.codexOpen);
  const codexCode = useNexus((s) => s.codexCode);
  const codexTitle = useNexus((s) => s.codexTitle);
  const codexLanguage = useNexus((s) => s.codexLanguage || "html");
  const codexCanPreview = useNexus((s) => s.codexCanPreview);
  const codexView = useNexus((s) => s.codexView);
  const codexViewport = useNexus((s) => s.codexViewport);
  const codexVersions = useNexus((s) => s.codexVersions);
  const codexVersionIndex = useNexus((s) => s.codexVersionIndex);
  const codexFullscreen = useNexus((s) => s.codexFullscreen);
  const codexFiles = useNexus((s) => s.codexFiles);
  const codexActiveFileIndex = useNexus((s) => s.codexActiveFileIndex);
  const codexThread = useNexus((s) => s.codexThread);
  const sessionBusy = useNexus((s) => s.session?.busy);

  const setCodexOpen = useNexus((s) => s.setCodexOpen);
  const setCodexView = useNexus((s) => s.setCodexView);
  const setCodexViewport = useNexus((s) => s.setCodexViewport);
  const setCodexVersionIndex = useNexus((s) => s.setCodexVersionIndex);
  const setCodexFullscreen = useNexus((s) => s.setCodexFullscreen);
  const setCodexActiveFileIndex = useNexus((s) => s.setCodexActiveFileIndex);
  const sendCodexThreadPrompt = useNexus((s) => s.sendCodexThreadPrompt);
  const clearCodexThread = useNexus((s) => s.clearCodexThread);
  const saveCodexRevision = useNexus((s) => s.saveCodexRevision);

  const [refreshKey, setRefreshKey] = useState(0);
  const [copied, setCopied] = useState(false);
  const [versionsMenuOpen, setVersionsMenuOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [wrapCode, setWrapCode] = useState(false);
  const [runtimeErrors, setRuntimeErrors] = useState<Array<{ message: string; lineno?: number }>>([]);
  const [threadInput, setThreadInput] = useState("");
  const [mobileModalTab, setMobileModalTab] = useState<"workspace" | "thread">("workspace");
  const [isEditing, setIsEditing] = useState(false);
  const [editableCode, setEditableCode] = useState("");
  const [jumpLine, setJumpLine] = useState("");

  // Live Canvas HTML Preview Enhancements
  const [consoleLogs, setConsoleLogs] = useState<Array<{ id: string; level: "log" | "info" | "warn" | "error"; args: string[]; timestamp: number }>>([]);
  const [consoleOpen, setConsoleOpen] = useState(false);
  const [consoleFilter, setConsoleFilter] = useState<"all" | "log" | "warn" | "error">("all");
  const [zoomPercent, setZoomPercent] = useState(100);
  const [showRuler, setShowRuler] = useState(false);
  const [cdnMenuOpen, setCdnMenuOpen] = useState(false);
  const [interceptedUrl, setInterceptedUrl] = useState<string | null>(null);

  const versionsDropdownRef = useRef<HTMLDivElement>(null);
  const cdnDropdownRef = useRef<HTMLDivElement>(null);
  const threadScrollRef = useRef<HTMLDivElement>(null);
  const codeScrollRef = useRef<HTMLDivElement>(null);
  const iframeRef = useRef<HTMLIFrameElement>(null);

  // Active code, title, and language based on version selector
  const activeVersion = codexVersions[codexVersionIndex];
  const activeCodeRaw = activeVersion?.code ?? codexCode;
  const activeTitle = activeVersion?.title ?? codexTitle ?? "Interactive Workspace";
  const activeLanguage = normalizeLanguage(activeVersion?.language ?? codexLanguage ?? "html");
  const isHtml = activeLanguage === "html";
  const canPreview = activeVersion?.canPreview !== undefined ? activeVersion.canPreview : (codexCanPreview && isHtml);

  // Active files in project
  const files: ProjectFile[] = useMemo(() => {
    if (activeVersion?.files && activeVersion.files.length > 0) {
      return activeVersion.files;
    }
    if (codexFiles && codexFiles.length > 0) {
      return codexFiles;
    }
    return [
      {
        name: isHtml ? "index.html" : `main${getFileExtension(activeLanguage)}`,
        path: isHtml ? "index.html" : `main${getFileExtension(activeLanguage)}`,
        language: activeLanguage,
        content: activeCodeRaw,
      },
    ];
  }, [activeVersion, codexFiles, isHtml, activeLanguage, activeCodeRaw]);

  // Current active file code
  const currentFile = files[codexActiveFileIndex] || files[0] || {
    name: "main",
    path: "main",
    language: activeLanguage,
    content: activeCodeRaw,
  };
  const activeCode = currentFile.content || activeCodeRaw;
  const currentFileLanguage = normalizeLanguage(currentFile.language || activeLanguage);


  // Search match count calculation
  const matchCount = useMemo(() => {
    if (!searchQuery.trim() || !activeCode) return 0;
    const lower = activeCode.toLowerCase();
    const query = searchQuery.toLowerCase();
    let count = 0;
    let pos = 0;
    while ((pos = lower.indexOf(query, pos)) !== -1) {
      count++;
      pos += query.length;
    }
    return count;
  }, [activeCode, searchQuery]);

  // Listen for iframe postMessage runtime errors and console streams
  useEffect(() => {
    const handleMessage = (e: MessageEvent) => {
      // Security: verify that the message originates exclusively from the sandboxed preview iframe
      if (!iframeRef.current || e.source !== iframeRef.current.contentWindow) return;
      if (!e.data || typeof e.data !== "object") return;
      if (e.data.type === "nexus-codex-error") {
        setRuntimeErrors((prev) => [
          ...prev.slice(-4),
          { message: e.data.message || "Script error", lineno: e.data.lineno },
        ]);
      } else if (e.data.type === "nexus-codex-console") {
        setConsoleLogs((prev) => [
          ...prev.slice(-99),
          {
            id: Math.random().toString(36).substring(2, 9),
            level: e.data.level || "log",
            args: Array.isArray(e.data.args) ? e.data.args : [String(e.data.args)],
            timestamp: e.data.timestamp || Date.now(),
          },
        ]);
      } else if (e.data.type === "nexus-codex-navigation") {
        setInterceptedUrl(e.data.href || "");
      }
    };
    window.addEventListener("message", handleMessage);
    return () => window.removeEventListener("message", handleMessage);
  }, []);

  // Close dropdowns on outside click
  useEffect(() => {
    if (!versionsMenuOpen && !cdnMenuOpen) return;
    const onClick = (e: MouseEvent) => {
      if (versionsDropdownRef.current && !versionsDropdownRef.current.contains(e.target as Node)) {
        setVersionsMenuOpen(false);
      }
      if (cdnDropdownRef.current && !cdnDropdownRef.current.contains(e.target as Node)) {
        setCdnMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", onClick);
    return () => window.removeEventListener("mousedown", onClick);
  }, [versionsMenuOpen, cdnMenuOpen]);

  // Keyboard shortcut (Escape exits fullscreen or closes modal)
  useEffect(() => {
    if (!codexOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (cdnMenuOpen) {
          setCdnMenuOpen(false);
          return;
        }
        if (versionsMenuOpen) {
          setVersionsMenuOpen(false);
          return;
        }
        if (codexFullscreen) {
          setCodexFullscreen(false);
        } else {
          setCodexOpen(false);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [codexOpen, codexFullscreen, cdnMenuOpen, versionsMenuOpen, setCodexFullscreen, setCodexOpen]);

  if (!codexOpen) return null;

  const sandboxedSrc = isHtml ? buildSandboxHtml(activeCode) : "";
  const lines = activeCode ? activeCode.split("\n") : [];
  const lineCount = lines.length;
  const byteSize = (new Blob([activeCode]).size / 1024).toFixed(1);
  const langColor = getLanguageColor(activeLanguage);
  const langName = getLanguageDisplayName(activeLanguage);

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(isEditing ? editableCode : activeCode);
      setCopied(true);
      pushToast(`✓ ${currentFile.name} copied to clipboard`);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      pushToast("Failed to copy code");
    }
  };

  const downloadActiveFile = () => {
    const ext = getFileExtension(currentFileLanguage);
    const filename = currentFile.name.includes(".") ? currentFile.name : `${currentFile.name}${ext}`;
    const content = isEditing ? editableCode : activeCode;
    const blob = new Blob([content], {
      type: isHtml ? "text/html;charset=utf-8" : "text/plain;charset=utf-8",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    pushToast(`✓ Downloaded ${filename}`);
  };

  const openInNewTab = () => {
    if (!isHtml) {
      downloadActiveFile();
      return;
    }
    const blob = new Blob([sandboxedSrc], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    window.open(url, "_blank");
  };

  const handleSendThreadMessage = (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!threadInput.trim() || sessionBusy) return;
    const prompt = threadInput.trim();
    setThreadInput("");
    void sendCodexThreadPrompt(prompt);
  };

  const handleChipClick = (prompt: string) => {
    if (sessionBusy) return;
    void sendCodexThreadPrompt(prompt);
  };

  const handleInjectCdn = (lib: CdnLibrary) => {
    const updated = injectLibraryIntoHtml(activeCode, lib.tag);
    if (updated === activeCode) {
      pushToast(`${lib.name} is already present`);
      setCdnMenuOpen(false);
      return;
    }
    saveCodexRevision(updated, `Add ${lib.name}`);
    setEditableCode(updated);
    setCdnMenuOpen(false);
    pushToast(`✓ Injected ${lib.name}`);
  };

  const handleFixErrorWithAi = (err: { message: string; lineno?: number }) => {
    const prompt = `Fix the JavaScript runtime error: "${err.message}"${err.lineno ? ` at line ${err.lineno}` : ""}. Ensure all variables and functions are defined properly.`;
    setThreadInput(prompt);
    setMobileModalTab("thread");
    pushToast("Loaded fix prompt into Thread");
  };

  const downloadStandaloneBundle = () => {
    const standalone = buildSandboxHtml(activeCode);
    const blob = new Blob([standalone], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${activeTitle.toLowerCase().replace(/[^a-z0-9]+/g, "-") || "bundle"}.standalone.html`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    pushToast("✓ Downloaded standalone bundle");
  };

  const handleSaveEdit = () => {
    saveCodexRevision(editableCode, `Edit: ${currentFile.name}`);
    setIsEditing(false);
    pushToast(`✓ Changes saved as v${codexVersions.length + 1}`);
  };

  const handleCancelEdit = () => {
    setEditableCode(activeCode);
    setIsEditing(false);
  };

  const handleJumpToLine = (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const n = parseInt(jumpLine, 10);
    if (!isNaN(n) && n >= 1 && n <= lineCount) {
      const el = document.getElementById(`codex-line-${n}`);
      if (el) {
        el.scrollIntoView({ behavior: "smooth", block: "center" });
        el.classList.add("bg-teal-500/30");
        setTimeout(() => el.classList.remove("bg-teal-500/30"), 1800);
      }
    }
  };

  const scrollToTop = () => {
    if (codeScrollRef.current) {
      codeScrollRef.current.scrollTo({ top: 0, behavior: "smooth" });
    }
  };

  const scrollToBottom = () => {
    if (codeScrollRef.current) {
      codeScrollRef.current.scrollTo({ top: codeScrollRef.current.scrollHeight, behavior: "smooth" });
    }
  };

  const isDjango = activeVersion?.projectType === "django" || files.some((f) => f.name.includes("manage.py") || f.name.includes("models.py"));
  const isNextjs = activeVersion?.projectType === "nextjs" || files.some((f) => f.name.includes("page.tsx") || f.name.includes("package.json"));

  // Helper to render text with search highlighting
  const renderLineWithSearch = (text: string, query: string) => {
    if (!query.trim() || !text) return text;
    const lowerText = text.toLowerCase();
    const lowerQuery = query.toLowerCase();
    const firstMatch = lowerText.indexOf(lowerQuery);
    if (firstMatch === -1) return text;

    const parts: React.ReactNode[] = [];
    let curr = 0;
    while (curr < text.length) {
      const matchIdx = lowerText.indexOf(lowerQuery, curr);
      if (matchIdx === -1) {
        parts.push(text.slice(curr));
        break;
      }
      if (matchIdx > curr) {
        parts.push(text.slice(curr, matchIdx));
      }
      parts.push(
        <mark key={curr} className="bg-amber-400/40 text-amber-200 rounded-xs px-0.5 font-semibold">
          {text.slice(matchIdx, matchIdx + query.length)}
        </mark>
      );
      curr = matchIdx + query.length;
    }
    return parts;
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/85 backdrop-blur-md p-0 sm:p-3 lg:p-5 anim-fade"
      role="dialog"
      aria-modal="true"
      aria-label="Codex Workspace Modal"
      onClick={(e) => {
        if (e.target === e.currentTarget && !codexFullscreen) {
          setCodexOpen(false);
        }
      }}
    >
      <div
        className={`relative flex flex-col overflow-hidden bg-[#0a0f1d] text-slate-100 border border-teal-500/35 shadow-[0_25px_80px_rgba(0,0,0,0.85)] transition-all duration-200 ${
          codexFullscreen
            ? "fixed inset-0 w-screen h-screen rounded-none z-50"
            : "w-full h-full max-sm:fixed max-sm:inset-0 max-sm:rounded-none max-w-[1440px] max-h-[95vh] rounded-2xl"
        }`}
      >
        {/* ── Top Header Bar ─────────────────────────────────────────────── */}
        <header className="flex min-h-12 shrink-0 items-center justify-between border-b border-white/[0.08] bg-[#0c1322] px-3 sm:px-4 py-2 z-20">
          {/* Left: Window Controls, Title, Version Pill */}
          <div className="flex min-w-0 items-center gap-2 sm:gap-3">
            {/* Close button */}
            <button
              type="button"
              onClick={() => setCodexOpen(false)}
              title="Close modal (Esc)"
              className="spring-press flex h-9 w-9 items-center justify-center rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:border-teal-500/50 hover:bg-white/[0.12] transition"
            >
              <CloseGlyph />
            </button>

            {/* Project / HTML Icon & Title */}
            <div className="flex min-w-0 items-center gap-2">
              <span className="text-base select-none">
                {isHtml ? "🎨" : isDjango ? "🐍" : isNextjs ? "▲" : "💻"}
              </span>
              <span className="truncate text-xs sm:text-sm font-semibold text-white max-w-[140px] sm:max-w-[280px]" title={activeTitle}>
                {activeTitle}
              </span>
            </div>

            {/* Language / Project Badge */}
            <span
              className="hidden sm:inline-flex items-center rounded-full border px-2 py-0.5 text-[10px] font-mono font-medium"
              style={{
                color: langColor,
                borderColor: `${langColor}50`,
                backgroundColor: `${langColor}20`,
              }}
            >
              {isDjango ? "Django REST Project" : isNextjs ? "Next.js App Project" : langName}
            </span>

            {/* Version Selector Dropdown */}
            {codexVersions.length > 0 && (
              <div className="relative" ref={versionsDropdownRef}>
                <button
                  type="button"
                  onClick={() => setVersionsMenuOpen(!versionsMenuOpen)}
                  className="spring-press flex items-center gap-1 rounded-full border border-teal-core/50 bg-teal-core/20 px-2.5 py-0.5 text-[10.5px] font-mono font-medium text-teal-300 hover:bg-teal-core/30 transition"
                  title="Switch revision"
                >
                  <span>v{activeVersion ? activeVersion.version : codexVersions.length}</span>
                  <span className="text-[9px] opacity-75">▾</span>
                </button>

                {versionsMenuOpen && (
                  <div className="anim-scale absolute left-0 top-full mt-1.5 w-64 rounded-xl border border-white/15 bg-[#0f172a] p-1 shadow-2xl z-30">
                    <div className="px-2.5 py-1 text-[10px] font-semibold text-slate-400 uppercase tracking-wider">
                      Revision History
                    </div>
                    <div className="max-h-56 overflow-y-auto space-y-0.5">
                      {codexVersions.map((v, i) => (
                        <button
                          key={v.id}
                          type="button"
                          onClick={() => {
                            setCodexVersionIndex(i);
                            setVersionsMenuOpen(false);
                          }}
                          className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                            i === codexVersionIndex
                              ? "bg-teal-core/25 text-teal-200 font-medium border border-teal-500/40"
                              : "text-slate-300 hover:bg-white/[0.06] hover:text-white"
                          }`}
                        >
                          <span className="truncate">
                            <span className="font-mono text-teal-300">v{v.version}</span> · {v.title || "Revision"}
                          </span>
                          <span className="text-[10px] text-slate-400 shrink-0 ml-2">
                            {new Date(v.timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Center: View Switcher (Preview vs Code) */}
          <div className="hidden md:flex items-center rounded-xl border border-white/15 bg-white/[0.05] p-1 shadow-sm">
            {canPreview && (
              <button
                type="button"
                onClick={() => setCodexView("preview")}
                className={`spring-press flex h-8 items-center gap-2 rounded-lg px-4 text-xs font-semibold transition ${
                  codexView === "preview"
                    ? "bg-teal-core text-white shadow-send"
                    : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                }`}
              >
                <EyeGlyph />
                <span>Live Preview</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => setCodexView("code")}
              className={`spring-press flex h-8 items-center gap-2 rounded-lg px-4 text-xs font-semibold transition ${
                codexView === "code" || !canPreview
                  ? "bg-teal-core text-white shadow-send"
                  : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
              }`}
            >
              <CodeGlyph />
              <span>Code & Files {files.length > 1 ? `(${files.length})` : ""}</span>
            </button>
          </div>

          {/* Right: Actions & Tools */}
          <div className="flex items-center gap-1.5 sm:gap-2">
            {/* Viewport switcher (for HTML preview) */}
            {isHtml && codexView === "preview" && (
              <div className="hidden lg:flex items-center rounded-xl border border-white/15 bg-white/[0.05] p-1 shadow-sm">
                <button
                  type="button"
                  onClick={() => setCodexViewport("desktop")}
                  title="Desktop viewport (100% full width)"
                  className={`spring-press flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs font-medium transition ${
                    codexViewport === "desktop"
                      ? "bg-teal-core text-white font-semibold shadow-sm"
                      : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                  }`}
                >
                  <span className="text-xs">🖥️</span>
                  <span>Desktop</span>
                </button>
                <button
                  type="button"
                  onClick={() => setCodexViewport("tablet")}
                  title="Tablet viewport (768px)"
                  className={`spring-press flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs font-medium transition ${
                    codexViewport === "tablet"
                      ? "bg-teal-core text-white font-semibold shadow-sm"
                      : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                  }`}
                >
                  <span className="text-xs">📱</span>
                  <span>Tablet</span>
                </button>
                <button
                  type="button"
                  onClick={() => setCodexViewport("mobile")}
                  title="Mobile viewport (375px)"
                  className={`spring-press flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs font-medium transition ${
                    codexViewport === "mobile"
                      ? "bg-teal-core text-white font-semibold shadow-sm"
                      : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                  }`}
                >
                  <span className="text-xs">📱</span>
                  <span>Mobile</span>
                </button>
              </div>
            )}

            {/* Zoom Controls (HTML only) */}
            {isHtml && codexView === "preview" && (
              <div className="hidden xl:flex items-center rounded-xl border border-white/15 bg-white/[0.05] p-1 shadow-sm font-mono text-xs">
                <button
                  type="button"
                  onClick={() => setZoomPercent(75)}
                  className={`spring-press flex h-8 items-center rounded-lg px-2.5 text-xs font-medium transition ${
                    zoomPercent === 75
                      ? "bg-teal-core text-white font-semibold shadow-sm"
                      : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                  }`}
                  title="Zoom 75%"
                >
                  75%
                </button>
                <button
                  type="button"
                  onClick={() => setZoomPercent(100)}
                  className={`spring-press flex h-8 items-center rounded-lg px-2.5 text-xs font-medium transition ${
                    zoomPercent === 100
                      ? "bg-teal-core text-white font-semibold shadow-sm"
                      : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                  }`}
                  title="Zoom 100% (Default)"
                >
                  100%
                </button>
                <button
                  type="button"
                  onClick={() => setZoomPercent(125)}
                  className={`spring-press flex h-8 items-center rounded-lg px-2.5 text-xs font-medium transition ${
                    zoomPercent === 125
                      ? "bg-teal-core text-white font-semibold shadow-sm"
                      : "text-slate-300 hover:text-white hover:bg-white/[0.06]"
                  }`}
                  title="Zoom 125%"
                >
                  125%
                </button>
              </div>
            )}

            {/* Pixel Ruler Toggle (HTML only) */}
            {isHtml && codexView === "preview" && (
              <button
                type="button"
                onClick={() => setShowRuler(!showRuler)}
                title={showRuler ? "Hide alignment ruler" : "Show pixel ruler"}
                className={`spring-press hidden sm:flex h-9 px-3 items-center gap-1.5 rounded-xl border text-xs font-medium transition ${
                  showRuler
                    ? "border-teal-500/50 bg-teal-core/25 text-teal-300 font-semibold shadow-sm"
                    : "border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1]"
                }`}
              >
                <span>📏</span>
                <span className="hidden md:inline">Ruler</span>
              </button>
            )}

            {/* Live Console Toggle (HTML only) */}
            {isHtml && codexView === "preview" && (
              <button
                type="button"
                onClick={() => setConsoleOpen(!consoleOpen)}
                title="Toggle live console output"
                className={`spring-press flex h-9 px-3 items-center gap-1.5 rounded-xl border text-xs font-medium transition ${
                  consoleOpen
                    ? "border-teal-500/50 bg-teal-core/25 text-teal-300 font-semibold shadow-sm"
                    : "border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1]"
                }`}
              >
                <span>⚡</span>
                <span className="hidden md:inline">Console</span>
                {consoleLogs.length > 0 && (
                  <span className={`rounded-full px-1.5 py-0.2 font-mono text-[10px] font-bold ${
                    consoleLogs.some((l) => l.level === "error") ? "bg-red-500/40 text-red-200" : "bg-teal-500/40 text-teal-200"
                  }`}>
                    {consoleLogs.length}
                  </span>
                )}
              </button>
            )}

            {/* CDN Library Injector Dropdown (HTML only) */}
            {isHtml && (
              <div className="relative" ref={cdnDropdownRef}>
                <button
                  type="button"
                  onClick={() => setCdnMenuOpen(!cdnMenuOpen)}
                  title="Inject CDN library (Tailwind, Lucide, Charts, etc.)"
                  className="spring-press hidden sm:flex h-9 px-3 items-center gap-1.5 rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1] transition text-xs font-medium"
                >
                  <span>📦</span>
                  <span className="hidden md:inline">CDN</span>
                  <span className="text-[10px] opacity-75">▾</span>
                </button>

                {cdnMenuOpen && (
                  <div className="anim-scale absolute right-0 top-full mt-1.5 w-64 rounded-xl border border-white/15 bg-[#0f172a] p-1.5 shadow-2xl z-40">
                    <div className="px-2 py-1 text-[10px] font-semibold text-slate-400 uppercase tracking-wider">
                      Add CDN Library
                    </div>
                    <div className="space-y-1">
                      {POPULAR_CDN_LIBRARIES.map((lib) => (
                        <button
                          key={lib.name}
                          type="button"
                          onClick={() => handleInjectCdn(lib)}
                          className="flex w-full items-start gap-2 rounded-lg p-2 text-left hover:bg-white/[0.08] transition"
                        >
                          <span className="text-sm">📌</span>
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center justify-between text-xs font-semibold text-white">
                              <span>{lib.name}</span>
                              <span className="rounded bg-teal-500/20 px-1 text-[9px] font-mono text-teal-300">
                                {lib.category}
                              </span>
                            </div>
                            <div className="text-[10.5px] text-slate-400 truncate">{lib.description}</div>
                          </div>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Standalone Bundle Download (HTML only) */}
            {isHtml && (
              <button
                type="button"
                onClick={downloadStandaloneBundle}
                title="Download single-file self-contained HTML bundle"
                className="spring-press hidden md:flex h-9 px-3 items-center gap-1.5 rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1] transition text-xs font-medium"
              >
                <span>💾</span>
                <span className="hidden xl:inline">Bundle</span>
              </button>
            )}

            {/* Refresh iframe (HTML only) */}
            {isHtml && codexView === "preview" && (
              <button
                type="button"
                onClick={() => setRefreshKey((k) => k + 1)}
                title="Reload preview"
                className="spring-press flex h-9 w-9 items-center justify-center rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1] transition"
              >
                <RefreshGlyph />
              </button>
            )}

            {/* Open in new tab (HTML only) */}
            {isHtml && (
              <button
                type="button"
                onClick={openInNewTab}
                title="Open rendered HTML page in a new native browser tab"
                className="spring-press flex h-9 px-3.5 items-center gap-2 rounded-xl bg-teal-core text-white shadow-send hover:brightness-110 active:scale-98 transition text-xs font-semibold"
              >
                <PopoutGlyph />
                <span className="hidden sm:inline">Open in Browser</span>
              </button>
            )}

            {/* Copy button */}
            <button
              type="button"
              onClick={copyCode}
              title={`Copy ${currentFile.name} code`}
              className="spring-press flex h-9 w-9 items-center justify-center rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1] transition"
            >
              {copied ? <span className="text-emerald-400 text-xs font-bold">✓</span> : <CopyGlyph />}
            </button>

            {/* Download file button */}
            <button
              type="button"
              onClick={downloadActiveFile}
              title={`Download ${currentFile.name}`}
              className="spring-press flex h-9 w-9 items-center justify-center rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1] transition"
            >
              <DownloadGlyph />
            </button>

            {/* Maximize / Restore button */}
            <button
              type="button"
              onClick={() => setCodexFullscreen(!codexFullscreen)}
              title={codexFullscreen ? "Restore modal size" : "Maximize full window"}
              className="spring-press hidden sm:flex h-9 w-9 items-center justify-center rounded-xl border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white hover:bg-white/[0.1] transition"
            >
              {codexFullscreen ? <CompressGlyph /> : <ExpandGlyph />}
            </button>
          </div>
        </header>

        {/* ── Mobile Segmented Tab Switcher (Preview / Code vs Thread) ───── */}
        <div className="lg:hidden flex items-center justify-between border-b border-white/[0.08] bg-[#0c1322] px-3 py-1.5 shrink-0 z-10">
          <div className="flex w-full items-center rounded-xl border border-white/10 bg-white/[0.04] p-0.5">
            {canPreview ? (
              <>
                <button
                  type="button"
                  data-tab="preview"
                  onClick={() => {
                    setMobileModalTab("workspace");
                    setCodexView("preview");
                  }}
                  className={`spring-press flex flex-1 items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition ${
                    mobileModalTab === "workspace" && codexView === "preview"
                      ? "bg-teal-core text-white shadow-sm font-semibold"
                      : "text-slate-300 hover:text-white"
                  }`}
                >
                  <EyeGlyph />
                  <span>Preview</span>
                </button>
                <button
                  type="button"
                  data-tab="code"
                  onClick={() => {
                    setMobileModalTab("workspace");
                    setCodexView("code");
                  }}
                  className={`spring-press flex flex-1 items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition ${
                    mobileModalTab === "workspace" && codexView === "code"
                      ? "bg-teal-core text-white shadow-sm font-semibold"
                      : "text-slate-300 hover:text-white"
                  }`}
                >
                  <CodeGlyph />
                  <span>Code {files.length > 1 ? `(${files.length})` : ""}</span>
                </button>
              </>
            ) : (
              <button
                type="button"
                data-tab="code"
                onClick={() => {
                  setMobileModalTab("workspace");
                  setCodexView("code");
                }}
                className={`spring-press flex flex-1 items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition ${
                  mobileModalTab === "workspace"
                    ? "bg-teal-core text-white shadow-sm font-semibold"
                    : "text-slate-300 hover:text-white"
                }`}
              >
                <CodeGlyph />
                <span>Code & Files {files.length > 1 ? `(${files.length})` : ""}</span>
              </button>
            )}
            <button
              type="button"
              data-tab="thread"
              onClick={() => setMobileModalTab("thread")}
              className={`spring-press flex flex-1 items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition ${
                mobileModalTab === "thread" ? "bg-teal-core text-white shadow-sm font-semibold" : "text-slate-300 hover:text-white"
              }`}
            >
              <span>💬 Thread</span>
              {codexThread.length > 0 && (
                <span className="rounded-full bg-teal-500/30 px-1.5 py-0.2 font-mono text-[9px] text-teal-300 font-bold">
                  {codexThread.length}
                </span>
              )}
            </button>
          </div>
        </div>

        {/* ── Multi-File Tab Bar (for multi-file projects) ────────────────── */}
        {files.length > 1 && (
          <div className="flex items-center gap-1 overflow-x-auto border-b border-white/[0.08] bg-[#080d17] px-3 py-1.5 shrink-0 no-scrollbar">
            <span className="text-[10px] font-mono text-slate-400 uppercase mr-1.5 flex items-center gap-1">
              <span>📁</span>
              <span>Project Files:</span>
            </span>
            {files.map((file, idx) => (
              <button
                key={file.path || idx}
                type="button"
                onClick={() => {
                  setCodexActiveFileIndex(idx);
                  setCodexView("code");
                  setIsEditing(false);
                }}
                className={`spring-press flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-mono transition shrink-0 ${
                  idx === codexActiveFileIndex
                    ? "border-teal-core/70 bg-teal-core/25 text-teal-200 font-semibold"
                    : "border-white/10 bg-white/[0.04] text-slate-300 hover:text-white hover:border-white/20"
                }`}
              >
                <span>📄</span>
                <span>{file.name}</span>
                <span className="text-[9.5px] text-slate-400">
                  ({file.content ? file.content.split("\n").length : 0}L)
                </span>
              </button>
            ))}
          </div>
        )}

        {/* ── Main Workspace Body (Dual-Column: Editor/Preview + Thread) ──── */}
        <div className="relative flex flex-1 min-h-0 flex-row overflow-hidden">
          {/* LEFT / CENTER: Workspace (Code Editor or HTML Preview) */}
          <div
            className={`relative flex min-h-0 flex-1 flex-col overflow-hidden transition-all duration-200 ${
              mobileModalTab === "workspace" ? "flex" : "hidden lg:flex"
            }`}
          >
            {/* View Mode A: Live HTML Sandboxed Preview */}
            {canPreview && codexView === "preview" ? (
              <div className="relative flex flex-1 min-h-0 flex-col items-center justify-center bg-[#070b14] overflow-hidden p-1 sm:p-3">
                {/* Responsive Viewport Sub-bar on smaller screens (< lg) */}
                <div className="flex lg:hidden items-center justify-between w-full border-b border-white/10 bg-[#09101d] px-3 py-2 shrink-0 text-xs gap-2">
                  <div className="flex items-center rounded-lg border border-white/15 bg-white/[0.06] p-0.5 shadow-sm">
                    <button
                      type="button"
                      onClick={() => setCodexViewport("desktop")}
                      className={`spring-press px-2.5 py-1 rounded-md text-xs transition ${
                        codexViewport === "desktop" ? "bg-teal-core text-white font-semibold shadow-sm" : "text-slate-300 hover:text-white"
                      }`}
                    >
                      🖥️ Desktop
                    </button>
                    <button
                      type="button"
                      onClick={() => setCodexViewport("tablet")}
                      className={`spring-press px-2.5 py-1 rounded-md text-xs transition ${
                        codexViewport === "tablet" ? "bg-teal-core text-white font-semibold shadow-sm" : "text-slate-300 hover:text-white"
                      }`}
                    >
                      📱 Tablet
                    </button>
                    <button
                      type="button"
                      onClick={() => setCodexViewport("mobile")}
                      className={`spring-press px-2.5 py-1 rounded-md text-xs transition ${
                        codexViewport === "mobile" ? "bg-teal-core text-white font-semibold shadow-sm" : "text-slate-300 hover:text-white"
                      }`}
                    >
                      📱 Mobile
                    </button>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => setRefreshKey((k) => k + 1)}
                      className="spring-press flex h-7.5 w-7.5 items-center justify-center rounded-lg border border-white/15 bg-white/[0.06] text-slate-300 hover:text-white"
                      title="Reload preview"
                    >
                      <RefreshGlyph />
                    </button>
                    <button
                      type="button"
                      onClick={openInNewTab}
                      className="spring-press flex h-7.5 items-center gap-1 rounded-lg bg-teal-core text-white px-2.5 text-xs font-semibold shadow-sm hover:brightness-110"
                      title="Open in new browser tab"
                    >
                      <PopoutGlyph />
                      <span>Browser</span>
                    </button>
                  </div>
                </div>
                {/* Pixel Ruler (Top) */}
                {showRuler && (
                  <div className="w-full h-5 border-b border-teal-500/30 bg-[#09101d] flex items-end px-2 text-[9px] font-mono text-teal-400 select-none overflow-hidden shrink-0">
                    <div className="flex justify-between w-full opacity-70">
                      <span>0px</span>
                      <span>200px</span>
                      <span>400px</span>
                      <span>600px</span>
                      <span>800px</span>
                      <span>1024px</span>
                      <span>1280px</span>
                    </div>
                  </div>
                )}

                {/* External Link Intercept Banner */}
                {interceptedUrl && (
                  <div className="w-full flex items-center justify-between bg-teal-950/80 border-b border-teal-500/40 px-3 py-1.5 text-xs text-teal-200 shrink-0 z-20 backdrop-blur-md">
                    <div className="flex items-center gap-2 truncate">
                      <span>🔗</span>
                      <span className="truncate">Navigation link intercepted: <span className="font-mono text-teal-300">{interceptedUrl}</span></span>
                    </div>
                    <div className="flex items-center gap-2 shrink-0">
                      <button
                        type="button"
                        onClick={() => {
                          window.open(interceptedUrl, "_blank");
                          setInterceptedUrl(null);
                        }}
                        className="rounded bg-teal-core px-2 py-0.5 text-[11px] font-medium text-white hover:brightness-110"
                      >
                        Open in New Tab
                      </button>
                      <button
                        type="button"
                        onClick={() => setInterceptedUrl(null)}
                        className="text-slate-400 hover:text-white text-[11px]"
                      >
                        Dismiss
                      </button>
                    </div>
                  </div>
                )}

                {/* Responsive Viewport Wrapper with Zoom Scale */}
                <div className="relative flex-1 w-full min-h-0 overflow-auto flex items-start justify-center p-2">
                  <div
                    style={{
                      transform: zoomPercent !== 100 ? `scale(${zoomPercent / 100})` : undefined,
                      transformOrigin: "top center",
                    }}
                    className={`relative h-full transition-all duration-200 rounded-xl overflow-hidden border border-white/10 shadow-2xl bg-white ${
                      codexViewport === "mobile"
                        ? "w-[375px] max-w-full"
                        : codexViewport === "tablet"
                          ? "w-[768px] max-w-full"
                          : "w-full"
                    }`}
                  >
                    <iframe
                      ref={iframeRef}
                      key={refreshKey}
                      title={activeTitle}
                      srcDoc={sandboxedSrc}
                      sandbox="allow-scripts allow-modals allow-forms"
                      className="h-full w-full border-0 bg-white"
                    />
                  </div>
                </div>

                {/* Interactive Live Console Panel */}
                {consoleOpen && (
                  <div className="w-full h-44 sm:h-52 border-t border-white/10 bg-[#090e1a] flex flex-col shrink-0 z-20">
                    <div className="flex items-center justify-between border-b border-white/10 px-3 py-1.5 text-xs bg-white/[0.02]">
                      <div className="flex items-center gap-2">
                        <span className="font-semibold text-slate-200">Live Console</span>
                        <div className="flex items-center gap-1 rounded bg-white/[0.04] p-0.5 text-[10px] font-mono">
                          {(["all", "log", "warn", "error"] as const).map((filter) => (
                            <button
                              key={filter}
                              type="button"
                              onClick={() => setConsoleFilter(filter)}
                              className={`rounded px-1.5 py-0.5 uppercase transition ${
                                consoleFilter === filter ? "bg-teal-core text-white font-bold" : "text-slate-400 hover:text-white"
                              }`}
                            >
                              {filter}
                            </button>
                          ))}
                        </div>
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => setConsoleLogs([])}
                          className="text-[10.5px] text-slate-400 hover:text-white"
                          title="Clear console output"
                        >
                          Clear
                        </button>
                        <button
                          type="button"
                          onClick={() => setConsoleOpen(false)}
                          className="text-slate-400 hover:text-white text-xs"
                          title="Close console"
                        >
                          ✕
                        </button>
                      </div>
                    </div>
                    <div className="flex-1 overflow-y-auto p-2 font-mono text-[11px] space-y-1">
                      {consoleLogs.length === 0 ? (
                        <div className="text-slate-500 italic py-4 text-center">No console output yet. (console.log, warn, error from preview stream here)</div>
                      ) : (
                        consoleLogs
                          .filter((l) => consoleFilter === "all" || l.level === consoleFilter)
                          .map((log) => (
                            <div
                              key={log.id}
                              className={`flex items-start gap-2 rounded px-2 py-0.5 ${
                                log.level === "error"
                                  ? "bg-red-950/40 text-red-300 border-l-2 border-red-500"
                                  : log.level === "warn"
                                    ? "bg-amber-950/30 text-amber-300 border-l-2 border-amber-500"
                                    : "text-slate-300 hover:bg-white/[0.03]"
                              }`}
                            >
                              <span className="text-[9.5px] opacity-60 shrink-0">
                                {new Date(log.timestamp).toLocaleTimeString([], { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" })}
                              </span>
                              <span className="font-bold text-[10px] uppercase opacity-75 shrink-0">[{log.level}]</span>
                              <span className="break-all whitespace-pre-wrap flex-1">{log.args.join(" ")}</span>
                            </div>
                          ))
                      )}
                    </div>
                  </div>
                )}

                {/* Runtime Error Toaster with AI Repair Button */}
                {runtimeErrors.length > 0 && (
                  <div className="absolute bottom-3 left-4 right-4 z-30 rounded-xl border border-red-500/40 bg-red-950/95 p-3 backdrop-blur-md shadow-2xl">
                    <div className="flex items-center justify-between text-xs font-semibold text-red-300 mb-1">
                      <span>⚠️ Runtime Script Exception ({runtimeErrors.length})</span>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => handleFixErrorWithAi(runtimeErrors[runtimeErrors.length - 1])}
                          className="spring-press rounded bg-red-600 hover:bg-red-500 text-white px-2 py-0.5 text-[10.5px] font-medium"
                        >
                          🛠️ Fix with AI
                        </button>
                        <button
                          type="button"
                          onClick={() => setRuntimeErrors([])}
                          className="text-[10px] text-red-400 hover:text-red-200"
                        >
                          Dismiss
                        </button>
                      </div>
                    </div>
                    <div className="text-[11px] font-mono text-slate-300 truncate">
                      {runtimeErrors[runtimeErrors.length - 1].message}
                    </div>
                  </div>
                )}
              </div>
            ) : !canPreview && codexView === "preview" ? (
              /* Non-HTML Project Preview / Architecture Screen */
              <div className="flex flex-1 min-h-0 flex-col items-center justify-center p-6 text-center bg-[#070b14] overflow-auto">
                <div className="max-w-md rounded-2xl border border-teal-500/30 bg-[#0e1627] p-6 shadow-xl text-left">
                  <div className="flex items-center gap-2.5 mb-3">
                    <span className="text-2xl">{isDjango ? "🐍" : isNextjs ? "▲" : "💻"}</span>
                    <div>
                      <h3 className="text-sm font-semibold text-white">{activeTitle}</h3>
                      <p className="text-xs text-slate-300">
                        {isDjango ? "Django Full Project" : isNextjs ? "Next.js Full Project" : `${langName} Project`}
                      </p>
                    </div>
                  </div>

                  <p className="text-xs text-slate-300 leading-relaxed mb-4">
                    In-browser interactive preview executes HTML5/Web documents. For this{" "}
                    <strong className="text-teal-300 font-mono">{langName}</strong> project, you can inspect and
                    navigate the code files, edit directly, download the project bundle, or iterate on the backend architecture using
                    the Thread.
                  </p>

                  <div className="rounded-xl border border-white/10 bg-white/[0.04] p-3 mb-4 space-y-1.5 font-mono text-xs">
                    <div className="text-[10.5px] uppercase tracking-wider text-slate-400 mb-1">
                      Project Files ({files.length}):
                    </div>
                    {files.slice(0, 5).map((f) => (
                      <div key={f.path} className="flex items-center justify-between text-slate-300">
                        <span className="truncate">📄 {f.name}</span>
                        <span className="text-slate-400 text-[10px]">
                          {f.content ? f.content.split("\n").length : 0} lines
                        </span>
                      </div>
                    ))}
                    {files.length > 5 && (
                      <div className="text-[10px] text-slate-400 italic">+ {files.length - 5} more files</div>
                    )}
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => setCodexView("code")}
                      className="spring-press flex-1 rounded-xl bg-teal-core py-2 text-center text-xs font-medium text-white shadow-sm hover:brightness-110 transition"
                    >
                      📂 View Code & Files
                    </button>
                    <button
                      type="button"
                      onClick={downloadActiveFile}
                      className="spring-press rounded-xl border border-white/10 bg-white/[0.06] px-3 py-2 text-xs font-medium text-slate-300 hover:text-white transition"
                    >
                      ⬇️ Download
                    </button>
                  </div>
                </div>
              </div>
            ) : (
              /* View Mode B: Code Editor View with 1000+ Line Support & In-Place Editing */
              <div className="relative flex flex-1 min-h-0 flex-col overflow-hidden bg-[#070b14]">
                {/* Search, Edit, and Navigation Subheader */}
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.08] bg-[#0c1322] px-3 py-1.5 text-xs text-slate-300 shrink-0">
                  {/* Left: Search input, wrap toggle, jump to line */}
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="relative flex items-center">
                      <input
                        type="text"
                        value={searchQuery}
                        onChange={(e) => setSearchQuery(e.target.value)}
                        placeholder="Search code… (⌘F)"
                        className="w-28 sm:w-44 rounded-lg border border-white/15 bg-white/[0.06] px-2.5 py-1 text-xs text-white placeholder:text-slate-400 focus:border-teal-core focus:outline-none"
                      />
                      {searchQuery && (
                        <span className="ml-1.5 rounded-full bg-amber-500/25 px-2 py-0.5 text-[10px] font-mono text-amber-300 font-semibold">
                          {matchCount} {matchCount === 1 ? "match" : "matches"}
                        </span>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => setWrapCode(!wrapCode)}
                      className={`rounded px-2 py-1 text-[10.5px] font-mono transition ${
                        wrapCode ? "bg-teal-core/25 text-teal-300 border border-teal-core/40" : "text-slate-400 hover:text-white border border-transparent"
                      }`}
                      title="Toggle soft wrapping"
                    >
                      {wrapCode ? "Wrap: On" : "Wrap: Off"}
                    </button>

                    {/* Quick navigation */}
                    <div className="hidden sm:flex items-center gap-1 border-l border-white/10 pl-2">
                      <button
                        type="button"
                        onClick={scrollToTop}
                        className="rounded px-1.5 py-0.5 text-[10.5px] font-mono text-slate-400 hover:text-white"
                        title="Scroll to top of file"
                      >
                        Top ↑
                      </button>
                      <button
                        type="button"
                        onClick={scrollToBottom}
                        className="rounded px-1.5 py-0.5 text-[10.5px] font-mono text-slate-400 hover:text-white"
                        title="Scroll to bottom of file"
                      >
                        Bottom ↓
                      </button>
                    </div>

                    {/* Jump to Line Form */}
                    <form onSubmit={handleJumpToLine} className="hidden md:flex items-center gap-1 border-l border-white/10 pl-2">
                      <span className="text-[10px] text-slate-400 font-mono">Go to:</span>
                      <input
                        type="number"
                        min="1"
                        max={lineCount}
                        value={jumpLine}
                        onChange={(e) => setJumpLine(e.target.value)}
                        placeholder="L#"
                        className="w-12 rounded border border-white/15 bg-white/[0.06] px-1 py-0.5 text-[10.5px] font-mono text-white placeholder:text-slate-500 focus:outline-none focus:border-teal-core"
                      />
                    </form>
                  </div>

                  {/* Right: Edit mode toggle / save & file stats */}
                  <div className="flex items-center gap-2">
                    <span className="hidden sm:inline font-mono text-[11px] text-slate-400">
                      {lineCount} lines · {byteSize} KB
                    </span>

                    {isEditing ? (
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={handleSaveEdit}
                          className="spring-press rounded-lg bg-teal-core px-2.5 py-1 text-[11px] font-medium text-white shadow-sm hover:brightness-110 transition"
                          title="Save changes and re-render preview"
                        >
                          💾 Save & Apply
                        </button>
                        <button
                          type="button"
                          onClick={handleCancelEdit}
                          className="spring-press rounded-lg border border-white/15 bg-white/[0.06] px-2 py-1 text-[11px] text-slate-300 hover:text-white transition"
                        >
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={() => {
                          setEditableCode(activeCode);
                          setIsEditing(true);
                        }}
                        className="spring-press flex items-center gap-1 rounded-lg border border-teal-500/40 bg-teal-500/20 px-2.5 py-1 text-[11px] font-mono font-medium text-teal-300 hover:bg-teal-500/30 transition"
                        title="Edit code directly in browser"
                      >
                        <span>✏️</span>
                        <span>Edit Code</span>
                      </button>
                    )}
                  </div>
                </div>

                {/* Highlighted Code / Interactive Editor Body */}
                <div
                  ref={codeScrollRef}
                  className="relative flex-1 overflow-auto bg-[#070b14] p-2 sm:p-3 font-mono text-[12px] leading-6 select-text"
                >
                  {isEditing ? (
                    /* Interactive Code Editor (TextArea with Line Numbers) */
                    <div className="relative flex min-h-full">
                      <div className="select-none pr-3 text-right font-mono text-[11px] text-slate-500 border-r border-white/10 mr-3 shrink-0 w-14 leading-6">
                        {editableCode.split("\n").map((_, i) => (
                          <div key={i}>{i + 1}</div>
                        ))}
                      </div>
                      <textarea
                        value={editableCode}
                        onChange={(e) => setEditableCode(e.target.value)}
                        onKeyDown={(e) => {
                          // Tab key indent support
                          if (e.key === "Tab") {
                            e.preventDefault();
                            const target = e.currentTarget;
                            const start = target.selectionStart;
                            const end = target.selectionEnd;
                            setEditableCode(
                              editableCode.substring(0, start) + "  " + editableCode.substring(end)
                            );
                            setTimeout(() => {
                              target.selectionStart = target.selectionEnd = start + 2;
                            }, 0);
                          }
                        }}
                        className={`w-full flex-1 resize-none bg-transparent font-mono text-[12px] leading-6 text-white outline-none border-0 p-0 ${
                          wrapCode ? "whitespace-pre-wrap break-all" : "whitespace-pre"
                        }`}
                        spellCheck={false}
                        autoCapitalize="off"
                        autoComplete="off"
                        autoCorrect="off"
                      />
                    </div>
                  ) : (
                    /* High-Performance Matched-Height Line View for 1000+ Lines (Zero-Drift Architecture) */
                    <div className="flex flex-col min-h-full w-full">
                      {lines.map((line, i) => (
                        <div
                          key={i}
                          id={`codex-line-${i + 1}`}
                          className="flex items-start font-mono text-[12px] leading-6 hover:bg-white/[0.04] group transition-colors rounded-xs"
                          style={{ contentVisibility: "auto", containIntrinsicSize: "24px" }}
                        >
                          {/* Gutter Line Number */}
                          <span className="w-14 select-none pr-3 text-right text-[11px] font-mono text-slate-500 border-r border-white/10 shrink-0 leading-6 group-hover:text-slate-300">
                            {i + 1}
                          </span>
                          {/* Code Content */}
                          <span
                            className={`pl-3.5 pr-4 flex-1 text-slate-200 leading-6 font-mono ${
                              wrapCode ? "whitespace-pre-wrap break-all" : "whitespace-pre"
                            }`}
                          >
                            {renderLineWithSearch(line, searchQuery)}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>

          {/* RIGHT: Thread Pane (Focused Follow-Up Iteration with Context) */}
          <div
            className={`w-full lg:w-[410px] shrink-0 border-l border-white/[0.08] flex flex-col bg-[#080d17] z-10 ${
              mobileModalTab === "thread" ? "flex" : "hidden lg:flex"
            }`}
          >
            {/* Thread Header */}
            <div className="flex items-center justify-between border-b border-white/[0.08] bg-[#0c1322] px-3.5 py-2 shrink-0">
              <div className="flex items-center gap-2">
                <span className="text-teal-300 text-sm">💬</span>
                <div>
                  <h4 className="text-xs font-semibold text-white">Codex Thread</h4>
                  <p className="text-[10px] text-slate-400">Iterating on v{activeVersion?.version || 1}</p>
                </div>
              </div>

              {codexThread.length > 0 && (
                <button
                  type="button"
                  onClick={clearCodexThread}
                  className="text-[10px] text-slate-400 hover:text-white transition"
                  title="Clear thread history"
                >
                  Clear Thread
                </button>
              )}
            </div>

            {/* Thread Messages List */}
            <div
              ref={threadScrollRef}
              className="flex-1 overflow-y-auto p-3 space-y-3 font-sans text-xs"
            >
              {/* Initial Thread Welcome Pill */}
              <div className="rounded-xl border border-teal-500/30 bg-teal-950/30 p-3 text-slate-200">
                <div className="flex items-center gap-1.5 text-teal-300 font-medium text-[11.5px] mb-1">
                  <span>🚀</span>
                  <span>Artifact Context Loaded: {activeTitle}</span>
                </div>
                <p className="text-[11px] leading-relaxed text-slate-300">
                  Ask follow-up questions in this thread to refine code, add features, refactor architecture, or restyle.
                  Each prompt carries strict full-code enforcement to regenerate complete 1000+ line code without truncation.
                </p>
              </div>

              {/* Thread History Messages */}
              {codexThread.map((entry) => (
                <div
                  key={entry.id}
                  className={`flex flex-col gap-1 rounded-xl p-3 transition ${
                    entry.role === "user"
                      ? "border border-teal-500/40 bg-teal-950/40 text-white ml-4"
                      : "border border-white/10 bg-white/[0.04] text-slate-200 mr-4"
                  }`}
                >
                  <div className="flex items-center justify-between text-[10px] font-mono text-slate-400">
                    <span className="font-semibold text-teal-300">
                      {entry.role === "user" ? "You (Follow-Up)" : "Nexus Assistant"}
                    </span>
                    <span>
                      {new Date(entry.timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                    </span>
                  </div>
                  <div className="whitespace-pre-wrap leading-relaxed text-xs">{entry.text}</div>
                </div>
              ))}

              {sessionBusy && (
                <div className="flex items-center gap-2 rounded-xl border border-white/10 bg-white/[0.04] p-2.5 text-slate-300 text-xs">
                  <Spinner />
                  <span>Generating complete updated version…</span>
                </div>
              )}
            </div>

            {/* Thread Follow-Up Suggestion Pills */}
            <div className="flex flex-col border-t border-white/[0.08] bg-[#090e1a] px-3 py-2 shrink-0">
              <div className="text-[10px] font-medium text-slate-400 mb-1.5 flex items-center justify-between">
                <span>✨ Follow-up suggestions:</span>
                <span className="text-[9px] opacity-75">Click to run</span>
              </div>
              <div className="flex items-center gap-1.5 overflow-x-auto pb-1 no-scrollbar touch-pan-x">
                {isHtml ? (
                  <>
                    <ThreadChip
                      label="Side-by-Side Comparison"
                      onClick={() => handleChipClick("Add a side-by-side comparison matrix with visual color-coded badges")}
                    />
                    <ThreadChip
                      label="Interactive Stepper"
                      onClick={() => handleChipClick("Add an interactive step-by-step walkthrough stepper with Next/Previous buttons")}
                    />
                    <ThreadChip
                      label="Dark Theme"
                      onClick={() => handleChipClick("Switch to an obsidian dark theme with sleek frosted borders and emerald accents")}
                    />
                    <ThreadChip
                      label="Search & Filter"
                      onClick={() => handleChipClick("Add a search input and category filter buttons to dynamically slice data")}
                    />
                    <ThreadChip
                      label="Mobile Responsive"
                      onClick={() => handleChipClick("Optimize CSS layout for mobile screens with collapsible sections")}
                    />
                  </>
                ) : isDjango ? (
                  <>
                    <ThreadChip
                      label="Add DRF Serializers"
                      onClick={() => handleChipClick("Add Django REST Framework ModelSerializers and ViewSets for all models")}
                    />
                    <ThreadChip
                      label="JWT Authentication"
                      onClick={() => handleChipClick("Configure simplejwt JWT authentication, login and token refresh views")}
                    />
                    <ThreadChip
                      label="Pagination & Filters"
                      onClick={() => handleChipClick("Add PageNumberPagination and django-filter backend filtering to views")}
                    />
                    <ThreadChip
                      label="Unit Tests"
                      onClick={() => handleChipClick("Add comprehensive Django APITestCase unit tests for endpoints")}
                    />
                  </>
                ) : isNextjs ? (
                  <>
                    <ThreadChip
                      label="Server Actions"
                      onClick={() => handleChipClick("Add Next.js 14 Server Actions with Zod form validation")}
                    />
                    <ThreadChip
                      label="Tailwind Dark Mode"
                      onClick={() => handleChipClick("Add Tailwind dark mode classes and theme switcher hook")}
                    />
                    <ThreadChip
                      label="Zustand Store"
                      onClick={() => handleChipClick("Add Zustand state store for client-side state management")}
                    />
                    <ThreadChip
                      label="API Route Handler"
                      onClick={() => handleChipClick("Add Next.js app router route.ts handler with GET/POST support")}
                    />
                  </>
                ) : (
                  <>
                    <ThreadChip
                      label="Unit Tests"
                      onClick={() => handleChipClick(`Add comprehensive unit tests for this ${langName} implementation`)}
                    />
                    <ThreadChip
                      label="Error Handling"
                      onClick={() => handleChipClick(`Add robust error handling and custom exception/result types in ${langName}`)}
                    />
                    <ThreadChip
                      label="Optimize Performance"
                      onClick={() => handleChipClick(`Refactor this ${langName} code for maximum performance and zero redundant allocations`)}
                    />
                    <ThreadChip
                      label="Docstrings & Types"
                      onClick={() => handleChipClick(`Add comprehensive docstrings, type annotations, and usage examples`)}
                    />
                  </>
                )}
              </div>
            </div>

            {/* Thread Composer Input */}
            <form onSubmit={handleSendThreadMessage} className="border-t border-white/[0.08] bg-[#0c1322] p-2.5 shrink-0">
              <div className="relative flex items-center rounded-xl border border-white/15 bg-white/[0.05] focus-within:border-teal-core transition">
                <input
                  type="text"
                  value={threadInput}
                  onChange={(e) => setThreadInput(e.target.value)}
                  placeholder="Ask a follow-up about this project… (↵ Enter)"
                  disabled={sessionBusy}
                  className="w-full bg-transparent px-3 py-2 text-xs text-white placeholder:text-slate-400 focus:outline-none disabled:opacity-50"
                />
                <button
                  type="submit"
                  disabled={!threadInput.trim() || sessionBusy}
                  className="spring-press flex h-8 w-8 min-h-[32px] min-w-[32px] items-center justify-center rounded-lg bg-teal-core text-white mr-1.5 disabled:opacity-30 disabled:pointer-events-none hover:brightness-110 transition"
                  title="Send follow-up"
                >
                  {sessionBusy ? <Spinner /> : <span>↑</span>}
                </button>
              </div>
            </form>
          </div>
        </div>
      </div>
    </div>
  );
}

function ThreadChip({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="spring-press flex shrink-0 items-center rounded-full border border-white/10 bg-white/[0.06] px-2.5 py-1 text-[10.5px] font-medium text-slate-300 hover:border-teal-core/50 hover:bg-teal-core/15 hover:text-white transition whitespace-nowrap"
    >
      <span>{label}</span>
    </button>
  );
}

function EyeGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M1.5 8C2.8 4.7 5.2 3 8 3s5.2 1.7 6.5 5c-1.3 3.3-3.7 5-6.5 5s-5.2-1.7-6.5-5Z"
        stroke="currentColor"
        strokeWidth="1.3"
      />
      <circle cx="8" cy="8" r="2.2" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

function CodeGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="m5.5 4.5-3.5 3.5 3.5 3.5m5-7 3.5 3.5-3.5 3.5"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function RefreshGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M2.5 8a5.5 5.5 0 1 0 1.2-3.4M2.5 3.5v3.5h3.5"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CopyGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="5" y="5" width="8.5" height="8.5" rx="2" stroke="currentColor" strokeWidth="1.3" />
      <path d="M3.5 11H3a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1h7a1 1 0 0 1 1 1v0.5" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

function PopoutGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M7 3H3a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V9M10 2h4v4M8 8l6-6" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function DownloadGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M8 2.5v8m0 0 3-3m-3 3-3-3M2.5 13.5h11" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function ExpandGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M2.5 6V2.5H6m4 0h3.5V6m0 4v3.5H10m-4 0H2.5V10" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function CompressGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M5.5 2.5v3H2.5m8-3v3h3m-3 8v-3h3m-8 3v-3H2.5" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function CloseGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="m3.5 3.5 9 9m0-9-9 9" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  );
}
