/**
 * Local event log + combined Wrapped (2027+).
 *
 * Every play and rating is appended to a localStorage log with a
 * client-generated `eventId` before (or instead of) going to the server.
 * When a server is reachable, pending events sync through the regular
 * endpoints carrying `client_event_id`, which the server dedups — so
 * retries are safe and nothing double-counts. On a device that never
 * connects (e.g. Android in local-only mode) the log alone feeds the
 * Wrapped: `fetchCombinedWrapped` falls back to a local-only report.
 *
 * The combined view merges the device's not-yet-synced events into the
 * server report, so the Wrapped always reflects what this device played.
 */

import { api, isConnected } from "../api/client";
import type { WrappedReport } from "@shared/api";

const LOG_KEY = "muorg-wrapped-log";
const LOG_LIMIT = 500;

export interface LocalEvent {
  eventId: string;
  type: "play" | "rating";
  trackId: number;
  /** Unix seconds when the event happened on this device. */
  ts: number;
  durationSecs?: number;
  deviceName?: string;
  profileId?: number;
  rating?: number | null;
}

export interface CombinedWrapped {
  report: WrappedReport;
  /** "server" = server report (plus local merge), "local" = local log only. */
  source: "server" | "local";
  /** Unsynced local events merged into this report. */
  pendingCount: number;
}

