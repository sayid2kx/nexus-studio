"use client";

// One store, every envelope. Mirrors chat.rs event semantics.

import { create } from "zustand";
import { isBuildMode, saveConversationIntent } from "@/lib/modes";
import { api } from "./api";
import { inferToastTone, type ToastTone } from "./errors";
import { sounds } from "./sound";
import {
  applyCanvasDiff,
  extractCodexArtifact,
  stripCanvasDiff,
  type CodexArtifact,
  type CodexVersion,
  type ProjectFile,
  parseProjectFiles,
  normalizeLanguage,
} from "./codex";
import type {
  Envelope, HistoryItem, MessageItem, PermissionRequestWire,
  QuestionRequestWire, SessionState, ToolCallEntry, WelcomeInfo,
} from "@/types/wire";

export type ConnState = "connecting" | "live" | "reconnecting";
export type LeftPanelTab = "sessions" | "files" | "git" | "tasks" | "security" | "stats";
export type SidePanelTab = LeftPanelTab | "canvas";

export const DEFAULT_PANEL_WIDTHS: Record<LeftPanelTab, number> = {
  sessions: 300,
  files: 320,
  git: 350,
  tasks: 320,
  security: 360,
  stats: 320,
};

const PANEL_WIDTHS_STORAGE_KEY = "nexus:panel-widths";

function safeViewportWidth(viewportWidth?: number): number {
  if (typeof viewportWidth === "number" && Number.isFinite(viewportWidth) && viewportWidth > 0) {
    return viewportWidth;
  }
  if (
    typeof window !== "undefined" &&
    typeof window.innerWidth === "number" &&
    Number.isFinite(window.innerWidth) &&
    window.innerWidth > 0
  ) {
    return window.innerWidth;
  }
  return 1440;
}

export function maxLeftPanelWidth(viewportWidth?: number): number {
  const vw = safeViewportWidth(viewportWidth);
  return Math.max(240, Math.floor(vw * 0.4));
}

export function clampLeftPanelWidth(width: number, viewportWidth?: number): number {
  const safeWidth = typeof width === "number" && Number.isFinite(width) ? width : 320;
  return Math.round(Math.min(Math.max(safeWidth, 240), maxLeftPanelWidth(viewportWidth)));
}

function readSavedPanelWidths(): Record<LeftPanelTab, number> {
  const base = { ...DEFAULT_PANEL_WIDTHS };
  if (typeof window === "undefined") return base;
  try {
    const raw = window.localStorage.getItem(PANEL_WIDTHS_STORAGE_KEY);
    if (!raw) return base;
    const parsed = JSON.parse(raw) as Partial<Record<LeftPanelTab, unknown>>;
    (Object.keys(base) as LeftPanelTab[]).forEach((tab) => {
      const val = parsed[tab];
      if (typeof val === "number" && Number.isFinite(val)) {
        base[tab] = Math.round(Math.max(val, 240));
      }
    });
  } catch {
    // Ignore storage read errors.
  }
  return base;
}

function savePanelWidths(widths: Record<LeftPanelTab, number>): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(PANEL_WIDTHS_STORAGE_KEY, JSON.stringify(widths));
  } catch {
    // Ignore storage write errors.
  }
}

interface CanvasEditBase {
  requestId: string;
  code: string;
  title: string;
  language: string;
  canPreview: boolean;
  files: ProjectFile[];
  activePath: string | null;
  isProject?: boolean;
  projectType?: CodexVersion["projectType"];
}

type SavedCanvasSnapshot = CodexArtifact & { version: number };

function canvasSnapshotKey(sessionId: string): string {
  return `nexus:canvas:${sessionId}`;
}

function readCanvasSnapshot(sessionId: string): SavedCanvasSnapshot | null {
  if (typeof window === "undefined") return null;
  try {
    const raw = window.localStorage.getItem(canvasSnapshotKey(sessionId));
    if (!raw) return null;
    const saved = JSON.parse(raw) as Partial<SavedCanvasSnapshot>;
    if (typeof saved.code !== "string" || typeof saved.title !== "string" || typeof saved.language !== "string") return null;
    if (!Array.isArray(saved.files) || !saved.files.every((file) =>
      typeof file?.path === "string" && typeof file?.name === "string" &&
      typeof file?.language === "string" && typeof file?.content === "string"
    )) return null;
    return {
      code: saved.code,
      title: saved.title,
      language: saved.language,
      isComplete: saved.isComplete ?? true,
      canPreview: saved.canPreview ?? saved.language === "html",
      isProject: saved.isProject,
      projectType: saved.projectType,
      files: saved.files,
      version: typeof saved.version === "number" && Number.isInteger(saved.version) && saved.version > 0
        ? saved.version
        : 1,
    };
  } catch {
    return null;
  }
}

function saveCanvasSnapshot(sessionId: string | undefined, artifact: CodexArtifact, version: number): void {
  if (!sessionId || typeof window === "undefined") return;
  try {
    window.localStorage.setItem(canvasSnapshotKey(sessionId), JSON.stringify({ ...artifact, version }));
  } catch {
    // Storage can be unavailable or full; the session transcript remains the fallback.
  }
}

// ─────────────────────────────────────────────
// Stream delta batching
// ─────────────────────────────────────────────
// One envelope per token re-renders the whole markdown draft (parse + syntax
// highlighting) dozens of times a second. Coalesce deltas into one commit per
// short window; every non-delta envelope flushes first, so ordering — and the
// transcript's append-only contract — is preserved.
const FLUSH_MS = 50;
// The codex artifact scan walks the whole draft with several global regexes;
// during a long generation that is O(draft) work 20×/s. Throttle it while
// streaming (the preview may lag half a second), but always scan when a fence
// just closed or on the forced flush that precedes a non-delta envelope.
const ARTIFACT_SCAN_MS = 500;
let pendingDraft = "";
let pendingThought = "";
let flushTimer: ReturnType<typeof setTimeout> | null = null;
let lastArtifactScan = 0;

