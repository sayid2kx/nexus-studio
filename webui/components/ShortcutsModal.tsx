"use client";

interface ShortcutsModalProps {
  open: boolean;
  onClose: () => void;
}

export function ShortcutsModal({ open, onClose }: ShortcutsModalProps) {
  if (!open) return null;

  const shortcuts = [
    {
      group: "Composer & Actions",
      items: [
        { kbd: ["Enter"], desc: "Send prompt or advance workflow" },
        { kbd: ["Shift", "Enter"], desc: "Insert line break in prompt" },
        { kbd: ["Esc"], desc: "Stop turn / cancel running agent / close dialog" },
        { kbd: ["/"], desc: "Open slash commands auto-completion palette" },
        { kbd: ["@"], desc: "Attach workspace file or document" },
      ],
    },
    {
      group: "Navigation & Modals",
      items: [
        { kbd: ["⌘ / Ctrl", "K"], desc: "Open Sessions & Chat History Vault" },
        { kbd: ["⌘ / Ctrl", "E"], desc: "Open Export Transcript dialog (MD, HTML, JSON)" },
        { kbd: ["⌘ / Ctrl", "S"], desc: "Open Session Analytics & Telemetry" },
        { kbd: ["⌘ / Ctrl", "B"], desc: "Toggle Workspace File Explorer drawer" },
        { kbd: ["?"], desc: "Open this Keyboard Shortcuts cheat sheet" },
      ],
    },
    {
      group: "Permission Gate",
      items: [
        { kbd: ["1"], desc: "Allow Once for this file/command" },
        { kbd: ["2"], desc: "Always Allow for target across session" },
        { kbd: ["3"], desc: "Deny permission request" },
      ],
    },
  ];

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm animate-in fade-in"
      onClick={onClose}
    >
      <div
        className="w-full max-w-xl flex flex-col rounded-2xl bg-slate-900/95 border border-slate-700/80 shadow-2xl overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-900/50">
          <div className="flex items-center gap-3">
            <span className="text-xl">⌨️</span>
            <div>
              <h2 className="text-base font-semibold text-slate-100">Keyboard Shortcuts</h2>
              <p className="text-xs text-slate-400">Master high-velocity keyboard navigation in Nexus Studio</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-slate-800 transition-colors"
          >
            ✕
          </button>
        </div>

        <div className="p-6 space-y-6 overflow-y-auto max-h-[70vh]">
          {shortcuts.map((group) => (
            <div key={group.group} className="space-y-2.5">
              <h3 className="text-xs uppercase font-semibold text-slate-400 tracking-wider">
                {group.group}
              </h3>
              <div className="space-y-2">
                {group.items.map((item, idx) => (
                  <div key={idx} className="flex items-center justify-between text-xs py-1">
                    <span className="text-slate-300">{item.desc}</span>
                    <div className="flex items-center gap-1">
                      {item.kbd.map((key, kIdx) => (
                        <kbd
                          key={kIdx}
                          className="px-2 py-0.5 rounded bg-slate-800 border border-slate-700 font-mono text-[11px] text-teal-300 shadow-sm"
                        >
                          {key}
                        </kbd>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>

        <div className="flex items-center justify-end px-6 py-3 border-t border-slate-800 bg-slate-900/50">
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-1.5 text-xs font-semibold rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-200 transition-colors"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
