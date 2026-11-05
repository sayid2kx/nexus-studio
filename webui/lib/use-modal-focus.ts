"use client";

/**
 * Focus a modal panel as soon as `focusKey` becomes truthy (i.e. the dialog
 * opens or its identity changes), and restore focus to the element that had
 * it before — so keyboard users land back where they started.
 *
 * The panel must have `tabIndex={-1}` and a matching identity key per dialog
 * instance (request id, question id, …). Pass `restoreFocus: false` when the
 * dialog gets replaced before it closes (e.g. sequential ask_user batches).
 */

import { useEffect, useRef } from "react";

export function useModalFocus<T extends HTMLElement>(
  focusKey: string | null | undefined,
  options: { restoreFocus?: boolean } = {},
) {
  const ref = useRef<T>(null);
  const restoreRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!focusKey) return;
    restoreRef.current = (document.activeElement as HTMLElement | null) ?? null;
    ref.current?.focus();
    return () => {
      if (options.restoreFocus !== false) {
        restoreRef.current?.focus?.();
      }
    };
    // Options are intentionally read once per open — re-running on identity
    // changes is what focusKey is for.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusKey]);

  return ref;
}
