import type { Metadata, Viewport } from "next";
import { Inter, Instrument_Serif, JetBrains_Mono } from "next/font/google";
import Script from "next/script";
import "./globals.css";

// Inter — the web's closest cut to SF Pro: neutral, SF-graduated weights,
// already kerned, VARIABLE. Instrument Serif carries the wordmark in a
// "New York" flavor; JetBrains Mono idles under SF Mono-first stacks.
const inter = Inter({
  variable: "--font-inter",
  subsets: ["latin"],
});

const instrument = Instrument_Serif({
  variable: "--font-instrument",
  weight: "400",
  style: ["normal", "italic"],
  subsets: ["latin"],
});

const jbmono = JetBrains_Mono({
  variable: "--font-jbmono",
  subsets: ["latin"],
});

export const metadata: Metadata = {
  title: "nexus · workspace",
  description: "Your workspace co-driver — plan, build, review.",
};

export const viewport: Viewport = {
  themeColor: "#f3f7f2",
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html
      lang="en"
      className={`${inter.variable} ${instrument.variable} ${jbmono.variable} h-full antialiased`}
      suppressHydrationWarning
    >
      <body className="flex min-h-full flex-col">
        {children}
        <Script id="nexus-theme-init" strategy="beforeInteractive">
          {`try{const saved=localStorage.getItem("nexus-theme");document.documentElement.dataset.theme=saved==="dark"?"dark":"light"}catch{document.documentElement.dataset.theme="light"}`}
        </Script>
      </body>
    </html>
  );
}
