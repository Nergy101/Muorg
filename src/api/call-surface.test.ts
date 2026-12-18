import { afterEach, describe, expect, it, vi } from "vitest";
import { createApi, type MuorgApi } from "./endpoints";
import { createTransport } from "./transport";

/**
 * Every wrapper in `endpoints.ts`, checked against the method and URL it is
 * supposed to produce.
 *
 * TypeScript already guarantees the path literal exists in the spec — that is
 * what `openapi-fetch` typed on `paths` buys. What it cannot catch is a wrapper
 * wired to the *wrong* real path: `deletePlaylist` calling `DELETE
 * /api/playlists/{id}/tracks` type-checks perfectly and destroys the wrong
 * thing. This table is the check for that.
 */

interface Seen {
  method: string;
  url: string;
  body?: string;
}

function record(): Seen[] {
  const seen: Seen[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: Request | string, init?: RequestInit) => {
      const req = typeof input === "string" ? null : input;
      seen.push({
        method: req?.method ?? init?.method ?? "GET",
        url: typeof input === "string" ? input : input.url,
        body: req ? await req.clone().text() : undefined,
      });
      // A shape permissive enough for every wrapper that reshapes its response.
      return new Response(
        JSON.stringify({
          ok: true,
          token: "t",
          path: "/p",
          tracks_added: 0,
          candidates: [],
          collisions: [],
          items: [],
          count: 0,
          updated: 0,
        }),
        { status: 200, headers: { "Content-Type": "application/json" } },
      );
    }),
  );
  return seen;
}

const api = (): MuorgApi =>
  createApi(createTransport({ baseUrl: () => "http://s.test", apiKey: () => "k" }));

afterEach(() => vi.unstubAllGlobals());

