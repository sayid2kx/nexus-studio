"use client";

import React, { useState, useEffect, useRef } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { resyncState, openNexusStream } from "@/lib/sse";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

export function AuthModal() {
  const authRequired = useNexus((s) => s.authRequired);
  const setAuthRequired = useNexus((s) => s.setAuthRequired);
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const userInputRef = useRef<HTMLInputElement>(null);
  const passInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (authRequired) {
      if (!username) {
        userInputRef.current?.focus();
      } else {
        passInputRef.current?.focus();
      }
      setError(null);
    }
  }, [authRequired, username]);

  if (!authRequired) return null;

  const handleLogin = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const u = username.trim();
    if (!u || !password) {
      setError("Please enter both username and password.");
      return;
    }
    setError(null);
    setLoading(true);

    try {
      await api.login(u, password);
      setAuthRequired(false);
      pushToast("Signed in successfully");
      await resyncState();
      openNexusStream();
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
            🔐
          </div>
          <div className="min-w-0">
            <h2 id="auth-modal-title" className="text-[15px] font-semibold text-frost">
              Authentication Required
            </h2>
            <p className="mt-0.5 text-[11.5px] text-frost-dim">
              Sign in with your database credentials to access the workspace.
            </p>
          </div>
        </div>

        <form onSubmit={handleLogin} className="flex flex-col gap-4 px-6 py-5">
          {error && (
            <div
              className="flex items-start gap-2.5 rounded-[12px] border border-ember/20 bg-ember/10 px-3.5 py-2.5 text-[12px] text-ember"
              role="alert"
            >
              <span className="shrink-0 text-[14px]">⚠️</span>
              <span className="font-medium leading-relaxed">{error}</span>
            </div>
          )}

          <label className="flex flex-col gap-1.5">
            <span className="text-[11px] font-semibold uppercase tracking-[0.12em] text-frost-faint">
              Username
            </span>
            <Input
              ref={userInputRef}
              type="text"
              autoComplete="username"
              value={username}
              onChange={(e) => {
                setUsername(e.target.value);
                setError(null);
              }}
              placeholder="Enter username"
              className="bg-surface-inset"
              aria-label="Username"
            />
          </label>

          <label className="flex flex-col gap-1.5">
            <span className="text-[11px] font-semibold uppercase tracking-[0.12em] text-frost-faint">
              Password
            </span>
            <div className="relative">
              <Input
                ref={passInputRef}
                type={showPassword ? "text" : "password"}
                autoComplete="current-password"
                value={password}
                onChange={(e) => {
                  setPassword(e.target.value);
                  setError(null);
                }}
                placeholder="Enter password"
                className="bg-surface-inset pr-11"
                aria-label="Password"
              />
              <button
                type="button"
                onClick={() => setShowPassword((v) => !v)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded-full px-1.5 py-1 text-[11px] text-frost-faint transition hover:text-frost"
                title={showPassword ? "Hide password" : "Show password"}
                aria-label={showPassword ? "Hide password" : "Show password"}
              >
                {showPassword ? "Hide" : "Show"}
              </button>
            </div>
          </label>

          <div className="mt-1 flex items-center justify-end gap-2">
            <Button
              type="submit"
              disabled={loading}
              variant="teal"
              size="default"
              className="min-w-[100px]"
            >
              {loading ? (
                <>
                  <span className="inline-block h-3 w-3 animate-spin rounded-full border-2 border-white/30 border-t-white" />
                  <span>Signing In…</span>
                </>
              ) : (
                "Sign In"
              )}
            </Button>
          </div>
        </form>
      </div>
    </div>
  );
}
