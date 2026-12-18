/**
 * Named calls against the Muorg server API.
 *
 * Every one of these is a one-liner over the spec-typed `openapi-fetch` client
 * in `transport.ts`. The URL literal must be a real path in `server/openapi.json`,
 * the method must be one that path serves, and the body and response types come
 * from the operation — all three are compile errors otherwise, so this file
 * cannot describe an endpoint the server does not have.
 *
 * The wrappers exist so the ~40 call sites across the two apps keep their
 * current shape (`api.getStats()` rather than an inline
 * `client.GET("/api/stats")`); they add names, not behaviour. The one place
 * with real logic is pagination — see {@link streamTracks}.
 */

import type { Transport } from "./transport";
import type {
  BatchMetadataItem,
  CatalogTrack,
  DuplicateResolveRequest,
  DuplicateResolveResponse,
  MatchCandidate,
  MetadataUpdate,
  PlaybackState,
  PlaybackStateInput,
  RecordPlayBody,
  RenameCollision,
  RescanResult,
  RootScanPref,
  ScanHistoryResponse,
  SmartTransformDiffItem,
  SmartTransformManifestDetail,
  SmartTransformManifestSummary,
  SmartTransformPlanItem,
  TracksPage,
} from "./types";
import { TRACKS_PAGE_SIZE } from "./types";

/** Response of `GET /api/tracks/{id}/stream-token`. */
export interface StreamTokenInfo {
  token: string;
  /** Server serves original FLAC from `/stream/flac/{token}/{id}`. */
  flac: boolean;
  /** Server serves original WAV from `/stream/wav/{token}/{id}`. */
  wav: boolean;
}

/**
 * NER-326: profile ids to scope stats/history queries to, as the comma-joined
 * query parameter the server expects. `undefined` (or an empty array) means
 * "no filter", which for per-profile endpoints is the default profile's own
 * rollup — the same numbers a single-profile server has always shown.
 */
function profilesParam(profiles?: number[]): string | undefined {
  return profiles && profiles.length > 0 ? profiles.join(",") : undefined;
}

