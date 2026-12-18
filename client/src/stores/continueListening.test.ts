import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import type { CatalogTrack } from "../types";
import type { PlaybackState, PlaybackStateInput } from "@shared/api";

const mocks = vi.hoisted(() => ({
  putPlaybackState: vi.fn(),
  getPlaybackState: vi.fn(),
  deletePlaybackState: vi.fn(),
  listProfiles: vi.fn(),
  readTextFile: vi.fn(),
  writeTextFile: vi.fn(),
}));

vi.mock("../api/client", () => ({
  api: {
    putPlaybackState: (...args: unknown[]) => mocks.putPlaybackState(...args),
    getPlaybackState: (...args: unknown[]) => mocks.getPlaybackState(...args),
    deletePlaybackState: (...args: unknown[]) => mocks.deletePlaybackState(...args),
    listProfiles: (...args: unknown[]) => mocks.listProfiles(...args),
  },
  getBackendMode: () => localStorage.getItem("muorg-backend-mode") === "online" ? "online" : "local",
  setBackendMode: (mode: string) => localStorage.setItem("muorg-backend-mode", mode),
  getOnlineServerUrl: () => localStorage.getItem("muorg-server-url") ?? "",
  getOnlineApiKey: () => localStorage.getItem("muorg-api-key") ?? "",
  getServerUrl: () => localStorage.getItem("muorg-server-url") || "http://localhost:7700",
  streamUrl: (id: number, token: string) => `http://server/stream/${token}/${id}`,
}));

vi.mock("@tauri-apps/plugin-fs", () => ({
  readTextFile: mocks.readTextFile,
  writeTextFile: mocks.writeTextFile,
  BaseDirectory: { AppConfig: "AppConfig" },
}));

vi.mock("./wrappedLog", () => ({
  logPlay: vi.fn(() => "evt-test"),
  logRating: vi.fn(() => "evt-test"),
  syncPendingEvents: vi.fn(async () => {}),
}));

const { useCatalogStore } = await import("./catalog");
const { useSettingsStore } = await import("./settings");
const { useProfilesStore } = await import("./profiles");
const { useContinueListeningStore } = await import("./continueListening");
const playback = await import("../state/playback");
const controls = await import("../state/playerControls");

function track(id: number): CatalogTrack {
  return {
    id,
    path: `/m/${id}.mp3`,
    root_id: 1,
    title: `Track ${id}`,
    artist: "Artist",
    album: null,
    album_artist: null,
    genre: null,
    duration_secs: 200,
    format: "mp3",
    mtime_secs: 0,
    has_cover: false,
    play_count: 0,
  } as CatalogTrack;
}

function remote(p: Partial<PlaybackState> = {}): PlaybackState {
  return {
    profile_id: 1,
    device_id: "remote-device",
    device_name: "Living room",
    track_id: 2,
    position_secs: 42.5,
    queue_ids: [1, 999, 2, 3],
    queue_index: 2,
    updated_at: Date.now(),
    ...p,
  };
}

async function flush(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
  await nextTick();
  await Promise.resolve();
}

function seedPausedContext(): void {
  const catalog = useCatalogStore();
  catalog.tracks = [track(1), track(2), track(3)];
  catalog.currentPlayingTrackId = 2;
  catalog.queueTrackIds = [3];
  playback.playHistory.value = [1];
  playback.playbackPositionSecs.value = 12;
  playback.hasPlaybackActivity.value = true;
}

beforeEach(async () => {
  localStorage.clear();
  localStorage.setItem("muorg-backend-mode", "online");
  localStorage.setItem("muorg-server-url", "http://server");
  localStorage.setItem("muorg-api-key", "key");
  setActivePinia(createPinia());
  vi.clearAllMocks();
  vi.useFakeTimers();
  mocks.getPlaybackState.mockResolvedValue(null);
  mocks.deletePlaybackState.mockResolvedValue(undefined);
  mocks.putPlaybackState.mockImplementation(async (input: PlaybackStateInput) => ({
    ...input,
    profile_id: input.profile_id ?? 1,
    updated_at: Date.now() + mocks.putPlaybackState.mock.calls.length,
  }));
  mocks.listProfiles.mockResolvedValue([{ id: 1, name: "You", is_default: true }]);
  mocks.readTextFile.mockRejectedValue(new Error("missing settings"));
  mocks.writeTextFile.mockResolvedValue(undefined);
  playback.playHistory.value = [];
  playback.playFuture.value = [];
  playback.playbackPositionSecs.value = 0;
  playback.hasPlaybackActivity.value = false;
  playback.isPlayingNow.value = false;
  playback.flacSeekOffset.value = 0;
  controls.cancelPendingPausedResume();
  controls.registerPlayerAudioElement(null);
  document.body.innerHTML = "";
  await useProfilesStore().refresh();
});