/** [description, call, expected method, expected path, expected body?] */
const CALLS: [string, (a: MuorgApi) => Promise<unknown>, string, string, unknown?][] = [
  // Catalog
  ["getRoots", (a) => a.getRoots(), "GET", "/api/roots"],
  ["getStats", (a) => a.getStats(), "GET", "/api/stats"],
  ["searchTracks", (a) => a.searchTracks("a b"), "GET", "/api/search?q=a%20b"],
  ["getRecentlyAdded", (a) => a.getRecentlyAdded(7), "GET", "/api/tracks/recently-added?limit=7"],
  ["getRecentlyPlayed", (a) => a.getRecentlyPlayed(7), "GET", "/api/play-history/recent?limit=7"],
  ["getMostPlayed", (a) => a.getMostPlayed(7, 14), "GET", "/api/play-history/top?limit=7&days=14"],

  // Listening statistics (NER-325)
  ["getListeningSummary", (a) => a.getListeningSummary(7), "GET", "/api/stats/summary?days=7"],
  ["getTopTracksByTime", (a) => a.getTopTracksByTime(5, 7), "GET", "/api/stats/top/tracks?limit=5&days=7"],
  ["getTopArtistsByTime", (a) => a.getTopArtistsByTime(5, 7), "GET", "/api/stats/top/artists?limit=5&days=7"],
  ["getTopAlbumsByTime", (a) => a.getTopAlbumsByTime(5, 7), "GET", "/api/stats/top/albums?limit=5&days=7"],
  ["getListeningTime", (a) => a.getListeningTime(8), "GET", "/api/stats/listening-time?weeks=8"],
  ["getPlayClock", (a) => a.getPlayClock(7), "GET", "/api/stats/clock?days=7"],
  ["getPlayTimeline", (a) => a.getPlayTimeline(7), "GET", "/api/stats/timeline?days=7"],
  ["getWrapped", (a) => a.getWrapped(2027), "GET", "/api/stats/wrapped?year=2027"],
  [
    "getWrapped (profiles)",
    (a) => a.getWrapped(2027, [1, 2]),
    "GET",
    "/api/stats/wrapped?year=2027&profiles=1%2C2",
  ],

  // Tracks
  ["getMetadata", (a) => a.getMetadata(3), "GET", "/api/tracks/3/metadata"],
  ["getLyrics", (a) => a.getLyrics(3), "GET", "/api/tracks/3/lyrics"],
  ["getLatestBackup", (a) => a.getLatestBackup(3), "GET", "/api/tracks/3/backup"],
  ["getStreamToken", (a) => a.getStreamToken(3), "GET", "/api/tracks/3/stream-token"],
  ["getStreamTokenInfo", (a) => a.getStreamTokenInfo(3), "GET", "/api/tracks/3/stream-token"],
  ["recordPlay", (a) => a.recordPlay(3), "POST", "/api/tracks/3/play"],
  [
    "recordPlay (device name)",
    (a) => a.recordPlay(3, "Living room"),
    "POST",
    "/api/tracks/3/play",
    { device_name: "Living room" },
  ],
  [
    "recordPlay (device name + duration)",
    (a) => a.recordPlay(3, "Living room", 42),
    "POST",
    "/api/tracks/3/play",
    { device_name: "Living room", duration_secs: 42 },
  ],
  [
    "recordPlay (profile)",
    (a) => a.recordPlay(3, "Living room", 42, 7),
    "POST",
    "/api/tracks/3/play",
    { device_name: "Living room", duration_secs: 42, profile_id: 7 },
  ],
  [
    "recordPlay (client event id)",
    (a) => a.recordPlay(3, "Living room", 42, 7, "evt-1"),
    "POST",
    "/api/tracks/3/play",
    {
      device_name: "Living room",
      duration_secs: 42,
      profile_id: 7,
      client_event_id: "evt-1",
    },
  ],
  [
    "getListeningSummary (profiles)",
    (a) => a.getListeningSummary(7, [7]),
    "GET",
    "/api/stats/summary?days=7&profiles=7",
  ],
  ["restoreFromBackup", (a) => a.restoreFromBackup(3), "POST", "/api/tracks/3/restore"],
  [
    "setRating",
    (a) => a.setRating(3, 4),
    "POST",
    "/api/tracks/3/rating",
    { rating: 4 },
  ],
  [
    "setRating (clearing)",
    (a) => a.setRating(3, null),
    "POST",
    "/api/tracks/3/rating",
    { rating: null },
  ],
  [
    "setRating (client event id)",
    (a) => a.setRating(3, 5, "evt-9"),
    "POST",
    "/api/tracks/3/rating",
    { rating: 5, client_event_id: "evt-9" },
  ],
  [
    "resolveDuplicate",
    (a) => a.resolveDuplicate({
      keeperId: 1,
      duplicateId: 2,
      fieldChoices: { genre: "duplicate", title: "keeper" },
      ratingChoice: "duplicate",
      backupBeforeWrite: true,
    }),
    "POST",
    "/api/tracks/duplicates/resolve",
    {
      keeper_id: 1,
      duplicate_id: 2,
      field_choices: { genre: "duplicate", title: "keeper" },
      rating_choice: "duplicate",
      backup_before_write: true,
    },
  ],
  [
    "resolveDuplicate (defaults)",
    (a) => a.resolveDuplicate({ keeperId: 1, duplicateId: 2, fieldChoices: {} }),
    "POST",
    "/api/tracks/duplicates/resolve",
    {
      keeper_id: 1,
      duplicate_id: 2,
      field_choices: {},
      rating_choice: "max",
      backup_before_write: false,
    },
  ],
  ["unarchiveTrack", (a) => a.unarchiveTrack(2), "POST", "/api/tracks/2/unarchive"],
  ["deleteTrack", (a) => a.deleteTrack(3), "DELETE", "/api/tracks/3"],
  [
    "renameTrackFile",
    (a) => a.renameTrackFile(3, "/new.mp3"),
    "POST",
    "/api/tracks/3/rename",
    { new_path: "/new.mp3", overwrite: false },
  ],
  [
    "renameTrackFile (overwrite)",
    (a) => a.renameTrackFile(3, "/new.mp3", true),
    "POST",
    "/api/tracks/3/rename",
    { new_path: "/new.mp3", overwrite: true },
  ],
  [
    "checkRenameCollisions",
    (a) => a.checkRenameCollisions([{ id: 3, newPath: "/new.mp3" }]),
    "POST",
    "/api/tracks/rename/check",
    { items: [{ id: 3, new_path: "/new.mp3" }] },
  ],
  [
    "dryRunSmartTransform",
    (a) => a.dryRunSmartTransform([{ id: 3, newPath: "/new.mp3" }]),
    "POST",
    "/api/tracks/smart-transform/dry-run",
    { items: [{ track_id: 3, new_path: "/new.mp3" }] },
  ],
  [
    "applySmartTransform",
    (a) => a.applySmartTransform([{ id: 3, newPath: "/new.mp3" }]),
    "POST",
    "/api/tracks/smart-transform/apply",
    { items: [{ track_id: 3, new_path: "/new.mp3" }] },
  ],
  [
    "listSmartTransformManifests",
    (a) => a.listSmartTransformManifests(),
    "GET",
    "/api/tracks/smart-transform/manifests",
  ],
  [
    "getSmartTransformManifest",
    (a) => a.getSmartTransformManifest(8),
    "GET",
    "/api/tracks/smart-transform/manifests/8",
  ],
  [
    "rollbackSmartTransform",
    (a) => a.rollbackSmartTransform(8),
    "POST",
    "/api/tracks/smart-transform/manifests/8/rollback",
  ],
  [
    "patchMetadata",
    (a) => a.patchMetadata(3, { title: "T" }, true),
    "PATCH",
    "/api/tracks/3/metadata",
    { title: "T", backup_before_write: true },
  ],
  [
    "patchMetadataBatch",
    (a) => a.patchMetadataBatch([{ id: 1, title: "X" }]),
    "POST",
    "/api/tracks/metadata/batch",
    [{ id: 1, title: "X" }],
  ],
  [
    "autoTagSuggestions",
    (a) => a.autoTagSuggestions(3, { artist: "A" }),
    "POST",
    "/api/tracks/3/auto-tag-suggestions",
    { artist: "A" },
  ],

  // Profiles (NER-326)
  ["listProfiles", (a) => a.listProfiles(), "GET", "/api/profiles"],
  ["createProfile", (a) => a.createProfile("Sam"), "POST", "/api/profiles", { name: "Sam" }],
  ["renameProfile", (a) => a.renameProfile(7, "Sam"), "PATCH", "/api/profiles/7", { name: "Sam" }],
  ["deleteProfile", (a) => a.deleteProfile(7), "DELETE", "/api/profiles/7"],

  // Playback (opt-in Continue Listening)
  [
    "putPlaybackState",
    (a) => a.putPlaybackState({
      profile_id: 7,
      device_id: "device-a",
      device_name: "Living room",
      track_id: 3,
      position_secs: 42.5,
      queue_ids: [3, 4],
      queue_index: 0,
    }),
    "PUT",
    "/api/playback/state",
    {
      profile_id: 7,
      device_id: "device-a",
      device_name: "Living room",
      track_id: 3,
      position_secs: 42.5,
      queue_ids: [3, 4],
      queue_index: 0,
    },
  ],
  ["getPlaybackState", (a) => a.getPlaybackState(7), "GET", "/api/playback/state?profile_id=7"],
  [
    "deletePlaybackState",
    (a) => a.deletePlaybackState(7, "device-a"),
    "DELETE",
    "/api/playback/state",
    { profile_id: 7, device_id: "device-a" },
  ],

  // Playlists
  ["getPlaylists", (a) => a.getPlaylists(), "GET", "/api/playlists"],
  ["getPlaylistTracks", (a) => a.getPlaylistTracks(5), "GET", "/api/playlists/5/tracks"],
  ["getPlaylistEntries", (a) => a.getPlaylistEntries(5), "GET", "/api/playlists/5/entries"],
  ["getSmartPlaylistTracks", (a) => a.getSmartPlaylistTracks(5), "GET", "/api/playlists/smart/5/tracks"],
  ["deletePlaylist", (a) => a.deletePlaylist(5), "DELETE", "/api/playlists/5"],
  [
    "createPlaylist",
    (a) => a.createPlaylist("Mine"),
    "POST",
    "/api/playlists",
    { name: "Mine" },
  ],
  [
    "updatePlaylist",
    (a) => a.updatePlaylist(5, { name: "New", icon: null }),
    "PATCH",
    "/api/playlists/5",
    { name: "New", icon: null },
  ],
  [
    "addTracksToPlaylist",
    (a) => a.addTracksToPlaylist(5, [1, 2]),
    "POST",
    "/api/playlists/5/tracks",
    { track_ids: [1, 2] },
  ],
  [
    "removeTracksFromPlaylist",
    (a) => a.removeTracksFromPlaylist(5, [1]),
    "DELETE",
    "/api/playlists/5/tracks",
    { track_ids: [1] },
  ],
  [
    "removePlaylistEntry",
    (a) => a.removePlaylistEntry(5, 9),
    "DELETE",
    "/api/playlists/5/entries/9",
  ],
  [
    "reorderPlaylists",
    (a) => a.reorderPlaylists([3, 1]),
    "PUT",
    "/api/playlists/order",
    { ids: [3, 1] },
  ],
  ["getPlaylistPins", (a) => a.getPlaylistPins(), "GET", "/api/playlists/pins"],
  [
    "setPlaylistPins",
    (a) => a.setPlaylistPins([3, 1]),
    "PUT",
    "/api/playlists/pins",
    { ids: [3, 1] },
  ],
  [
    "reorderPlaylistTracks",
    (a) => a.reorderPlaylistTracks(5, [2, 1]),
    "PUT",
    "/api/playlists/5/tracks/order",
    { ids: [2, 1] },
  ],
  [
    "createSmartPlaylist",
    (a) => a.createSmartPlaylist("S", "[]"),
    "POST",
    "/api/playlists/smart",
    { name: "S", rules_json: "[]" },
  ],
  [
    "updateSmartPlaylistRules",
    (a) => a.updateSmartPlaylistRules(5, "[]"),
    "PATCH",
    "/api/playlists/smart/5/rules",
    { rules_json: "[]" },
  ],

  // Cast
  ["castDevices", (a) => a.castDevices(), "GET", "/api/cast/devices"],
  ["castStatus", (a) => a.castStatus(), "GET", "/api/cast/status"],
  ["castStartDiscovery", (a) => a.castStartDiscovery(), "POST", "/api/cast/discovery/start"],
  ["castStopDiscovery", (a) => a.castStopDiscovery(), "POST", "/api/cast/discovery/stop"],
  ["castPause", (a) => a.castPause(), "POST", "/api/cast/pause"],
  ["castResume", (a) => a.castResume(), "POST", "/api/cast/resume"],
  ["castStop", (a) => a.castStop(), "POST", "/api/cast/stop"],
  [
    "castPlay",
    (a) => a.castPlay("10.0.0.5", 8009, 3),
    "POST",
    "/api/cast/play",
    { device_address: "10.0.0.5", device_port: 8009, track_id: 3 },
  ],
  [
    "castSeek",
    (a) => a.castSeek(30.5, true),
    "POST",
    "/api/cast/seek",
    { position_secs: 30.5, was_playing: true },
  ],
  [
    "castSetVolume",
    (a) => a.castSetVolume(0.4),
    "POST",
    "/api/cast/volume",
    { level: 0.4 },
  ],

  // Admin and system
  ["health", (a) => a.health(), "GET", "/api/health"],
  ["purgeDeleted", (a) => a.purgeDeleted(), "POST", "/api/admin/purge-deleted"],
  ["browse (roots)", (a) => a.browse(), "GET", "/api/admin/browse"],
  ["browse (path)", (a) => a.browse("/music/rock"), "GET", "/api/admin/browse?path=%2Fmusic%2Frock"],
  ["getBackupDirectory", (a) => a.getBackupDirectory(), "GET", "/api/admin/backup-directory"],
  ["getServerConfig", (a) => a.getServerConfig(), "GET", "/api/admin/config"],
  ["getAdminHealth", (a) => a.getAdminHealth(), "GET", "/api/admin/health"],
  [
    "rescan (one root)",
    (a) => a.rescan("/music"),
    "POST",
    "/api/admin/rescan",
    { root_path: "/music" },
  ],
  ["rescan (all roots)", (a) => a.rescan(), "POST", "/api/admin/rescan", {}],
  [
    "rescanDetailed",
    (a) => a.rescanDetailed("/music"),
    "POST",
    "/api/admin/rescan",
    { root_path: "/music" },
  ],
  [
    "rescanDetailed (existing root)",
    (a) => a.rescanDetailed("/music", false),
    "POST",
    "/api/admin/rescan",
    { root_path: "/music", save_root: false },
  ],
  ["getScans", (a) => a.getScans(), "GET", "/api/admin/scans"],
  [
    "retryScan",
    (a) => a.retryScan(42),
    "POST",
    "/api/admin/scans/42/retry",
  ],
  [
    "setScanPrefs",
    (a) => a.setScanPrefs("/music", 3600),
    "PUT",
    "/api/admin/scan-prefs",
    { root_path: "/music", interval_secs: 3600 },
  ],
  [
    "clearScanPrefs",
    (a) => a.clearScanPrefs("/music"),
    "DELETE",
    "/api/admin/scan-prefs",
    { root_path: "/music" },
  ],
  [
    "removeFolder",
    (a) => a.removeFolder("/music"),
    "POST",
    "/api/admin/remove-folder",
    { root_path: "/music" },
  ],
  [
    "fetchImage",
    (a) => a.fetchImage("http://img.test/a.jpg"),
    "POST",
    "/api/fetch-image",
    { url: "http://img.test/a.jpg" },
  ],
];

