import { describe, expect, it } from "vitest";
import type { CatalogTrack } from "../types";
import {
  remapWebDuplicateState,
  type WebDuplicateState,
} from "./duplicateResolution";

function track(id: number): CatalogTrack {
  return {
    id,
    path: `/music/${id}.mp3`,
    title: `Track ${id}`,
    artist: "Artist",
    album: "Album",
  } as CatalogTrack;
}

function state(): WebDuplicateState {
  return {
    player: {
      queue: [track(2), track(1), track(3)],
      playOrder: [0, 1, 2],
      // The keeper's old position collapses into the loser's earlier position.
      playOrderPos: 1,
      userQueue: [track(3), track(2)],
      userQueuePos: 1,
      pendingTrackId: 2,
      favorites: new Set([2, 3]),
    },
    selection: {
      selected: new Set([2, 1, 3]),
      selecting: true,
      anchorId: 2,
    },
    playlists: {
      trackIdSets: new Map([
        [10, new Set([2])],
        [11, new Set([3])],
        [12, new Set([1, 2])],
      ]),
    },
  };
}

describe("remapWebDuplicateState", () => {
  it("removes the archived loser from live queues, current indices, selection and playlists", () => {
    const value = state();
    const keeper = { ...track(1), title: "Merged keeper" };
    const result = remapWebDuplicateState(value, keeper, 2);

    expect(value.player.queue.map((track) => track.id)).toEqual([1, 3]);
    expect(value.player.queue[0].title).toBe("Merged keeper");
    expect(value.player.playOrder).toEqual([0, 1]);
    expect(value.player.playOrderPos).toBe(0);
    expect(
      value.player.queue[value.player.playOrder[value.player.playOrderPos]].id,
    ).toBe(1);

    expect(value.player.userQueue.map((track) => track.id)).toEqual([3, 1]);
    expect(value.player.userQueuePos).toBe(1);
    expect(value.player.userQueue[value.player.userQueuePos].id).toBe(1);
    expect(value.player.pendingTrackId).toBe(1);
    expect([...value.player.favorites]).toEqual([1, 3]);

    expect([...value.selection.selected]).toEqual([1, 3]);
    expect(value.selection.anchorId).toBe(1);
    expect(value.selection.selecting).toBe(true);

    expect([...value.playlists.trackIdSets.get(10)!]).toEqual([1]);
    expect([...value.playlists.trackIdSets.get(11)!]).toEqual([3]);
    expect([...value.playlists.trackIdSets.get(12)!]).toEqual([1]);
    expect(result.affectedPlaylistIds).toEqual([10, 12]);
  });

  it("keeps an unaffected current track and empty selection coherent", () => {
    const value = state();
    value.player.queue = [track(3), track(4)];
    value.player.playOrder = [0, 1];
    value.player.playOrderPos = 1;
    value.player.userQueue = [];
    value.player.userQueuePos = -1;
    value.player.pendingTrackId = null;
    value.selection.selected = new Set();
    value.selection.anchorId = null;

    remapWebDuplicateState(value, track(1), 2);

    expect(value.player.queue.map((track) => track.id)).toEqual([3, 4]);
    expect(value.player.playOrder).toEqual([0, 1]);
    expect(value.player.playOrderPos).toBe(1);
    expect(value.player.queue[value.player.playOrder[1]].id).toBe(4);
    expect(value.player.pendingTrackId).toBeNull();
    expect(value.selection.selected.size).toBe(0);
    expect(value.selection.selecting).toBe(false);
    expect(value.selection.anchorId).toBeNull();
  });
});