afterEach(() => {
  useContinueListeningStore().stop();
  controls.cancelPendingPausedResume();
  vi.clearAllTimers();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

describe("desktop Continue Listening controller", () => {
  it("is default-off with zero API calls and keeps a stable device UUID", async () => {
    const settings = useSettingsStore();
    const deviceId = settings.continueListeningDeviceId;
    expect(settings.continueListeningEnabled).toBe(false);
    expect(deviceId).toMatch(/^[0-9a-f-]{36}$/i);
    const feature = useContinueListeningStore();

    await feature.start();
    await feature.publishNow(true);
    await feature.pollNow();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();
    expect(mocks.getPlaybackState).not.toHaveBeenCalled();
    expect(mocks.deletePlaybackState).not.toHaveBeenCalled();

    feature.stop();
    setActivePinia(createPinia());
    expect(useSettingsStore().continueListeningDeviceId).toBe(deviceId);
  });

  it("is inert in local mode even when the persisted toggle is on", async () => {
    const settings = useSettingsStore();
    settings.setBackendMode("local");
    settings.setContinueListeningEnabled(true);
    const feature = useContinueListeningStore();
    seedPausedContext();

    await feature.start();
    await feature.publishNow(true);
    await feature.pollNow();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();
    expect(mocks.getPlaybackState).not.toHaveBeenCalled();
    expect(mocks.deletePlaybackState).not.toHaveBeenCalled();
  });

  it("enables immediately after a disabled start, while paused, with desktop queue mapping", async () => {
    seedPausedContext();
    const settings = useSettingsStore();
    settings.deviceName = "x".repeat(129);
    const feature = useContinueListeningStore();
    await feature.start();
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();

    await feature.setEnabled(true);
    await flush();
    expect(mocks.putPlaybackState).toHaveBeenCalledTimes(1);
    expect(mocks.getPlaybackState).toHaveBeenCalledTimes(1);
    expect(mocks.putPlaybackState.mock.calls[0][0]).toMatchObject({
      profile_id: 1,
      track_id: 2,
      position_secs: 12,
      queue_ids: [1, 2, 3],
      queue_index: 1,
      device_name: "x".repeat(128),
    });
    expect(playback.isPlayingNow.value).toBe(false);
  });

  it("publishes on the 5-second playing cadence and on pause/track edges", async () => {
    seedPausedContext();
    playback.isPlayingNow.value = true;
    const catalog = useCatalogStore();
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    mocks.putPlaybackState.mockClear();
    mocks.getPlaybackState.mockClear();

    await vi.advanceTimersByTimeAsync(4_999);
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(mocks.putPlaybackState).toHaveBeenCalledTimes(1);

    playback.isPlayingNow.value = false;
    await flush();
    expect(mocks.putPlaybackState).toHaveBeenCalledTimes(2);
    mocks.putPlaybackState.mockClear();
    catalog.queueTrackIds = [];
    catalog.currentPlayingTrackId = 3;
    await flush();
    expect(mocks.putPlaybackState).toHaveBeenCalledTimes(1);
    expect(mocks.putPlaybackState.mock.calls[0][0]).toMatchObject({
      track_id: 3,
      queue_ids: [1, 3],
      queue_index: 1,
    });
  });

  it("suppresses self, stale, active-context and dismissed cards but not a fresh paused seed", async () => {
    const catalog = useCatalogStore();
    catalog.tracks = [track(1), track(2), track(3)];
    catalog.selectedTrackIds = [1];
    catalog.currentPlayingTrackId = 1;
    const settings = useSettingsStore();
    const feature = useContinueListeningStore();
    mocks.getPlaybackState.mockResolvedValue(remote());

    await feature.setEnabled(true);
    await flush();
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();
    expect(feature.card).not.toBeNull();

    feature.remoteState = null;
    mocks.getPlaybackState.mockResolvedValue(remote({
      device_id: settings.continueListeningDeviceId,
      updated_at: Date.now() + 1,
    }));
    await feature.pollNow();
    expect(feature.card).toBeNull();

    feature.remoteState = null;
    mocks.getPlaybackState.mockResolvedValue(remote({ updated_at: Date.now() - 25 * 60 * 60 * 1000 }));
    await feature.pollNow();
    expect(feature.card).toBeNull();

    feature.remoteState = null;
    mocks.getPlaybackState.mockResolvedValue(remote({ updated_at: Date.now() + 2 }));
    catalog.queueTrackIds = [3];
    await feature.pollNow();
    expect(feature.card).toBeNull();
    catalog.queueTrackIds = [];
    await nextTick();
    expect(feature.card).not.toBeNull();

    feature.dismiss();
    expect(feature.card).toBeNull();
    await feature.pollNow();
    expect(feature.card).toBeNull();
  });

  it("logout cleanup deletes only this device's id and restores default-off", async () => {
    seedPausedContext();
    const settings = useSettingsStore();
    const feature = useContinueListeningStore();
    mocks.getPlaybackState.mockResolvedValue(remote());
    await feature.setEnabled(true);
    await flush();
    mocks.deletePlaybackState.mockClear();
    mocks.putPlaybackState.mockClear();
    mocks.getPlaybackState.mockClear();

    await feature.clearOwnState();
    expect(mocks.deletePlaybackState).toHaveBeenCalledWith(1, settings.continueListeningDeviceId);
    expect(mocks.deletePlaybackState.mock.calls[0][1]).not.toBe("remote-device");
    expect(settings.continueListeningEnabled).toBe(false);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();
    expect(mocks.getPlaybackState).not.toHaveBeenCalled();
  });

  it("bounds opt-out when DELETE never resolves", async () => {
    const settings = useSettingsStore();
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    mocks.deletePlaybackState.mockReturnValue(new Promise<never>(() => {}));
    mocks.deletePlaybackState.mockClear();
    let finished = false;

    const clearing = feature.setEnabled(false).then(() => { finished = true; });
    await flush();
    expect(mocks.deletePlaybackState).toHaveBeenCalledTimes(1);
    expect(finished).toBe(false);
    await vi.advanceTimersByTimeAsync(2_999);
    expect(finished).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    await clearing;
    expect(finished).toBe(true);
    expect(settings.continueListeningEnabled).toBe(false);
  });

  it("never writes profile 1 during boot or leaves an orphaned row after opt-out", async () => {
    seedPausedContext();
    const profiles = useProfilesStore();
    const settings = useSettingsStore();
    profiles.profiles = [];
    profiles.activeProfileId = 1;
    profiles.loaded = false;
    localStorage.removeItem("muorg.activeProfileId.http://server");
    const rows = new Map<number, PlaybackState>();
    const writtenProfiles: number[] = [];
    mocks.putPlaybackState.mockImplementation(async (input: PlaybackStateInput) => {
      const profileId = input.profile_id ?? 1;
      writtenProfiles.push(profileId);
      const published = {
        ...input,
        profile_id: profileId,
        updated_at: Date.now() + writtenProfiles.length,
      } as PlaybackState;
      rows.set(profileId, published);
      return published;
    });
    mocks.getPlaybackState.mockImplementation(async (profileId: number) => rows.get(profileId) ?? null);
    mocks.deletePlaybackState.mockImplementation(async (profileId: number) => {
      rows.delete(profileId);
    });
    settings.setContinueListeningEnabled(true);
    const feature = useContinueListeningStore();

    await feature.start();
    await flush();
    expect(writtenProfiles).toEqual([]);
    expect(mocks.getPlaybackState).not.toHaveBeenCalled();
    await feature.setEnabled(false);
    expect(mocks.deletePlaybackState).not.toHaveBeenCalled();
    expect(rows.size).toBe(0);

    await feature.setEnabled(true);
    profiles.profiles = [
      { id: 1, name: "You", is_default: true },
      { id: 2, name: "Partner", is_default: false },
    ];
    profiles.activeProfileId = 2;
    profiles.loaded = true;
    await flush();
    await flush();
    expect(writtenProfiles).toEqual([2]);
    expect(mocks.getPlaybackState.mock.calls.every(([profileId]) => profileId === 2)).toBe(true);
    expect(rows.has(1)).toBe(false);
    expect(rows.has(2)).toBe(true);

    await feature.setEnabled(false);
    expect(mocks.deletePlaybackState).toHaveBeenCalledWith(2, settings.continueListeningDeviceId);
    expect(mocks.deletePlaybackState).not.toHaveBeenCalledWith(1, expect.anything());
    expect(rows.size).toBe(0);
  });

  it("ignores a late publish response and ownership mark from the previous profile", async () => {
    seedPausedContext();
    const profiles = useProfilesStore();
    profiles.profiles = [
      { id: 1, name: "You", is_default: true },
      { id: 2, name: "Partner", is_default: false },
    ];
    profiles.activeProfileId = 1;
    profiles.loaded = true;
    const settings = useSettingsStore();
    settings.setContinueListeningEnabled(true);
    let resolvePut!: () => void;
    const response = new Promise<PlaybackState>((resolve) => {
      resolvePut = () => resolve(remote({ profile_id: 1, updated_at: 9_999 }));
    });
    mocks.putPlaybackState.mockReturnValue(response);
    const feature = useContinueListeningStore();

    const starting = feature.start();
    await flush();
    expect(mocks.putPlaybackState).toHaveBeenCalledTimes(1);
    profiles.activeProfileId = 2;
    settings.setContinueListeningEnabled(false);
    await flush();
    const stateB = remote({ profile_id: 2, device_id: "device-b", updated_at: 1 });
    feature.remoteState = stateB;

    resolvePut();
    await starting;
    await flush();
    expect(mocks.putPlaybackState).toHaveBeenCalledTimes(1);
    expect(feature.remoteState).toEqual(stateB);
    await feature.clearOwnState();
    expect(mocks.deletePlaybackState).not.toHaveBeenCalled();
  });
});
