export default function Spinner() {
  return (
    <div className="relative h-5 w-5" role="status" aria-label="Loading">
      <div className="absolute inset-0 rounded-full border border-ink-700" />
      <div className="anim-orbit absolute inset-0">
        <span className="absolute left-1/2 top-[-1px] h-1 w-1 -translate-x-1/2 rounded-full bg-teal-bright shadow-[0_0_8px_2px_rgb(79_121_87/0.35)]" />
      </div>
    </div>
  );
}
