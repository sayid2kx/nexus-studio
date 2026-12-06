"use client";

import { useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { loadOlderHistory, pushToast, useNexus } from "@/lib/store";
import { api } from "@/lib/api";
import { approvePendingPlan } from "@/lib/plans";
import { parseUserTurn } from "@/lib/errors";
import { resyncState } from "@/lib/sse";
import { splitStreaming, VISUAL_LANGS } from "@/lib/fences";
import { Markdown, StreamingVisualSkeleton } from "./Markdown";
import {
  AssistantTurn,
  ConnectingHero,
  ThinkingDisclosure,
  TurnHeader,
  SystemNotice,
  TheThread,
  UserTurn,
  WelcomeHero,
  InlineDecisionCard,
} from "./Turns";
import { TranscriptSearch } from "./TranscriptSearch";
import { ArrowDown } from "lucide-react";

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
  const routerMode = useNexus((x) => x.routerMode);
  const permission = useNexus((x) => x.permission);
  const question = useNexus((x) => x.question);
  const pendingPlan = s?.pendingPlan;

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
      el.classList.add("ring-2", "ring-live", "rounded-xl", "transition-all");
      setTimeout(() => {
        el.classList.remove("ring-2", "ring-live", "rounded-xl", "transition-all");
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

  // Scroll listener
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
  }, [pinned, draft, thought, liveTools.length, s?.history.length, permission, question]);

  const reuseKey = s?.sessionId ?? "none";
  const deferredDraft = useDeferredValue(draft);
  const streaming = useMemo(
    () => (deferredDraft ? splitStreaming(deferredDraft, VISUAL_LANGS) : null),
    [deferredDraft],
  );

  const liveRouteLabel = useMemo(() => {
    const list = s?.history ?? [];
    for (let i = list.length - 1; i >= 0; i -= 1) {
      if (list[i].role === "user") {
        return parseUserTurn(list[i].content).routeLabel ?? (routerMode === "auto" ? "Auto" : undefined);
      }
    }
    return routerMode === "auto" ? "Auto" : undefined;
  }, [s?.history, routerMode]);

  return (
    <div className="relative min-h-0 flex-1 flex flex-col overflow-hidden bg-canvas">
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

      {/* Transcript Scroll Container */}
      <div ref={scrollRef} id="transcript-scroll" className="h-full overflow-y-auto [scrollbar-gutter:stable] px-3 sm:px-4 [overflow-anchor:none] scroll-pb-56 md:scroll-pb-48">
        {/* Left aligned column, max-width 46rem (~736px), 24px gaps between turns (Section 10) */}
        <div key={reuseKey} className="mx-auto flex w-full max-w-[46rem] flex-col gap-6 px-1 pb-[calc(14rem+env(safe-area-inset-bottom,0px))] md:pb-48 pt-6">
          {s?.historyHasMore && (
            <div className="py-2 text-center font-mono text-2xs text-fg-subtle" aria-live="polite">
              {loadingOlder ? "Loading earlier messages…" : "Scroll up to load earlier messages"}
            </div>
          )}

          {/* Empty / connecting hero */}
          {(!s || s.history.length === 0) &&
            !draft &&
            (welcome ? <WelcomeHero w={welcome} /> : <ConnectingHero />)}

          {/* History Messages */}
          {s?.history.map((m, idx, arr) => {
            let routeLabel: string | undefined;
            if (m.role === "assistant") {
              for (let j = idx - 1; j >= 0; j -= 1) {
                if (arr[j].role === "user") {
                  routeLabel = parseUserTurn(arr[j].content).routeLabel;
                  break;
                }
              }
            }
            return (
              <div key={m.id} id={`msg-${m.id}`}>
                {m.role === "user" ? (
                  <UserTurn m={m} />
                ) : m.role === "system" ? (
                  <SystemNotice m={m} />
                ) : (
                  <AssistantTurn m={m} routeLabel={routeLabel} />
                )}
              </div>
            );
          })}

          {/* Active Live Turn */}
          {(thinking || thought || draft || liveTools.length > 0 || permission || question || pendingPlan) && (
            <div className="space-y-3">
              <TurnHeader m={liveMessage} model={s?.model ?? ""} mode={s?.mode} routeLabel={liveRouteLabel} />

              {/* Thought block */}
              {thought && <ThinkingDisclosure text={thought} live />}

              {/* Live Tool activity on The Thread */}
              {liveTools.length > 0 && <TheThread calls={liveTools} live />}

              {/* Inline Decision Card for Permission Gate (Section 9 & 12) */}
              {permission && (
                <div className="relative pl-6 my-4">
                  <div className="absolute left-2.5 top-0 bottom-0 w-px bg-attn" />
                  <div className="absolute -left-[19px] top-2">
                    <div className="h-2.5 w-2.5 rounded-full border-2 border-attn bg-surface-1" />
                  </div>
                  <InlineDecisionCard
                    title={`Permission request: ${permission.action}`}
                    detail={`${permission.target || permission.tool} ${permission.preview ? `\n${permission.preview}` : ""}`}
                    primaryLabel="Allow once"
                    secondaryLabel="Allow for this session"
                    ghostLabel="Deny"
                    onPrimary={() => {
                      useNexus.setState({ permission: null });
                      void api.decide("once", permission.id).finally(() => resyncState());
                    }}
                    onSecondary={() => {
                      useNexus.setState({ permission: null });
                      void api.decide("always", permission.id).finally(() => resyncState());
                    }}
                    onGhost={() => {
                      useNexus.setState({ permission: null });
                      void api.decide("no", permission.id).finally(() => resyncState());
                    }}
                  />
                </div>
              )}

              {/* Inline Decision Card for /plan approval */}
              {pendingPlan && (
                <div className="relative pl-6 my-4">
                  <div className="absolute left-2.5 top-0 bottom-0 w-px bg-attn" />
                  <div className="absolute -left-[19px] top-2">
                    <div className="h-2.5 w-2.5 rounded-full border-2 border-attn bg-surface-1" />
                  </div>
                  <InlineDecisionCard
                    title="Plan approval"
                    detail="Review milestones. Approval switches to Build and starts execution."
                    primaryLabel="Approve & Build"
                    secondaryLabel="Refine"
                    ghostLabel="Discard"
                    onPrimary={() => { void approvePendingPlan(); }}
                    onSecondary={() => {
                      window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: "Refine plan: " }));
                    }}
                    onGhost={() => {
                      useNexus.setState((st) => ({
                        session: st.session ? { ...st.session, pendingPlan: undefined } : st.session,
                      }));
                      void api.plan("discard").finally(() => resyncState());
                    }}
                  />
                </div>
              )}

              {/* Live Streaming draft */}
              {streaming && (
                <>
                  {streaming.stable && <Markdown text={streaming.stable} />}
                  {streaming.pending && <StreamingVisualSkeleton kind={streaming.pending.lang} />}
                </>
              )}

              {/* Live Thinking indicator */}
              {thinking && !draft && (
                <div className="flex items-center gap-2 text-xs text-live font-medium">
                  <span className="h-2 w-2 rounded-full bg-live anim-live-pulse" />
                  <span>Reasoning…</span>
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Jump to latest button (Section 13) */}
      {!pinned && (
        <button
          onClick={() => {
            const el = scrollRef.current;
            el?.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
            setPinned(true);
          }}
          className="glass spring-press absolute bottom-52 md:bottom-44 left-1/2 -translate-x-1/2 z-30 flex items-center gap-1.5 rounded-full px-3.5 py-1.5 text-xs font-medium text-fg-muted hover:text-fg shadow-float transition border border-line"
        >
          <ArrowDown size={13} strokeWidth={1.5} />
          <span>Jump to latest</span>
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