describe("call surface", () => {
  it.each(CALLS)("%s", async (_name, call, method, path, body) => {
    const seen = record();
    await call(api());

    expect(seen).toHaveLength(1);
    expect(seen[0].method).toBe(method);
    expect(seen[0].url).toBe(`http://s.test${path}`);
    if (body !== undefined) {
      expect(JSON.parse(seen[0].body ?? "null")).toEqual(body);
    }
  });

  it("covers every wrapper that talks to the server", () => {
    // Guards against a new endpoint being added without a row above.
    const exercised = new Set(
      CALLS.map(([name]) => name.replace(/ \(.*\)$/, "")),
    );
    const notHttp = new Set(["streamTracks", "fetchAllTracks", "getTracksPage", "getCoverBlob", "streamUrl", "flacStreamUrl", "wavStreamUrl", "streamUrlForTrack"]);
    const missing = Object.keys(api()).filter(
      (k) => !exercised.has(k) && !notHttp.has(k),
    );
    expect(missing, `untested endpoints: ${missing.join(", ")}`).toEqual([]);
  });
});

describe("cover art", () => {
  it("requests a downscaled cover only when a size is given", async () => {
    const seen = record();
    await api().getCoverBlob(3);
    await api().getCoverBlob(3, 256);

    expect(seen[0].url).toBe("http://s.test/api/tracks/3/cover");
    expect(seen[1].url).toBe("http://s.test/api/tracks/3/cover?size=256");
  });
});