function readLog(): LocalEvent[] {
  try {
    const raw = localStorage.getItem(LOG_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as LocalEvent[];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeLog(events: LocalEvent[]): void {
  try {
    localStorage.setItem(LOG_KEY, JSON.stringify(events.slice(-LOG_LIMIT)));
  } catch {
    /* storage full or unavailable — the log is best-effort */
  }
}

function newEventId(): string {
  return crypto.randomUUID();
}

/** Append a play to the local log. Returns the event id (used as client_event_id on sync). */
export function logPlay(
  trackId: number,
  opts: { durationSecs?: number; deviceName?: string; profileId?: number } = {},
): string {
  const eventId = newEventId();
  const events = readLog();
  events.push({
    eventId,
    type: "play",
    trackId,
    ts: Math.floor(Date.now() / 1000),
    durationSecs: opts.durationSecs,
    deviceName: opts.deviceName,
    profileId: opts.profileId,
  });
  writeLog(events);
  return eventId;
}

/** Append a rating change to the local log. Returns the event id. */
export function logRating(trackId: number, rating: number | null): string {
  const eventId = newEventId();
  const events = readLog();
  events.push({ eventId, type: "rating", trackId, ts: Math.floor(Date.now() / 1000), rating });
  writeLog(events);
  return eventId;
}

/** Events not yet known to be on the server. */
export function pendingEvents(): LocalEvent[] {
  return readLog();
}

let syncing = false;

/**
 * Push every logged event to the server, oldest first, tagging each with its
 * `client_event_id` so the server dedups replays. Successfully synced events
 * are dropped from the log (the server now owns them). Fire-and-forget:
 * failures leave the events in the log for the next attempt.
 */
export async function syncPendingEvents(): Promise<void> {
  if (syncing || !isConnected()) return;
  syncing = true;
  try {
    const events = readLog();
    const remaining: LocalEvent[] = [];
    for (const ev of events) {
      try {
        if (ev.type === "play") {
          await api.recordPlay(ev.trackId, ev.deviceName, ev.durationSecs, ev.profileId, ev.eventId);
        } else {
          await api.setRating(ev.trackId, ev.rating ?? null, ev.eventId);
        }
      } catch {
        remaining.push(ev);
      }
    }
    writeLog(remaining);
  } finally {
    syncing = false;
  }
}

/** One initial sync plus a re-sync whenever the browser comes back online. */
export function initWrappedSync(): void {
  void syncPendingEvents();
  window.addEventListener("online", () => void syncPendingEvents());
}

const DAY = 86_400;
const WEEK = 7 * DAY;

function bumpBucket<T extends { plays: number; listening_secs: number }>(
  rows: T[],
  match: (row: T) => boolean,
  secs: number,
  make: () => T,
): void {
  const row = rows.find(match);
  if (row) {
    row.plays += 1;
    row.listening_secs += secs;
  } else {
    rows.push(make());
  }
}

/** Add one local play event to the report's time-based sections. */
function mergePlayIntoReport(report: WrappedReport, ev: LocalEvent): void {
  const secs = ev.durationSecs ?? 0;
  report.totals.plays += 1;
  report.totals.listening_secs += secs;
  const day = Math.floor(ev.ts / DAY) * DAY;
  const week = day - (day % WEEK);
  bumpBucket(report.daily, (r) => r.day_unix === day, secs, () => ({ day_unix: day, plays: 1, listening_secs: secs }));
  bumpBucket(report.weekly, (r) => r.week_unix === week, secs, () => ({ week_unix: week, plays: 1, listening_secs: secs }));
  const d = new Date(ev.ts * 1000);
  const hour = d.getHours();
  const weekday = d.getDay();
  bumpBucket(report.hours, (r) => r.hour === hour, secs, () => ({ hour, plays: 1, listening_secs: secs }));
  bumpBucket(report.weekdays, (r) => r.weekday === weekday, secs, () => ({ weekday, plays: 1, listening_secs: secs }));
  const cell = report.heatmap.find((c) => c.weekday === weekday && c.hour === hour);
  if (cell) cell.listening_secs += secs;
  else report.heatmap.push({ weekday, hour, listening_secs: secs });
}

/**
 * The Wrapped for `year`, combined to the best of this device's ability:
 * the server report with this device's unsynced local events merged in, or —
 * when no server is reachable — a report built from the local log alone.
 */
export async function fetchCombinedWrapped(year: number, profiles?: number[]): Promise<CombinedWrapped> {
  const local = readLog();
  const localInYear = local.filter((e) => Math.floor(e.ts / DAY) * DAY >= yearStart(year) && e.ts < yearStart(year + 1));

  let report: WrappedReport | null = null;
  if (isConnected()) {
    try {
      report = await api.getWrapped(year, profiles);
      void syncPendingEvents();
    } catch {
      report = null;
    }
  }

  if (!report) {
    return { report: emptyReport(year), source: "local", pendingCount: localInYear.length };
  }

  // Merge this device's unsynced events into the time-based sections. Top
  // lists and discoveries stay server-side: merging them needs catalog
  // metadata the report does not carry.
  for (const ev of localInYear) {
    if (ev.type === "play") {
      mergePlayIntoReport(report, ev);
    } else if (ev.rating != null) {
      report.ratings.events += 1;
      if (ev.rating === 5) report.ratings.five_stars += 1;
    }
  }
  report.daily.sort((a, b) => a.day_unix - b.day_unix);
  report.weekly.sort((a, b) => a.week_unix - b.week_unix);
  report.hours.sort((a, b) => a.hour - b.hour);
  report.weekdays.sort((a, b) => a.weekday - b.weekday);
  return { report, source: "server", pendingCount: localInYear.length };
}

function yearStart(year: number): number {
  return Math.floor(Date.UTC(year, 0, 1) / 1000 / DAY) * DAY;
}

function emptyReport(year: number): WrappedReport {
  const report: WrappedReport = {
    year,
    totals: { plays: 0, listening_secs: 0, distinct_tracks: 0, distinct_artists: 0, distinct_albums: 0 },
    top_tracks: [],
    top_artists: [],
    top_albums: [],
    top_genres: [],
    top_years: [],
    devices: [],
    discoveries: { artists: [], albums: [], genres: [], track_count: 0 },
    streak: { longest_run_days: 0, best_day_unix: null, best_day_secs: 0 },
    daily: [],
    weekly: [],
    hours: [],
    weekdays: [],
    heatmap: [],
    ratings: { events: 0, average_rating: null, five_stars: 0 },
    playlists_created: 0,
    songs_added_to_playlists: 0,
    tracks_added_to_library: 0,
  };
  // Local-only mode: fill the time-based sections from the log so the reel
  // still has a shape.
  const local = readLog().filter((e) => e.ts >= yearStart(year) && e.ts < yearStart(year + 1));
  for (const ev of local) {
    if (ev.type === "play") mergePlayIntoReport(report, ev);
  }
  report.totals.distinct_tracks = new Set(local.filter((e) => e.type === "play").map((e) => e.trackId)).size;
  report.daily.sort((a, b) => a.day_unix - b.day_unix);
  report.weekly.sort((a, b) => a.week_unix - b.week_unix);
  return report;
}