export function createApi(t: Transport) {
  const { client, unwrap } = t;

  const api = {
    // ------------------------------------------------------------ catalog ---

    async getRoots() {
      return unwrap(await client.GET("/api/roots"), "/api/roots");
    },

    /**
     * One page of the catalog. `total` comes from `X-Total-Count`, so the caller
     * knows how much is left without a second request.
     */
    async getTracksPage(
      offset = 0,
      limit = TRACKS_PAGE_SIZE,
    ): Promise<TracksPage> {
      const result = await client.GET("/api/tracks", {
        params: { query: { offset, limit } },
      });
      const tracks = unwrap(result, "/api/tracks") ?? [];
      const header = result.response.headers.get("X-Total-Count");
      const total = header != null ? Number(header) : tracks.length;
      return {
        tracks: tracks as CatalogTrack[],
        total: Number.isFinite(total) ? total : tracks.length,
      };
    },

    /**
     * The whole catalog, page by page, yielded as each page lands.
     *
     * This is the one place pagination is implemented. Every client previously
     * rolled its own loop and every client got it wrong at least once — the
     * desktop app, the web app and Android each shipped a release that showed
     * only the first 500 tracks.
     *
     * Consume it with `for await`, and render what you have as you go rather
     * than waiting for the last page:
     *
     * ```ts
     * for await (const page of api.streamTracks()) {
     *   tracks.push(...page.tracks);
     * }
     * ```
     */
    async *streamTracks(
      pageSize = TRACKS_PAGE_SIZE,
    ): AsyncGenerator<TracksPage, void, void> {
      const first = await api.getTracksPage(0, pageSize);
      yield first;

      let loaded = first.tracks.length;
      // `total` can move under us if a scan finishes mid-load; re-read it from
      // each page rather than trusting the first one.
      let total = first.total;
      while (loaded < total && first.tracks.length > 0) {
        const page = await api.getTracksPage(loaded, pageSize);
        if (page.tracks.length === 0) break;
        total = page.total;
        loaded += page.tracks.length;
        yield page;
      }
    },

    /** The whole catalog in one array. Prefer {@link streamTracks} for UI. */
    async fetchAllTracks(pageSize = TRACKS_PAGE_SIZE): Promise<CatalogTrack[]> {
      const out: CatalogTrack[] = [];
      for await (const page of api.streamTracks(pageSize)) out.push(...page.tracks);
      return out;
    },

    async searchTracks(query: string) {
      return unwrap(
        await client.GET("/api/search", { params: { query: { q: query } } }),
        "/api/search",
      );
    },

    async getStats() {
      return unwrap(await client.GET("/api/stats"), "/api/stats");
    },

    async getRecentlyAdded(limit = 50) {
      return unwrap(
        await client.GET("/api/tracks/recently-added", {
          params: { query: { limit } },
        }),
        "/api/tracks/recently-added",
      );
    },

    async getRecentlyPlayed(limit = 50, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/play-history/recent", {
          params: { query: { limit, profiles: profilesParam(profiles) } },
        }),
        "/api/play-history/recent",
      );
    },

    async getMostPlayed(limit = 50, days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/play-history/top", {
          params: { query: { limit, days, profiles: profilesParam(profiles) } },
        }),
        "/api/play-history/top",
      );
    },

    // ----------------------------------------------- listening statistics ---

    /**
     * Listening totals over the window: plays, seconds listened, and how many
     * distinct tracks, artists and albums that covered (NER-325).
     */
    async getListeningSummary(days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/summary", {
          params: { query: { days, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/summary",
      );
    },

    /** Top tracks inside the window, ranked by seconds listened. */
    async getTopTracksByTime(limit = 10, days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/top/tracks", {
          params: { query: { limit, days, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/top/tracks",
      );
    },

    /** Top artists inside the window, ranked by seconds listened. */
    async getTopArtistsByTime(limit = 10, days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/top/artists", {
          params: { query: { limit, days, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/top/artists",
      );
    },

    /** Top albums inside the window, ranked by seconds listened. */
    async getTopAlbumsByTime(limit = 10, days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/top/albums", {
          params: { query: { limit, days, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/top/albums",
      );
    },

    /**
     * Listening time per week, read from the rollup so pruning play history
     * never eats the graph. Empty weeks included, oldest first.
     */
    async getListeningTime(weeks = 12, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/listening-time", {
          params: { query: { weeks, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/listening-time",
      );
    },

    /**
     * Plays and listening time per hour of the day, in the server's local
     * timezone. Only hours with plays are returned.
     */
    async getPlayClock(days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/clock", {
          params: { query: { days, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/clock",
      );
    },

    /**
     * Raw play events (played_at + listening_secs) inside the window, oldest
     * first. Powers streaks, session stats and weekday×hour heatmaps.
     */
    async getPlayTimeline(days = 30, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/timeline", {
          params: { query: { days, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/timeline",
      );
    },

    /**
     * Year-end "Wrapped" report for one year, computed from the durable
     * rollups so it keeps answering after raw play history is pruned.
     */
    async getWrapped(year: number, profiles?: number[]) {
      return unwrap(
        await client.GET("/api/stats/wrapped", {
          params: { query: { year, profiles: profilesParam(profiles) } },
        }),
        "/api/stats/wrapped",
      );
    },

    // ------------------------------------------------------------- tracks ---

    /** Bytes, not JSON — goes straight through the transport. */
    getCoverBlob(trackId: number, size?: number) {
      return t.fetchBlob(
        `/api/tracks/${trackId}/cover${size != null ? `?size=${size}` : ""}`,
      );
    },

    async getMetadata(trackId: number) {
      return unwrap(
        await client.GET("/api/tracks/{id}/metadata", {
          params: { path: { id: trackId } },
        }),
        "/api/tracks/{id}/metadata",
      );
    },

    /** Resolves to `null` when the track has no embedded lyrics (404). */
    async getLyrics(trackId: number) {
      const result = await client.GET("/api/tracks/{id}/lyrics", {
        params: { path: { id: trackId } },
      });
      return result.error !== undefined ? null : (result.data ?? null);
    },

    async patchMetadata(
      trackId: number,
      update: MetadataUpdate,
      backupBeforeWrite = false,
    ) {
      return unwrap(
        await client.PATCH("/api/tracks/{id}/metadata", {
          params: { path: { id: trackId } },
          body: { ...update, backup_before_write: backupBeforeWrite },
        }),
        "/api/tracks/{id}/metadata",
      );
    },

    async patchMetadataBatch(items: BatchMetadataItem[]) {
      return unwrap(
        await client.POST("/api/tracks/metadata/batch", { body: items }),
        "/api/tracks/metadata/batch",
      );
    },

    async setRating(trackId: number, rating: number | null, clientEventId?: string) {
      const body: { rating: number | null; client_event_id?: string } = { rating };
      if (clientEventId != null) body.client_event_id = clientEventId;
      return unwrap(
        await client.POST("/api/tracks/{id}/rating", {
          params: { path: { id: trackId } },
          body,
        }),
        "/api/tracks/{id}/rating",
      );
    },

    /**
     * Record a play. `deviceName` is the optional per-device name the play is
     * attributed to in play history; `durationSecs` is the optional seconds
     * actually listened (NER-325). Omit either to leave it unset — the stats
     * endpoints then estimate from the track's catalog duration.
     */
    async recordPlay(
      trackId: number,
      deviceName?: string,
      durationSecs?: number,
      profileId?: number,
      clientEventId?: string,
    ) {
      const body: RecordPlayBody = {};
      if (deviceName != null) body.device_name = deviceName;
      if (durationSecs != null) body.duration_secs = durationSecs;
      if (profileId != null) body.profile_id = profileId;
      if (clientEventId != null) body.client_event_id = clientEventId;
      return unwrap(
        await client.POST("/api/tracks/{id}/play", {
          params: { path: { id: trackId } },
          body,
        }),
        "/api/tracks/{id}/play",
      );
    },

    async getLatestBackup(trackId: number) {
      return unwrap(
        await client.GET("/api/tracks/{id}/backup", {
          params: { path: { id: trackId } },
        }),
        "/api/tracks/{id}/backup",
      );
    },

    async restoreFromBackup(trackId: number) {
      return unwrap(
        await client.POST("/api/tracks/{id}/restore", {
          params: { path: { id: trackId } },
        }),
        "/api/tracks/{id}/restore",
      );
    },

    /** Merge one duplicate pair and archive (never file-delete) the loser. */
    async resolveDuplicate(
      request: DuplicateResolveRequest,
    ): Promise<DuplicateResolveResponse> {
      const fieldChoices: Record<string, "keeper" | "duplicate"> = {};
      for (const [field, choice] of Object.entries(request.fieldChoices)) {
        if (choice != null) fieldChoices[field] = choice;
      }
      return unwrap(
        await client.POST("/api/tracks/duplicates/resolve", {
          body: {
            keeper_id: request.keeperId,
            duplicate_id: request.duplicateId,
            field_choices: fieldChoices,
            rating_choice: request.ratingChoice ?? "max",
            backup_before_write: request.backupBeforeWrite ?? false,
          },
        }),
        "/api/tracks/duplicates/resolve",
      ) as DuplicateResolveResponse;
    },

    /** Restore an archived row to the live catalog without moving its file. */
    async unarchiveTrack(trackId: number): Promise<CatalogTrack> {
      return unwrap(
        await client.POST("/api/tracks/{id}/unarchive", {
          params: { path: { id: trackId } },
        }),
        "/api/tracks/{id}/unarchive",
      ) as CatalogTrack;
    },

    /**
     * Delete a track's file from the server (local disk or remote bucket) and
     * remove its catalog row. Destructive — confirm with the user first.
     */
    async deleteTrack(trackId: number) {
      return unwrap(
        await client.DELETE("/api/tracks/{id}", { params: { path: { id: trackId } } }),
        "/api/tracks/{id}",
      );
    },

    /**
     * Move a track's file. Refused when the destination already exists unless
     * `overwrite` is set — check first with {@link checkRenameCollisions} so the
     * user can choose cancel/override instead of failing mid-batch.
     */
    async renameTrackFile(trackId: number, newPath: string, overwrite = false) {
      return unwrap(
        await client.POST("/api/tracks/{id}/rename", {
          params: { path: { id: trackId } },
          body: { new_path: newPath, overwrite },
        }),
        "/api/tracks/{id}/rename",
      );
    },

    /**
     * Pre-flight a batch rename: the destinations that already exist on disk,
     * or that more than one item targets. Empty when the batch is safe to run.
     */
    async checkRenameCollisions(
      items: { id: number; newPath: string }[],
    ): Promise<RenameCollision[]> {
      return unwrap(
        await client.POST("/api/tracks/rename/check", {
          body: { items: items.map((i) => ({ id: i.id, new_path: i.newPath })) },
        }),
        "/api/tracks/rename/check",
      ).collisions;
    },

    /** Read-only server diff for a reversible Smart Transform batch. */
    async dryRunSmartTransform(
      items: SmartTransformPlanItem[],
    ): Promise<SmartTransformDiffItem[]> {
      const response = unwrap(
        await client.POST("/api/tracks/smart-transform/dry-run", {
          body: {
            items: items.map((item) => ({
              track_id: item.id,
              new_path: item.newPath,
            })),
          },
        }),
        "/api/tracks/smart-transform/dry-run",
      );
      return response.items as SmartTransformDiffItem[];
    },

    /** Apply a ready batch once, persisting a manifest for later rollback. */
    async applySmartTransform(
      items: SmartTransformPlanItem[],
    ): Promise<SmartTransformManifestDetail> {
      return unwrap(
        await client.POST("/api/tracks/smart-transform/apply", {
          body: {
            items: items.map((item) => ({
              track_id: item.id,
              new_path: item.newPath,
            })),
          },
        }),
        "/api/tracks/smart-transform/apply",
      ) as SmartTransformManifestDetail;
    },

    async listSmartTransformManifests(): Promise<SmartTransformManifestSummary[]> {
      return unwrap(
        await client.GET("/api/tracks/smart-transform/manifests"),
        "/api/tracks/smart-transform/manifests",
      ) as SmartTransformManifestSummary[];
    },

    async getSmartTransformManifest(
      manifestId: number,
    ): Promise<SmartTransformManifestDetail> {
      return unwrap(
        await client.GET("/api/tracks/smart-transform/manifests/{id}", {
          params: { path: { id: manifestId } },
        }),
        "/api/tracks/smart-transform/manifests/{id}",
      ) as SmartTransformManifestDetail;
    },

    async rollbackSmartTransform(
      manifestId: number,
    ): Promise<SmartTransformManifestDetail> {
      return unwrap(
        await client.POST("/api/tracks/smart-transform/manifests/{id}/rollback", {
          params: { path: { id: manifestId } },
        }),
        "/api/tracks/smart-transform/manifests/{id}/rollback",
      ) as SmartTransformManifestDetail;
    },

    /**
     * MusicBrainz candidates. With no `query`, the server builds one from the
     * file's own tags.
     */
    async autoTagSuggestions(
      trackId: number,
      query?: {
        artist?: string | null;
        title?: string | null;
        album?: string | null;
        duration_secs?: number | null;
      },
    ): Promise<MatchCandidate[]> {
      const result = await client.POST("/api/tracks/{id}/auto-tag-suggestions", {
        params: { path: { id: trackId } },
        body: query ?? {},
      });
      // `unwrap`'s normalisation is shallow, so it reaches the response object
      // but not the candidates inside it. Same reasoning applies to them: serde
      // always emits the keys, `null` when empty.
      return unwrap(result, "/api/tracks/{id}/auto-tag-suggestions")
        .candidates as MatchCandidate[];
    },

    async getStreamToken(trackId: number) {
      const result = await client.GET("/api/tracks/{id}/stream-token", {
        params: { path: { id: trackId } },
      });
      return unwrap(result, "/api/tracks/{id}/stream-token").token;
    },

    /**
     * The stream token plus the server's `flac`/`wav` capability flags: when
     * set, the server serves original FLAC/WAV bytes from
     * `/stream/flac/{token}/{id}` / `/stream/wav/{token}/{id}` (see
     * {@link streamUrlForTrack}).
     */
    async getStreamTokenInfo(trackId: number): Promise<StreamTokenInfo> {
      const result = await client.GET("/api/tracks/{id}/stream-token", {
        params: { path: { id: trackId } },
      });
      return unwrap(result, "/api/tracks/{id}/stream-token");
    },

    streamUrl: t.streamUrl,
    flacStreamUrl: t.flacStreamUrl,
    wavStreamUrl: t.wavStreamUrl,

    /**
     * Picks the playback URL for a track: the original FLAC/WAV when the
     * server advertised the matching capability and the track has that
     * format, otherwise the (possibly transcoded) `/stream/{token}/{id}` URL.
     * `startSecs` only applies to the transcoded URL — FLAC/WAV seek natively
     * via byte ranges.
     */
    streamUrlForTrack(
      track: CatalogTrack,
      tokenInfo: StreamTokenInfo,
      startSecs?: number,
    ): string {
      const format = track.format.toLowerCase();
      if (tokenInfo.flac && format === "flac") {
        return t.flacStreamUrl(track.id, tokenInfo.token);
      }
      if (tokenInfo.wav && format === "wav") {
        return t.wavStreamUrl(track.id, tokenInfo.token);
      }
      return t.streamUrl(track.id, tokenInfo.token, startSecs);
    },

    // ------------------------------------------------------------- profiles ---

    /**
     * All listening profiles, default first. NER-326: with one profile the
     * feature is invisible; a second profile is what turns it on everywhere.
     */
    async listProfiles() {
      return unwrap(await client.GET("/api/profiles"), "/api/profiles");
    },

    /** Create a profile; the server trims and enforces 1..=64 characters. */
    async createProfile(name: string) {
      return unwrap(
        await client.POST("/api/profiles", { body: { name } }),
        "/api/profiles",
      );
    },

    /** Rename a profile. The default profile's id is fixed, its name is not. */
    async renameProfile(id: number, name: string) {
      return unwrap(
        await client.PATCH("/api/profiles/{id}", {
          params: { path: { id } },
          body: { name },
        }),
        "/api/profiles/{id}",
      );
    },

    /**
     * Delete a profile. The server refuses the default or last profile and
     * moves the profile's play history back to the default profile.
     */
    async deleteProfile(id: number) {
      return unwrap(
        await client.DELETE("/api/profiles/{id}", {
          params: { path: { id } },
        }),
        "/api/profiles/{id}",
      );
    },

    // ------------------------------------------------------------ playback ---

    /** Publish this device's latest opt-in Continue Listening state. */
    async putPlaybackState(input: PlaybackStateInput): Promise<PlaybackState> {
      return unwrap(
        await client.PUT("/api/playback/state", { body: input }),
        "/api/playback/state",
      ) as PlaybackState;
    },

    /** Latest state for a profile, or `null` when none is safe to resume. */
    async getPlaybackState(profileId = 1): Promise<PlaybackState | null> {
      return unwrap(
        await client.GET("/api/playback/state", {
          params: { query: { profile_id: profileId } },
        }),
        "/api/playback/state",
      ) as PlaybackState | null;
    },

    /** Clear only state currently owned by this device. */
    async deletePlaybackState(profileId: number, deviceId: string): Promise<void> {
      await unwrap(
        await client.DELETE("/api/playback/state", {
          body: { profile_id: profileId, device_id: deviceId },
        }),
        "/api/playback/state",
      );
    },

    // ---------------------------------------------------------- playlists ---

    async getPlaylists() {
      return unwrap(await client.GET("/api/playlists"), "/api/playlists");
    },

    async createPlaylist(name: string) {
      return unwrap(
        await client.POST("/api/playlists", { body: { name } }),
        "/api/playlists",
      );
    },

    async updatePlaylist(
      id: number,
      patch: { name?: string; icon?: string | null },
    ) {
      return unwrap(
        await client.PATCH("/api/playlists/{id}", {
          params: { path: { id } },
          body: patch,
        }),
        "/api/playlists/{id}",
      );
    },

    async deletePlaylist(id: number) {
      return unwrap(
        await client.DELETE("/api/playlists/{id}", { params: { path: { id } } }),
        "/api/playlists/{id}",
      );
    },

    async getPlaylistTracks(id: number) {
      return unwrap(
        await client.GET("/api/playlists/{id}/tracks", {
          params: { path: { id } },
        }),
        "/api/playlists/{id}/tracks",
      );
    },

    async getPlaylistEntries(id: number) {
      return unwrap(
        await client.GET("/api/playlists/{id}/entries", {
          params: { path: { id } },
        }),
        "/api/playlists/{id}/entries",
      );
    },

    async addTracksToPlaylist(id: number, trackIds: number[]) {
      return unwrap(
        await client.POST("/api/playlists/{id}/tracks", {
          params: { path: { id } },
          body: { track_ids: trackIds },
        }),
        "/api/playlists/{id}/tracks",
      );
    },

    async removeTracksFromPlaylist(id: number, trackIds: number[]) {
      return unwrap(
        await client.DELETE("/api/playlists/{id}/tracks", {
          params: { path: { id } },
          body: { track_ids: trackIds },
        }),
        "/api/playlists/{id}/tracks",
      );
    },

    async removePlaylistEntry(playlistId: number, entryId: number) {
      return unwrap(
        await client.DELETE("/api/playlists/{id}/entries/{entry_id}", {
          params: { path: { id: playlistId, entry_id: entryId } },
        }),
        "/api/playlists/{id}/entries/{entry_id}",
      );
    },

    async reorderPlaylists(ids: number[]) {
      return unwrap(
        await client.PUT("/api/playlists/order", { body: { ids } }),
        "/api/playlists/order",
      );
    },

    /** Pinned playlist ids, in pin order. */
    async getPlaylistPins() {
      return unwrap(await client.GET("/api/playlists/pins"), "/api/playlists/pins");
    },

    /** Replace the whole pin set, in the order given. */
    async setPlaylistPins(ids: number[]) {
      return unwrap(
        await client.PUT("/api/playlists/pins", { body: { ids } }),
        "/api/playlists/pins",
      );
    },

    async reorderPlaylistTracks(id: number, ids: number[]) {
      return unwrap(
        await client.PUT("/api/playlists/{id}/tracks/order", {
          params: { path: { id } },
          body: { ids },
        }),
        "/api/playlists/{id}/tracks/order",
      );
    },

    async createSmartPlaylist(name: string, rulesJson: string) {
      return unwrap(
        await client.POST("/api/playlists/smart", {
          body: { name, rules_json: rulesJson },
        }),
        "/api/playlists/smart",
      );
    },

    async updateSmartPlaylistRules(id: number, rulesJson: string) {
      return unwrap(
        await client.PATCH("/api/playlists/smart/{id}/rules", {
          params: { path: { id } },
          body: { rules_json: rulesJson },
        }),
        "/api/playlists/smart/{id}/rules",
      );
    },

    async getSmartPlaylistTracks(id: number) {
      return unwrap(
        await client.GET("/api/playlists/smart/{id}/tracks", {
          params: { path: { id } },
        }),
        "/api/playlists/smart/{id}/tracks",
      );
    },

    // --------------------------------------------------------------- cast ---

    async castDevices() {
      return unwrap(await client.GET("/api/cast/devices"), "/api/cast/devices");
    },

    async castStartDiscovery() {
      unwrap(
        await client.POST("/api/cast/discovery/start"),
        "/api/cast/discovery/start",
      );
    },

    async castStopDiscovery() {
      unwrap(
        await client.POST("/api/cast/discovery/stop"),
        "/api/cast/discovery/stop",
      );
    },

    async castStatus() {
      return unwrap(await client.GET("/api/cast/status"), "/api/cast/status");
    },

    /**
     * Start casting. Resolves to the session id the server stamped the session
     * with; while polling {@link castStatus}, an active session whose
     * `session_id` differs from this one means another device took over.
     */
    async castPlay(
      deviceAddress: string,
      devicePort: number,
      trackId: number,
      track?: Pick<CatalogTrack, "title" | "artist" | "album" | "duration_secs">,
      sourceUrl?: string,
    ): Promise<string> {
      return unwrap(
        await client.POST("/api/cast/play", {
          body: {
            device_address: deviceAddress,
            device_port: devicePort,
            track_id: trackId,
            // The sidecar resolves the track in ITS library by metadata when
            // the id belongs to a different (e.g. online) library.
            title: track?.title ?? undefined,
            artist: track?.artist ?? undefined,
            album: track?.album ?? undefined,
            duration_secs: track?.duration_secs ?? undefined,
            // Online mode: the remote server's own stream URL for the track,
            // proxied by the sidecar to the cast device over the LAN.
            source_url: sourceUrl ?? undefined,
          },
        }),
        "/api/cast/play",
      ).session_id;
    },

    async castPause() {
      unwrap(await client.POST("/api/cast/pause"), "/api/cast/pause");
    },

    async castResume() {
      unwrap(await client.POST("/api/cast/resume"), "/api/cast/resume");
    },

    async castStop() {
      unwrap(await client.POST("/api/cast/stop"), "/api/cast/stop");
    },

    async castSeek(positionSecs: number, wasPlaying: boolean) {
      unwrap(
        await client.POST("/api/cast/seek", {
          body: { position_secs: positionSecs, was_playing: wasPlaying },
        }),
        "/api/cast/seek",
      );
    },

    async castSetVolume(level: number) {
      unwrap(
        await client.POST("/api/cast/volume", { body: { level } }),
        "/api/cast/volume",
      );
    },

    // -------------------------------------------------------------- admin ---

    /**
     * Full manual-rescan summary, including per-file failures. The default
     * preserves legacy add-folder behavior; existing-folder Rescan controls
     * pass `saveRoot=false` so they cannot resurrect a removed root.
     */
    async rescanDetailed(rootPath?: string, saveRoot = true): Promise<RescanResult> {
      const result = await client.POST("/api/admin/rescan", {
        body: rootPath
          ? { root_path: rootPath, ...(saveRoot ? {} : { save_root: false }) }
          : {},
      });
      return unwrap(result, "/api/admin/rescan") as RescanResult;
    },

    /** Compatibility numeric rows-written result: added + updated. */
    async rescan(rootPath?: string): Promise<number> {
      return (await api.rescanDetailed(rootPath)).tracks_added;
    },

    /** Recent persistent runs plus per-root intervals and the global default. */
    async getScans(): Promise<ScanHistoryResponse> {
      return unwrap(
        await client.GET("/api/admin/scans"),
        "/api/admin/scans",
      ) as ScanHistoryResponse;
    },

    /** Retry a previous run's root as a new persistent scan run. */
    async retryScan(id: number): Promise<RescanResult> {
      return unwrap(
        await client.POST("/api/admin/scans/{id}/retry", {
          params: { path: { id } },
        }),
        "/api/admin/scans/{id}/retry",
      ) as RescanResult;
    },

    /** Set an explicit per-root interval; zero means off, not inherit. */
    async setScanPrefs(rootPath: string, intervalSecs: number): Promise<RootScanPref> {
      return unwrap(
        await client.PUT("/api/admin/scan-prefs", {
          body: { root_path: rootPath, interval_secs: intervalSecs },
        }),
        "/api/admin/scan-prefs",
      );
    },

    /** Clear the explicit row so this root inherits the server default. */
    async clearScanPrefs(rootPath: string): Promise<void> {
      await unwrap(
        await client.DELETE("/api/admin/scan-prefs", {
          body: { root_path: rootPath },
        }),
        "/api/admin/scan-prefs",
      );
    },

    async removeFolder(rootPath: string) {
      return unwrap(
        await client.POST("/api/admin/remove-folder", {
          body: { root_path: rootPath },
        }),
        "/api/admin/remove-folder",
      );
    },

    /**
     * List immediate sub-directories of a server-side path, or — with no
     * `path` — the operator-permitted starting points. Used to build a
     * folder picker for "Add folder"; the server confines this to
     * `[library] browse_roots`.
     */
    async browse(path?: string) {
      return unwrap(
        await client.GET("/api/admin/browse", { params: { query: { path } } }),
        "/api/admin/browse",
      );
    },

    /** Permanently purge soft-deleted catalog rows, bypassing the grace period. */
    async purgeDeleted() {
      return unwrap(
        await client.POST("/api/admin/purge-deleted"),
        "/api/admin/purge-deleted",
      );
    },

    async getBackupDirectory() {
      const result = await client.GET("/api/admin/backup-directory");
      return unwrap(result, "/api/admin/backup-directory").path;
    },

    /**
     * The server's TOML config as displayable sections. Secrets come back
     * already redacted by the server (asterisks + last 3 chars) — the full
     * secret is never sent over the network.
     */
    async getServerConfig() {
      return unwrap(
        await client.GET("/api/admin/config"),
        "/api/admin/config",
      );
    },

    /**
     * Deeper server health check: also proves the catalog is readable.
     * Returns `{ status, server, version }` — `status` is `"ok"` or
     * `"degraded"`, `version` is the muorg-server build version.
     */
    async getAdminHealth() {
      return unwrap(
        await client.GET("/api/admin/health"),
        "/api/admin/health",
      );
    },

    async fetchImage(url: string) {
      return unwrap(
        await client.POST("/api/fetch-image", { body: { url } }),
        "/api/fetch-image",
      );
    },

    /**
     * Unauthenticated liveness probe; throws when the server is unreachable.
     * Returns the status text: `"Healthy"`, or `"Scanning"` while the
     * startup library scan still runs (used to poll a rescan to completion).
     */
    async health(): Promise<string> {
      return unwrap(
        await client.GET("/api/health", { parseAs: "text" }),
        "/api/health",
      ) as string;
    },
  };

  return api;
}

export type MuorgApi = ReturnType<typeof createApi>;
