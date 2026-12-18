import { PLAY_HISTORY_LIMIT } from "./playback";

/**
 * Desktop retains only the latest 100 consumed tracks. Publish exactly that
 * resumable context: recent history + current + up-next, with current indexed.
 * Older consumed entries no longer exist locally and are not invented here.
 */
export function createDesktopPlaybackQueue(
  history: readonly number[],
  currentTrackId: number,
  upNext: readonly number[],
): { queueIds: number[]; queueIndex: number } {
  const recentHistory = history.slice(-PLAY_HISTORY_LIMIT);
  return {
    queueIds: [...recentHistory, currentTrackId, ...upNext],
    queueIndex: recentHistory.length,
  };
}

export interface DesktopResumeQueue {
  /** IDs before current, oldest first, capped to the existing history limit. */
  history: number[];
  currentTrackId: number;
  /** IDs after current, in their original order (including duplicates). */
  upNext: number[];
  /** The wire format has no user/system split; restored up-next is system context. */
  queueSplitIndex: 0;
}

/** Map the shared validated wire queue onto desktop history/current/up-next. */
export function splitDesktopPlaybackQueue(
  queueIds: readonly number[],
  queueIndex: number,
): DesktopResumeQueue | null {
  if (!Number.isInteger(queueIndex) || queueIndex < 0 || queueIndex >= queueIds.length) return null;
  const currentTrackId = queueIds[queueIndex];
  if (!Number.isInteger(currentTrackId) || currentTrackId <= 0) return null;
  return {
    history: queueIds.slice(0, queueIndex).slice(-PLAY_HISTORY_LIMIT),
    currentTrackId,
    upNext: queueIds.slice(queueIndex + 1),
    queueSplitIndex: 0,
  };
}
