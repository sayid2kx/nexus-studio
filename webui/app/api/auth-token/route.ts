import { NextResponse } from "next/server";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";

export async function GET() {
  // 1. Check environment variable
  const envToken = process.env.NEXUS_AUTH_TOKEN || process.env.NEXT_PUBLIC_NEXUS_TOKEN;
  if (envToken && envToken.trim()) {
    return NextResponse.json({ ok: true, token: envToken.trim() });
  }

  // 2. Check ~/.nexus-cli/auth_token
  try {
    const tokenPath = path.join(os.homedir(), ".nexus-cli", "auth_token");
    if (fs.existsSync(tokenPath)) {
      const token = fs.readFileSync(tokenPath, "utf-8").trim();
      if (token) {
        return NextResponse.json({ ok: true, token });
      }
    }
  } catch {}

  return NextResponse.json({ ok: false, token: null });
}
