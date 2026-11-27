/**
 * Shared tool-risk classification — drives the dots on tool cards, the
 * permission gate's tone and the copy on the permission dialog.
 */

export type Risk = "mutating" | "dangerous" | "neutral";

export const RISK: Record<string, Risk> = {
  write_file: "mutating",
  edit_file: "mutating",
  run_command: "dangerous",
  manage_process: "dangerous",
  run_shell: "dangerous",
  download_file: "mutating",
  search_replace: "mutating",
};

export function riskFor(tool: string): Risk {
  return RISK[tool] ?? "neutral";
}

/** Short human label for the permission gate kicker / card pills. */
export function riskLabel(tool: string): string {
  switch (riskFor(tool)) {
    case "dangerous":
      if (tool === "manage_process") return "Background process";
      return "Destructive command";
    case "mutating":
      if (tool === "write_file" || tool === "edit_file") return "File change";
      return "Changes files";
    default:
      return "Read only";
  }
}

/** Accent used to tint a permission request (ember = destructive). */
export function riskAccent(tool: string): "ember" | "amber" | "frost" {
  switch (riskFor(tool)) {
    case "dangerous":
      return "ember";
    case "mutating":
      return "amber";
    default:
      return "frost";
  }
}
