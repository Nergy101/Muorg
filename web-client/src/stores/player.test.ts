import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import type { CatalogTrack } from "../types";
import type { PlaybackState } from "@shared/api";

/**
 * The player store, with the API and toast modules stubbed.
 *
 * Covers the audit fixes that live in this store: a play counts after 30 s
 * of listening, not at track start (Q20).
 */

const issueStreamTokenInfo = vi.fn();
const recordPlay = vi.fn();
const getTracks = vi.fn();
const getStats = vi.fn();
const getCoverBlob = vi.fn();
const getRecentPlayHistory = vi.fn();
const getMetadata = vi.fn();
const listProfiles = vi.fn();
const toastShow = vi.fn();

vi.mock("../api/catalog", () => ({
  issueStreamTokenInfo: (...a: unknown[]) => issueStreamTokenInfo(...a),
  recordPlay: (...a: unknown[]) => recordPlay(...a),
  getTracks: (...a: unknown[]) => getTracks(...a),
  getStats: (...a: unknown[]) => getStats(...a),
  getCoverBlob: (...a: unknown[]) => getCoverBlob(...a),
  getRecentPlayHistory: (...a: unknown[]) => getRecentPlayHistory(...a),
  getMetadata: (...a: unknown[]) => getMetadata(...a),
  // NER-326: the profiles store reads these through the same module; the
  // player itself never calls them.
  listProfiles: (...a: unknown[]) => listProfiles(...a),
  createProfile: vi.fn(),
  renameProfile: vi.fn(),
  deleteProfile: vi.fn(),
}));

vi.mock("../api/client", () => ({
  api: {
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
}));

vi.mock("../composables/useToast", () => ({
  showToast: (...a: unknown[]) => toastShow(...a),
  showWarning: vi.fn(),
}));

// Wrapped local log: stubbed so play counting tests stay deterministic and
// never touch localStorage or the network.
const logPlay = vi.fn((..._a: unknown[]) => "evt-test");
vi.mock("./wrappedLog", () => ({
  logPlay: (...a: unknown[]) => logPlay(...a),
  syncPendingEvents: vi.fn(async () => {}),
}));

// The player store reads the current route to keep the dynamic accent off the
// settings page; the real router would pull in every view (and their assets).
vi.mock("../router", () => ({
  router: { currentRoute: { value: { name: "home" } } },
}));

// happy-dom's media elements don't really play; stub the transport so the
// player store's event listeners fire deterministically.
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

function track(p: Partial<CatalogTrack> & { id: number }): CatalogTrack {
  return {
    path: `/m/${p.id}.mp3`,
    root_id: 1,
    title: `t${p.id}`,
    artist: null,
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
    ...p,
  };
}

beforeEach(() => {
  localStorage.clear();
  setActivePinia(createPinia());
  vi.clearAllMocks();
  vi.useFakeTimers();
  issueStreamTokenInfo.mockResolvedValue({ token: "tok", flac: false, wav: false });
  recordPlay.mockResolvedValue(undefined);
  listProfiles.mockResolvedValue([]);
  getTracks.mockResolvedValue({ tracks: [], total: 0 });
  getStats.mockResolvedValue({
    track_count: 0,
    album_count: 0,
    artist_count: 0,
    total_duration_secs: 0,
  });
  getCoverBlob.mockResolvedValue(null);
  getRecentPlayHistory.mockResolvedValue([]);
  getMetadata.mockResolvedValue(null);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("play counting (Q20)", () => {
  it("does not count a play at track start", async () => {
    const player = usePlayerStore();
    const t = track({ id: 7 });
    await player.playTrack(t, [t]);
    await nextTick();

    expect(player.isPlaying).toBe(true);
    expect(recordPlay).not.toHaveBeenCalled();
  });

  it("counts a play once the track has been playing for 30 s", async () => {
    const settings = useSettingsStore();
    settings.setDeviceName("Test Device");
    const player = usePlayerStore();
    const t = track({ id: 7 });
    await player.playTrack(t, [t]);
    await nextTick();
    expect(recordPlay).not.toHaveBeenCalled();

    // 29 s — still under the threshold.
    player.positionSecs = 29;
    await nextTick();
    expect(recordPlay).not.toHaveBeenCalled();

    // 30 s — the play counts, attributed to this device's name (Q19).
    player.positionSecs = 30;
    await nextTick();
    expect(recordPlay).toHaveBeenCalledTimes(1);
    expect(recordPlay).toHaveBeenCalledWith(7, "Test Device", undefined, undefined, "evt-test");
  });

  it("counts a play only once per track", async () => {
    const player = usePlayerStore();
    const t = track({ id: 7 });
    await player.playTrack(t, [t]);
    await nextTick();

    player.positionSecs = 45;
    await nextTick();
    player.positionSecs = 60;
    await nextTick();

    expect(recordPlay).toHaveBeenCalledTimes(1);
  });

  it("does not count while paused", async () => {
    const player = usePlayerStore();
    const t = track({ id: 7 });
    await player.playTrack(t, [t]);
    await nextTick();

    player.pauseForCast(); // pauses the element and clears isPlaying
    await nextTick();
    player.positionSecs = 45;
    await nextTick();

    expect(recordPlay).not.toHaveBeenCalled();
  });
});

describe("Continue Listening paused adoption", () => {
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

  it("filters unknown queue ids, restores index/current/position and stays paused", async () => {
    const library = useLibraryStore();
    library.tracks = [track({ id: 1 }), track({ id: 2 }), track({ id: 3 })];
    const player = usePlayerStore();

    expect(player.adoptPlaybackState(remote())).toBe(true);
    await nextTick();
    expect(player.queue.map((t) => t.id)).toEqual([1, 2, 3]);
    expect(player.currentTrack?.id).toBe(2);
    expect(player.playOrderPos).toBe(1);
    expect(player.positionSecs).toBe(42.5);
    expect(player.isPlaying).toBe(false);
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();

    // Only the explicit user play action resolves a stream and applies offset.
    player.playPause();
    await Promise.resolve();
    await Promise.resolve();
    await nextTick();
    expect(issueStreamTokenInfo).toHaveBeenCalledWith(2);
    expect(player.audioEl?.src).toContain("start=42.5");
    expect(player.isPlaying).toBe(true);
  });

  it("rejects an unknown current track without replacing the local queue", async () => {
    const library = useLibraryStore();
    const local = track({ id: 1 });
    library.tracks = [local];
    const player = usePlayerStore();
    await player.playTrack(local, [local]);
    await nextTick();
    const calls = vi.mocked(HTMLMediaElement.prototype.play).mock.calls.length;

    expect(player.adoptPlaybackState(remote({ track_id: 999, queue_ids: [999], queue_index: 0 }))).toBe(false);
    expect(player.currentTrack?.id).toBe(1);
    expect(vi.mocked(HTMLMediaElement.prototype.play).mock.calls.length).toBe(calls);
  });
});