function canvasRatioForWidth(width: number): number {
  const viewportWidth = safeViewportWidth();
  return Math.min(0.7, Math.max(0.5, width / viewportWidth));
}

function flushDeltas(force = false): void {
  if (flushTimer !== null) {
    clearTimeout(flushTimer);
    flushTimer = null;
  }
  if (!pendingDraft && !pendingThought) return;
  if (useNexus.getState().stopping) {
    pendingDraft = "";
    pendingThought = "";
    return;
  }
  const draft = pendingDraft;
  const thought = pendingThought;
  pendingDraft = "";
  pendingThought = "";
  useNexus.setState((st) => {
    const nextDraft = draft ? st.draft + draft : st.draft;
    let codexUpdate = {};
    const shouldCheck = !st.canvasEditBase && isBuildMode(st.session?.mode ?? "code") && (st.pendingCodexAutoOpen || st.codexOpen);
    const now = Date.now();
    // A fence that just closed means the artifact shape may have changed:
    // scan immediately. Otherwise throttle the O(draft) scan while streaming.
    const fenceClosed = nextDraft.trimEnd().endsWith("```");
    if (shouldCheck && (force || fenceClosed || now - lastArtifactScan >= ARTIFACT_SCAN_MS)) {
      lastArtifactScan = now;
      const artifact = extractCodexArtifact(nextDraft);
      if (artifact && artifact.code) {
        const parsedFiles = artifact.files || parseProjectFiles(artifact.code, artifact.language);
        codexUpdate = {
          codexOpen: true,
          ...(!st.codexOpen ? { sidePanelTab: null } : {}),
          codexCode: artifact.code,
          codexTitle: artifact.title,
          codexLanguage: artifact.language,
          codexCanPreview: artifact.canPreview,
          codexFiles: parsedFiles,
          ...(artifact.canPreview ? {} : { codexView: "code" as const }),
        };
      }
    }
    return {
      draft: nextDraft,
      thought: thought ? st.thought + thought : st.thought,
      ...codexUpdate,
    };
  });
}

function queueDelta(kind: "draft" | "thought", text: string): void {
  if (kind === "draft") pendingDraft += text;
  else pendingThought += text;
  if (flushTimer === null) flushTimer = setTimeout(flushDeltas, FLUSH_MS);
}

/** A server snapshot supersedes anything still buffered locally. */
function discardDeltas(): void {
  pendingDraft = "";
  pendingThought = "";
  if (flushTimer !== null) {
    clearTimeout(flushTimer);
    flushTimer = null;
  }
}

interface NexusState {
  conn: ConnState;
  session: SessionState | null;
  welcome: WelcomeInfo | null;
  /** draft of the streaming assistant turn (idless until committed) */
  draft: string;
  thought: string;
  thinking: boolean;
  stopping: boolean;
  liveTools: ToolCallEntry[];
  permission: PermissionRequestWire | null;
  question: QuestionRequestWire | null;
  /** transient UI notification — auto-cleared (paused while hovered/focused) */
  toast: string | null;
  toastTone: ToastTone;
  /** chats vault (sessions sheet) — opened via /sessions, the rail, or ⌘L */
  vault: boolean;
  /** unified left side panel: closed by default, slides in beside the rail */
  sidePanelTab: LeftPanelTab | null;
  sidePanelWidth: number;
  panelWidths: Record<LeftPanelTab, number>;
  panelWidthsHydrated: boolean;
  canvasWidthRatio: number;
  railPinned: boolean;
  setRailPinned(pinned: boolean): void;
  openSidePanel(tab: SidePanelTab): void;
  closeSidePanel(): void;
  setSidePanelWidth(width: number): void;
  setCanvasWidthRatio(ratio: number): void;
  /** Main-area workspace file preview */
  previewFilePath: string | null;
  previewFileSize: number | null;
  previewFromFilesPanel: boolean;
  openFilePreview(path: string, size?: number | null, fromFilesPanel?: boolean): void;
  closeFilePreview(): void;
  /** left dock: sidebar with chats, search filter, tools — toggleable via ⌘B or expand/collapse buttons */
  sidebarOpen: boolean;
  setSidebarOpen(open: boolean): void;
  toggleSidebar(): void;
  /** right dock: workspace panel — todos, goal, transcript search */
  workspacePanelOpen: boolean;
  setWorkspacePanelOpen(open: boolean): void;
  exportModalOpen: boolean;
  statsModalOpen: boolean;
  fileExplorerOpen: boolean;
  templatesModalOpen: boolean;
  shortcutsModalOpen: boolean;
  searchBarOpen: boolean;
  scratchpadOpen: boolean;
  gitModalOpen: boolean;
  computeModalOpen: boolean;
  setComputeModalOpen(open: boolean): void;
  paletteOpen: boolean;
  setPaletteOpen(open: boolean): void;
  authRequired: boolean;
  setAuthRequired(open: boolean): void;
  /** Cognitive Router state */
  routerMode: "auto" | "fast" | "deep" | "codex" | "chart";
  setRouterMode(mode: "auto" | "fast" | "deep" | "codex" | "chart"): void;
  /** Responsive mobile active tab ("chat" | "codex") */
  mobileTab: "chat" | "codex";
  setMobileTab(tab: "chat" | "codex"): void;
  /** Dual-pane draggable split width percentage (25 to 75) */
  splitRatio: number;
  setSplitRatio(ratio: number): void;
  /** Build Canvas workspace state */
  codexOpen: boolean;
  codexCode: string;
  codexTitle: string;
  codexLanguage: string;
  codexCanPreview: boolean;
  codexView: "preview" | "code";
  codexViewport: "desktop" | "tablet" | "mobile";
  codexVersions: CodexVersion[];
  codexVersionIndex: number;
  codexFullscreen: boolean;
  pendingCodexAutoOpen: boolean;
  canvasEditBase: CanvasEditBase | null;
  codexFiles: ProjectFile[];
  codexActiveFileIndex: number;
  setConn(c: ConnState): void;
  setToast(t: string | null, tone?: ToastTone): void;
  setVault(v: boolean): void;
  setExportModalOpen(open: boolean): void;
  setStatsModalOpen(open: boolean): void;
  setFileExplorerOpen(open: boolean): void;
  setTemplatesModalOpen(open: boolean): void;
  setShortcutsModalOpen(open: boolean): void;
  setSearchBarOpen(open: boolean): void;
  setScratchpadOpen(open: boolean): void;
  setGitModalOpen(open: boolean): void;
  setCodexOpen(open: boolean): void;
  setCodexCode(code: string, title?: string, language?: string, canPreview?: boolean, files?: ProjectFile[]): void;
  setCodexView(view: "preview" | "code"): void;
  setCodexViewport(vp: "desktop" | "tablet" | "mobile"): void;
  setCodexVersionIndex(index: number): void;
  setCodexFullscreen(fs: boolean): void;
  setPendingCodexAutoOpen(pending: boolean): void;
  setCodexFiles(files: ProjectFile[]): void;
  setCodexActiveFileIndex(idx: number): void;
  updateCodexActiveFileContent(content: string): void;
  saveCodexRevision(newContent: string, revisionTitle?: string): void;
  sendCanvasFollowup(prompt: string): Promise<void>;
  closeCodex(): void;
  toggleMessagePin(id: string): void;
  requestStop(): Promise<void>;
  applyEnvelope(e: Envelope): void;
  patchSession(s: Partial<SessionState>): void;
}

