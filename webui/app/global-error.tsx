"use client";

// Global error boundary — replaces the root layout, so it must render its
// own <html>/<body> and cannot rely on globals.css. Honors the OS color
// scheme; a hard failure is no place for a theme toggle.

export default function GlobalError({
  retry,
}: {
  error: unknown;
  retry: () => void;
}) {
  return (
    <html lang="en">
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta name="theme-color" content="#111713" media="(prefers-color-scheme: dark)" />
        <meta name="theme-color" content="#f3f7f2" media="(prefers-color-scheme: light)" />
        <title>nexus studio · something went wrong</title>
        <style>{`
          :root { color-scheme: light dark; }
          body {
            margin: 0;
            min-height: 100dvh;
            display: grid;
            place-items: center;
            padding: 1rem;
            font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif;
            background: #f3f7f2;
            color: #1e2b21;
          }
          @media (prefers-color-scheme: dark) {
            body { background: #111713; color: #edf4ed; }
            .card { border-color: rgb(221 236 222 / 0.12); background: #171f19; }
            .button { background: #397a49; }
          }
          .card {
            border: 1px solid #d7e1d7;
            background: #ffffff;
            border-radius: 24px;
            padding: 1.75rem;
            max-width: 26rem;
            text-align: center;
          }
          .button {
            margin-top: 1.25rem;
            border: 0;
            border-radius: 12px;
            background: #4f7957;
            color: #ffffff;
            font: inherit;
            font-weight: 600;
            padding: 0.65rem 1.4rem;
            cursor: pointer;
          }
        `}</style>
      </head>
      <body>
        <main className="card" role="alert">
          <h1 style={{ fontSize: "1.25rem", margin: "0 0 0.5rem" }}>
            nexus studio hit a fatal error
          </h1>
          <p style={{ margin: 0, lineHeight: 1.6, opacity: 0.85 }}>
            Reload the workspace. Your chats live on the server, not in this tab.
          </p>
          <button className="button" type="button" onClick={() => retry()}>
            Reload
          </button>
        </main>
      </body>
    </html>
  );
}
