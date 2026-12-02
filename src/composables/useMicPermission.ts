import { onMounted, ref } from "vue";

export type MicPermissionState = "unknown" | "granted" | "denied" | "prompt";

/**
 * Microphone permission state for Whistle dictation (Labs). Reads the current
 * permission on mount (where the Permissions API is available) and exposes
 * `request()`, which prompts the user with a real getUserMedia call.
 */
export function useMicPermission() {
  const state = ref<MicPermissionState>("unknown");

  async function readCurrent(): Promise<void> {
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
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      stream.getTracks().forEach((t) => t.stop());
      state.value = "granted";
    } catch {
      state.value = "denied";
    }
    return state.value;
  }

  onMounted(() => {
    void readCurrent();
  });

  return { state, request, readCurrent };
}
