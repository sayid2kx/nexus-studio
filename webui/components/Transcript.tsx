"use client";

// Scroll container + live zone (thought preview, draft, live tools, spinners).

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { loadOlderHistory, pushToast, useNexus } from "@/lib/store";
import { Markdown } from "./Markdown";
import { AssistantTurn, Header, SystemNotice, ToolGroup, UserTurn, WelcomeHero } from "./Turns";
import { Spinner } from "@/app/page";

export default function Transcript() {
  const scrollRef = useRef<HTMLDivElement>(null);
  const loadingOlderRef = useRef(false);
  const scrollAnchorRef = useRef<{ sessionId: string; top: number; height: number } | null>(null);
  const [pinned, setPinned] = useState(true);
  const [loadingOlder, setLoadingOlder] = useState(false);
  const s = useNexus((x) => x.session);
  const welcome = useNexus((x) => x.welcome);
  const draft = useNexus((x) => x.draft);
  const thought = useNexus((x) => x.thought);
  const thinking = useNexus((x) => x.thinking);
  const liveTools = useNexus((x) => x.liveTools);

  // stick-to-bottom unless the reader scrolled up
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const onScroll = () => {
      setPinned(el.scrollHeight - el.scrollTop - el.clientHeight < 120);
      const session = useNexus.getState().session;
      if (
        el.scrollTop < 80 &&
        session?.historyHasMore &&
        session.historyBefore > 0 &&
        !loadingOlderRef.current
      ) {
        const sessionId = session.sessionId;
        const before = session.historyBefore;
        loadingOlderRef.current = true;
        setLoadingOlder(true);
        scrollAnchorRef.current = { sessionId, top: el.scrollTop, height: el.scrollHeight };
        void loadOlderHistory(sessionId, before)
          .then((added) => {
            if (added === 0) scrollAnchorRef.current = null;
          })
          .catch((error: unknown) => {
            scrollAnchorRef.current = null;
            pushToast(error instanceof Error ? error.message : String(error));
          })
          .finally(() => {
            loadingOlderRef.current = false;
            setLoadingOlder(false);
          });
      }
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => el.removeEventListener("scroll", onScroll);
  }, []);

  useLayoutEffect(() => {
    const el = scrollRef.current;
    const anchor = scrollAnchorRef.current;
    if (!el || !anchor) return;
    if (anchor.sessionId !== s?.sessionId) {
      scrollAnchorRef.current = null;
      return;
    }
    el.scrollTop = anchor.top + (el.scrollHeight - anchor.height);
    scrollAnchorRef.current = null;
  }, [s?.sessionId, s?.history.length]);

  useEffect(() => {
    const el = scrollRef.current;
    if (el && pinned) el.scrollTo({ top: el.scrollHeight });
  });

  const reuseKey = s?.sessionId ?? "none";

  return (
    <div className="relative min-h-0 flex-1">
      <div ref={scrollRef} className="h-full overflow-y-auto px-4 [overflow-anchor:none]">
        <div key={reuseKey} className="mx-auto flex w-full max-w-[50rem] flex-col gap-7 px-1 pb-8 pt-7 sm:px-2 sm:pt-8">
          {s?.historyHasMore && (
            <div className="py-2 text-center text-[11px] text-frost-dim" aria-live="polite">
              {loadingOlder ? "Loading earlier messages…" : "Scroll to the top to load earlier messages"}
            </div>
          )}
          {s?.history.length === 0 && !draft && welcome && <WelcomeHero w={welcome} />}

          {s?.history.map((m) =>
            m.role === "user" ? (
              <UserTurn key={m.id} m={m} />
            ) : m.role === "system" ? (
              <SystemNotice key={m.id} m={m} />
            ) : (
              <AssistantTurn key={m.id} m={m} />
            ),
          )}

          {/* live zone */}
          {(thinking || thought || draft || liveTools.length > 0) && (
            <div className="anim-fade">
              <Header m={liveFake()} model={liveModel(s)} mode={liveMode(s)} />
              {thought && (
                <div className="mb-2 rounded-[12px] border border-line bg-panel-soft px-3.5 py-2.5 font-mono text-[12px] italic leading-relaxed text-frost-dim anim-shimmer">
                  <span className="mr-2 text-violet-frost">⏳</span>
                  {tail(thought, 340)}
                </div>
              )}
              {liveTools.length > 0 && <ToolGroup calls={liveTools} live />}
              {draft && <Markdown text={draft} />}
              {draft && <span className="nexus-caret" aria-hidden />}
              {thinking && !draft && (
                <div className="flex items-center gap-2.5 text-[12.5px] text-frost-dim">
                  <Spinner />
                  <span className="anim-shimmer font-medium">thinking…</span>
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {!pinned && (
        <button
          onClick={() => {
            const el = scrollRef.current;
            el?.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
            setPinned(true);
          }}
          className="glass absolute bottom-4 left-1/2 -translate-x-1/2 rounded-full px-3.5 py-1.5 text-[12px] font-medium text-frost-dim transition hover:text-frost anim-rise"
        >
          ↓ jump to latest
        </button>
      )}
    </div>
  );
}

function liveFake() {
  return {
    id: "live",
    role: "assistant" as const,
    content: "",
    timestamp: new Date().toISOString(),
    isStreaming: true,
    toolCalls: [],
    attachments: [],
  };
}
function liveModel(s: ReturnType<typeof useNexus.getState>["session"]): string {
  return s?.model ?? "";
}
function liveMode(s: ReturnType<typeof useNexus.getState>["session"]): string {
  return s?.mode ?? "";
}

function tail(s: string, n: number): string {
  return s.length <= n ? s : "…" + s.slice(-n);
}
