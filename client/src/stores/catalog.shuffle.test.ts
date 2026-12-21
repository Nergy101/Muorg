import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";

vi.mock("../api/catalog", () => ({
  getCover: vi.fn(async () => null),
}));

import { useCatalogStore } from "./catalog";
import { useSettingsStore } from "./settings";
import { recordPlayHistory, replacePlayHistory } from "../state/playback";
import type { CatalogTrack } from "../types";

function makeTracks(count: number): CatalogTrack[] {
  return Array.from({ length: count }, (_, index) => ({
    id: index + 1,
    path: `/music/${index + 1}.mp3`,
    title: `Track ${index + 1}`,
  })) as CatalogTrack[];
}

function start(store: ReturnType<typeof useCatalogStore>, ids: number[], shuffle = false): number {
  const startId = store.playContext(ids, { shuffle });
  expect(startId).not.toBeNull();
  store.setCurrentPlaying(startId!);
  return startId!;
}

function advance(store: ReturnType<typeof useCatalogStore>): number | null {
  const current = store.currentPlayingTrackId;
  const next = store.playNextPlaybackTrack();
  if (next) {
    recordPlayHistory(current, next.id);
    store.setCurrentPlaying(next.id);
  }
  return next?.id ?? null;
}

describe("context shuffle", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    replacePlayHistory([]);
    const settings = useSettingsStore();
    settings.setShuffle(false);
    settings.setRepeat("none");
    settings.setContinuousPlayback(false);
  });

  it("shuffles the remaining queue without repeating tracks in a cycle", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(4);
    const first = start(store, [1, 2, 3, 4]);

    store.setShuffleEnabled(true);
    expect(store.queueTrackIds).toHaveLength(3);
    expect(new Set(store.queueTrackIds).size).toBe(3);
    expect(store.queueTrackIds).not.toContain(first);

    const played = [first];
    while (true) {
      const next = advance(store);
      if (next == null) break;
      played.push(next);
      expect(played.length).toBeLessThanOrEqual(4);
    }
    expect(new Set(played)).toEqual(new Set([1, 2, 3, 4]));
    expect(played).toHaveLength(4);
  });

  it("restores original remaining order when shuffle is turned off", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(4);
    start(store, [1, 2, 3, 4]);
    expect(advance(store)).toBe(2);

    store.setShuffleEnabled(true);
    expect(store.queueTrackIds).toHaveLength(2);
    store.setShuffleEnabled(false);
    expect(store.queueTrackIds).toEqual([3, 4]);
    expect(advance(store)).toBe(3);
    expect(advance(store)).toBe(4);
    expect(advance(store)).toBeNull();
  });

  it("starts playlist shuffle with a random anchor and plays every entry once", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(5);
    const settings = useSettingsStore();
    const first = start(store, [1, 2, 3, 4, 5], true);

    expect(settings.shuffle).toBe(true);
    expect(store.queueTrackIds).toHaveLength(4);
    expect(new Set(store.queueTrackIds).size).toBe(4);
    const played = [first];
    while (true) {
      const next = advance(store);
      if (next == null) break;
      played.push(next);
      expect(played.length).toBeLessThanOrEqual(5);
    }
    expect(new Set(played)).toEqual(new Set([1, 2, 3, 4, 5]));
    expect(played).toHaveLength(5);
  });

  it("keeps explicit user-queue tracks ahead of the shuffled system queue", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(4);
    const first = start(store, [1, 2, 3], true);
    store.addToQueue([4]);

    expect(advance(store)).toBe(4);
    expect(store.currentPlaybackFromUserQueue).toBe(true);
    const systemTracks: number[] = [];
    while (true) {
      const next = advance(store);
      if (next == null) break;
      systemTracks.push(next);
      expect(systemTracks.length).toBeLessThanOrEqual(2);
    }
    expect(new Set(systemTracks)).toEqual(new Set([1, 2, 3].filter((id) => id !== first)));
  });

  it("wraps a repeat-all context into a new cycle", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(3);
    const settings = useSettingsStore();
    start(store, [1, 2, 3]);
    expect(advance(store)).toBe(2);
    expect(advance(store)).toBe(3);
    settings.setRepeat("all");

    expect(advance(store)).toBe(1);
    expect(advance(store)).toBe(2);
    expect(advance(store)).toBe(3);
    expect(advance(store)).toBe(1);
  });

  it("does not resurrect an entry removed from the system queue", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(4);
    start(store, [1, 2, 3, 4]);
    store.removeFromQueueAtIndex(0);

    store.setShuffleEnabled(true);
    store.setShuffleEnabled(false);
    expect(store.queueTrackIds).toEqual([3, 4]);
  });

  it("cancels shuffle-all when a new context starts and ignores empty contexts", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(50);
    store.startShuffleAll(store.tracks);
    expect(store.shuffleAllActive).toBe(true);

    start(store, [1, 2, 3]);
    expect(store.shuffleAllActive).toBe(false);
    expect(store.shuffleAllPoolIds).toEqual([]);

    const before = store.playingFromPlaylistId;
    expect(store.playContext([], { playlistId: 99 })).toBeNull();
    expect(store.playingFromPlaylistId).toBe(before);
  });

  it("initializes a new context even when the same track is already current", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(3);
    start(store, [1, 2, 3]);
    expect(store.queueTrackIds).toEqual([2, 3]);

    store.playContext([1, 2, 3], { shuffle: true, startTrackId: 1 });
    expect(useSettingsStore().shuffle).toBe(true);
    expect(store.queueTrackIds).toHaveLength(2);
    expect(new Set(store.queueTrackIds)).toEqual(new Set([2, 3]));
  });

  it("starts repeat-all shuffle cycles without an immediate repeat", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(4);
    useSettingsStore().setRepeat("all");
    const firstCycle = [start(store, [1, 2, 3, 4], true)];
    for (let index = 0; index < 3; index++) firstCycle.push(advance(store)!);
    expect(new Set(firstCycle)).toEqual(new Set([1, 2, 3, 4]));

    const secondCycle = [advance(store)!];
    expect(secondCycle[0]).not.toBe(firstCycle[firstCycle.length - 1]);
    for (let index = 0; index < 3; index++) secondCycle.push(advance(store)!);
    expect(new Set(secondCycle)).toEqual(new Set([1, 2, 3, 4]));
  });

  it("previous and next follow the actual shuffled play order", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(4);
    start(store, [1, 2, 3, 4], true);
    const second = advance(store)!;
    const third = advance(store)!;

    const previous = store.playPreviousPlaybackTrack();
    expect(previous?.id).toBe(second);
    if (previous) {
      recordPlayHistory(third, previous.id);
      store.setCurrentPlaying(previous.id);
    }
    const forward = store.playNextPlaybackTrack();
    expect(forward?.id).toBe(third);
    if (forward) {
      recordPlayHistory(second, forward.id);
      store.setCurrentPlaying(forward.id);
    }
  });
});
