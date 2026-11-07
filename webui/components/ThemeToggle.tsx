"use client";

/** Apple-style fluid appearance toggle (Sun / Moon) */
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
    const themeColor = next === "dark" ? "#0a0a0c" : "#fbfbfd";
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
      className="grid h-8 w-8 place-items-center rounded-full border border-line bg-panel-soft text-frost-dim transition-all duration-200 hover:bg-panel-hover hover:text-frost active:scale-90"
    >
      <svg className="theme-icon-sun transition-transform duration-300 hover:rotate-45" width="15" height="15" viewBox="0 0 20 20" fill="none" aria-hidden="true">
        <circle cx="10" cy="10" r="3.5" stroke="currentColor" strokeWidth="1.6" />
        <path d="M10 2v2M10 16v2M18 10h-2M4 10H2m13.66-5.66-1.42 1.42M5.76 14.24l-1.42 1.42m11.32 0-1.42-1.42M5.76 5.76 4.34 4.34" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
      </svg>
      <svg className="theme-icon-moon transition-transform duration-300 hover:-rotate-12" width="15" height="15" viewBox="0 0 20 20" fill="none" aria-hidden="true">
        <path d="M17 12.3A7.5 7.5 0 0 1 7.7 3a7.5 7.5 0 1 0 9.3 9.3Z" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
      </svg>
    </button>
  );
}
