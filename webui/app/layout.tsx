import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import "./globals.css";
import "katex/dist/katex.min.css";

const instrumentSans = localFont({
  src: "./fonts/InstrumentSans-Variable.woff2",
  variable: "--font-instrument",
  weight: "400 700",
  style: "normal",
  display: "swap",
  declarations: [{ prop: "font-stretch", value: "100%" }],
});

const jbmono = localFont({
  src: "./fonts/JetBrainsMono-Variable.woff2",
  variable: "--font-jetbrains",
  weight: "100 800",
  style: "normal",
  display: "swap",
});

export const metadata: Metadata = {
  applicationName: "Nexus Studio",
  title: "nexus studio · workspace",
  description: "Your workspace co-driver — plan, build, review.",
  robots: { index: false, follow: false },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#F5F7F8" },
    { media: "(prefers-color-scheme: dark)", color: "#0A0D0E" },
  ],
};

// Runs synchronously before first paint: applies the stored theme (or the
// system preference) to <html> so the page never flashes the wrong palette.
const themeInit = [
  'try{',
  'const saved=localStorage.getItem("nexus-theme");',
  'const theme=saved==="dark"||saved==="light"?saved',
  ':(window.matchMedia("(prefers-color-scheme: light)").matches?"light":"dark");',
  'const root=document.documentElement;',
  'root.dataset.theme=theme;',
  'root.style.colorScheme=theme;',
  '}catch(e){document.documentElement.dataset.theme="dark";document.documentElement.style.colorScheme="dark"}',
].join("");

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html
      lang="en"
      className={`${instrumentSans.variable} ${jbmono.variable} h-full antialiased font-sans`}
      suppressHydrationWarning
    >
      <body className="flex min-h-full flex-col bg-canvas text-fg" suppressHydrationWarning>
        <script dangerouslySetInnerHTML={{ __html: themeInit }} />
        {children}
      </body>
    </html>
  );
}
