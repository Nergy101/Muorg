import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";
import type { CatalogTrack } from "../../types";
import type { PlaybackState, PlaybackStateInput } from "@shared/api";

const mocks = vi.hoisted(() => ({
  putPlaybackState: vi.fn(),
  getPlaybackState: vi.fn(),
  deletePlaybackState: vi.fn(),
  listProfiles: vi.fn(),
  readTextFile: vi.fn(),
  writeTextFile: vi.fn(),
  issueStreamToken: vi.fn(),
  getMetadata: vi.fn(),
  getCover: vi.fn(),
}));

vi.mock("../../api/client", () => ({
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

vi.mock("../../api/catalog", () => ({
  issueStreamToken: (...args: unknown[]) => mocks.issueStreamToken(...args),
  getMetadata: (...args: unknown[]) => mocks.getMetadata(...args),
  getCover: (...args: unknown[]) => mocks.getCover(...args),
  recordPlay: vi.fn(async () => {}),
}));

vi.mock("../../api/cast", () => ({
  startDiscovery: vi.fn(async () => {}),
  stopDiscovery: vi.fn(async () => {}),
  castPlay: vi.fn(async () => "session-1"),
  castPause: vi.fn(async () => {}),
  castResume: vi.fn(async () => {}),
  castSeek: vi.fn(async () => {}),
  castStop: vi.fn(async () => {}),
  setCastVolume: vi.fn(async () => {}),
}));

vi.mock("@tauri-apps/plugin-fs", () => ({
  readTextFile: mocks.readTextFile,
  writeTextFile: mocks.writeTextFile,
  BaseDirectory: { AppConfig: "AppConfig" },
}));

vi.mock("../../stores/wrappedLog", () => ({
  logPlay: vi.fn(() => "evt-test"),
  logRating: vi.fn(() => "evt-test"),
  syncPendingEvents: vi.fn(async () => {}),
}));

HTMLMediaElement.prototype.play = vi.fn(function (this: HTMLMediaElement) {
  Object.defineProperty(this, "paused", { configurable: true, value: false });
  this.dispatchEvent(new Event("play"));
  return Promise.resolve();
});
HTMLMediaElement.prototype.pause = vi.fn(function (this: HTMLMediaElement) {
  Object.defineProperty(this, "paused", { configurable: true, value: true });
  this.dispatchEvent(new Event("pause"));
});
HTMLMediaElement.prototype.load = vi.fn();

const { default: PlayerBar } = await import("./PlayerBar.vue");
const { useCatalogStore } = await import("../../stores/catalog");
const { useCastStore } = await import("../../stores/cast");
const { useSettingsStore } = await import("../../stores/settings");
const { useProfilesStore } = await import("../../stores/profiles");
const { useContinueListeningStore } = await import("../../stores/continueListening");
const playback = await import("../../state/playback");
const controls = await import("../../state/playerControls");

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
  for (let i = 0; i < 4; i++) {
    await Promise.resolve();
    await nextTick();
  }
}

const wrappers: VueWrapper[] = [];

async function mountSelected(selectedId: number, trackIds = [1, 2, 3]) {
  const catalog = useCatalogStore();
  catalog.tracks = trackIds.map(track);
  catalog.setSelection([selectedId]);
  const wrapper = mount(PlayerBar, { attachTo: document.body });
  wrappers.push(wrapper);
  await flush();
  vi.mocked(HTMLMediaElement.prototype.play).mockClear();
  return { wrapper, catalog, settings: useSettingsStore() };
}

function makeMetadataReady(element: Element): void {
  Object.defineProperty(element, "readyState", { configurable: true, value: 1 });
  element.dispatchEvent(new Event("loadedmetadata"));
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
  mocks.issueStreamToken.mockImplementation(async (id: number) => `tok${id}`);
  mocks.getMetadata.mockResolvedValue(null);
  mocks.getCover.mockResolvedValue(null);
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
  while (wrappers.length) wrappers.pop()!.unmount();
  controls.cancelPendingPausedResume();
  vi.clearAllTimers();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

describe("PlayerBar Continue Listening paused resume", () => {
  it("lands paused at the requested offset after initialization and overrides autoplay", async () => {
    const { wrapper, catalog, settings } = await mountSelected(1);
    settings.setAutoplayOnSelect(true);
    catalog.setPlayRequestTrackId(2);

    const pending = controls.requestPausedResume(2, 42.5);
    catalog.setSelection([2]);
    await flush();
    const audio = wrapper.find("audio");
    expect(audio.exists()).toBe(true);
    makeMetadataReady(audio.element);

    await expect(pending.done).resolves.toBe(true);
    await flush();
    expect((audio.element as HTMLAudioElement).currentTime).toBe(42.5);
    expect((audio.element as HTMLAudioElement).paused).toBe(true);
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect(catalog.playRequestTrackId).toBeNull();
    expect(controls.pendingPausedResume.value).toBeNull();
    expect(playback.isPlayingNow.value).toBe(false);
  });

  it("never applies an old request or late load to a newer track", async () => {
    const { wrapper, catalog } = await mountSelected(1);
    let resolveTrack2!: (token: string) => void;
    mocks.issueStreamToken.mockImplementation((id: number) => {
      if (id === 2) {
        return new Promise<string>((resolve) => { resolveTrack2 = resolve; });
      }
      return Promise.resolve(`tok${id}`);
    });

    const pending = controls.requestPausedResume(2, 40);
    catalog.setSelection([2]);
    await flush();
    catalog.setSelection([3]);
    await flush();
    await expect(pending.done).resolves.toBe(false);

    resolveTrack2("tok2-late");
    await flush();
    const audio = wrapper.find("audio");
    makeMetadataReady(audio.element);
    await flush();
    expect(audio.attributes("src")).toContain("tok3");
    expect((audio.element as HTMLAudioElement).currentTime).not.toBe(40);
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect(controls.pendingPausedResume.value).toBeNull();
  });

  it("resumes a filtered Home card into exact desktop context, paused, and records adoption", async () => {
    const original = remote();
    mocks.getPlaybackState.mockResolvedValue(original);
    const { wrapper, catalog, settings } = await mountSelected(4, [1, 2, 3, 4]);
    settings.setAutoplayOnSelect(true);
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    await flush();
    expect(feature.card).not.toBeNull();
    expect(mocks.putPlaybackState).not.toHaveBeenCalled();

    const resuming = feature.resume();
    await flush();
    expect(controls.pendingPausedResume.value?.trackId).toBe(2);
    const audio = wrapper.find("audio");
    makeMetadataReady(audio.element);
    await expect(resuming).resolves.toBe(true);
    await flush();

    expect((audio.element as HTMLAudioElement).currentTime).toBe(42.5);
    expect((audio.element as HTMLAudioElement).paused).toBe(true);
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect(catalog.selectedTrackIds).toEqual([2]);
    expect(catalog.currentPlayingTrackId).toBe(2);
    expect(catalog.queueTrackIds).toEqual([3]);
    expect(catalog.queueSplitIndex).toBe(0);
    expect(catalog.playRequestTrackId).toBeNull();
    expect(playback.playHistory.value).toEqual([1]);
    expect(playback.playFuture.value).toEqual([]);
    expect(settings.sessionCurrentTrackId).toBe(2);
    expect(settings.sessionCurrentPositionSecs).toBe(42.5);
    expect(settings.sessionQueueTrackIds).toEqual([3]);
    expect(settings.sessionQueueSplitIndex).toBe(0);

    const markerKey = Object.keys(localStorage).find((key) =>
      key.startsWith("muorg-desktop-continue-listening-adopted."),
    );
    expect(markerKey).toBeDefined();
    expect(JSON.parse(localStorage.getItem(markerKey!)!)).toMatchObject({
      updatedAt: original.updated_at,
    });

    // Remove active-context evidence to isolate the adopted high-water mark.
    playback.playHistory.value = [];
    playback.playFuture.value = [];
    playback.playbackPositionSecs.value = 0;
    playback.hasPlaybackActivity.value = false;
    catalog.queueTrackIds = [];
    settings.sessionCurrentPositionSecs = 0;
    await feature.pollNow();
    expect(feature.card).toBeNull();
  });

  it("ignores cast polls during and after paused resume until explicit transport control", async () => {
    const cast = useCastStore();
    cast.setConnectedDevice("cast-1", "Speaker");
    cast.castStatus = { status: "playing", positionSecs: 7 };
    const original = remote();
    mocks.getPlaybackState.mockResolvedValue(original);
    const { wrapper, catalog } = await mountSelected(4, [1, 2, 3, 4]);
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    await flush();
    expect(feature.card).not.toBeNull();

    const resuming = feature.resume();
    await flush();
    const audio = wrapper.find("audio");
    cast.handleStatusEvent({ status: "playing", positionSecs: 7 });
    await flush();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect((audio.element as HTMLAudioElement).currentTime).not.toBe(7);

    makeMetadataReady(audio.element);
    await expect(resuming).resolves.toBe(true);
    await flush();
    cast.handleStatusEvent({ status: "playing", positionSecs: 7 });
    await flush();
    cast.handleStatusEvent({ status: "paused", positionSecs: 7 });
    await flush();
    cast.handleStatusEvent({ status: "stopped", finished: true });
    await flush();

    expect(catalog.selectedTrackIds).toEqual([2]);
    expect((audio.element as HTMLAudioElement).currentTime).toBe(42.5);
    expect((audio.element as HTMLAudioElement).paused).toBe(true);
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();

    await wrapper.find('button[aria-label="Play"]').trigger("click");
    await flush();
    cast.handleStatusEvent({ status: "playing", positionSecs: 50 });
    await flush();
    expect(HTMLMediaElement.prototype.play).toHaveBeenCalledTimes(1);
    expect((audio.element as HTMLAudioElement).currentTime).toBe(50);
  });

  it("invalidates an autoplay canplay listener armed before the handoff", async () => {
    const original = remote();
    mocks.getPlaybackState.mockResolvedValue(original);
    const { wrapper, catalog, settings } = await mountSelected(4, [1, 2, 3, 4]);
    catalog.clearSelection();
    await flush();
    settings.setAutoplayOnSelect(true);
    catalog.setSelection([2]);
    await flush();
    const armedAudio = wrapper.find("audio").element;
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    await flush();
    expect(feature.card).not.toBeNull();

    const resuming = feature.resume();
    await flush();
    makeMetadataReady(wrapper.find("audio").element);
    await expect(resuming).resolves.toBe(true);
    await flush();
    armedAudio.dispatchEvent(new Event("canplay"));
    await flush();

    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect((wrapper.find("audio").element as HTMLAudioElement).paused).toBe(true);
    expect((wrapper.find("audio").element as HTMLAudioElement).currentTime).toBe(42.5);
  });

  it("times out a stalled handoff without adopting context or hiding the retry card", async () => {
    const original = remote();
    mocks.getPlaybackState.mockResolvedValue(original);
    const { catalog } = await mountSelected(4, [1, 2, 3, 4]);
    const feature = useContinueListeningStore();
    await feature.setEnabled(true);
    await flush();
    expect(feature.card).not.toBeNull();
    mocks.issueStreamToken.mockImplementation((id: number) =>
      id === 2 ? new Promise<string>(() => {}) : Promise.resolve(`tok${id}`),
    );

    const resuming = feature.resume();
    await flush();
    expect(feature.resuming).toBe(true);
    await vi.advanceTimersByTimeAsync(controls.PAUSED_RESUME_TIMEOUT_MS - 1);
    expect(feature.resuming).toBe(true);
    await vi.advanceTimersByTimeAsync(1);

    await expect(resuming).resolves.toBe(false);
    expect(feature.resuming).toBe(false);
    expect(feature.card?.state).toEqual(original);
    expect(catalog.queueTrackIds).toEqual([]);
    expect(playback.playHistory.value).toEqual([]);
    expect(controls.pendingPausedResume.value).toBeNull();
    expect(controls.pausedResumeCastGuard.value).toBeNull();
  });
});
