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
import type { CatalogTrack } from "../types";

/**
 * "Your queue" vs "System queue": the queue stays one flat ordered list, with
 * queueSplitIndex marking the boundary — [0, split) are user-added tracks,
 * [split, n) came from a played context (mix/album/playlist/shuffle-all).
 * User additions insert at the boundary so they take precedence over the
 * system queue; dragging across the boundary flips the entry's side.
 */
describe("queue split (your queue vs system queue)", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  function makeTracks(n: number): CatalogTrack[] {
    return Array.from({ length: n }, (_, i) => ({
      id: i + 1,
      path: `/music/${i + 1}.mp3`,
      title: `Track ${i + 1}`,
    })) as CatalogTrack[];
  }

  it("setQueueFromContext replaces the queue and makes it all system (split 0)", () => {
    const store = useCatalogStore();
    store.addToQueue([1, 2]);
    expect(store.queueSplitIndex).toBe(2);

    store.setQueueFromContext([10, 20, 30]);
    expect(store.queueTrackIds).toEqual([10, 20, 30]);
    expect(store.queueSplitIndex).toBe(0);
  });

  it("addToQueue inserts at the split so user tracks take precedence over the system queue", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20, 30]); // playing a mix: all system
    store.addToQueue([1, 2]);
    expect(store.queueTrackIds).toEqual([1, 2, 10, 20, 30]);
    expect(store.queueSplitIndex).toBe(2);

    store.addToQueue([3]);
    expect(store.queueTrackIds).toEqual([1, 2, 3, 10, 20, 30]);
    expect(store.queueSplitIndex).toBe(3);
  });

  it("addToQueue appends at the end when there is no system queue", () => {
    const store = useCatalogStore();
    store.addToQueue([1, 2]);
    store.addToQueue([3]);
    expect(store.queueTrackIds).toEqual([1, 2, 3]);
    expect(store.queueSplitIndex).toBe(3);
  });

  it("addToQueue still dedupes against existing entries", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20]);
    store.addToQueue([10, 1, 20]);
    expect(store.queueTrackIds).toEqual([1, 10, 20]);
    expect(store.queueSplitIndex).toBe(1);
  });

  it("reorderQueue promotes a system track dragged above the boundary to your queue", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20, 30]);
    store.addToQueue([1, 2]); // [1, 2 | 10, 20, 30], split 2

    store.reorderQueue(2, 0); // drag 10 (index 2) to the front
    expect(store.queueTrackIds).toEqual([10, 1, 2, 20, 30]);
    expect(store.queueSplitIndex).toBe(3);
  });

  it("reorderQueue demotes a user track dragged below the boundary to the system queue", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20, 30]);
    store.addToQueue([1, 2]); // [1, 2 | 10, 20, 30], split 2

    store.reorderQueue(0, 4); // drag 1 to the end
    expect(store.queueTrackIds).toEqual([2, 10, 20, 30, 1]);
    expect(store.queueSplitIndex).toBe(1);
  });

  it("reorderQueue within one side keeps the split", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20, 30]);
    store.addToQueue([1, 2]); // split 2

    store.reorderQueue(0, 1); // swap within your queue
    expect(store.queueTrackIds).toEqual([2, 1, 10, 20, 30]);
    expect(store.queueSplitIndex).toBe(2);

    store.reorderQueue(4, 2); // move 30 within the system queue
    expect(store.queueTrackIds).toEqual([2, 1, 30, 10, 20]);
    expect(store.queueSplitIndex).toBe(2);
  });

  it("removeFromQueueAtIndex adjusts the split when removing a user entry", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20]);
    store.addToQueue([1, 2]); // [1, 2 | 10, 20], split 2

    store.removeFromQueueAtIndex(0);
    expect(store.queueTrackIds).toEqual([2, 10, 20]);
    expect(store.queueSplitIndex).toBe(1);

    store.removeFromQueueAtIndex(1); // removing a system entry keeps the split
    expect(store.queueTrackIds).toEqual([2, 20]);
    expect(store.queueSplitIndex).toBe(1);
  });

  it("setCurrentPlaying adjusts the split when the consumed entry was a user entry", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20]);
    store.addToQueue([1, 2]); // [1, 2 | 10, 20], split 2

    store.setCurrentPlaying(1);
    expect(store.queueTrackIds).toEqual([2, 10, 20]);
    expect(store.queueSplitIndex).toBe(1);
  });

  it("clearQueue resets the split", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10]);
    store.addToQueue([1]);
    store.clearQueue();
    expect(store.queueTrackIds).toEqual([]);
    expect(store.queueSplitIndex).toBe(0);
  });

  it("startShuffleAll resets the split (shuffle-all queue is system)", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(30);
    store.addToQueue([1]);
    store.startShuffleAll(store.tracks);
    expect(store.queueSplitIndex).toBe(0);
    expect(store.queueTrackIds.length).toBeGreaterThan(0);
  });

  it("shuffle-all top-ups append to the system side and keep the split", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20, 30]);
    store.addToQueue([1, 2]); // [1, 2 | 10, 20, 30], split 2
    store.shuffleAllActive = true;
    store.shuffleAllPoolIds = [40, 50];

    // Drain the user prefix and down to a single entry so the top-up fires.
    store.removeFromQueueAtIndex(0); // removes 1 → split 1
    store.removeFromQueueAtIndex(0); // removes 2 → split 0
    store.removeFromQueueAtIndex(0); // removes 10 → [20, 30]
    store.removeFromQueueAtIndex(0); // [30], length 1
    expect(store.queueSplitIndex).toBe(0);

    store._topUpShuffleAllQueue();
    // Top-up batch lands at the end (system side); the split is untouched.
    expect(store.queueTrackIds).toEqual([30, 40, 50]);
    expect(store.queueSplitIndex).toBe(0);
  });

  it("restoreSession applies the saved split, clamped to the queue length", () => {
    const store = useCatalogStore();
    store.tracks = makeTracks(5);

    store.restoreSession([1, 2, 3], 2);
    expect(store.queueTrackIds).toEqual([1, 2, 3]);
    expect(store.queueSplitIndex).toBe(2);

    store.restoreSession([1, 2, 3], 99);
    expect(store.queueSplitIndex).toBe(3);

    store.restoreSession([1, 2, 3]); // old saves without a split → all system
    expect(store.queueSplitIndex).toBe(0);
  });

  it("playingFromPlaylistId survives setCurrentPlaying(null) but not a new queue context", () => {
    const store = useCatalogStore();
    store.setQueueFromContext([10, 20]);
    store.setPlayingFromPlaylistId(6);
    expect(store.playingFromPlaylistId).toBe(6);
    // Track not yet streamed into `tracks` → player reports null: the
    // playlist is still the playing source, the flag must survive.
    store.setCurrentPlaying(null);
    expect(store.playingFromPlaylistId).toBe(6);
    store.setCurrentPlaying(10);
    expect(store.playingFromPlaylistId).toBe(6);
    // A different context (album, mix, shuffle-all) replaces the queue.
    store.setQueueFromContext([30, 40]);
    expect(store.playingFromPlaylistId).toBeNull();
  });
});
