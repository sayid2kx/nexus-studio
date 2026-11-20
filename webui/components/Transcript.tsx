"use client";

// Scroll container + Apple Liquid live zone (thought preview, draft, live tools, aurora state).

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { loadOlderHistory, pushToast, useNexus } from "@/lib/store";
import { Markdown } from "./Markdown";
import { AssistantTurn, ConnectingHero, Header, SystemNotice, ToolGroup, UserTurn, WelcomeHero } from "./Turns";
import { TranscriptSearch } from "./TranscriptSearch";
import Spinner from "@/components/Spinner";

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
  const searchBarOpen = useNexus((x) => x.searchBarOpen);
  const setSearchBarOpen = useNexus((x) => x.setSearchBarOpen);
  const [searchQuery, setSearchQuery] = useState("");
  const [matchIdx, setMatchIdx] = useState(0);

  const history = s?.history;
  const matchingIds = useMemo(() => {
    if (!searchQuery.trim() || !history) return [];
    const q = searchQuery.toLowerCase();
    return history.filter((m) => m.content.toLowerCase().includes(q)).map((m) => m.id);
  }, [history, searchQuery]);

  const scrollToMatch = (idx: number) => {
    if (matchingIds.length === 0) return;
    const targetId = matchingIds[idx];
    if (!targetId) return;
    const el = document.getElementById(`msg-${targetId}`);
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
      el.classList.add("ring-2", "ring-teal-400", "rounded-2xl", "transition-all");
      setTimeout(() => {
        el.classList.remove("ring-2", "ring-teal-400", "rounded-2xl", "transition-all");
      }, 1800);
    }
  };

  const handleNextMatch = () => {
    if (matchingIds.length === 0) return;
    const next = (matchIdx + 1) % matchingIds.length;
    setMatchIdx(next);
    scrollToMatch(next);
  };

  const handlePrevMatch = () => {
    if (matchingIds.length === 0) return;
    const prev = (matchIdx - 1 + matchingIds.length) % matchingIds.length;
    setMatchIdx(prev);
    scrollToMatch(prev);
  };

  const [liveStartedAt, setLiveStartedAt] = useState(() => new Date().toISOString());
  const thinkingRef = useRef(thinking);
  useEffect(() => {
    if (thinking && !thinkingRef.current) setLiveStartedAt(new Date().toISOString());
    thinkingRef.current = thinking;
  }, [thinking]);
  const liveMessage = useMemo(() => liveFake(liveStartedAt), [liveStartedAt]);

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
  }, [pinned, draft, thought, liveTools.length, s?.history.length]);

  const reuseKey = s?.sessionId ?? "none";

  return (
    <div className="relative min-h-0 flex-1">
      {searchBarOpen && (
        <div className="absolute top-4 right-6 z-30">
          <TranscriptSearch
            onSearchChange={(q) => {
              setSearchQuery(q);
              setMatchIdx(0);
              if (q) {
                setTimeout(() => scrollToMatch(0), 100);
              }
            }}
            matchesCount={matchingIds.length}
            currentMatchIndex={matchIdx}
            onNextMatch={handleNextMatch}
            onPrevMatch={handlePrevMatch}
            onClose={() => setSearchBarOpen(false)}
          />
        </div>
      )}

      <div ref={scrollRef} id="transcript-scroll" className="h-full overflow-y-auto px-4 [overflow-anchor:none]">
        <div key={reuseKey} className="mx-auto flex w-full max-w-[58rem] flex-col gap-6 px-1 pb-10 pt-5 sm:px-2 sm:pt-6">
          {s?.historyHasMore && (
            <div className="py-2 text-center text-[11px] font-medium text-frost-faint" aria-live="polite">
              {loadingOlder ? "Loading earlier messages…" : "Scroll to load earlier messages"}
            </div>
          )}

          {/* The transcript is empty until the backend hands over a session —
              render the welcome (or connecting) hero in that case too, so
              the canvas is never a blank void. */}
          {(!s || s.history.length === 0) &&
            !draft &&
            (welcome ? <WelcomeHero w={welcome} /> : <ConnectingHero />)}

          {s?.history.map((m) => (
            <div key={m.id} id={`msg-${m.id}`} className="transition-all duration-300">
              {m.role === "user" ? (
                <UserTurn m={m} />
              ) : m.role === "system" ? (
                <SystemNotice m={m} />
              ) : (
                <AssistantTurn m={m} />
              )}
            </div>
          ))}

          {/* Apple Liquid Live Response Zone */}
          {(thinking || thought || draft || liveTools.length > 0) && (
            <div className="anim-fade space-y-3">
              <Header m={liveMessage} model={liveModel(s)} mode={liveMode(s)} />

              {/* Apple Intelligence Aurora Thinking Capsule */}
              {thought && (
                <div className="glass-soft relative overflow-hidden rounded-[16px] border border-violet-frost/25 px-4 py-3 text-[12px] italic leading-relaxed text-frost-dim shadow-sm anim-shimmer">
                  <div className="flex items-center gap-2 font-mono">
                    <span className="text-[13px] text-violet-frost">✦</span>
                    <span className="truncate">{tail(thought, 340)}</span>
                  </div>
                </div>
              )}

              {liveTools.length > 0 && <ToolGroup calls={liveTools} live />}

              {draft && <Markdown text={draft} />}
              {draft && <span className="nexus-caret" aria-hidden />}

              {thinking && !draft && (
                <div className="flex items-center gap-2.5 text-[12.5px] text-frost-dim">
                  <Spinner />
                  <span className="text-apple-intelligence font-medium anim-shimmer">Thinking…</span>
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
          className="glass spring-press absolute bottom-4 left-1/2 -translate-x-1/2 flex items-center gap-1.5 rounded-full px-4 py-1.5 text-[12px] font-medium text-frost-dim shadow-lift transition hover:text-frost anim-rise active:scale-95"
        >
          <span>↓</span>
          <span>Jump to Latest</span>
        </button>
      )}
    </div>
  );
}

function liveFake(at: string) {
  return {
    id: "live",
    role: "assistant" as const,
    content: "",
    timestamp: at,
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
