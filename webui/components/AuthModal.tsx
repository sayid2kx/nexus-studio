"use client";

import React, { useState, useEffect, useRef } from "react";
import { useNexus } from "@/lib/store";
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
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-md animate-in fade-in duration-150"
    >
      <div className="w-full max-w-md overflow-hidden rounded-2xl border border-line bg-panel-base/98 shadow-2xl p-6 text-frost">
        <div className="flex items-center gap-3 mb-4">
          <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-teal-core/15 text-teal-bright text-xl">
            🔒
          </div>
          <div>
            <h2 id="auth-modal-title" className="text-sm font-semibold text-frost">
              Authentication Required
            </h2>
            <p className="text-xs text-frost-dim">
              The backend server requires a valid Bearer token.
            </p>
          </div>
        </div>

        <p className="text-xs text-frost-dim leading-relaxed mb-4">
          A security token is saved on your machine at:
          <br />
          <code className="inline-block mt-1.5 px-2 py-1 rounded bg-panel-soft text-teal-bright font-mono text-[11px] select-all border border-line">
            ~/.nexus-cli/auth_token
          </code>
        </p>

        <form onSubmit={handleSave} className="space-y-4">
          <div>
            <label className="block text-[11px] font-medium text-frost-dim mb-1">
              Bearer Token
            </label>
            <div className="relative">
              <input
                ref={inputRef}
                type={showToken ? "text" : "password"}
                value={token}
                onChange={(e) => {
                  setToken(e.target.value);
                  setError(null);
                }}
                placeholder="Paste token here..."
                className="w-full rounded-xl border border-line bg-panel-soft px-3 py-2 pr-10 text-xs font-mono text-frost placeholder:text-frost-faint focus:border-teal-core/60 focus:outline-none"
              />
              <button
                type="button"
                onClick={() => setShowToken(!showToken)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-frost-faint hover:text-frost text-xs"
                title={showToken ? "Hide token" : "Show token"}
              >
                {showToken ? "Hide" : "Show"}
              </button>
            </div>
            {error && (
              <p className="text-[11px] text-ember mt-1.5 font-medium">{error}</p>
            )}
          </div>

          <div className="flex items-center justify-end gap-2 pt-2">
            <button
              type="submit"
              disabled={loading}
              className="spring-press flex items-center gap-2 rounded-xl bg-teal-core px-4 py-2 text-xs font-medium text-white shadow-sm hover:bg-teal-core/90 transition-colors disabled:opacity-50 cursor-pointer"
            >
              {loading ? "Connecting..." : "Save & Authenticate"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
