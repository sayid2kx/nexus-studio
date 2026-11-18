import type { Metadata, Viewport } from "next";
import { Inter, Instrument_Serif, JetBrains_Mono } from "next/font/google";
import "./globals.css";
import "katex/dist/katex.min.css";

// Inter — the web's closest cut to SF Pro: neutral, SF-graduated weights,
// already kerned, VARIABLE. Instrument Serif carries the wordmark in a
// "New York" flavor; JetBrains Mono is the mono fallback.
const inter = Inter({
  variable: "--font-inter",
  subsets: ["latin"],
  display: "swap",
});

const instrument = Instrument_Serif({
  variable: "--font-instrument",
  weight: "400",
  style: ["normal", "italic"],
  subsets: ["latin"],
  display: "swap",
});

const jbmono = JetBrains_Mono({
  variable: "--font-jbmono",
  subsets: ["latin"],
  display: "swap",
});

export const metadata: Metadata = {
  applicationName: "Nexus Studio",
  title: "nexus studio · workspace",
  description: "Your workspace co-driver — plan, build, review.",
  // Local sidecar UI, never meant to be indexed.
  robots: { index: false, follow: false },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#fbfbfd" },
    { media: "(prefers-color-scheme: dark)", color: "#0a0a0c" },
  ],
};

// Runs synchronously before first paint: applies the stored theme (or the
// system preference) to <html> so the page never flashes the wrong palette.
const themeInit = [
  'try{',
  'const saved=localStorage.getItem("nexus-theme");',
  'const theme=saved==="dark"||saved==="light"?saved',
  ':(window.matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light");',
  'const root=document.documentElement;',
  'root.dataset.theme=theme;',
  'root.style.colorScheme=theme;',
  '}catch(e){document.documentElement.dataset.theme="light";document.documentElement.style.colorScheme="light"}',
].join("");

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html
      lang="en"
      className={`${inter.variable} ${instrument.variable} ${jbmono.variable} h-full antialiased`}
      suppressHydrationWarning
    >
      <body className="flex min-h-full flex-col">
        <script dangerouslySetInnerHTML={{ __html: themeInit }} />
        {children}
      </body>
    </html>
  );
}
