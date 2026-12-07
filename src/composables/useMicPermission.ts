import { onMounted, ref } from "vue";
import { isLinux } from "../utils/platform";

export type MicPermissionState = "unknown" | "granted" | "denied" | "prompt";

interface TauriGlobal {
  core?: { invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> };
}

function tauriInvoke(cmd: string): Promise<unknown> | null {
  const core = (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__?.core;
  if (!core?.invoke) return null;
  return core.invoke(cmd);
}

/**
 * Ask the host app (macOS desktop) for microphone access through AVFoundation.
 * This is what triggers the real system prompt and adds the app to System
 * Settings → Privacy & Security → Microphone — WKWebView's getUserMedia does
 * not reliably show that prompt on its own. Returns true when access is (or
 * already was) granted, false when denied. In a plain browser there is no
 * native layer, so this resolves true and getUserMedia prompts instead.
 */
export async function requestNativeMicAccess(): Promise<boolean> {
  try {
    const result = await tauriInvoke("request_microphone_access");
    return result === null ? true : Boolean(result);
  } catch {
    return true;
  }
}

/** Current native microphone authorization status on macOS desktop, if available. */
async function nativeMicStatus(): Promise<MicPermissionState | null> {
  try {
    const status = await tauriInvoke("microphone_access_status");
    if (typeof status !== "string") return null;
    if (status === "authorized") return "granted";
    if (status === "denied" || status === "restricted") return "denied";
    return "prompt";
  } catch {
    return null;
  }
}

/**
 * Microphone permission state for Whistle dictation (Labs). Reads the current
 * permission on mount (native TCC status on macOS desktop, Permissions API
 * elsewhere) and exposes `request()`, which prompts the user — natively on
 * macOS desktop so the real system dialog appears, via getUserMedia elsewhere.
 */
export function useMicPermission() {
  const state = ref<MicPermissionState>("unknown");

  async function readCurrent(): Promise<void> {
    // Linux desktop: mic access is disabled (webview permission handler denies
    // it in the Rust side), so report it as denied without asking anything.
    if (isLinux()) {
      state.value = "denied";
      return;
    }
    const native = await nativeMicStatus();
    if (native) {
      state.value = native;
      return;
    }
    try {
      const result = await navigator.permissions.query({ name: "microphone" as PermissionName });
      state.value = result.state === "granted" ? "granted" : result.state === "denied" ? "denied" : "prompt";
      result.onchange = () => {
        state.value = result.state === "granted" ? "granted" : result.state === "denied" ? "denied" : "prompt";
      };
    } catch {
      // Permissions API unavailable (e.g. Firefox) — leave as unknown until requested.
      state.value = "unknown";
    }
  }

  /** Prompts for mic access; resolves to the resulting state. */
  async function request(): Promise<MicPermissionState> {
    // Linux desktop: never prompt — mic access is disabled there.
    if (isLinux()) {
      state.value = "denied";
      return state.value;
    }
    if (!(await requestNativeMicAccess())) {
      state.value = "denied";
      return state.value;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      stream.getTracks().forEach((t) => t.stop());
      state.value = "granted";
    } catch {
      // getUserMedia can fail inside WKWebView even when TCC has authorized the
      // app — trust the native TCC status rather than the webview result.
      state.value = (await nativeMicStatus()) === "granted" ? "granted" : "denied";
    }
    return state.value;
  }

  onMounted(() => {
    void readCurrent();
  });

  return { state, request, readCurrent };
}
