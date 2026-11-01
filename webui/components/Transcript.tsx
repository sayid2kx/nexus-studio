"use client";

// Scroll container + live zone (thought preview, draft, live tools, spinners).

import { useEffect, useRef, useState } from "react";
import { useNexus } from "@/lib/store";
import { Markdown } from "./Markdown";
import { AssistantTurn, Header, SystemNotice, ToolGroup, UserTurn, WelcomeHero } from "./Turns";
import { Spinner } from "@/app/page";

export default function Transcript() {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [pinned, setPinned] = useState(true);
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
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => el.removeEventListener("scroll", onScroll);
  }, []);

  useEffect(() => {
    const el = scrollRef.current;
    if (el && pinned) el.scrollTo({ top: el.scrollHeight });
  });

  const reuseKey = s?.sessionId ?? "none";

  return (
    <div className="relative min-h-0 flex-1">
      <div ref={scrollRef} className="h-full overflow-y-auto px-4">
        <div key={reuseKey} className="mx-auto flex w-full max-w-[46rem] flex-col gap-6 pb-6 pt-6">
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
              <Header m={liveFake(s)} model={liveModel(s)} mode={liveMode(s)} />
              {thought && (
                <div className="mb-2 rounded-[12px] bg-white/[0.04] px-3.5 py-2.5 font-mono text-[12px] italic leading-relaxed text-frost-dim anim-shimmer">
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

function liveFake(s: ReturnType<typeof useNexus.getState>["session"]) {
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
