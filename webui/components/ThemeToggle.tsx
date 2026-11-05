"use client";

/** Light sage paper and dark moss night appearance switch. */
export default function ThemeToggle() {
  const toggle = () => {
    const root = document.documentElement;
    const next = root.dataset.theme === "dark" ? "light" : "dark";
    root.dataset.theme = next;
    root.style.colorScheme = next;
    try {
      localStorage.setItem("nexus-theme", next);
    } catch {
      // The current page still changes theme when storage is unavailable.
    }
    // Pin every theme-color meta to the chosen scheme (a manual choice
    // outranks prefers-color-scheme for browser chrome).
    const themeColor = next === "dark" ? "#111713" : "#f3f7f2";
    document
      .querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')
      .forEach((meta) => {
        meta.content = themeColor;
      });
  };

  return (
    <button
      type="button"
      onClick={toggle}
      aria-label="Toggle light and dark appearance"
      title="Switch appearance"
      className="grid h-9 w-9 place-items-center rounded-full border border-line bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95"
    >
      <svg className="theme-icon-sun" width="16" height="16" viewBox="0 0 20 20" fill="none" aria-hidden="true">
        <circle cx="10" cy="10" r="3.25" stroke="currentColor" strokeWidth="1.5" />
        <path d="M10 2.5v1.6M10 15.9v1.6M17.5 10h-1.6M4.1 10H2.5m12.8-5.3-1.1 1.1M5.8 14.2l-1.1 1.1m10.6 0-1.1-1.1M5.8 5.8 4.7 4.7" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
      <svg className="theme-icon-moon" width="16" height="16" viewBox="0 0 20 20" fill="none" aria-hidden="true">
        <path d="M16.8 12.1A7 7 0 0 1 7.9 3.2a7.2 7.2 0 1 0 8.9 8.9Z" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
      </svg>
    </button>
  );
}