export const useNexus = create<NexusState>((set, get) => ({
  conn: "connecting",
  session: null,
  welcome: null,
  draft: "",
  thought: "",
  thinking: false,
  stopping: false,
  liveTools: [],
  permission: null,
  question: null,
  toast: null,
  toastTone: "info",
  vault: false,
  sidePanelTab: null,
  sidePanelWidth: DEFAULT_PANEL_WIDTHS.sessions,
  panelWidths: { ...DEFAULT_PANEL_WIDTHS },
  panelWidthsHydrated: false,
  canvasWidthRatio: 0.5,
  railPinned: false,
  setRailPinned: (railPinned) => set({ railPinned, sidebarOpen: railPinned }),
  openSidePanel: (tab) =>
    set((s) => {
      if (tab === "canvas") {
        if (!isBuildMode(s.session?.mode ?? "code")) return s;
        return {
          codexOpen: true,
          codexFullscreen: false,
          sidePanelTab: null,
        };
      }
      const widths = s.panelWidthsHydrated ? s.panelWidths : readSavedPanelWidths();
      const targetWidth = clampLeftPanelWidth(widths[tab] ?? DEFAULT_PANEL_WIDTHS[tab]);
      return {
        sidePanelTab: tab,
        sidePanelWidth: targetWidth,
        panelWidths: widths,
        panelWidthsHydrated: true,
      };
    }),
  closeSidePanel: () =>
    set({
      sidePanelTab: null,
    }),
  setSidePanelWidth: (w) =>
    set((s) => {
      if (!s.sidePanelTab) {
        if (s.codexOpen) {
          return { canvasWidthRatio: canvasRatioForWidth(w) };
        }
        return s;
      }
      const clamped = clampLeftPanelWidth(w);
      const nextWidths = { ...s.panelWidths, [s.sidePanelTab]: clamped };
      savePanelWidths(nextWidths);
      return {
        sidePanelWidth: clamped,
        panelWidths: nextWidths,
        panelWidthsHydrated: true,
      };
    }),
  setCanvasWidthRatio: (ratio) =>
    set({ canvasWidthRatio: Math.min(0.7, Math.max(0.5, ratio)) }),
  previewFilePath: null,
  previewFileSize: null,
  previewFromFilesPanel: false,
  openFilePreview: (path, size = null, fromFilesPanel = false) =>
    set({
      previewFilePath: path,
      previewFileSize: size,
      previewFromFilesPanel: fromFilesPanel,
    }),
  closeFilePreview: () =>
    set({
      previewFilePath: null,
      previewFileSize: null,
      previewFromFilesPanel: false,
    }),
  sidebarOpen: true,
  workspacePanelOpen: false,
  exportModalOpen: false,
  statsModalOpen: false,
  fileExplorerOpen: false,
  templatesModalOpen: false,
  shortcutsModalOpen: false,
  searchBarOpen: false,
  scratchpadOpen: false,
  gitModalOpen: false,
  computeModalOpen: false,
  paletteOpen: false,
  authRequired: false,
  routerMode: "auto",
  mobileTab: "chat",
  splitRatio: 50,
  codexOpen: false,
  codexCode: "",
  codexTitle: "Interactive Web Canvas",
  codexLanguage: "html",
  codexCanPreview: true,
  codexView: "preview",
  codexViewport: "desktop",
  codexVersions: [],
  codexVersionIndex: 0,
  codexFullscreen: false,
  pendingCodexAutoOpen: false,
  canvasEditBase: null,
  codexFiles: [],
  codexActiveFileIndex: 0,

  setRouterMode: (routerMode) => set({ routerMode }),
  setMobileTab: (mobileTab) => set({ mobileTab }),
  setSplitRatio: (splitRatio) => set({ splitRatio: Math.min(Math.max(splitRatio, 25), 75) }),
  setConn: (conn) => set({ conn }),
  setToast: (toast, tone) =>
    set({
      toast,
      toastTone: toast ? (tone ?? inferToastTone(toast)) : "info",
    }),
  setVault: (vault) => set({ vault }),
  setSidebarOpen: (sidebarOpen) => set({ sidebarOpen, railPinned: sidebarOpen }),
  toggleSidebar: () =>
    set((state) => {
      const next = !state.railPinned;
      return { railPinned: next, sidebarOpen: next };
    }),
  setWorkspacePanelOpen: (workspacePanelOpen) => set({ workspacePanelOpen }),
  setExportModalOpen: (exportModalOpen) => set({ exportModalOpen }),
  setStatsModalOpen: (statsModalOpen) => set({ statsModalOpen }),
  setFileExplorerOpen: (fileExplorerOpen) => set({ fileExplorerOpen }),
  setTemplatesModalOpen: (templatesModalOpen) => set({ templatesModalOpen }),
  setShortcutsModalOpen: (shortcutsModalOpen) => set({ shortcutsModalOpen }),
  setSearchBarOpen: (searchBarOpen) => set({ searchBarOpen }),
  setScratchpadOpen: (scratchpadOpen) => set({ scratchpadOpen }),
  setGitModalOpen: (gitModalOpen) => set({ gitModalOpen }),
  setComputeModalOpen: (computeModalOpen) => set({ computeModalOpen }),
  setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
  setAuthRequired: (authRequired) => set({ authRequired }),
  setCodexOpen: (codexOpen) =>
    set((s) => {
      if (codexOpen && !isBuildMode(s.session?.mode ?? "code")) return s;
      return {
        codexOpen,
        codexFullscreen: codexOpen ? s.codexFullscreen : false,
        pendingCodexAutoOpen: codexOpen ? s.pendingCodexAutoOpen : false,
        ...(codexOpen && !s.codexOpen ? { sidePanelTab: null } : {}),
      };
    }),
  setCodexFiles: (codexFiles) => set({ codexFiles }),
  setCodexActiveFileIndex: (codexActiveFileIndex) => set({ codexActiveFileIndex }),
  updateCodexActiveFileContent: (newContent) =>
    set((st) => {
      const files = st.codexFiles.length > 0 ? [...st.codexFiles] : [{
        name: st.codexLanguage === "html" ? "index.html" : "main",
        path: st.codexLanguage === "html" ? "index.html" : "main",
        language: st.codexLanguage,
        content: newContent,
      }];
      const idx = st.codexActiveFileIndex;
      if (files[idx]) {
        files[idx] = { ...files[idx], content: newContent };
      }
      return {
        codexFiles: files,
        codexCode: idx === 0 ? newContent : st.codexCode,
      };
    }),
  saveCodexRevision: (newContent, revisionTitle) =>
    set((st) => {
      const files = st.codexFiles.length > 0 ? [...st.codexFiles] : [{
        name: st.codexLanguage === "html" ? "index.html" : "main",
        path: st.codexLanguage === "html" ? "index.html" : "main",
        language: st.codexLanguage,
        content: newContent,
      }];
      const idx = st.codexActiveFileIndex;
      if (files[idx]) {
        files[idx] = { ...files[idx], content: newContent };
      }
      const versions = [...st.codexVersions];
      const newVer: CodexVersion = {
        id: `v${versions.length + 1}-${Date.now()}`,
        version: versions.length + 1,
        title: revisionTitle || `Edit: ${files[idx]?.name || "code"}`,
        code: idx === 0 ? newContent : st.codexCode,
        language: st.codexLanguage,
        canPreview: st.codexCanPreview,
        files,
        timestamp: Date.now(),
      };
      return {
        codexFiles: files,
        codexCode: idx === 0 ? newContent : st.codexCode,
        codexVersions: [...versions, newVer],
        codexVersionIndex: versions.length,
      };
    }),
  sendCanvasFollowup: async (prompt: string) => {
    const st = get();
    if (!prompt.trim() || !st.codexCode.trim()) return;
    const files = (st.codexFiles.length > 0
      ? st.codexFiles
      : parseProjectFiles(st.codexCode, st.codexLanguage)).map((file) => ({ ...file }));
    const activeVersion = st.codexVersions[st.codexVersionIndex];
    const requestId = `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    const editBase: CanvasEditBase = {
      requestId,
      code: st.codexCode,
      title: st.codexTitle,
      language: st.codexLanguage,
      canPreview: st.codexCanPreview,
      files,
      activePath: files[st.codexActiveFileIndex]?.path ?? null,
      isProject: activeVersion?.isProject,
      projectType: activeVersion?.projectType,
    };
    const searchStart = `${"<".repeat(7)} SEARCH`;
    const editSeparator = "=".repeat(7);
    const replaceEnd = `${">".repeat(7)} REPLACE`;
    const createStart = `${"<".repeat(7)} CREATE`;
    const createEnd = `${">".repeat(7)} CREATE`;
    const deleteStart = `${"<".repeat(7)} DELETE`;
    const deleteEnd = `${">".repeat(7)} DELETE`;
    const turnContext = `CANVAS ITERATION — CURRENT ARTIFACT
Title: ${editBase.title}
Revision: ${activeVersion?.version ?? st.codexVersions.length}
Primary language: ${editBase.language}

Requirements and implementation workflow:
1. Derive up to three concrete acceptance criteria from the requested user flow.
2. Locate only the relevant UI, state, and event handlers plus their direct dependencies. Do not audit unrelated sections, read every line, or count line numbers. Expand the inspection only if a concrete dependency requires it.
3. Make the smallest complete multi-line edits that meet the criteria. Preserve unrelated content and working interactions. A full redesign still edits the supplied files in place.

Output contract:
- Briefly state the requirements and how the change addresses them, then provide exactly one fenced canvas-edit block.
- Format each edit exactly like this:
FILE: <exact path>
${searchStart}
exact existing text
${editSeparator}
replacement text
${replaceEnd}
- Keep each search small and unique; add nearby context only when needed. For a new file, use CREATE markers around its contents: ${createStart}, then the full new file, then ${createEnd}. To remove a file, use the empty pair ${deleteStart} and ${deleteEnd}.
- Do not emit complete file contents, unified-diff line numbers, or repeated validation narration. If no change is needed, say so briefly and omit the edit block.

Current files (read-only base for the patch):
${files.map((file) => `<canvas_file path="${file.path}" language="${file.language}">\n${file.content}\n</canvas_file>`).join("\n\n")}`;
    set({ canvasEditBase: editBase });
    try {
      await api.message(prompt.trim(), { turnContext });
    } catch (err: unknown) {
      const errMsg = err instanceof Error ? err.message : String(err);
      if (get().canvasEditBase?.requestId === requestId) set({ canvasEditBase: null });
      pushToast(`Failed to send Canvas update: ${errMsg}`);
    }
  },
  setCodexCode: (code, title, language = "html", canPreview, files) =>
    set((st) => {
      const normLang = normalizeLanguage(language);
      const cleanTitle = title || st.codexTitle || "Interactive Workspace";
      const isHtml = normLang === "html";
      const actualCanPreview = canPreview !== undefined ? canPreview : isHtml;
      const parsedFiles = files && files.length > 0 ? files : parseProjectFiles(code, normLang);
      const versions = [...st.codexVersions];
      const isNew = versions.length === 0 || versions[versions.length - 1].code !== code;
      let nextVersions = versions;
      let nextIndex = st.codexVersionIndex;
      if (isNew && code.trim()) {
        const newVer: CodexVersion = {
          id: `v${versions.length + 1}-${Date.now()}`,
          version: versions.length + 1,
          title: cleanTitle,
          code,
          language: normLang,
          canPreview: actualCanPreview,
          files: parsedFiles,
          timestamp: Date.now(),
        };
        nextVersions = [...versions, newVer];
        nextIndex = nextVersions.length - 1;
      }
      return {
        codexCode: code,
        codexTitle: cleanTitle,
        codexLanguage: normLang,
        codexCanPreview: actualCanPreview,
        codexFiles: parsedFiles,
        codexActiveFileIndex: 0,
        codexVersions: nextVersions,
        codexVersionIndex: nextIndex,
        ...(!actualCanPreview ? { codexView: "code" as const } : {}),
      };
    }),
  setCodexView: (codexView) => set({ codexView }),
  setCodexViewport: (codexViewport) => set({ codexViewport }),
  setCodexVersionIndex: (index) =>
    set((st) => {
      const v = st.codexVersions[index];
      if (!v) return { codexVersionIndex: index };
      const parsedFiles = v.files && v.files.length > 0 ? v.files : parseProjectFiles(v.code, v.language || st.codexLanguage);
      return {
        codexVersionIndex: index,
        codexCode: v.code,
        codexTitle: v.title,
        codexLanguage: v.language || st.codexLanguage,
        codexCanPreview: v.canPreview !== undefined ? v.canPreview : (v.language === "html"),
        codexFiles: parsedFiles,
        codexActiveFileIndex: 0,
      };
    }),
  setCodexFullscreen: (codexFullscreen) => set({ codexFullscreen }),
  setPendingCodexAutoOpen: (pendingCodexAutoOpen) => set({ pendingCodexAutoOpen }),
  closeCodex: () => set({
    codexOpen: false,
    codexFullscreen: false,
    pendingCodexAutoOpen: false,
  }),
  toggleMessagePin: (id) =>
    set((st) => {
      if (!st.session) return st;
      const history = st.session.history.map((m) =>
        m.id === id ? { ...m, isPinned: !m.isPinned } : m
      );
      return { session: { ...st.session, history } };
    }),

  patchSession: (s) =>
    set((st) => {
      if (s.mode && st.session?.sessionId) {
        saveConversationIntent(st.session.sessionId, s.mode);
      }
      const leavesBuild = s.mode !== undefined && !isBuildMode(s.mode);
      const closesCanvas = leavesBuild && st.codexOpen;
      return {
        session: st.session ? { ...st.session, ...s } : st.session,
        ...(closesCanvas ? {
          codexOpen: false,
          codexFullscreen: false,
          pendingCodexAutoOpen: false,
          canvasEditBase: null,
        } : {}),
      };
    }),

  requestStop: async () => {
    discardDeltas();
    set({
      stopping: true,
      thinking: false,
      pendingCodexAutoOpen: false,
      permission: null,
      question: null,
    });
    const timer =
      typeof window !== "undefined"
        ? window.setTimeout(() => {
            if (useNexus.getState().stopping) {
              void resyncState().catch(() => undefined);
            }
          }, 1200)
        : null;
    try {
      await api.cancel();
    } catch (err: unknown) {
      if (timer !== null) clearTimeout(timer);
      set({ stopping: false });
      pushToast(err instanceof Error ? err.message : String(err));
      void resyncState().catch(() => undefined);
    }
  },

  applyEnvelope: (e) => {
    // Deltas are buffered; anything else is a barrier and must see them
    // applied first (a commit clears the draft, a reset replaces it, …).
    const delta = e.type === "streamDelta" || e.type === "thoughtDelta";
    if (!delta) flushDeltas(true);
    const st = get();
    const s = st.session;
    switch (e.type) {
      case "busy":
        if (s) {
          set({
            session: { ...s, busy: e.busy, ...(e.busy ? {} : { planRunning: false }) },
            ...(e.busy ? {} : { stopping: false }),
          });
        } else if (!e.busy) {
          set({ stopping: false });
        }
        break;
      case "state": {
        const state = stripTag(e as unknown as SessionState & { type: string });
        const sameSession = s?.sessionId === state.sessionId;
        const history = sameSession ? mergeHistory(s.history, state.history) : state.history;
        const historyBefore = sameSession
          ? Math.min(s.historyBefore, state.historyBefore)
          : state.historyBefore;
        // Empty session → hero. The bare snapshot carries no welcome item
        // (the server only embeds one in historyBatch/sessionStarted), and
        // resyncs after /new or a reconnect used to wipe the hero
        // mid-flight — so synthesize it from the snapshot fields and keep
        // any richer welcome the server already sent.
        const empty = history.length === 0;
        const welcome = empty
          ? (sameSession ? st.welcome : null) ?? synthesizeWelcome(state)
          : null;
        // The snapshot carries the in-flight turn (`liveDraft`/`liveThought`/
        // `liveTools`) because SSE has no replay. Prefer it when this tab has
        // not been watching the turn (fresh tab, reload); otherwise keep the
        // local copy, which is strictly further along and cannot rewind.
        const isActive = Boolean(state.busy || state.planRunning || state.goal?.status === "running");
        const leavesBuild = !isBuildMode(state.mode);
        const closesCanvas = leavesBuild && st.codexOpen;
        const watched = sameSession && (st.draft.length > 0 || st.liveTools.length > 0);
        const draft = isActive
          ? st.stopping
            ? st.draft
            : watched
              ? st.draft
              : state.liveDraft ?? ""
          : "";
        const thought = isActive
          ? st.stopping
            ? st.thought
            : watched
              ? st.thought
              : state.liveThought ?? ""
          : "";
        const liveTools = isActive ? (watched ? st.liveTools : state.liveTools ?? []) : [];
        const awaitingUser = !!(st.permission || st.question);
        const restoredArt = (!st.codexCode || !sameSession)
          ? readCanvasSnapshot(state.sessionId) ?? findLatestCodexInHistory(history)
          : null;
        const restoredVersion = restoredArt && "version" in restoredArt && typeof restoredArt.version === "number"
          ? restoredArt.version
          : 1;
        const codexRestore = restoredArt ? {
          codexCode: restoredArt.code,
          codexTitle: restoredArt.title,
          codexLanguage: restoredArt.language || "html",
          codexCanPreview: restoredArt.canPreview !== undefined ? restoredArt.canPreview : (restoredArt.language === "html"),
          codexFiles: restoredArt.files || parseProjectFiles(restoredArt.code, restoredArt.language || "html"),
          codexActiveFileIndex: 0,
          codexVersions: [{
            id: `v${restoredVersion}-${Date.now()}`,
            version: restoredVersion,
            title: restoredArt.title,
            code: restoredArt.code,
            language: restoredArt.language || "html",
            canPreview: restoredArt.canPreview !== undefined ? restoredArt.canPreview : (restoredArt.language === "html"),
            isProject: restoredArt.isProject,
            projectType: restoredArt.projectType,
            files: restoredArt.files || parseProjectFiles(restoredArt.code, restoredArt.language || "html"),
            timestamp: Date.now(),
          }],
          codexVersionIndex: 0,
        } : {};
        set({
          session: {
            ...state,
            history,
            historyBefore,
            historyHasMore: historyBefore > 0 &&
              (sameSession ? s.historyHasMore && state.historyHasMore : state.historyHasMore),
          },
          welcome,
          draft,
          thought,
          thinking: isActive && !st.stopping && !draft && !awaitingUser,
          stopping: isActive ? st.stopping : false,
          liveTools,
          // The snapshot is authoritative for prompts parked server-side:
          // re-attach them for fresh tabs, clear them once resolved.
          permission: state.pendingPermission ?? null,
          question: state.pendingQuestion ?? null,
          ...(!sameSession ? { canvasEditBase: null } : {}),
          ...(closesCanvas ? {
            codexOpen: false,
            codexFullscreen: false,
            pendingCodexAutoOpen: false,
            canvasEditBase: null,
          } : {}),
          ...codexRestore,
        });
        discardDeltas();
        break;
      }
      case "sessionReset":
        discardDeltas();
        set({
          session: s ? {
            ...s,
            history: [],
            historyBefore: 0,
            historyHasMore: false,
            todos: [],
            pendingPlan: undefined,
            goal: null,
          } : null,
          welcome: null,
          draft: "",
          thought: "",
          thinking: false,
          stopping: false,
          liveTools: [],
          previewFilePath: null,
          previewFileSize: null,
          previewFromFilesPanel: false,
          codexOpen: false,
          codexCode: "",
          codexTitle: "Interactive Workspace",
          codexVersions: [],
          codexVersionIndex: 0,
          codexFullscreen: false,
          pendingCodexAutoOpen: false,
          canvasEditBase: null,
          codexFiles: [],
          codexActiveFileIndex: 0,
        });
        break;
      case "sessionStarted":
        discardDeltas();
        // Fresh/loaded session: the interactive surface resets here — but
        // the transcript does NOT. The server's load flow publishes
        // reset → historyBatch → started, so clearing at `started` would
        // erase the restored transcript right after it lands; `/new` flows
        // clear via the preceding `sessionReset`. Only the welcome chip
        // (and plan) ride on this envelope.
        set({
          session: s ? { ...s, todos: [], pendingPlan: undefined, goal: null } : s,
          welcome: e.welcome,
          draft: "",
          thought: "",
          thinking: false,
          stopping: false,
          liveTools: [],
          canvasEditBase: null,
        });
        break;
      case "historyBatch": {
        discardDeltas();
        const batchHistory = historyOnly(e.items);
        const restoredArt = (!st.codexCode || s?.sessionId !== e.sessionId)
          ? readCanvasSnapshot(e.sessionId) ?? findLatestCodexInHistory(batchHistory)
          : null;
        const restoredVersion = restoredArt && "version" in restoredArt && typeof restoredArt.version === "number"
          ? restoredArt.version
          : 1;
        const codexRestore = restoredArt ? {
          codexCode: restoredArt.code,
          codexTitle: restoredArt.title,
          codexLanguage: restoredArt.language || "html",
          codexCanPreview: restoredArt.canPreview !== undefined ? restoredArt.canPreview : (restoredArt.language === "html"),
          codexFiles: restoredArt.files || parseProjectFiles(restoredArt.code, restoredArt.language || "html"),
          codexActiveFileIndex: 0,
          codexVersions: [{
            id: `v${restoredVersion}-${Date.now()}`,
            version: restoredVersion,
            title: restoredArt.title,
            code: restoredArt.code,
            language: restoredArt.language || "html",
            canPreview: restoredArt.canPreview !== undefined ? restoredArt.canPreview : (restoredArt.language === "html"),
            isProject: restoredArt.isProject,
            projectType: restoredArt.projectType,
            files: restoredArt.files || parseProjectFiles(restoredArt.code, restoredArt.language || "html"),
            timestamp: Date.now(),
          }],
          codexVersionIndex: 0,
        } : {};
        set({
            session: s ? {
              ...s,
              sessionId: e.sessionId,
              history: batchHistory,
              historyBefore: e.before,
              historyHasMore: e.hasMore,
            } : s,
            welcome: welcomeOf(e.items) ?? st.welcome,
            draft: "", thought: "", thinking: false, liveTools: [],
            ...codexRestore,
        });
        break;
      }
      case "historyCommitted": {
        discardDeltas();
        if (e.item.type === "welcome") { set({ welcome: stripTag(e.item) }); break; }
        if (e.item.role !== "assistant") {
          const clearsLive =
            e.item.role === "system" &&
            (e.item.content.includes("Response stopped") ||
              e.item.content.startsWith("**Error:"));
          set({
            session: s ? { ...s, history: appendHistory(s.history, e.item) } : s,
            ...(clearsLive
              ? { stopping: false, thinking: false, draft: "", thought: "", liveTools: [], canvasEditBase: null }
              : {}),
          });
        } else {
          // Assistant turn finalizes: replace draft, clear live zone.
          const final: MessageItem = { ...stripTag(e.item), isStreaming: false };
          if (st.draft) final.isStreaming = false;

          let codexUpdates: Partial<NexusState> = {};
          if (st.canvasEditBase) {
            const base = st.canvasEditBase;
            const baseStillCurrent = st.codexCode === base.code &&
              st.codexFiles.length === base.files.length &&
              st.codexFiles.every((file, index) =>
                file.path === base.files[index]?.path && file.content === base.files[index]?.content
              );
            const patch = applyCanvasDiff(final.content, base.files, base.language);
            final.content = stripCanvasDiff(final.content);

            if (!baseStillCurrent) {
              pushToast("Canvas update was not applied because the source changed while it was generating.");
            } else if (patch && !patch.ok) {
              pushToast(`Canvas update was not applied: ${patch.error}`);
            } else if (patch?.ok) {
              const changed = patch.code !== base.code || patch.files.length !== base.files.length ||
                patch.files.some((file, index) =>
                  file.path !== base.files[index]?.path || file.content !== base.files[index]?.content
                );
              if (changed) {
                const versions = [...st.codexVersions];
                const nextVersion = Math.max(0, ...versions.map((version) => version.version)) + 1;
                const revision: CodexVersion = {
                  id: `v${nextVersion}-${Date.now()}`,
                  version: nextVersion,
                  title: base.title,
                  code: patch.code,
                  language: base.language,
                  canPreview: base.canPreview,
                  isProject: base.isProject,
                  projectType: base.projectType,
                  files: patch.files,
                  timestamp: Date.now(),
                };
                saveCanvasSnapshot(s?.sessionId, {
                  code: patch.code,
                  title: base.title,
                  language: base.language,
                  isComplete: true,
                  canPreview: base.canPreview,
                  isProject: base.isProject,
                  projectType: base.projectType,
                  files: patch.files,
                }, nextVersion);
                codexUpdates = {
                  codexCode: patch.code,
                  codexTitle: base.title,
                  codexLanguage: base.language,
                  codexCanPreview: base.canPreview,
                  codexFiles: patch.files,
                  codexActiveFileIndex: Math.max(0, patch.files.findIndex((file) => file.path === base.activePath)),
                  codexVersions: [...versions, revision],
                  codexVersionIndex: versions.length,
                };
              }
            } else if (extractCodexArtifact(final.content)) {
              pushToast("Canvas update was not applied. The response must use a focused Canvas edit block; ask it to retry the edit.");
            }
            codexUpdates.canvasEditBase = null;
          } else {
            // Check for Codex Canvas artifact (HTML or full projects)
            const artifact = extractCodexArtifact(final.content);
            if (artifact && artifact.code) {
            const versions = [...st.codexVersions];
            const isNew = versions.length === 0 || versions[versions.length - 1].code !== artifact.code;
            let nextVersions = versions;
            let nextIndex = st.codexVersionIndex;
            const parsedFiles = artifact.files || parseProjectFiles(artifact.code, artifact.language);
            if (isNew) {
              const newVer: CodexVersion = {
                id: `v${versions.length + 1}-${Date.now()}`,
                version: versions.length + 1,
                title: artifact.title,
                code: artifact.code,
                language: artifact.language,
                canPreview: artifact.canPreview,
                isProject: artifact.isProject,
                projectType: artifact.projectType,
                files: parsedFiles,
                timestamp: Date.now(),
              };
              nextVersions = [...versions, newVer];
              nextIndex = nextVersions.length - 1;
            }

            saveCanvasSnapshot(
              s?.sessionId,
              { ...artifact, files: parsedFiles },
              nextVersions[nextIndex]?.version ?? nextIndex + 1,
            );

            const opensCanvas = isBuildMode(s?.mode ?? "code") && (st.codexOpen || st.pendingCodexAutoOpen);
            codexUpdates = {
              codexOpen: opensCanvas,
              codexCode: artifact.code,
              codexTitle: artifact.title,
              codexLanguage: artifact.language,
              codexCanPreview: artifact.canPreview,
              codexFiles: parsedFiles,
              codexVersions: nextVersions,
              codexVersionIndex: nextIndex,
              pendingCodexAutoOpen: false,
              ...(!st.codexOpen && opensCanvas ? { sidePanelTab: null } : {}),
              ...(artifact.canPreview ? {} : { codexView: "code" as const }),
            };
            }
          }

          set({
            session: s ? { ...s, history: appendHistory(s.history, final) } : s,
            draft: "", thought: "", thinking: false, stopping: false, liveTools: [],
            ...codexUpdates,
          });
        }
        break;
      }
      case "streamDelta":
        if (!st.stopping) queueDelta("draft", e.text);
        break;
      case "thoughtDelta":
        if (!st.stopping) queueDelta("thought", e.text);
        break;
      case "thinking":
        if (st.stopping) {
          if (st.thinking) set({ thinking: false });
        } else {
          set({ thinking: e.active, ...(e.active ? { thought: "" } : {}) });
        }
        break;
      case "toolCalls":
        set({ liveTools: e.calls });
        break;
      case "tokens":
        if (s) set({ session: { ...s, tokensUsed: e.used } });
        break;
      case "permission":
        set({ permission: e });
        break;
      case "question":
        set({ question: e.request });
        break;
      case "todos":
        if (s) set({ session: { ...s, todos: e.todos } });
        break;
      case "planReady":
        if (s) set({ session: { ...s, pendingPlan: { objective: e.objective, planText: e.planText } } });
        break;
      case "goal":
        if (s) set({ session: { ...s, goal: e.state } });
        break;
      case "turnFinished":
      case "passthroughDone":
        discardDeltas();
        set({
          draft: "",
          thought: "",
          thinking: false,
          liveTools: [],
          canvasEditBase: null,
          ...(s?.planRunning || s?.goal?.status === "running" ? {} : { stopping: false }),
        });
        sounds.playTurnComplete();
        break;
      case "lagged": {
        // Frames were dropped — resync costs one GET (fire-and-forget).
        void resyncState().catch(() => undefined);
        break;
      }
      default:
        break;
    }
  },
}));

if (typeof window !== "undefined") {
  (window as unknown as { __nexus?: typeof useNexus }).__nexus = useNexus;
}

/** GET /api/state → apply as a `state` envelope (REST returns a bare snapshot). */
export async function resyncState(): Promise<void> {
  const snap = (await api.state()) as unknown as SessionState;
  useNexus.getState().applyEnvelope({ type: "state", ...snap } as Envelope);
}

const historyLoads = new Set<string>();

/** Fetch and prepend one older transcript page for the still-active session. */
export async function loadOlderHistory(sessionId: string, before: number): Promise<number> {
  const key = `${sessionId}:${before}`;
  if (historyLoads.has(key)) return 0;
  historyLoads.add(key);
  try {
    const page = await api.history(sessionId, before);
    let added = 0;
    useNexus.setState((state) => {
      const current = state.session;
      if (!current || current.sessionId !== page.sessionId || current.historyBefore !== before) {
        return state;
      }
      const known = new Set(current.history.map((item) => item.id));
      const earlier = page.items.filter((item) => !known.has(item.id));
      added = earlier.length;
      return {
        session: {
          ...current,
          history: [...earlier, ...current.history],
          historyBefore: page.before,
          historyHasMore: page.hasMore,
        },
      };
    });
    return added;
  } finally {
    historyLoads.delete(key);
  }
}
let toastTimer: number | null = null;
let toastPaused = false;

function scheduleToastDismiss(message: string): void {
  if (toastTimer !== null && typeof window !== "undefined") {
    window.clearTimeout(toastTimer);
    toastTimer = null;
  }
  if (typeof window === "undefined" || toastPaused) return;
  toastTimer = window.setTimeout(() => {
    toastTimer = null;
    const cur = useNexus.getState();
    if (cur.toast === message) cur.setToast(null);
  }, 4200);
}

export function pauseToastTimer(): void {
  toastPaused = true;
  if (toastTimer !== null && typeof window !== "undefined") {
    window.clearTimeout(toastTimer);
    toastTimer = null;
  }
}

export function resumeToastTimer(): void {
  toastPaused = false;
  const cur = useNexus.getState().toast;
  if (cur) scheduleToastDismiss(cur);
}

export function pushToast(t: string, tone?: ToastTone) {
  useNexus.getState().setToast(t, tone);
  scheduleToastDismiss(t);
}

function historyOnly(items: HistoryItem[]): MessageItem[] {
  return items.filter((i): i is ({ type: "message" } & MessageItem) => i.type === "message").map(stripTag);
}

export function mergeHistory(current: MessageItem[], incoming: MessageItem[]): MessageItem[] {
  // Parse timestamps once per item, not once per comparison — Date.parse in
  // the comparator turns the merge into O(n log n) parsings.
  const byId = new Map<string, { item: MessageItem; at: number }>();
  for (const item of current) byId.set(item.id, { item, at: Date.parse(item.timestamp) || 0 });
  for (const item of incoming) byId.set(item.id, { item, at: Date.parse(item.timestamp) || 0 });
  return [...byId.values()]
    .sort((a, b) => a.at - b.at)
    .map(({ item }) => item);
}

function appendHistory(current: MessageItem[], item: MessageItem): MessageItem[] {
  const index = current.findIndex((existing) => existing.id === item.id);
  if (index < 0) return [...current, item];
  const next = current.slice();
  next[index] = item;
  return next;
}

/** WelcomeInfo rebuilt from the bare state snapshot (all fields the hero shows). */
function synthesizeWelcome(s: SessionState): WelcomeInfo {
  return {
    model: s.modelName || s.model,
    modelId: s.model,
    hasApiKey: s.hasApiKey,
    mode: s.modeName || s.mode,
    modeIcon: "⚡",
    cwd: s.cwd,
    gitBranch: s.gitBranch,
    contextFile: s.contextFile,
  };
}
function welcomeOf(items: HistoryItem[]): WelcomeInfo | null {
  const w = items.find((i) => i.type === "welcome");
  return w ? stripTag(w as { type: "welcome" } & WelcomeInfo) : null;
}
function findLatestCodexInHistory(history: MessageItem[]): import("./codex").CodexArtifact | null {
  for (let i = history.length - 1; i >= 0; i -= 1) {
    if (history[i].role === "assistant") {
      const art = extractCodexArtifact(history[i].content);
      if (art && art.code) return art;
    }
  }
  return null;
}

// Strip the `type` tag the serde enum added.
function stripTag<T extends object>(x: T & { type: string }): T {
  const { type, ...rest } = x;
  void type;
  return rest as T;
}
