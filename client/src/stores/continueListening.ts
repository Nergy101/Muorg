import { defineStore } from "pinia";
import { computed, nextTick, ref, watch } from "vue";
import {
  api,
  getBackendMode,
  getOnlineApiKey,
  getOnlineServerUrl,
} from "../api/client";
import type { PlaybackState, PlaybackStateInput } from "@shared/api";
import {
  CONTINUE_LISTENING_POLL_INTERVAL_MS,
  CONTINUE_LISTENING_PUBLISH_INTERVAL_MS,
  clampDeviceName,
  comparePlaybackStates,
  handledThrough,
  playbackContextKey,
  readPlaybackMarker,
  resolvePlaybackResume,
  shouldOfferPlaybackState,
  waitForBestEffort,
  writePlaybackMarker,
  type PlaybackMarker,
} from "@shared/utils/continueListening";
import { useCatalogStore } from "./catalog";
import { useProfilesStore } from "./profiles";
import { useSettingsStore } from "./settings";
import {
  hasPlaybackActivity,
  isPlayingNow,
  playFuture,
  playHistory,
  playbackPositionSecs,
  replacePlayHistory,
} from "../state/playback";
import {
  createDesktopPlaybackQueue,
  splitDesktopPlaybackQueue,
} from "../state/continueListeningQueue";
import {
  cancelPendingPausedResume,
  playerAudioEl,
  requestPausedResume,
} from "../state/playerControls";

