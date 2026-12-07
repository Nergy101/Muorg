/**
 * True when running on Linux (the Tauri desktop build uses WebKitGTK there).
 * Android UAs also contain "Linux", so exclude them explicitly.
 */
export function isLinux(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
}
