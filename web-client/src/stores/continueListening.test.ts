import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import type { CatalogTrack } from "../types";
import type { PlaybackState, PlaybackStateInput } from "@shared/api";

const putPlaybackState = vi.fn();
const getPlaybackState = vi.fn();
const deletePlaybackState = vi.fn();
const issueStreamTokenInfo = vi.fn();
const recordPlay = vi.fn();
const getTracks = vi.fn();
const getStats = vi.fn();
const getCoverBlob = vi.fn();
const getRecentPlayHistory = vi.fn();
const getMetadata = vi.fn();
const listProfiles = vi.fn();

vi.mock("../api/catalog", () => ({
  issueStreamTokenInfo: (...a: unknown[]) => issueStreamTokenInfo(...a),
  recordPlay: (...a: unknown[]) => recordPlay(...a),
  getTracks: (...a: unknown[]) => getTracks(...a),
  getStats: (...a: unknown[]) => getStats(...a),
  getCoverBlob: (...a: unknown[]) => getCoverBlob(...a),
  getRecentPlayHistory: (...a: unknown[]) => getRecentPlayHistory(...a),
  getMetadata: (...a: unknown[]) => getMetadata(...a),
  listProfiles: (...a: unknown[]) => listProfiles(...a),
  createProfile: vi.fn(),
  renameProfile: vi.fn(),
  deleteProfile: vi.fn(),
}));

vi.mock("../api/client", () => ({
  api: {
    putPlaybackState: (...a: unknown[]) => putPlaybackState(...a),
    getPlaybackState: (...a: unknown[]) => getPlaybackState(...a),
    deletePlaybackState: (...a: unknown[]) => deletePlaybackState(...a),
    castStatus: vi.fn(),
    castPlay: vi.fn(),
    castStop: vi.fn(),
    castPause: vi.fn(),
    castResume: vi.fn(),
    castSeek: vi.fn(),
    castSetVolume: vi.fn(),
    castDevices: vi.fn(),
    castStartDiscovery: vi.fn(),
    castStopDiscovery: vi.fn(),
    streamUrlForTrack: (t: { id: number; format: string }, info: { token: string; flac: boolean; wav: boolean }, start?: number) => {
      const f = t.format.toLowerCase();
      if (info.flac && f === "flac") return `http://server/stream/flac/${info.token}/${t.id}`;
      if (info.wav && f === "wav") return `http://server/stream/wav/${info.token}/${t.id}`;
      return `http://server/stream/${info.token}/${t.id}${start ? `?start=${start}` : ""}`;
    },
  },
  streamUrl: (id: number, token: string, start?: number) =>
    `http://server/stream/${token}/${id}${start ? `?start=${start}` : ""}`,
  getServerUrl: () => "http://server",
  isConnected: () => true,
}));

vi.mock("../composables/useToast", () => ({
  showToast: vi.fn(),
  showWarning: vi.fn(),
}));
vi.mock("./wrappedLog", () => ({
  logPlay: vi.fn(() => "evt-test"),
  syncPendingEvents: vi.fn(async () => {}),
}));
vi.mock("../router", () => ({
  router: { currentRoute: { value: { name: "home" } } },
}));

HTMLMediaElement.prototype.play = vi.fn(function (this: HTMLMediaElement) {
  this.dispatchEvent(new Event("play"));
  return Promise.resolve();
});
HTMLMediaElement.prototype.pause = vi.fn(function (this: HTMLMediaElement) {
  this.dispatchEvent(new Event("pause"));
});
HTMLMediaElement.prototype.load = vi.fn();

const { usePlayerStore } = await import("./player");
const { useSettingsStore } = await import("./settings");
const { useLibraryStore } = await import("./library");
const { useProfilesStore } = await import("./profiles");
const { useContinueListeningStore } = await import("./continueListening");

function track(id: number): CatalogTrack {
  return {
    id,
    path: `/m/${id}.mp3`,
    root_id: 1,
    title: `Track ${id}`,
    artist: "Artist",
    album: null,
    album_artist: null,
    featuring: null,
    year: null,
    genre: null,
    track_number: null,
    disc_number: null,
    duration_secs: 200,
    format: "mp3",
    mtime_secs: 0,
    has_cover: false,
    rating: null,
    play_count: 0,
    last_played_at: null,
  };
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
}

