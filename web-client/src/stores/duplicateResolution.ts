import type { CatalogTrack } from "../types";
import {
  remapDuplicateIds,
  remapDuplicateQueue,
  remapDuplicateTrackId,
} from "@shared/reports";

export interface WebPlayerDuplicateState {
  queue: CatalogTrack[];
  playOrder: number[];
  playOrderPos: number;
  userQueue: CatalogTrack[];
  userQueuePos: number;
  pendingTrackId: number | null;
  favorites: Set<number>;
}

export interface WebSelectionDuplicateState {
  selected: Set<number>;
  selecting: boolean;
  anchorId: number | null;
}

export interface WebPlaylistDuplicateState {
  trackIdSets: Map<number, Set<number>>;
}

export interface WebDuplicateState {
  player: WebPlayerDuplicateState;
  selection: WebSelectionDuplicateState;
  playlists: WebPlaylistDuplicateState;
}

function remapTrackQueue(
  queue: readonly CatalogTrack[],
  keeper: CatalogTrack,
  loserId: number,
) {
  const remap = remapDuplicateQueue(
    queue.map((track) => track.id),
    queue.length,
    keeper.id,
    loserId,
  );
  const byId = new Map(queue.map((track) => [track.id, track]));
  byId.set(keeper.id, keeper);
  byId.delete(loserId);
  return {
    tracks: remap.ids.map((id) => byId.get(id)!),
    indexMap: remap.indexMap,
  };
}

function remapSystemQueue(
  player: WebPlayerDuplicateState,
  keeper: CatalogTrack,
  loserId: number,
): void {
  const oldQueue = player.queue;
  const oldPlayOrderPos = player.playOrderPos;
  const oldCurrentQueueIndex = player.playOrder[oldPlayOrderPos] ?? -1;
  const oldCurrentId = oldCurrentQueueIndex >= 0
    ? oldQueue[oldCurrentQueueIndex]?.id ?? null
    : null;
  const remappedCurrentId = remapDuplicateTrackId(oldCurrentId, keeper.id, loserId);
  const queue = remapTrackQueue(oldQueue, keeper, loserId);

  const playOrder: number[] = [];
  const seen = new Set<number>();
  let playOrderPos = -1;
  player.playOrder.forEach((oldIndex, oldOrderPos) => {
    const newIndex = queue.indexMap[oldIndex];
    if (newIndex === undefined || seen.has(newIndex)) return;
    seen.add(newIndex);
    if (oldOrderPos === oldPlayOrderPos) playOrderPos = playOrder.length;
    playOrder.push(newIndex);
  });

  // If the current entry collapsed into an earlier keeper entry, its old
  // play-order position disappeared. Keep playing the equivalent retained row.
  if (oldPlayOrderPos >= 0 && playOrderPos < 0) {
    const newCurrentIndex = queue.tracks.findIndex(
      (track) => track.id === remappedCurrentId,
    );
    playOrderPos = playOrder.indexOf(newCurrentIndex);
  }

  player.queue = queue.tracks;
  player.playOrder = playOrder;
  player.playOrderPos = playOrderPos;
}

/**
 * Apply a completed server resolve to live web store state. The server has
 * already merged durable history/membership; this only removes the archived id
 * from caches and playback/selection contexts that would otherwise retain it.
 */
export function remapWebDuplicateState(
  state: WebDuplicateState,
  keeper: CatalogTrack,
  loserId: number,
): { affectedPlaylistIds: number[] } {
  const { player, selection, playlists } = state;
  const affectedPlaylistIds = [...playlists.trackIdSets.entries()]
    .filter(([, ids]) => ids.has(keeper.id) || ids.has(loserId))
    .map(([playlistId]) => playlistId);

  remapSystemQueue(player, keeper, loserId);

  const oldUserQueuePos = player.userQueuePos;
  const userQueue = remapTrackQueue(player.userQueue, keeper, loserId);
  player.userQueue = userQueue.tracks;
  player.userQueuePos = oldUserQueuePos >= 0
    ? userQueue.indexMap[oldUserQueuePos] ?? -1
    : oldUserQueuePos;
  player.pendingTrackId = remapDuplicateTrackId(
    player.pendingTrackId,
    keeper.id,
    loserId,
  );
  player.favorites = new Set(
    remapDuplicateIds([...player.favorites], keeper.id, loserId),
  );

  selection.selected = new Set(
    remapDuplicateIds([...selection.selected], keeper.id, loserId),
  );
  selection.anchorId = remapDuplicateTrackId(
    selection.anchorId,
    keeper.id,
    loserId,
  );
  if (selection.selected.size === 0) selection.selecting = false;

  playlists.trackIdSets = new Map(
    [...playlists.trackIdSets.entries()].map(([playlistId, ids]) => [
      playlistId,
      new Set(remapDuplicateIds([...ids], keeper.id, loserId)),
    ] as const),
  );

  return { affectedPlaylistIds };
}
