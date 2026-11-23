"use client";

import React, { useState, useEffect, useRef } from "react";
import { Lock, AlertCircle, Eye, EyeOff } from "lucide-react";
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
      className="fixed inset-0 z-50 flex items-center justify-center bg-canvas/70 backdrop-blur-sm p-4 anim-fade"
    >
      <div className="w-full max-w-md overflow-hidden rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet">
        <div className="flex items-center gap-3 border-b border-line px-6 py-4">
          <div className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-fg-muted">
            <Lock className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <h2 id="auth-modal-title" className="text-sm font-semibold text-fg">
              Authentication required
            </h2>
            <p className="mt-0.5 text-xs text-fg-subtle">
              Sign in with database credentials to access workspace.
            </p>
          </div>
        </div>

        <form onSubmit={handleLogin} className="flex flex-col gap-4 px-6 py-5">
          {error && (
            <div
              className="flex items-start gap-2.5 rounded-lg border border-err/20 bg-err-soft px-3.5 py-2.5 text-xs text-err"
              role="alert"
            >
              <AlertCircle className="h-4 w-4 shrink-0 mt-0.5" />
              <span className="font-medium leading-relaxed">{error}</span>
            </div>
          )}

          <label className="flex flex-col gap-1.5">
            <span className="text-[11px] font-medium text-fg-subtle">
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
              aria-label="Username"
            />
          </label>

          <label className="flex flex-col gap-1.5">
            <span className="text-[11px] font-medium text-fg-subtle">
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
                className="pr-10"
                aria-label="Password"
              />
              <button
                type="button"
                onClick={() => setShowPassword((v) => !v)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-fg-subtle hover:text-fg p-1"
                title={showPassword ? "Hide password" : "Show password"}
                aria-label={showPassword ? "Hide password" : "Show password"}
              >
                {showPassword ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
              </button>
            </div>
          </label>

          <div className="mt-2 flex items-center justify-end gap-2">
            <Button
              type="submit"
              disabled={loading}
              variant="default"
              size="default"
              className="min-w-[100px]"
            >
              {loading ? "Signing in…" : "Sign in"}
            </Button>
          </div>
        </form>
      </div>
    </div>
  );
}
