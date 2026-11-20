"use client";

import React, { useState, useEffect, useRef } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { setAuthToken, getAuthToken } from "@/lib/api";
import { resyncState } from "@/lib/sse";

export function AuthModal() {
  const authRequired = useNexus((s) => s.authRequired);
  const setAuthRequired = useNexus((s) => s.setAuthRequired);
  const [token, setToken] = useState(() => getAuthToken() ?? "");
  const [showToken, setShowToken] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (authRequired) {
      inputRef.current?.focus();
      setError(null);
    }
  }, [authRequired]);

  if (!authRequired) return null;

  const handleSave = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const trimmed = token.trim();
    if (!trimmed) {
      setError("Please enter a valid authentication token.");
      return;
    }
    setError(null);
    setLoading(true);

    try {
      setAuthToken(trimmed);
      setAuthRequired(false);
      await resyncState();
      window.location.reload();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setAuthRequired(true);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="auth-modal-title"
      className="fixed inset-0 z-50 flex items-center justify-center bg-overlay backdrop-blur-md p-4 anim-fade"
    >
      <div className="glass-card w-full max-w-md overflow-hidden rounded-[26px] text-frost shadow-2xl anim-sheet">
        <div className="flex items-center gap-3 border-b border-line bg-panel-soft/40 px-6 py-4.5">
          <div className="grid h-10 w-10 shrink-0 place-items-center rounded-[12px] bg-teal-bright/12 text-[18px] text-teal-bright">
            🔒
          </div>
          <div className="min-w-0">
            <h2 id="auth-modal-title" className="text-[15px] font-semibold text-frost">
              Authentication Required
            </h2>
            <p className="mt-0.5 text-[11.5px] text-frost-dim">
              The backend server requires a valid Bearer token.
            </p>
          </div>
        </div>

        <form onSubmit={handleSave} className="flex flex-col gap-4 px-6 py-5">
          <label className="flex flex-col gap-1.5">
            <span className="text-[11px] font-semibold uppercase tracking-[0.12em] text-frost-faint">Bearer Token</span>
            <div className="relative">
              <input
                ref={inputRef}
                type={showToken ? "text" : "password"}
                value={token}
                onChange={(e) => {
                  setToken(e.target.value);
                  setError(null);
                }}
                placeholder="Paste token here…"
                className="glass-soft w-full rounded-[12px] border border-line bg-surface-inset px-3.5 py-2.5 pr-11 font-mono text-[12.5px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/15"
                aria-label="Bearer token"
              />
              <button
                type="button"
                onClick={() => setShowToken((v) => !v)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded-full px-1.5 py-1 text-[11px] text-frost-faint transition hover:text-frost"
                title={showToken ? "Hide token" : "Show token"}
                aria-label={showToken ? "Hide token" : "Show token"}
              >
                {showToken ? "Hide" : "Show"}
              </button>
            </div>
            {error && (
              <p className="text-[11.5px] font-medium text-ember" role="alert">{error}</p>
            )}
          </label>

          <p className="rounded-[12px] border border-line/70 bg-surface-inset px-3.5 py-2.5 text-[11px] leading-relaxed text-frost-dim">
            A security token is saved on your machine at:
            <code className="mt-1.5 inline-block select-all rounded border border-line bg-panel-soft px-2 py-1 font-mono text-[10.5px] text-teal-bright">
              ~/.nexus-cli/auth_token
            </code>
          </p>

          <div className="flex items-center justify-between gap-2">
            <span className="hidden text-[10.5px] text-frost-faint">Entered once, stored locally.</span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  setAuthRequired(false);
                  pushToast("Auth skipped — workspace disabled in this tab");
                }}
                className="spring-press rounded-[11px] bg-panel-soft px-3.5 py-2 text-[12px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95"
              >
                Skip
              </button>
              <button
                type="submit"
                disabled={loading}
                className="spring-press rounded-[11px] bg-teal-bright px-4 py-2 text-[12.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95 disabled:cursor-not-allowed disabled:opacity-40"
              >
                {loading ? "Connecting…" : "Save & Authenticate"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
