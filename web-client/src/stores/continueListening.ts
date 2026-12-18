import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { api, getServerUrl, isConnected } from "../api/client";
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
import { useLibraryStore } from "./library";
import { usePlayerStore } from "./player";
import { useProfilesStore } from "./profiles";
import { useSettingsStore } from "./settings";

/** Opt-in publisher/poller and explicit Home-card actions for web. */
export const useContinueListeningStore = defineStore("continueListening", () => {
  const settings = useSettingsStore();
  const player = usePlayerStore();
  const library = useLibraryStore();
  const profiles = useProfilesStore();

  const remoteState = ref<PlaybackState | null>(null);
  const adopted = ref<PlaybackMarker | null>(null);
  const dismissed = ref<PlaybackMarker | null>(null);
  const resuming = ref(false);

  let started = false;
  let context = "";
  let generation = 0;
  let pollSequence = 0;
  let hasPublished = false;
  let publishTimer: ReturnType<typeof setInterval> | undefined;
  let pollTimer: ReturnType<typeof setInterval> | undefined;
  let writeQueue: Promise<void> = Promise.resolve();

  const profileId = computed(() => profiles.activeProfile?.id ?? profiles.activeProfileId);
  const online = computed(() => isConnected() && !settings.offlineMode);
  const profileReady = computed(() => {
    const persistedId = profiles.activeProfileId;
    if (!Number.isInteger(persistedId) || persistedId <= 0) return false;
    // A synchronously persisted explicit choice is safe during boot. Without
    // one, wait for the server list rather than guessing the default profile.
    return profiles.hasStoredChoice() || (profiles.loaded && profiles.activeProfile != null);
  });
  const enabled = computed(() =>
    settings.continueListeningEnabled && online.value && profileReady.value,
  );
  const hasActiveQueue = computed(
    () => player.queue.length > 0 || player.userQueue.length > 0 || player.currentTrack != null,
  );

  function markerKey(kind: "adopted" | "dismissed", forContext = context): string {
    return `muorg-web-continue-listening-${kind}.${encodeURIComponent(forContext)}`;
  }

  function bindContext(): void {
    const next = online.value && profileReady.value
      ? playbackContextKey(getServerUrl(), profileId.value)
      : "";
    if (next === context) return;
    context = next;
    remoteState.value = null;
    adopted.value = context ? readPlaybackMarker(localStorage, markerKey("adopted")) : null;
    dismissed.value = context ? readPlaybackMarker(localStorage, markerKey("dismissed")) : null;
  }

  const card = computed(() => {
    const state = remoteState.value;
    if (!started || !enabled.value || resuming.value || !state) return null;
    if (library.loading || library.loadingMore) return null;
    const resolved = resolvePlaybackResume(state, library.tracks);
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

  /** True when this activation/context needs an immediate publish+poll. */
  function syncTimers(): boolean {
    const previousContext = context;
    bindContext();
    if (!started || !enabled.value) {
      clearTimers();
      return false;
    }
    const changed = previousContext !== context || !publishTimer || !pollTimer;
    if (!publishTimer) {
      publishTimer = setInterval(() => void publishNow(false), CONTINUE_LISTENING_PUBLISH_INTERVAL_MS);
    }
    if (!pollTimer) {
      pollTimer = setInterval(() => void pollNow(), CONTINUE_LISTENING_POLL_INTERVAL_MS);
    }
    return changed;
  }

  function enqueueWrite(task: () => Promise<void>): Promise<void> {
    const result = writeQueue.then(task, task);
    writeQueue = result.catch(() => undefined);
    return result;
  }

  /** Linearize the web player's system/user queues into one resumable queue. */
  function createSnapshot(): PlaybackStateInput | null {
    const track = player.currentTrack;
    if (!track) return null;
    const system = player.playOrder
      .map((index) => player.queue[index])
      .filter((candidate) => candidate != null);
    const systemPos = player.playOrderPos;
    let queue: typeof system;
    let queueIndex: number;

    if (player.userQueuePos >= 0) {
      // The suspended system context resumes after the active user queue.
      queue = [...player.userQueue, ...system.slice(Math.max(0, systemPos + 1))];
      queueIndex = player.userQueuePos;
    } else if (player.userQueue.length > 0) {
      // User tracks inserted while a system track plays run after that track.
      const at = Math.max(0, Math.min(systemPos + 1, system.length));
      queue = [...system.slice(0, at), ...player.userQueue, ...system.slice(at)];
      queueIndex = Math.max(0, systemPos);
    } else {
      queue = system;
      queueIndex = systemPos;
    }

    if (queue[queueIndex]?.id !== track.id) {
      const found = queue.findIndex((candidate) => candidate.id === track.id);
      if (found >= 0) queueIndex = found;
      else {
        queue = [track, ...queue];
        queueIndex = 0;
      }
    }
    return {
      profile_id: profileId.value,
      device_id: settings.continueListeningDeviceId,
      device_name: clampDeviceName(settings.deviceName) || "Muorg",
      track_id: track.id,
      position_secs: Number.isFinite(player.positionSecs) ? Math.max(0, player.positionSecs) : 0,
      queue_ids: queue.map((candidate) => candidate.id),
      queue_index: queueIndex,
    };
  }

  /** `force` is used for pause/track/opt-in edges; the timer passes false. */
  function publishNow(force = false): Promise<void> {
    return enqueueWrite(async () => {
      if (!started || !enabled.value || resuming.value) return;
      if (!force && !player.isPlaying) return;
      bindContext();
      const input = createSnapshot();
      if (!input) return;
      const writeGeneration = generation;
      const writeContext = context;
      try {
        const published = await api.putPlaybackState(input);
        if (writeGeneration !== generation || writeContext !== context) return;
        hasPublished = true;
        if (remoteState.value && comparePlaybackStates(published, remoteState.value) >= 0) {
          remoteState.value = published;
        }
      } catch {
        // Continue Listening is best-effort and must never interrupt playback.
      }
    });
  }

  async function pollNow(): Promise<void> {
    if (!started || !enabled.value || resuming.value) return;
    bindContext();
    const sequence = ++pollSequence;
    const pollGeneration = generation;
    const polledContext = context;
    const polledProfileId = profileId.value;
    try {
      const state = await api.getPlaybackState(polledProfileId);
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
      if (remoteState.value && comparePlaybackStates(state, remoteState.value) < 0) return;
      // This only updates the explicit card. It never touches the player.
      remoteState.value = state;
    } catch {
      // Old servers/offline failures simply leave the last explicit card alone.
    }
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

  async function clear(force: boolean): Promise<void> {
    bindContext();
    const shouldClear = force || settings.continueListeningEnabled || hasPublished;
    const profile = profileId.value;
    const serverUrl = getServerUrl();
    const ownerContext = context;
    const deviceId = settings.continueListeningDeviceId;
    started = false;
    generation++;
    pollSequence++;
    clearTimers();
    remoteState.value = null;
    if (!shouldClear || !serverUrl || !ownerContext) return;

    const operation = (async () => {
      // A write that began before opt-out finishes first; the subsequent DELETE
      // is device-owned, so it still cannot erase a newer different-device row.
      await writeQueue;
      // A late operation must never send A's delete to server/profile B.
      if (playbackContextKey(getServerUrl(), profileId.value) !== ownerContext) return;
      try {
        await api.deletePlaybackState(profile, deviceId);
        hasPublished = false;
      } catch {
        // Logout/opt-out still proceeds when the server is unreachable.
      }
    })();
    await waitForBestEffort(operation);
  }

  async function clearOwnState(): Promise<void> {
    const wasEnabled = settings.continueListeningEnabled;
    // Disable first so a profile/watch update cannot reactivate during logout.
    if (wasEnabled) settings.setContinueListeningEnabled(false);
    await clear(wasEnabled);
  }

  async function setEnabled(value: boolean): Promise<void> {
    if (value === settings.continueListeningEnabled) return;
    settings.setContinueListeningEnabled(value);
    if (value) {
      if (!started) {
        await start();
      } else if (syncTimers()) {
        // App may already have started the store while the toggle was off.
        await Promise.all([publishNow(true), pollNow()]);
      }
    } else {
      await clear(true);
    }
  }

  async function resume(): Promise<boolean> {
    const state = card.value?.state;
    if (!state || resuming.value || hasActiveQueue.value) return false;
    resuming.value = true;
    try {
      // Do not let an older queued publish land after the explicit adoption.
      await writeQueue;
      // card is intentionally hidden while resuming; validate the captured
      // state itself rather than using its visibility as a cancellation signal.
      if (!enabled.value || remoteState.value !== state) return false;
      const adoptedState = player.adoptPlaybackState(state);
      if (!adoptedState) return false;
      recordMarker("adopted", state);
      remoteState.value = null;
      return true;
    } finally {
      resuming.value = false;
    }
  }

  function dismiss(): void {
    const state = card.value?.state ?? remoteState.value;
    if (!state) return;
    recordMarker("dismissed", state);
    remoteState.value = null;
  }

  async function start(): Promise<void> {
    if (started) return;
    started = true;
    if (syncTimers()) await Promise.all([publishNow(true), pollNow()]);
  }

  function stop(): void {
    started = false;
    generation++;
    pollSequence++;
    clearTimers();
    remoteState.value = null;
  }

  // Immediate edges supplement the 5-second playing timer. No watcher applies
  // remote state; only the explicit resume() action above can do that.
  watch(() => player.isPlaying, () => void publishNow(true));
  watch(() => player.currentTrack?.id, () => void publishNow(true));
  watch(
    () => [
      settings.continueListeningEnabled,
      settings.offlineMode,
      profiles.activeProfile?.id,
      profiles.activeProfileId,
      profiles.loaded,
      profiles.profiles,
    ],
    () => {
      if (!started && settings.continueListeningEnabled && online.value) {
        void start();
        return;
      }
      if (syncTimers()) void Promise.all([publishNow(true), pollNow()]);
      if (!enabled.value) remoteState.value = null;
    },
  );

  return {
    card,
    remoteState,
    resuming,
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