/** Opt-in desktop publisher/poller. Remote state is only applied by resume(). */
export const useContinueListeningStore = defineStore("continueListening", () => {
  const settings = useSettingsStore();
  const catalog = useCatalogStore();
  const profiles = useProfilesStore();

  const remoteState = ref<PlaybackState | null>(null);
  const adopted = ref<PlaybackMarker | null>(null);
  const dismissed = ref<PlaybackMarker | null>(null);
  const resuming = ref(false);

  let started = false;
  let context = "";
  let activationKey = "";
  let generation = 0;
  let pollSequence = 0;
  let hasPublished = false;
  let publishTimer: ReturnType<typeof setInterval> | undefined;
  let pollTimer: ReturnType<typeof setInterval> | undefined;
  let writeQueue: Promise<void> = Promise.resolve();

  const profileId = computed(() => profiles.activeProfile?.id ?? profiles.activeProfileId);
  const profileReady = computed(() => {
    const persistedId = profiles.activeProfileId;
    if (!Number.isInteger(persistedId) || persistedId <= 0) return false;
    return profiles.hasStoredChoice() || (profiles.loaded && profiles.activeProfile != null);
  });
  // getServerUrl() deliberately falls back to the sidecar; never use it for
  // feature gating. Local mode and incomplete online credentials are inert.
  const online = computed(() =>
    settings.backendMode === "online" &&
    getBackendMode() === "online" &&
    getOnlineServerUrl().trim().length > 0 &&
    getOnlineApiKey().trim().length > 0,
  );
  const enabled = computed(() =>
    settings.continueListeningEnabled && online.value && profileReady.value,
  );
  const hasActiveQueue = computed(() => {
    const currentId = catalog.currentPlayingTrackId;
    const restoredPosition = currentId != null &&
      settings.sessionCurrentTrackId === currentId &&
      settings.sessionCurrentPositionSecs > 0;
    // A fresh first-track selection seed is deliberately absent from this list.
    return hasPlaybackActivity.value ||
      isPlayingNow.value ||
      catalog.queueTrackIds.length > 0 ||
      playHistory.value.length > 0 ||
      playFuture.value.length > 0 ||
      playbackPositionSecs.value > 0 ||
      restoredPosition;
  });

  function markerKey(kind: "adopted" | "dismissed", forContext = context): string {
    return `muorg-desktop-continue-listening-${kind}.${encodeURIComponent(forContext)}`;
  }

  function currentOnlineContext(): { key: string; serverUrl: string; profileId: number } | null {
    if (!online.value || !profileReady.value) return null;
    const serverUrl = getOnlineServerUrl().trim().replace(/\/$/, "");
    const id = profileId.value;
    return { key: playbackContextKey(serverUrl, id), serverUrl, profileId: id };
  }

  function bindContext(): boolean {
    const next = currentOnlineContext()?.key ?? "";
    if (next === context) return false;
    context = next;
    remoteState.value = null;
    hasPublished = false;
    adopted.value = context ? readPlaybackMarker(localStorage, markerKey("adopted")) : null;
    dismissed.value = context ? readPlaybackMarker(localStorage, markerKey("dismissed")) : null;
    return true;
  }

  const card = computed(() => {
    const state = remoteState.value;
    if (!started || !enabled.value || resuming.value || !state) return null;
    if (catalog.loading || catalog.loadingMore) return null;
    const resolved = resolvePlaybackResume(state, catalog.tracks);
    if (!resolved) return null;
    if (!shouldOfferPlaybackState(state, {
      localDeviceId: settings.continueListeningDeviceId,
      hasActiveQueue: hasActiveQueue.value,
      handledThrough: handledThrough(adopted.value, dismissed.value),
    })) {
      return null;
    }
    return { state, track: resolved.track };
  });

  function clearTimers(): void {
    if (publishTimer) clearInterval(publishTimer);
    if (pollTimer) clearInterval(pollTimer);
    publishTimer = undefined;
    pollTimer = undefined;
  }

  function enqueueWrite(task: () => Promise<void>): Promise<void> {
    const result = writeQueue.then(task, task);
    writeQueue = result.catch(() => undefined);
    return result;
  }

  /** Recent retained history + current + up-next is the desktop's actual context. */
  function createSnapshot(): PlaybackStateInput | null {
    const trackId = catalog.currentPlayingTrackId;
    const track = trackId == null
      ? undefined
      : catalog.tracks.find((candidate) => candidate.id === trackId);
    if (!track || trackId == null) return null;
    const queue = createDesktopPlaybackQueue(
      playHistory.value,
      trackId,
      catalog.queueTrackIds,
    );
    return {
      profile_id: profileId.value,
      device_id: settings.continueListeningDeviceId,
      device_name: clampDeviceName(settings.deviceName) || "Muorg",
      track_id: trackId,
      position_secs: Number.isFinite(playbackPositionSecs.value)
        ? Math.max(0, playbackPositionSecs.value)
        : 0,
      queue_ids: queue.queueIds,
      queue_index: queue.queueIndex,
    };
  }

  /** `force` is used for actual play/pause/track edges; the timer passes false. */
  function publishNow(force = false): Promise<void> {
    return enqueueWrite(async () => {
      if (!started || !enabled.value || resuming.value) return;
      if (!force && !isPlayingNow.value) return;
      // In particular, do not publish the initial paused selection seed on opt-in.
      if (!hasActiveQueue.value) return;
      bindContext();
      const input = createSnapshot();
      if (!input) return;
      const writeGeneration = generation;
      const writeContext = context;
      try {
        const published = await api.putPlaybackState(input);
        if (
          writeGeneration !== generation ||
          writeContext !== context ||
          !enabled.value
        ) {
          return;
        }
        hasPublished = true;
        if (!remoteState.value || comparePlaybackStates(published, remoteState.value) >= 0) {
          remoteState.value = published;
        }
      } catch {
        // Best-effort only; Continue Listening must never interrupt playback.
      }
    });
  }

  async function pollNow(): Promise<void> {
    if (!started || !enabled.value || resuming.value) return;
    bindContext();
    const owner = currentOnlineContext();
    if (!owner) return;
    const sequence = ++pollSequence;
    const pollGeneration = generation;
    const polledContext = context;
    try {
      const state = await api.getPlaybackState(owner.profileId);
      if (
        sequence !== pollSequence ||
        pollGeneration !== generation ||
        polledContext !== context
      ) {
        return;
      }
      if (!state) {
        remoteState.value = null;
        return;
      }
      // Deterministic total ordering also discards late/out-of-order responses.
      if (remoteState.value && comparePlaybackStates(state, remoteState.value) < 0) return;
      // This updates only the explicit card; it never touches the player.
      remoteState.value = state;
    } catch {
      // Old servers/offline failures leave the last explicit card alone.
    }
  }

  /** Start/stop timers and run one immediate publish+poll per activation context. */
  async function syncActivation(): Promise<void> {
    bindContext();
    const nextActivation = started && enabled.value ? context : "";
    const changed = nextActivation !== activationKey;
    activationKey = nextActivation;
    if (!nextActivation) {
      clearTimers();
      remoteState.value = null;
      cancelPendingPausedResume();
      return;
    }
    if (!publishTimer) {
      publishTimer = setInterval(
        () => void publishNow(false),
        CONTINUE_LISTENING_PUBLISH_INTERVAL_MS,
      );
    }
    if (!pollTimer) {
      pollTimer = setInterval(() => void pollNow(), CONTINUE_LISTENING_POLL_INTERVAL_MS);
    }
    if (changed) await Promise.all([publishNow(true), pollNow()]);
  }

  function recordMarker(kind: "adopted" | "dismissed", state: PlaybackState): void {
    const marker = {
      updatedAt: Math.max(state.updated_at, handledThrough(adopted.value, dismissed.value)),
      recordedAt: Date.now(),
    };
    try {
      const stored = writePlaybackMarker(localStorage, markerKey(kind), state, marker.recordedAt);
      if (kind === "adopted") adopted.value = stored;
      else dismissed.value = stored;
    } catch {
      if (kind === "adopted") adopted.value = marker;
      else dismissed.value = marker;
    }
  }

  /**
   * Stop local activity and optionally DELETE only this device's row. The
   * server conditional delete protects a newer row owned by another device.
   */
  async function clear(force: boolean): Promise<void> {
    bindContext();
    const shouldClear = force || settings.continueListeningEnabled || hasPublished;
    const owner = currentOnlineContext();
    const clearContext = context;
    const deviceId = settings.continueListeningDeviceId;
    generation++;
    pollSequence++;
    activationKey = "";
    clearTimers();
    remoteState.value = null;
    cancelPendingPausedResume();
    if (!shouldClear || !owner || !clearContext || owner.key !== clearContext) return;

    const operation = (async () => {
      // A write that began before opt-out finishes first. If the user changes
      // server while waiting, do not send the old delete to the new server.
      await writeQueue;
      if (currentOnlineContext()?.key !== owner.key) return;
      try {
        await api.deletePlaybackState(owner.profileId, deviceId);
        hasPublished = false;
      } catch {
        // Opt-out/logout still proceeds when the server is unreachable.
      }
    })();
    await waitForBestEffort(operation);
  }

  async function clearOwnState(): Promise<void> {
    const wasEnabled = settings.continueListeningEnabled;
    if (wasEnabled) settings.setContinueListeningEnabled(false);
    await clear(wasEnabled);
    stop();
  }

  async function setEnabled(value: boolean): Promise<void> {
    if (value === settings.continueListeningEnabled) {
      if (value && !started) await start();
      return;
    }
    settings.setContinueListeningEnabled(value);
    if (value) {
      if (!started) await start();
      else await syncActivation();
    } else {
      await clear(true);
    }
  }

  function restoreUpNext(trackIds: number[]): void {
    // clearQueue also ends any old shuffle-all pool; setQueueFromContext then
    // applies the explicit split=0 required by the wire mapping.
    catalog.clearQueue();
    catalog.setQueueFromContext(trackIds);
  }

  async function resume(): Promise<boolean> {
    const state = card.value?.state;
    if (!state || resuming.value || hasActiveQueue.value) return false;
    resuming.value = true;
    const resumeGeneration = generation;
    const resumeContext = context;
    try {
      // Do not let an older queued publish land after the explicit adoption.
      await writeQueue;
      if (
        !enabled.value ||
        generation !== resumeGeneration ||
        context !== resumeContext ||
        remoteState.value !== state ||
        hasActiveQueue.value
      ) {
        return false;
      }
      const resolved = resolvePlaybackResume(state, catalog.tracks);
      const mapped = resolved
        ? splitDesktopPlaybackQueue(resolved.queueIds, resolved.queueIndex)
        : null;
      if (!resolved || !mapped || mapped.currentTrackId !== resolved.track.id) return false;

      // Force a real null -> track watcher pass even if the paused seed already
      // had the same track selected. Arm only after the old watcher has run.
      catalog.clearSelection();
      await nextTick();
      if (generation !== resumeGeneration || context !== resumeContext) return false;
      catalog.setPlayRequestTrackId(null);
      const pending = requestPausedResume(mapped.currentTrackId, resolved.positionSecs);
      catalog.setSelection([mapped.currentTrackId]);
      await nextTick();
      if (!playerAudioEl.value) await nextTick();
      if (!playerAudioEl.value) {
        cancelPendingPausedResume(pending.request.nonce);
        return false;
      }

      const applied = await pending.done;
      if (
        !applied ||
        !enabled.value ||
        generation !== resumeGeneration ||
        context !== resumeContext ||
        remoteState.value !== state
      ) {
        return false;
      }
      // Commit the adopted context only after the paused seek succeeds. A failed
      // or timed-out handoff leaves the local queue/history and the card eligible.
      // Assigning up-next after setCurrentPlaying also preserves duplicate ids.
      replacePlayHistory(mapped.history);
      restoreUpNext(mapped.upNext);
      settings.setSessionState(
        mapped.upNext,
        mapped.currentTrackId,
        resolved.positionSecs,
        mapped.queueSplitIndex,
      );
      recordMarker("adopted", state);
      remoteState.value = null;
      return true;
    } finally {
      resuming.value = false;
    }
  }

  function dismiss(): void {
    const state = card.value?.state;
    if (!state) return;
    recordMarker("dismissed", state);
    remoteState.value = null;
  }

  async function start(): Promise<void> {
    if (started) return;
    started = true;
    await syncActivation();
  }

  function stop(): void {
    started = false;
    generation++;
    pollSequence++;
    activationKey = "";
    clearTimers();
    remoteState.value = null;
    cancelPendingPausedResume();
  }

  // Immediate edges supplement the 5-second playing timer. No watcher applies
  // remote state; only the explicit resume action above can do that.
  watch(isPlayingNow, () => void publishNow(true), { flush: "post" });
  watch(() => catalog.currentPlayingTrackId, () => void publishNow(true), { flush: "post" });
  watch(
    () => [
      settings.continueListeningEnabled,
      settings.backendMode,
      profiles.activeProfile?.id,
      profiles.activeProfileId,
      profiles.loaded,
      profiles.profiles,
    ],
    () => void syncActivation(),
    { flush: "post" },
  );

  return {
    card,
    remoteState,
    resuming,
    online,
    enabled,
    hasActiveQueue,
    createSnapshot,
    start,
    stop,
    publishNow,
    pollNow,
    setEnabled,
    clearOwnState,
    resume,
    dismiss,
  };
});
