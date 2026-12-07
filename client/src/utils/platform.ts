/** True when running on macOS (Tauri desktop build on a Mac). */
export function isMac(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Macintosh|Mac OS X/.test(navigator.userAgent);
}

/**
 * True when running on Linux (Tauri desktop build on Linux, WebKitGTK).
 * Android UAs also contain "Linux", so exclude them explicitly.
 */
export function isLinux(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
}

/** Label for the primary modifier key: "Cmd" on macOS, "Ctrl" elsewhere. */
export function modKeyLabel(): string {
  return isMac() ? "Cmd" : "Ctrl";
}

/** "Cmd+K" on macOS, "Ctrl+K" elsewhere. */
export function modKeyCombo(key: string): string {
  return `${modKeyLabel()}+${key}`;
}
