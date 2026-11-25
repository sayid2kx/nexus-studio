"use client";

import { useSyncExternalStore } from "react";

export type Theme = "light" | "dark";

function readTheme(): Theme {
  if (typeof document === "undefined") return "light";
  const d = document.documentElement;
  if (d.dataset.theme === "dark" || d.classList.contains("dark")) return "dark";
  if (d.dataset.theme === "light") return "light";
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "light";
}

function subscribeTheme(cb: () => void): () => void {
  if (typeof document === "undefined") return () => undefined;
  const mo = new MutationObserver(cb);
  mo.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme", "class"],
  });
  const mq =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)")
      : null;
  mq?.addEventListener("change", cb);
  return () => {
    mo.disconnect();
    mq?.removeEventListener("change", cb);
  };
}

export function useTheme(): Theme {
  return useSyncExternalStore(subscribeTheme, readTheme, () => "light" as Theme);
}
