import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";

vi.mock("../api/catalog", () => ({
  getCover: vi.fn(async (id: number) => ({
    base64: `cover-${id}`,
    mime: "image/jpeg",
    size_bytes: 1,
  })),
}));

import { useCatalogStore } from "./catalog";
import { playFuture, playHistory, recordPlayHistory } from "../state/playback";
import type { CatalogTrack } from "../types";

/**
 * Q32: switching local ↔ online clears the queue, selection, roots and
 * tracks — all of them belong to the other catalog. Roots/tracks matter most:
 * loadRoots/loadTracks only replace them on success, so without the clear a
 * failed load leaves the other mode's folders showing under the new mode.
 */
describe("mode switch clears queue and selection", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    playHistory.value = [];
    playFuture.value = [];
  });

  it("clears the queue, selection, shuffle-all and play history", () => {
    const store = useCatalogStore();
    store.tracks = Array.from({ length: 5 }, (_, i) => ({
      id: i + 1,
      path: `/music/${i + 1}.mp3`,
    })) as CatalogTrack[];
    store.startShuffleAll(store.tracks);
    store.setCurrentPlaying(store.queueTrackIds[0]);
    recordPlayHistory(1, 2);
    recordPlayHistory(2, 3);
    store.setSelection([1, 2]);
    store.roots = ["/online/music"];
    store.totalTracks = 5;
    store.setPlayRequestTrackId(1);

    expect(store.queueTrackIds.length).toBeGreaterThan(0);
    expect(store.selectedTrackIds.length).toBeGreaterThan(0);
    expect(store.shuffleAllActive).toBe(true);
    expect(playHistory.value.length).toBeGreaterThan(0);

    store.clearQueueAndSelection();

    expect(store.queueTrackIds).toEqual([]);
    expect(store.selectedTrackIds).toEqual([]);
    expect(store.currentPlayingTrackId).toBeNull();
    expect(store.shuffleAllActive).toBe(false);
    expect(store.shuffleAllPoolIds).toEqual([]);
    expect(store.roots).toEqual([]);
    expect(store.tracks).toEqual([]);
    expect(store.totalTracks).toBe(0);
    // A stale play request must not survive the switch — its id could collide
    // with a track id in the new catalog and auto-play on load.
    expect(store.playRequestTrackId).toBeNull();
    // The next load must not seed the selection (which would flip the player's
    // singleTrack and auto-play the new catalog's first track).
    expect(store.skipSelectionSeed).toBe(true);
    expect(playHistory.value).toEqual([]);
    expect(playFuture.value).toEqual([]);
  });
});
