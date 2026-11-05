import Link from "next/link";

export default function NotFound() {
  return (
    <main className="grid h-dvh place-items-center px-4">
      <section className="glass w-full max-w-md rounded-dialog p-7 anim-sheet text-center">
        <p className="text-[11px] font-semibold uppercase tracking-[0.14em] text-frost-faint">
          404
        </p>
        <h1 className="mt-2 font-display text-[26px] tracking-tight text-frost">
          This page doesn&apos;t exist
        </h1>
        <p className="mt-2 text-[13px] leading-relaxed text-frost-dim">
          Nexus is a single-workspace app — everything lives on the home screen.
        </p>
        <Link
          href="/"
          className="mt-5 inline-block rounded-[12px] bg-teal-core px-5 py-2.5 text-[14px] font-medium text-white transition hover:brightness-110"
        >
          Back to the workspace
        </Link>
      </section>
    </main>
  );
}
