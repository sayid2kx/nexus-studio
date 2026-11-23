"use client";

import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";
import {
  Code,
  Blocks,
  Bug,
  MessageSquare,
  PenTool,
  Stethoscope,
  GraduationCap,
  Sun,
  Moon,
  Check,
  AlertTriangle,
  Play,
  RotateCcw,
} from "lucide-react";

export default function DesignGalleryPage() {
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    if (typeof document !== "undefined") {
      return (document.documentElement.dataset.theme as "dark" | "light") || "dark";
    }
    return "dark";
  });
  const [runState, setRunState] = useState<"idle" | "live" | "wait">("live");
  const [activeTab, setActiveTab] = useState<"chat" | "plan" | "build">("chat");

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    setTheme(next);
    if (typeof document !== "undefined") {
      document.documentElement.dataset.theme = next;
      document.documentElement.style.colorScheme = next;
      try {
        localStorage.setItem("nexus-theme", next);
      } catch {}
    }
  };

  return (
    <div className="min-h-screen bg-canvas text-fg">
      {/* RunLine demo directly below header */}
      <div className="relative h-1 w-full bg-line overflow-hidden">
        {runState === "live" && (
          <div className="absolute inset-y-0 w-1/3 bg-live anim-runline" />
        )}
        {runState === "wait" && (
          <div className="absolute inset-y-0 w-1/3 bg-attn anim-runline" />
        )}
      </div>

      <header className="flex h-11 items-center justify-between border-b border-line px-6 bg-surface-1">
        <div className="flex items-center gap-3">
          <span className="font-semibold text-sm">Nexus Studio</span>
          <span className="text-fg-subtle text-xs">/</span>
          <span className="text-fg-muted text-xs">Design System Gallery</span>
        </div>
        <div className="flex items-center gap-3">
          <div className="flex items-center gap-1.5 text-xs text-fg-muted">
            <span>RunLine:</span>
            <button
              onClick={() => setRunState("idle")}
              className={`rounded px-2 py-0.5 text-xs ${
                runState === "idle" ? "bg-surface-3 text-fg" : "text-fg-subtle hover:text-fg"
              }`}
            >
              Idle
            </button>
            <button
              onClick={() => setRunState("live")}
              className={`rounded px-2 py-0.5 text-xs ${
                runState === "live" ? "bg-live-soft text-live font-medium" : "text-fg-subtle hover:text-fg"
              }`}
            >
              Live (Tide)
            </button>
            <button
              onClick={() => setRunState("wait")}
              className={`rounded px-2 py-0.5 text-xs ${
                runState === "wait" ? "bg-attn-soft text-attn font-medium" : "text-fg-subtle hover:text-fg"
              }`}
            >
              Wait (Brass)
            </button>
          </div>
          <button
            onClick={toggleTheme}
            className="flex h-7 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-xs text-fg hover:bg-surface-3 transition"
          >
            {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
            <span>{theme === "dark" ? "Light (Frost)" : "Dark"}</span>
          </button>
        </div>
      </header>

      <main className="mx-auto max-w-5xl space-y-12 px-6 py-10">
        {/* Intro */}
        <section className="space-y-2">
          <h1 className="text-3xl font-semibold tracking-tight text-fg">Nexus Studio Design System</h1>
          <p className="text-base text-fg-muted max-w-2xl">
            A workshop where an agent works and a person decides. Calm, precise and quiet everywhere except one place: The Thread.
          </p>
        </section>

        {/* 1. Color Tokens */}
        <section className="space-y-4">
          <h2 className="text-xl font-semibold text-fg border-b border-line pb-2">1. Color Tokens (OKLCH)</h2>
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-4 lg:grid-cols-6">
            <ColorSwatch name="canvas" bg="bg-canvas" border="border-line" desc="App background" />
            <ColorSwatch name="surface-1" bg="bg-surface-1" border="border-line" desc="Panels, inputs" />
            <ColorSwatch name="surface-2" bg="bg-surface-2" border="border-line" desc="Hover, selected" />
            <ColorSwatch name="surface-3" bg="bg-surface-3" border="border-line" desc="Pressed, thumb" />
            <ColorSwatch name="fg" bg="bg-fg" text="text-canvas" desc="Primary text" />
            <ColorSwatch name="fg-muted" bg="bg-fg-muted" text="text-canvas" desc="Supporting text" />
            <ColorSwatch name="fg-subtle" bg="bg-fg-subtle" text="text-canvas" desc="Timestamps, hints" />
            <ColorSwatch name="primary" bg="bg-primary" text="text-primary-fg" desc="Main call to action" />
            <ColorSwatch name="live (tide)" bg="bg-live" text="text-canvas" desc="Agent working" />
            <ColorSwatch name="live-soft" bg="bg-live-soft" text="text-live" border="border-line" desc="12% tide tint" />
            <ColorSwatch name="attn (brass)" bg="bg-attn" text="text-canvas" desc="Waiting for person" />
            <ColorSwatch name="attn-soft" bg="bg-attn-soft" text="text-attn" border="border-line" desc="12% brass tint" />
            <ColorSwatch name="ok" bg="bg-ok" text="text-canvas" desc="Finished successfully" />
            <ColorSwatch name="ok-soft" bg="bg-ok-soft" text="text-ok" border="border-line" desc="12% ok tint" />
            <ColorSwatch name="err" bg="bg-err" text="text-canvas" desc="Failed or destructive" />
            <ColorSwatch name="err-soft" bg="bg-err-soft" text="text-err" border="border-line" desc="12% err tint" />
          </div>
        </section>

        {/* 2. Typography Scale */}
        <section className="space-y-4">
          <h2 className="text-xl font-semibold text-fg border-b border-line pb-2">2. Typography Scale (Instrument Sans & JetBrains Mono)</h2>
          <div className="space-y-3 rounded-xl border border-line bg-surface-1 p-6">
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-3xl font-semibold tracking-tight">text-3xl: 34 / 40 (Onboarding & Hero)</span>
              <span className="font-mono text-xs text-fg-subtle">34px</span>
            </div>
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-2xl font-semibold">text-2xl: 26 / 32 (Page Titles)</span>
              <span className="font-mono text-xs text-fg-subtle">26px</span>
            </div>
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-xl font-semibold">text-xl: 20 / 26 (Panel Titles)</span>
              <span className="font-mono text-xs text-fg-subtle">20px</span>
            </div>
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-lg font-medium">text-lg: 16 / 24 (Dialog & Panel Headings)</span>
              <span className="font-mono text-xs text-fg-subtle">16px</span>
            </div>
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-base text-fg">text-base: 14 / 22 (Body & Prose text-wrap: pretty)</span>
              <span className="font-mono text-xs text-fg-subtle">14px</span>
            </div>
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-sm text-fg-muted font-medium">text-sm: 13 / 20 (Controls, Step Titles, Rows)</span>
              <span className="font-mono text-xs text-fg-subtle">13px</span>
            </div>
            <div className="flex items-baseline justify-between border-b border-line/50 pb-2">
              <span className="text-xs text-fg-subtle">text-xs: 12 / 18 (Secondary Text & Timestamps)</span>
              <span className="font-mono text-xs text-fg-subtle">12px</span>
            </div>
            <div className="flex items-baseline justify-between">
              <span className="text-2xs font-medium text-fg-subtle uppercase">text-2xs: 11 / 16 (Badges & Keycaps Only)</span>
              <span className="font-mono text-xs text-fg-subtle">11px</span>
            </div>
          </div>
        </section>

        {/* 3. The Thread & Signature Nodes */}
        <section className="space-y-4">
          <h2 className="text-xl font-semibold text-fg border-b border-line pb-2">3. The Signature: The Thread</h2>
          <p className="text-sm text-fg-muted">
            A single hairline links steps, checkpoints and decisions. State is encoded by shape and color together.
          </p>

          <div className="rounded-xl border border-line bg-surface-1 p-6">
            <div className="relative pl-6 space-y-6">
              {/* Vertical Thread Hairline */}
              <div className="absolute left-2.5 top-2 bottom-2 w-px bg-line" />

              {/* Step 1: Checkpoint */}
              <div className="relative flex items-start gap-3">
                <div className="absolute -left-[19px] top-1 h-3 w-3 rotate-45 border border-line-strong bg-surface-2" />
                <div className="flex-1">
                  <div className="flex items-center justify-between text-sm">
                    <span className="font-medium text-fg">Checkpoint created</span>
                    <span className="font-mono text-xs tabular-nums text-fg-subtle">09:41</span>
                  </div>
                  <p className="text-xs text-fg-muted">Branch main synced with origin/main</p>
                </div>
              </div>

              {/* Step 2: Done */}
              <div className="relative flex items-start gap-3">
                <div className="absolute -left-[17px] top-1.5 h-2 w-2 rounded-full bg-fg-subtle" />
                <div className="flex-1">
                  <div className="flex items-center justify-between text-sm">
                    <span className="text-fg">Read 4 project files</span>
                    <span className="font-mono text-xs tabular-nums text-fg-subtle">45ms</span>
                  </div>
                  <span className="font-mono text-xs text-fg-subtle">src/lib.rs, Cargo.toml, src/types.rs</span>
                </div>
              </div>

              {/* Step 3: Wait / Decision Card */}
              <div className="relative flex items-start gap-3">
                <div className="absolute -left-[18px] top-1.5 h-2.5 w-2.5 rounded-full border-2 border-attn bg-surface-1" />
                <div className="flex-1 space-y-2">
                  <div className="flex items-center justify-between text-sm">
                    <span className="font-medium text-attn">Decision required: Permission request</span>
                    <span className="font-mono text-xs tabular-nums text-attn">Waiting</span>
                  </div>

                  {/* Decision Card */}
                  <div className="rounded-xl border border-attn/35 bg-attn-soft p-4 space-y-3">
                    <div className="flex items-center justify-between">
                      <span className="text-sm font-medium text-fg">Run shell command?</span>
                      <span className="font-mono text-xs text-attn bg-attn/10 px-2 py-0.5 rounded">cargo test</span>
                    </div>
                    <p className="text-xs text-fg-muted">
                      The agent wants to execute <code className="font-mono text-fg">cargo test --lib</code> in workspace root.
                    </p>
                    <div className="flex items-center gap-2 pt-1">
                      <button className="h-8 rounded-md bg-primary px-3 text-xs font-medium text-primary-fg hover:opacity-90 transition">
                        Allow once
                      </button>
                      <button className="h-8 rounded-md border border-line bg-surface-2 px-3 text-xs font-medium text-fg hover:bg-surface-3 transition">
                        Allow for this session
                      </button>
                      <button className="h-8 rounded-md px-3 text-xs font-medium text-fg-muted hover:text-fg transition">
                        Deny
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              {/* Step 4: Live */}
              <div className="relative flex items-start gap-3">
                <div className="absolute -left-[18px] top-1.5 h-2.5 w-2.5 rounded-full bg-live anim-live-pulse" />
                <div className="flex-1">
                  <div className="flex items-center justify-between text-sm">
                    <span className="font-medium text-live">Executing test suite…</span>
                    <span className="font-mono text-xs tabular-nums text-live">running</span>
                  </div>
                  <span className="text-xs text-fg-muted">Running unit tests in parallel</span>
                </div>
              </div>

              {/* Step 5: Error */}
              <div className="relative flex items-start gap-3">
                <div className="absolute -left-[17px] top-1.5 h-2 w-2 rounded-full bg-err" />
                <div className="flex-1">
                  <div className="flex items-center justify-between text-sm">
                    <span className="text-err font-medium">Test failed</span>
                    <span className="font-mono text-xs tabular-nums text-err">exit 1</span>
                  </div>
                  <p className="text-xs text-fg-muted">1 test panicked in src/tools/executor.rs</p>
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* 4. Controls & Components */}
        <section className="space-y-4">
          <h2 className="text-xl font-semibold text-fg border-b border-line pb-2">4. Controls & Shapes</h2>

          <div className="grid gap-6 sm:grid-cols-2">
            {/* Segmented Control */}
            <div className="rounded-xl border border-line bg-surface-1 p-5 space-y-3">
              <span className="text-xs font-medium text-fg-muted">Segmented Control (32px high, equal width)</span>
              <div className="flex h-8 rounded-lg border border-line bg-surface-2 p-0.5">
                {(["chat", "plan", "build"] as const).map((tab) => (
                  <button
                    key={tab}
                    onClick={() => setActiveTab(tab)}
                    className={`flex-1 rounded-md text-xs font-medium capitalize transition-all duration-300 ${
                      activeTab === tab
                        ? "bg-surface-1 text-fg shadow-sm"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    {tab}
                  </button>
                ))}
              </div>
            </div>

            {/* Badges and Keycaps */}
            <div className="rounded-xl border border-line bg-surface-1 p-5 space-y-3">
              <span className="text-xs font-medium text-fg-muted">Badges & Keycaps</span>
              <div className="flex flex-wrap items-center gap-2">
                <span className="inline-flex items-center rounded-full bg-live-soft px-2.5 py-0.5 text-2xs font-medium text-live border border-live/25">
                  ● Agent live
                </span>
                <span className="inline-flex items-center rounded-full bg-attn-soft px-2.5 py-0.5 text-2xs font-medium text-attn border border-attn/25">
                  Wait
                </span>
                <span className="inline-flex items-center rounded-full bg-ok-soft px-2.5 py-0.5 text-2xs font-medium text-ok border border-ok/25">
                  ✓ Passed
                </span>
                <span className="inline-flex items-center rounded-full bg-err-soft px-2.5 py-0.5 text-2xs font-medium text-err border border-err/25">
                  Failed
                </span>
                <kbd className="kbd">⌘K</kbd>
                <kbd className="kbd">Esc</kbd>
                <kbd className="kbd">↵</kbd>
              </div>
            </div>

            {/* Buttons */}
            <div className="rounded-xl border border-line bg-surface-1 p-5 space-y-3">
              <span className="text-xs font-medium text-fg-muted">Button Variants & Heights</span>
              <div className="flex flex-wrap items-center gap-2">
                <button className="h-7 rounded-md bg-primary px-2.5 text-xs font-medium text-primary-fg hover:opacity-90 transition">
                  Primary 28px
                </button>
                <button className="h-8 rounded-md bg-primary px-3 text-sm font-medium text-primary-fg hover:opacity-90 transition">
                  Primary 32px
                </button>
                <button className="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-fg hover:opacity-90 transition">
                  Primary 36px
                </button>
                <button className="h-8 rounded-md border border-line bg-surface-2 px-3 text-sm font-medium text-fg hover:bg-surface-3 transition">
                  Secondary
                </button>
                <button className="h-8 rounded-md px-3 text-sm font-medium text-fg-muted hover:text-fg transition">
                  Ghost
                </button>
                <button className="h-8 rounded-md bg-err-soft text-err px-3 text-sm font-medium hover:bg-err/20 transition">
                  Danger
                </button>
              </div>
            </div>

            {/* Inputs & Form Fields */}
            <div className="rounded-xl border border-line bg-surface-1 p-5 space-y-3">
              <span className="text-xs font-medium text-fg-muted">Input with field-edge (36px high)</span>
              <div className="space-y-2">
                <input
                  type="text"
                  placeholder="Focus me to see tide focus ring..."
                  className="h-9 w-full rounded-md border border-field-edge bg-surface-1 px-3 text-sm text-fg placeholder:text-fg-subtle outline-none focus:border-live focus:ring-2 focus:ring-live/20 transition"
                />
              </div>
            </div>
          </div>
        </section>

        {/* 5. Lucide Mode Icons */}
        <section className="space-y-4">
          <h2 className="text-xl font-semibold text-fg border-b border-line pb-2">5. Mode Icons (lucide, 1.5 stroke)</h2>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4 lg:grid-cols-7">
            <ModeIconCard icon={<Code size={18} strokeWidth={1.5} />} label="Coding" />
            <ModeIconCard icon={<Blocks size={18} strokeWidth={1.5} />} label="Architect" />
            <ModeIconCard icon={<Bug size={18} strokeWidth={1.5} />} label="Debugger" />
            <ModeIconCard icon={<MessageSquare size={18} strokeWidth={1.5} />} label="General" />
            <ModeIconCard icon={<PenTool size={18} strokeWidth={1.5} />} label="Creative" />
            <ModeIconCard icon={<Stethoscope size={18} strokeWidth={1.5} />} label="Medical" />
            <ModeIconCard icon={<GraduationCap size={18} strokeWidth={1.5} />} label="Tutor" />
          </div>
        </section>

        {/* 6. Code & Diff Block */}
        <section className="space-y-4">
          <h2 className="text-xl font-semibold text-fg border-b border-line pb-2">6. Code & Diff Block</h2>
          <div className="rounded-xl border border-line bg-surface-1 overflow-hidden">
            <div className="flex h-9 items-center justify-between border-b border-line px-4 bg-surface-2 text-xs">
              <span className="font-mono text-fg-muted">src/tools/executor.rs</span>
              <button className="text-fg-subtle hover:text-fg transition">Copy</button>
            </div>
            <div className="p-4 font-mono text-xs leading-relaxed overflow-x-auto space-y-0.5">
              <div className="text-fg-subtle">@@ -14,5 +14,5 @@ pub async fn execute_tool(call: &amp;ToolCall) &#123;</div>
              <div className="bg-err-soft text-err px-2 py-0.5 rounded">-    let old_buffer = RingBuffer::new(1024);</div>
              <div className="bg-ok-soft text-ok px-2 py-0.5 rounded">+    let new_buffer = RingBuffer::with_capacity(4096);</div>
              <div className="text-fg px-2">     new_buffer.flush().await?;</div>
            </div>
          </div>
        </section>
      </main>
    </div>
  );
}

function ColorSwatch({
  name,
  bg,
  text = "text-fg",
  border = "",
  desc,
}: {
  name: string;
  bg: string;
  text?: string;
  border?: string;
  desc: string;
}) {
  return (
    <div className="space-y-1.5">
      <div className={`h-14 w-full rounded-lg ${bg} ${border ? `border ${border}` : ""} flex items-center justify-center p-2`}>
        <span className={`text-xs font-mono font-medium ${text}`}>{name}</span>
      </div>
      <p className="text-2xs text-fg-subtle leading-tight">{desc}</p>
    </div>
  );
}

function ModeIconCard({ icon, label }: { icon: React.ReactNode; label: string }) {
  return (
    <div className="flex flex-col items-center gap-2 rounded-lg border border-line bg-surface-1 p-3 text-center">
      <div className="text-fg-muted">{icon}</div>
      <span className="text-xs font-medium text-fg">{label}</span>
    </div>
  );
}
