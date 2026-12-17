import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const recordPlay = vi.fn(async (..._a: unknown[]) => ({}));
const setRating = vi.fn(async (..._a: unknown[]) => ({}));
const getWrapped = vi.fn(async (..._a: unknown[]) => ({}));

vi.mock("../api/client", () => ({
  api: {
    recordPlay: (...a: unknown[]) => recordPlay(...a),
    setRating: (...a: unknown[]) => setRating(...a),
    getWrapped: (...a: unknown[]) => getWrapped(...a),
  },
  isConnected: () => true,
}));

import { fetchCombinedWrapped, logPlay, logRating, pendingEvents, syncPendingEvents } from "./wrappedLog";

const YEAR = new Date().getFullYear();
const inYear = (daysAgo: number, hour: number): number => {
  const d = new Date();
  d.setDate(d.getDate() - daysAgo);
  d.setHours(hour, 0, 0, 0);
  if (d.getFullYear() !== YEAR) d.setFullYear(YEAR);
  return Math.floor(d.getTime() / 1000);
};

function emptyReport() {
  return {
    year: YEAR,
    totals: { plays: 10, listening_secs: 1000, distinct_tracks: 2, distinct_artists: 2, distinct_albums: 1 },
    top_tracks: [], top_artists: [], top_albums: [], top_genres: [], top_years: [], devices: [],
    discoveries: { artists: [], albums: [], genres: [], track_count: 0 },
    streak: { longest_run_days: 0, best_day_unix: null, best_day_secs: 0 },
    daily: [{ day_unix: Math.floor(inYear(1, 12) / 86400) * 86400, plays: 10, listening_secs: 1000 }],
    weekly: [],
    hours: [{ hour: 12, plays: 10, listening_secs: 1000 }],
    weekdays: [],
    heatmap: [{ weekday: new Date(inYear(1, 12) * 1000).getDay(), hour: 12, listening_secs: 1000 }],
    ratings: { events: 1, average_rating: 4, five_stars: 0 },
    playlists_created: 0, songs_added_to_playlists: 0, tracks_added_to_library: 0,
  };
}

beforeEach(() => {
  localStorage.clear();
  recordPlay.mockClear();
  setRating.mockClear();
  getWrapped.mockReset();
});

afterEach(() => vi.unstubAllGlobals());

describe("wrappedLog", () => {
  it("logs plays and syncs them with their event id, then drops them", async () => {
    const id = logPlay(7, { deviceName: "dev", durationSecs: 42 });
    expect(pendingEvents()).toHaveLength(1);
    await syncPendingEvents();
    expect(recordPlay).toHaveBeenCalledWith(7, "dev", 42, undefined, id);
    expect(pendingEvents()).toHaveLength(0);
  });

  it("logs ratings and syncs them with their event id", async () => {
    const id = logRating(3, 5);
    await syncPendingEvents();
    expect(setRating).toHaveBeenCalledWith(3, 5, id);
  });

  it("keeps events in the log when the sync fails", async () => {
    recordPlay.mockRejectedValueOnce(new Error("offline"));
    logPlay(7);
    await syncPendingEvents();
    expect(pendingEvents()).toHaveLength(1);
  });

  it("merges unsynced local plays into the server report", async () => {
    getWrapped.mockResolvedValue(emptyReport());
    const ts = inYear(1, 12);
    const ev = { eventId: "x", type: "play" as const, trackId: 9, ts, durationSecs: 60 };
    localStorage.setItem("muorg-wrapped-log", JSON.stringify([ev]));
    const { report, source, pendingCount } = await fetchCombinedWrapped(YEAR);
    expect(source).toBe("server");
    expect(pendingCount).toBe(1);
    expect(report.totals.plays).toBe(11);
    expect(report.totals.listening_secs).toBe(1060);
    const day = Math.floor(ts / 86400) * 86400;
    expect(report.daily.find((d) => d.day_unix === day)?.listening_secs).toBe(1060);
    expect(report.hours.find((h) => h.hour === 12)?.plays).toBe(11);
  });

  it("falls back to a local-only report when the server is unreachable", async () => {
    getWrapped.mockRejectedValue(new Error("offline"));
    const ts = inYear(2, 9);
    localStorage.setItem(
      "muorg-wrapped-log",
      JSON.stringify([{ eventId: "y", type: "play", trackId: 5, ts, durationSecs: 30 }]),
    );
    const { report, source, pendingCount } = await fetchCombinedWrapped(YEAR);
    expect(source).toBe("local");
    expect(pendingCount).toBe(1);
    expect(report.totals.plays).toBe(1);
    expect(report.totals.listening_secs).toBe(30);
    expect(report.totals.distinct_tracks).toBe(1);
    expect(report.hours.find((h) => h.hour === 9)?.listening_secs).toBe(30);
  });
});