beforeEach(async () => {
  localStorage.clear();
  document.body.innerHTML = "";
  setActivePinia(createPinia());
  vi.clearAllMocks();
  vi.useFakeTimers();
  getPlaybackState.mockResolvedValue(null);
  deletePlaybackState.mockResolvedValue(undefined);
  putPlaybackState.mockImplementation(async (input: PlaybackStateInput) => ({
    ...input,
    profile_id: input.profile_id ?? 1,
    updated_at: Date.now(),
  }));
  issueStreamTokenInfo.mockResolvedValue({ token: "tok", flac: false, wav: false });
  recordPlay.mockResolvedValue(undefined);
  listProfiles.mockResolvedValue([{ id: 1, name: "You", is_default: true }]);
  getTracks.mockResolvedValue({ tracks: [], total: 0 });
  getStats.mockResolvedValue({ track_count: 0, album_count: 0, artist_count: 0, total_duration_secs: 0 });
  getCoverBlob.mockResolvedValue(null);
  getRecentPlayHistory.mockResolvedValue([]);
  getMetadata.mockResolvedValue(null);
  await useProfilesStore().refresh();
});

afterEach(() => {
  useContinueListeningStore().stop();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

describe("web Continue Listening", () => {
  it("is default-off with zero API writes and keeps a stable device UUID", async () => {
    const settings = useSettingsStore();
    const deviceId = settings.continueListeningDeviceId;
    expect(settings.continueListeningEnabled).toBe(false);
    expect(deviceId).toMatch(/^[0-9a-f-]{36}$/i);

    const feature = useContinueListeningStore();
    await feature.start();
    await feature.publishNow(true);
    await feature.pollNow();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(putPlaybackState).not.toHaveBeenCalled();
    expect(getPlaybackState).not.toHaveBeenCalled();
    expect(deletePlaybackState).not.toHaveBeenCalled();

    feature.stop();
    setActivePinia(createPinia());
    expect(useSettingsStore().continueListeningDeviceId).toBe(deviceId);
  });

  it("publishes on the 5-second playing cadence and on pause/track change", async () => {
    const library = useLibraryStore();
    library.tracks = [track(1), track(2)];
    const player = usePlayerStore();
    player.queue = [library.tracks[0], library.tracks[1]];
    player.playOrder = [0, 1];
    player.playOrderPos = 0;
    player.positionSecs = 10;
    player.isPlaying = true;
    const feature = useContinueListeningStore();

    await feature.setEnabled(true);
    expect(putPlaybackState).toHaveBeenCalledTimes(1);
    putPlaybackState.mockClear();
    getPlaybackState.mockClear();

    await vi.advanceTimersByTimeAsync(4_999);
    expect(putPlaybackState).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(putPlaybackState).toHaveBeenCalledTimes(1);

    player.isPlaying = false;
    await flush();
    expect(putPlaybackState).toHaveBeenCalledTimes(2);
    putPlaybackState.mockClear();
    player.playOrderPos = 1;
    await flush();
    expect(putPlaybackState).toHaveBeenCalledTimes(1);
    expect(putPlaybackState.mock.calls[0][0]).toMatchObject({ track_id: 2, queue_index: 1 });
  });

  it("suppresses self, stale, active-queue and dismissed cards", async () => {
    const library = useLibraryStore();
    library.tracks = [track(1), track(2), track(3)];
    const settings = useSettingsStore();
    const player = usePlayerStore();
    const feature = useContinueListeningStore();
    const original = remote();
    getPlaybackState.mockResolvedValue(original);
    await feature.setEnabled(true);
    await flush();
    expect(feature.card).not.toBeNull();

    feature.remoteState = null;
    getPlaybackState.mockResolvedValue(remote({ device_id: settings.continueListeningDeviceId, updated_at: Date.now() + 1 }));
    await feature.pollNow();
    expect(feature.card).toBeNull();

    feature.remoteState = null;
    getPlaybackState.mockResolvedValue(remote({ updated_at: Date.now() - 25 * 60 * 60 * 1000 }));
    await feature.pollNow();
    expect(feature.card).toBeNull();

    feature.remoteState = null;
    getPlaybackState.mockResolvedValue(remote({ updated_at: Date.now() + 2 }));
    player.queue = [library.tracks[0]];
    player.playOrder = [0];
    player.playOrderPos = 0;
    await feature.pollNow();
    expect(feature.card).toBeNull();

    player.queue = [];
    player.playOrder = [];
    player.playOrderPos = -1;
    await nextTick();
    expect(feature.card).not.toBeNull();
    feature.dismiss();
    expect(feature.card).toBeNull();
    await feature.pollNow();
    expect(feature.card).toBeNull();
  });

  it("resumes filtered state paused and does not offer the adopted stamp again", async () => {
    const library = useLibraryStore();
    library.tracks = [track(1), track(2), track(3)];
    const player = usePlayerStore();
    const feature = useContinueListeningStore();
    const original = remote();
    getPlaybackState.mockResolvedValue(original);
    await feature.setEnabled(true);
    await flush();
    expect(feature.card).not.toBeNull();

    await expect(feature.resume()).resolves.toBe(true);
    expect(player.queue.map((t) => t.id)).toEqual([1, 2, 3]);
    expect(player.currentTrack?.id).toBe(2);
    expect(player.playOrderPos).toBe(1);
    expect(player.positionSecs).toBe(42.5);
    expect(player.isPlaying).toBe(false);
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    const markerKey = Object.keys(localStorage).find((key) => key.startsWith("muorg-web-continue-listening-adopted."));
    expect(markerKey).toBeDefined();
    expect(JSON.parse(localStorage.getItem(markerKey!)!)).toMatchObject({ updatedAt: original.updated_at });

    player.queue = [];
    player.playOrder = [];
    player.playOrderPos = -1;
    player.userQueue = [];
    player.userQueuePos = -1;
    await feature.pollNow();
    expect(feature.card).toBeNull();
  });

  it("opt-out deletes only this device's state and then stays silent", async () => {
    const settings = useSettingsStore();
    const library = useLibraryStore();
    library.tracks = [track(1), track(2), track(3)];
    const feature = useContinueListeningStore();
    getPlaybackState.mockResolvedValue(remote());
    await feature.setEnabled(true);
    await flush();
    deletePlaybackState.mockClear();
    putPlaybackState.mockClear();
    getPlaybackState.mockClear();

    await feature.setEnabled(false);
    expect(deletePlaybackState).toHaveBeenCalledWith(1, settings.continueListeningDeviceId);
    expect(deletePlaybackState.mock.calls[0][1]).not.toBe("remote-device");
    await vi.advanceTimersByTimeAsync(20_000);
    expect(putPlaybackState).not.toHaveBeenCalled();
    expect(getPlaybackState).not.toHaveBeenCalled();
  });

  it("logout-style cleanup deletes own state and restores default-off", async () => {
    const settings = useSettingsStore();
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    deletePlaybackState.mockClear();

    await feature.clearOwnState();
    expect(deletePlaybackState).toHaveBeenCalledWith(1, settings.continueListeningDeviceId);
    expect(settings.continueListeningEnabled).toBe(false);
    expect(JSON.parse(localStorage.getItem("muorg-web-continue-listening")!)).toBe(false);
  });

  it("offline mode is inert even when the persisted toggle is on", async () => {
    const settings = useSettingsStore();
    settings.setOfflineMode(true);
    settings.setContinueListeningEnabled(true);
    const feature = useContinueListeningStore();
    await feature.start();
    await feature.publishNow(true);
    await feature.pollNow();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(putPlaybackState).not.toHaveBeenCalled();
    expect(getPlaybackState).not.toHaveBeenCalled();
    expect(deletePlaybackState).not.toHaveBeenCalled();
  });

  it("enables immediately when App already started disabled, even while paused", async () => {
    const library = useLibraryStore();
    library.tracks = [track(1), track(2)];
    const player = usePlayerStore();
    player.queue = [...library.tracks];
    player.playOrder = [0, 1];
    player.playOrderPos = 0;
    player.positionSecs = 12;
    player.isPlaying = false;
    const feature = useContinueListeningStore();

    await feature.start();
    expect(putPlaybackState).not.toHaveBeenCalled();
    expect(getPlaybackState).not.toHaveBeenCalled();

    await feature.setEnabled(true);
    await flush();
    expect(putPlaybackState).toHaveBeenCalledTimes(1);
    expect(getPlaybackState).toHaveBeenCalledTimes(1);
    expect(putPlaybackState.mock.calls[0][0]).toMatchObject({
      profile_id: 1,
      track_id: 1,
      position_secs: 12,
    });
    expect(player.isPlaying).toBe(false);
  });

  it("never guesses profile 1 during boot or leaves an orphaned row after opt-out", async () => {
    const library = useLibraryStore();
    library.tracks = [track(1), track(2)];
    const player = usePlayerStore();
    player.queue = [...library.tracks];
    player.playOrder = [0, 1];
    player.playOrderPos = 0;
    const profiles = useProfilesStore();
    const settings = useSettingsStore();
    profiles.profiles = [];
    profiles.activeProfileId = 1;
    profiles.loaded = false;
    localStorage.removeItem("muorg.activeProfileId.http://server");
    const rows = new Map<number, PlaybackState>();
    const writtenProfiles: number[] = [];
    putPlaybackState.mockImplementation(async (input: PlaybackStateInput) => {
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
    getPlaybackState.mockImplementation(async (profileId: number) => rows.get(profileId) ?? null);
    deletePlaybackState.mockImplementation(async (profileId: number) => {
      rows.delete(profileId);
    });
    settings.setContinueListeningEnabled(true);
    const feature = useContinueListeningStore();

    await feature.start();
    await flush();
    expect(writtenProfiles).toEqual([]);
    expect(getPlaybackState).not.toHaveBeenCalled();
    await feature.setEnabled(false);
    expect(deletePlaybackState).not.toHaveBeenCalled();
    expect(rows.size).toBe(0);

    // Re-enable before the profile response arrives, then finish boot as profile 2.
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
    expect(getPlaybackState.mock.calls.every(([profileId]) => profileId === 2)).toBe(true);
    expect(rows.has(1)).toBe(false);
    expect(rows.has(2)).toBe(true);

    await feature.setEnabled(false);
    expect(deletePlaybackState).toHaveBeenCalledWith(2, settings.continueListeningDeviceId);
    expect(deletePlaybackState).not.toHaveBeenCalledWith(1, expect.anything());
    expect(rows.size).toBe(0);
  });

  it("ignores a late publish response and ownership mark from the previous profile", async () => {
    const library = useLibraryStore();
    library.tracks = [track(1), track(2)];
    const player = usePlayerStore();
    player.queue = [...library.tracks];
    player.playOrder = [0, 1];
    player.playOrderPos = 0;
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
    putPlaybackState.mockReturnValue(response);
    const feature = useContinueListeningStore();

    const starting = feature.start();
    await flush();
    expect(putPlaybackState).toHaveBeenCalledTimes(1);
    profiles.activeProfileId = 2;
    settings.setContinueListeningEnabled(false);
    await flush();
    const stateB = remote({ profile_id: 2, device_id: "device-b", updated_at: 1 });
    feature.remoteState = stateB;

    resolvePut();
    await starting;
    await flush();
    expect(putPlaybackState).toHaveBeenCalledTimes(1);
    expect(feature.remoteState).toEqual(stateB);

    // If A had set hasPublished, this cleanup would incorrectly DELETE B.
    await feature.clearOwnState();
    expect(deletePlaybackState).not.toHaveBeenCalled();
  });

  it("bounds opt-out when DELETE never resolves", async () => {
    const settings = useSettingsStore();
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    deletePlaybackState.mockReturnValue(new Promise<never>(() => {}));
    deletePlaybackState.mockClear();
    let finished = false;

    const clearing = feature.setEnabled(false).then(() => { finished = true; });
    await flush();
    expect(deletePlaybackState).toHaveBeenCalledTimes(1);
    expect(finished).toBe(false);
    await vi.advanceTimersByTimeAsync(2_999);
    expect(finished).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    await clearing;
    expect(finished).toBe(true);
    expect(settings.continueListeningEnabled).toBe(false);
  });

  it("clamps setter and pre-existing overlong device names at the publish boundary", () => {
    const library = useLibraryStore();
    library.tracks = [track(1)];
    const player = usePlayerStore();
    player.queue = [...library.tracks];
    player.playOrder = [0];
    player.playOrderPos = 0;
    const settings = useSettingsStore();
    settings.setDeviceName("🎵".repeat(129));
    expect(settings.deviceName).toBe("🎵".repeat(128));

    // Simulate an old persisted value that bypassed the setter.
    settings.deviceName = "x".repeat(129);
    const snapshot = useContinueListeningStore().createSnapshot();
    expect(snapshot?.device_name).toBe("x".repeat(128));
    expect([...snapshot!.device_name!]).toHaveLength(128);
  });
});
