"use client";

import { useEffect, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { api, type StudioSettings } from "@/lib/api";
import { BarChart2, SlidersHorizontal } from "lucide-react";

const PERMISSION_MODES = [
  { id: "default", label: "Default — ask each time" },
  { id: "accept-edits", label: "Accept edits — ask for shell/network" },
  { id: "plan", label: "Plan — read-only, mutations denied" },
  { id: "bypass-permissions", label: "Bypass — auto-approve everything" },
] as const;

export default function StatsView() {
  const session = useNexus((x) => x.session);
  const [settings, setSettings] = useState<StudioSettings | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);

  const loadSettings = () => {
    void api
      .settings()
      .then((s) => {
        setSettings(s);
        setSettingsError(null);
      })
      .catch((err) => setSettingsError(err instanceof Error ? err.message : String(err)));
  };

  useEffect(loadSettings, []);

  const patchSettings = (patch: { permissionMode?: string; formatOnEdit?: boolean }) => {
    setSettings((prev) =>
      prev
        ? {
            ...prev,
            ...(patch.permissionMode ? { permissionMode: patch.permissionMode } : {}),
            ...(patch.formatOnEdit !== undefined ? { formatOnEdit: patch.formatOnEdit } : {}),
          }
        : prev,
    );
    void api
      .updateSettings(patch)
      .then(loadSettings)
      .catch((err) => {
        pushToast(err instanceof Error ? err.message : String(err), "error");
        loadSettings();
      });
  };
  const totalTokens = session?.tokensUsed ?? 0;
  const maxTokens = session?.contextWindow || 1_048_576;
  const turnsCount = session?.history?.length ?? 0;
  const model = session?.model ?? "gemini-flash-lite-latest";
  const modeLabel = session?.modeName || session?.mode || "code";

  return (
    <div className="flex flex-col gap-5 p-4 select-none">
      <div className="flex items-center gap-2 border-b border-line pb-2">
        <BarChart2 size={15} strokeWidth={1.5} className="text-live" />
        <span className="text-xs font-semibold text-fg">Session statistics</span>
      </div>

      {/* Metric Cards - unboxed: a number, a label, and a hairline (Section 12) */}
      <div className="grid grid-cols-2 gap-4">
        <div className="border-b border-line pb-3">
          <div className="font-mono text-2xl font-semibold tabular-nums text-fg">
            {totalTokens.toLocaleString()}
          </div>
          <div className="text-xs text-fg-muted mt-0.5">Total tokens</div>
        </div>

        <div className="border-b border-line pb-3">
          <div className="font-mono text-2xl font-semibold tabular-nums text-fg">
            {turnsCount}
          </div>
          <div className="text-xs text-fg-muted mt-0.5">Turns in history</div>
        </div>
      </div>

      {/* Model Spec */}
      <div className="rounded-lg border border-line bg-surface-1 p-3.5 space-y-2">
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Active model</span>
          <span className="font-mono text-fg truncate">{model}</span>
        </div>
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Active mode</span>
          <span className="font-mono text-fg capitalize">{modeLabel}</span>
        </div>
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Context limit</span>
          <span className="font-mono text-fg tabular-nums">{maxTokens.toLocaleString()} tokens</span>
        </div>
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Sampling profile</span>
          <span className="font-mono text-fg">1.0 · adaptive thinking</span>
        </div>
      </div>

      {/* Studio settings (layered .nexus/settings.json) */}
      <div className="rounded-lg border border-line bg-surface-1 p-3.5 space-y-3">
        <div className="flex items-center gap-2">
          <SlidersHorizontal size={13} strokeWidth={1.5} className="text-live" />
          <span className="text-xs font-semibold text-fg">Studio settings</span>
        </div>
        {settingsError ? (
          <p className="text-xs text-fg-muted">
            Could not load settings: {settingsError}
          </p>
        ) : !settings ? (
          <p className="text-xs text-fg-muted">Loading studio settings…</p>
        ) : (
          <>
            <div className="flex items-center justify-between text-xs gap-3">
              <span className="text-fg-muted">Permission mode</span>
              <select
                aria-label="Permission mode"
                value={settings.permissionMode ?? "default"}
                onChange={(e) => patchSettings({ permissionMode: e.target.value })}
                className="rounded-md border border-line bg-surface-2 px-2 py-1 text-xs text-fg outline-none focus-visible:ring-1 focus-visible:ring-live"
              >
                {PERMISSION_MODES.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.label}
                  </option>
                ))}
              </select>
            </div>
            <label className="flex items-center justify-between text-xs gap-3 cursor-pointer">
              <span className="text-fg-muted">Format files after edit</span>
              <input
                type="checkbox"
                aria-label="Format files after edit"
                checked={settings.formatOnEdit ?? true}
                onChange={(e) => patchSettings({ formatOnEdit: e.target.checked })}
                className="h-4 w-4 shrink-0 accent-live"
              />
            </label>
            <div className="space-y-1 border-t border-line pt-2.5 text-xs">
              <div className="flex items-center justify-between gap-3">
                <span className="text-fg-muted">MCP servers</span>
                <span className="font-mono text-fg truncate">
                  {settings.mcpServers?.length
                    ? settings.mcpServers
                        .map((s) =>
                          s.connected
                            ? `${s.name} ✔ ${s.tools.length}`
                            : `${s.name} ○`,
                        )
                        .join(" · ")
                    : "none — run /mcp"}
                </span>
              </div>
              <div className="flex items-center justify-between gap-3">
                <span className="text-fg-muted">Skills</span>
                <span className="font-mono text-fg truncate">
                  {settings.skills?.length ? settings.skills.join(", ") : "none"}
                </span>
              </div>
              <div className="flex items-center justify-between gap-3">
                <span className="text-fg-muted">Subagents</span>
                <span className="font-mono text-fg truncate">
                  {settings.agents?.length ? settings.agents.join(", ") : "none"}
                </span>
              </div>
              <div className="flex items-center justify-between gap-3">
                <span className="text-fg-muted">Custom commands</span>
                <span className="font-mono text-fg truncate">
                  {settings.customCommands?.length
                    ? settings.customCommands.map((c) => `/${c}`).join(", ")
                    : "none"}
                </span>
              </div>
              <div className="flex items-center justify-between gap-3">
                <span className="text-fg-muted">Hooks</span>
                <span className="font-mono text-fg truncate">
                  {settings.hooks
                    ? Object.entries(settings.hooks)
                        .filter(([, n]) => n > 0)
                        .map(([k, n]) => `${k} ${n}`)
                        .join(" · ") || "none"
                    : "none"}
                </span>
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
