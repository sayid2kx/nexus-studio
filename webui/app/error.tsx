"use client";

// Segment error boundary — catches render/runtime failures below the root
// layout and offers in-place recovery.

import { useEffect } from "react";

export default function Error({
  error,
  retry,
}: {
  error: unknown;
  retry: () => void;
}) {
  useEffect(() => {
    console.error("[nexus studio] render error", error);
  }, [error]);

  return (
    <main className="grid h-dvh place-items-center px-4">
      <section className="glass w-full max-w-md rounded-dialog p-7 anim-sheet" role="alert">
        <p className="text-[11px] font-semibold uppercase tracking-[0.12em] text-ember">
          Something went wrong
        </p>
        <h1 className="mt-2 font-display text-[26px] tracking-tight text-frost">
          The workspace hit an unexpected error
        </h1>
        <p className="mt-2 text-[13px] leading-relaxed text-frost-dim">
          Your chat is safe on the server. Try rendering the page again; if it keeps
          failing, reload the tab.
        </p>
        <button
          type="button"
          onClick={() => retry()}
          className="mt-5 w-full rounded-[12px] bg-teal-core px-4 py-2.5 text-[14px] font-medium text-white transition hover:brightness-110 active:scale-[0.98]"
        >
          Try again
        </button>
      </section>
    </main>
  );
}
