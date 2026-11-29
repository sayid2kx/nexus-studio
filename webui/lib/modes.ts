/** Modes that belong to the Build workspace pillar. */
export function isBuildMode(mode: string | null | undefined): boolean {
  return mode === "code" || mode === "debug";
}
