import type { Metadata, Viewport } from "next";
import { Instrument_Sans, JetBrains_Mono } from "next/font/google";
import "./globals.css";
import "katex/dist/katex.min.css";

const instrumentSans = Instrument_Sans({
  variable: "--font-instrument",
  subsets: ["latin"],
  display: "swap",
});

const jbmono = JetBrains_Mono({
  variable: "--font-jetbrains",
  subsets: ["latin"],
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
      <body className="flex min-h-full flex-col bg-canvas text-fg">
        <script dangerouslySetInnerHTML={{ __html: themeInit }} />
        {children}
      </body>
    </html>
  );
}
