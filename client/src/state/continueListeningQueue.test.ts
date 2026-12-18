import { beforeEach, describe, expect, it } from "vitest";
import {
  createDesktopPlaybackQueue,
  splitDesktopPlaybackQueue,
} from "./continueListeningQueue";
import {
  playFuture,
  playHistory,
  recordPlayHistory,
  replacePlayHistory,
  stepBackPlayHistory,
} from "./playback";

describe("desktop Continue Listening queue mapping", () => {
  beforeEach(() => {
    playHistory.value = [];
    playFuture.value = [];
  });

  it("publishes only the retained 100 history entries plus current and up-next", () => {
    const history = Array.from({ length: 105 }, (_, index) => index + 1);
    const result = createDesktopPlaybackQueue(history, 1_000, [1_001, 1_002]);
    expect(result.queueIndex).toBe(100);
    expect(result.queueIds).toHaveLength(103);
    expect(result.queueIds.slice(0, 3)).toEqual([6, 7, 8]);
    expect(result.queueIds.slice(100)).toEqual([1_000, 1_001, 1_002]);
  });

  it("restores before/current/after into history, selection and ordered up-next", () => {
    expect(splitDesktopPlaybackQueue([1, 2, 3, 3, 4], 2)).toEqual({
      history: [1, 2],
      currentTrackId: 3,
      upNext: [3, 4],
      queueSplitIndex: 0,
    });
  });

  it("caps restored history without reversing it and rejects invalid indexes", () => {
    const ids = Array.from({ length: 106 }, (_, index) => index + 1);
    const result = splitDesktopPlaybackQueue(ids, 104);
    expect(result?.history).toHaveLength(100);
    expect(result?.history.slice(0, 2)).toEqual([5, 6]);
    expect(result?.history[99]).toBe(104);
    expect(result?.currentTrackId).toBe(105);
    expect(result?.upNext).toEqual([106]);
    expect(splitDesktopPlaybackQueue(ids, -1)).toBeNull();
    expect(splitDesktopPlaybackQueue(ids, 106)).toBeNull();
  });

  it("replaces history and clears future and stale Previous targeting", () => {
    playHistory.value = [7, 8];
    expect(stepBackPlayHistory(9, () => true)).toBe(8);
    expect(playFuture.value).toEqual([9]);

    replacePlayHistory(Array.from({ length: 105 }, (_, index) => index + 1));
    expect(playHistory.value).toHaveLength(100);
    expect(playHistory.value[0]).toBe(6);
    expect(playFuture.value).toEqual([]);

    // The old pending target 8 must not swallow this ordinary forward record.
    playHistory.value = [1, 2];
    replacePlayHistory([1, 2]);
    // Re-create a pending target, then replace again before recording.
    playHistory.value = [8];
    stepBackPlayHistory(9, () => true);
    replacePlayHistory([1, 2]);
    recordPlayHistory(2, 8);
    expect(playHistory.value).toEqual([1, 2, 2]);
  });
});
