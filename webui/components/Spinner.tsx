export default function Spinner() {
  return (
    <div className="relative inline-flex h-4 w-4 shrink-0 items-center justify-center" role="status" aria-label="Loading">
      <svg className="anim-orbit h-full w-full text-teal-bright" viewBox="0 0 24 24" fill="none">
        <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="2.4" className="opacity-15" />
        <path
          d="M12 3a9 9 0 0 1 9 9"
          stroke="url(#apple-spinner-gradient)"
          strokeWidth="2.4"
          strokeLinecap="round"
        />
        <defs>
          <linearGradient id="apple-spinner-gradient" x1="12" y1="3" x2="21" y2="12" gradientUnits="userSpaceOnUse">
            <stop stopColor="var(--color-teal-bright)" />
            <stop offset="1" stopColor="var(--color-violet-frost)" />
          </linearGradient>
        </defs>
      </svg>
    </div>
  );
}
