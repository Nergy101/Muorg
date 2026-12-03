import { computed, ref, watch } from "vue";
import { defineStore } from "pinia";
import * as castApi from "../api/cast";
import { showToast } from "../state/toast";

export type CastSessionStatus =
  | { status: "idle" }
  | { status: "connecting" }
  | { status: "transcoding" }
  | { status: "playing"; positionSecs?: number }
  | { status: "paused"; positionSecs?: number }
  | { status: "stopped"; finished: boolean }
  | { status: "error"; message: string };

export interface CastDevice {
  id: string;
  name: string;
  address: string;
  port: number;
}

export const useCastStore = defineStore("cast", () => {
  const castStatus = ref<CastSessionStatus>({ status: "idle" });
  const connectedDeviceId = ref<string | null>(null);
  const connectedDeviceName = ref<string | null>(null);
  const discoveredDevices = ref<CastDevice[]>([]);
  const castVolume = ref<number | null>(null);
  /** Session id returned by castPlay when this device started the cast. */
  const sessionId = ref<string | null>(null);

  const isCasting = computed(() =>
    ["playing", "paused", "transcoding", "connecting"].includes(castStatus.value.status),
  );

  const pendingCastResume = ref(false);
  function setPendingCastResume(v: boolean) {
    pendingCastResume.value = v;
  }

  const castError = computed(() =>
    castStatus.value.status === "error"
      ? (castStatus.value as { status: "error"; message: string }).message
      : null,
  );

  // track-ended callbacks registered by the player
  const _trackEndedCallbacks: (() => void)[] = [];
  function onTrackEnded(cb: () => void) {
    _trackEndedCallbacks.push(cb);
    return () => {
      const i = _trackEndedCallbacks.indexOf(cb);
      if (i >= 0) _trackEndedCallbacks.splice(i, 1);
    };
  }

  /** Set by stopCast(): while the server session is still winding down (its
   *  connect can block for seconds), status polls must not resurrect the
   *  "connecting" state we just cleared locally. Cleared on any terminal or
   *  new-session status. */
  let castCancelled = false;

  function handleStatusEvent(payload: CastSessionStatus) {
    if (castCancelled && (payload.status === "connecting" || payload.status === "transcoding")) {
      return; // stale in-flight status from the session we just cancelled
    }
    if (payload.status !== "connecting" && payload.status !== "transcoding") {
      castCancelled = false;
    }
    const prev = castStatus.value.status;
    castStatus.value = payload;

    if (payload.status === "stopped" && payload.finished) {
      for (const cb of _trackEndedCallbacks) cb();
    } else if (payload.status === "error") {
      // Surface the failure — the picker closes itself once a device is
      // picked, so without a toast a failed connect would be invisible.
      if (prev !== "error") {
        showToast(`Cast failed: ${payload.message}`, 6000);
      }
      connectedDeviceId.value = null;
      connectedDeviceName.value = null;
      castVolume.value = null;
      sessionId.value = null;
    }

    // When cast confirms it's playing after a track change, clear the pending flag
    // so the local (muted) audio element resumes position tracking.
    if (prev !== "playing" && payload.status === "playing" && pendingCastResume.value) {
      pendingCastResume.value = false;
    }
  }

  function handleDeviceListEvent(devices: CastDevice[]) {
    discoveredDevices.value = devices;
  }

  function setConnectedDevice(id: string, name: string) {
    castCancelled = false;
    connectedDeviceId.value = id;
    connectedDeviceName.value = name;
    sessionId.value = null;
  }

  function setSessionId(id: string | null) {
    sessionId.value = id;
  }

  /**
   * Called on every status poll with the server's current session id.
   * There is one global cast session per server: if we started a cast (we
   * hold a session id) but the server reports an active session carrying a
   * different id, another device took the session over. Clear our local cast
   * state so the UI stops showing "casting". Returns true when a takeover was
   * detected, so the caller can notify the user (fires once per takeover).
   */
  function handleSessionId(polledSessionId: string): boolean {
    if (sessionId.value === null) return false;
    if (!isCasting.value) return false;
    if (polledSessionId === "" || polledSessionId === sessionId.value) return false;
    sessionId.value = null;
    connectedDeviceId.value = null;
    connectedDeviceName.value = null;
    castVolume.value = null;
    return true;
  }

  // Hard cap on the "connecting" state: if the server hasn't moved past
  // connecting within 10s, give up locally (the server-side timeouts cover
  // the actual socket, this covers the UI/session state) so the popover and
  // button never sit in "Connecting…" forever.
  let connectTimer: ReturnType<typeof setTimeout> | null = null;
  watch(castStatus, (s) => {
    if (s.status === "connecting") {
      if (connectTimer) clearTimeout(connectTimer);
      connectTimer = setTimeout(() => {
        if (castStatus.value.status === "connecting") {
          showToast("Cast connection timed out", 5000);
          void stopCast();
        }
      }, 10_000);
    } else if (connectTimer) {
      clearTimeout(connectTimer);
      connectTimer = null;
    }
  });

  async function stopCast() {
    connectedDeviceId.value = null;
    connectedDeviceName.value = null;
    castVolume.value = null;
    sessionId.value = null;
    // Reset the status locally too: the server may be stuck in a blocking
    // connect and keep reporting "connecting", which would otherwise overwrite
    // this reset on the next status poll and leave the UI stuck.
    castCancelled = true;
    castStatus.value = { status: "idle" };
    try {
      await castApi.castStop();
    } catch (e) {
      console.error("[Cast] stop error:", e);
    }
  }

  function handleVolumeEvent(level: number) {
    castVolume.value = level;
  }

  async function setCastVolume(level: number) {
    const clamped = Math.min(1, Math.max(0, level));
    castVolume.value = clamped;
    try {
      await castApi.setCastVolume(clamped);
    } catch (e) {
      console.error("[Cast] set_volume error:", e);
    }
  }

  return {
    castStatus,
    connectedDeviceId,
    connectedDeviceName,
    discoveredDevices,
    castVolume,
    sessionId,
    isCasting,
    castError,
    pendingCastResume,
    setPendingCastResume,
    handleStatusEvent,
    handleDeviceListEvent,
    handleVolumeEvent,
    setConnectedDevice,
    setSessionId,
    handleSessionId,
    stopCast,
    setCastVolume,
    onTrackEnded,
  };
});
