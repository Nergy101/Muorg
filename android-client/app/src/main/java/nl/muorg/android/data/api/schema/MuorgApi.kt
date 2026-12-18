// GENERATED FILE — do not edit.
//
// Source: server/openapi.json, itself derived from the muorg-server route
// handlers. Regenerate with ./scripts/generate-api-clients.sh after any API
// change; CI fails if this file is stale.
//
// One method per operation in the spec. Repositories map these wire types onto
// the app's own models — see WireMapping.kt in the data layer.

package nl.muorg.android.data.api.schema

import retrofit2.Response
import okhttp3.ResponseBody
import retrofit2.http.Body
import retrofit2.http.DELETE
import retrofit2.http.GET
import retrofit2.http.HTTP
import retrofit2.http.PATCH
import retrofit2.http.POST
import retrofit2.http.PUT
import retrofit2.http.Path
import retrofit2.http.Query

/**
 * The complete Muorg server API, generated from its OpenAPI document.
 */
interface MuorgApi {

    /**
     * Where pre-write backups are kept on the server.
     *
     * `GET /api/admin/backup-directory`
     */
    @GET("api/admin/backup-directory")
    suspend fun getBackupDirectory(): Response<BackupDirectoryResponse>

    /**
     * List immediate sub-directories of a server-side path. With no `path`,
     * lists the configured starting points instead (see `allowed_browse_roots`).
     * Never returns files, and refuses any path outside the allowlist — see the
     * module docs on `[library] browse_roots`.
     *
     * `GET /api/admin/browse`
     */
    @GET("api/admin/browse")
    suspend fun browse(
        @Query("path") path: String? = null,
    ): Response<BrowseResponse>

    /**
     * Deprecated alias of [`purge_deleted`]: despite the name, this has never
     * cleared anything but soft-deleted rows. Kept for one release so existing
     * clients are not broken by the rename; new callers should use
     * `/api/admin/purge-deleted`.
     *
     * `POST /api/admin/clear-cache`
     */
    @POST("api/admin/clear-cache")
    suspend fun clearCache(): Response<OkResponse>

    /**
     * The server's TOML config as displayable sections. Secrets (`api_key`,
     * remote `secret_access_key`) are redacted to asterisks + last 3 chars —
     * the full secret is never sent over the network.
     *
     * `GET /api/admin/config`
     */
    @GET("api/admin/config")
    suspend fun getConfig(): Response<List<ConfigSectionView>>

    /**
     * Deeper health check than `/api/health`: also proves the catalog is readable.
     *
     * `GET /api/admin/health`
     */
    @GET("api/admin/health")
    suspend fun adminHealth(): Response<AdminHealthResponse>

    /**
     * Prometheus exposition format.
     *
     * `GET /api/admin/metrics`
     */
    @GET("api/admin/metrics")
    suspend fun adminMetrics(): Response<ResponseBody>

    /**
     * Purge soft-deleted catalog rows immediately, bypassing the normal grace
     * period a `DELETE /api/tracks/{id}` leaves them in.
     *
     * `POST /api/admin/purge-deleted`
     */
    @POST("api/admin/purge-deleted")
    suspend fun purgeDeleted(): Response<OkResponse>

    /**
     * Drop a root and soft-delete the tracks under it.
     *
     * `POST /api/admin/remove-folder`
     */
    @POST("api/admin/remove-folder")
    suspend fun removeFolder(
        @Body body: RemoveFolderBody,
    ): Response<OkResponse>

    /**
     * Rescan one root, or every DB root when no body is sent. All execution,
     * locking, and history persistence is shared with scheduled and retry scans.
     *
     * `POST /api/admin/rescan`
     */
    @POST("api/admin/rescan")
    suspend fun rescan(
        @Body body: RescanBody?,
    ): Response<RescanResult>

    /**
     * Set a root's explicit automatic-rescan interval. A saved zero overrides the
     * global default; roots with no row inherit `[library] rescan_interval_secs`.
     *
     * `PUT /api/admin/scan-prefs`
     */
    @PUT("api/admin/scan-prefs")
    suspend fun setScanPrefs(
        @Body body: ScanPrefsBody,
    ): Response<RootScanPref>

    /**
     * Clear an explicit preference so the root inherits the server default.
     *
     * `DELETE /api/admin/scan-prefs`
     */
    @HTTP(method = "DELETE", path = "api/admin/scan-prefs", hasBody = true)
    suspend fun deleteScanPrefs(
        @Body body: DeleteScanPrefsBody,
    ): Response<OkResponse>

    /**
     * Return recent persistent scan runs and the per-root scheduling prefs.
     *
     * `GET /api/admin/scans`
     */
    @GET("api/admin/scans")
    suspend fun listScans(): Response<ScanHistoryResponse>

    /**
     * Retry the root associated with a previous run as a new persistent run.
     *
     * `POST /api/admin/scans/{id}/retry`
     */
    @POST("api/admin/scans/{id}/retry")
    suspend fun retryScan(
        @Path("id") id: Long,
    ): Response<RescanResult>

    /**
     * Checks GitHub for a newer server release. The server is distributed as a
     * Docker image, so this reports what to pull rather than swapping binaries.
     *
     * `POST /api/admin/update`
     */
    @POST("api/admin/update")
    suspend fun adminUpdate(): Response<UpdateStatusResponse>

    /**
     * Chromecast devices seen by the current mDNS sweep.
     *
     * `GET /api/cast/devices`
     */
    @GET("api/cast/devices")
    suspend fun castDevices(): Response<List<CastDevice>>

    /**
     * Begin mDNS discovery.
     *
     * `POST /api/cast/discovery/start`
     */
    @POST("api/cast/discovery/start")
    suspend fun castStartDiscovery(): Response<Unit>

    /**
     * Stop mDNS discovery.
     *
     * `POST /api/cast/discovery/stop`
     */
    @POST("api/cast/discovery/stop")
    suspend fun castStopDiscovery(): Response<Unit>

    /**
     * Pause the cast session.
     *
     * `POST /api/cast/pause`
     */
    @POST("api/cast/pause")
    suspend fun castPause(): Response<Unit>

    /**
     * Start casting a track to a device.
     *
     * `POST /api/cast/play`
     */
    @POST("api/cast/play")
    suspend fun castPlay(
        @Body body: PlayBody,
    ): Response<CastPlayResponse>

    /**
     * Resume the cast session.
     *
     * `POST /api/cast/resume`
     */
    @POST("api/cast/resume")
    suspend fun castResume(): Response<Unit>

    /**
     * Seek within the casting track.
     *
     * `POST /api/cast/seek`
     */
    @POST("api/cast/seek")
    suspend fun castSeek(
        @Body body: SeekBody,
    ): Response<Unit>

    /**
     * Current cast session state and device volume.
     *
     * `GET /api/cast/status`
     */
    @GET("api/cast/status")
    suspend fun castStatus(): Response<CastStatusResponse>

    /**
     * Tear down the cast session.
     *
     * `POST /api/cast/stop`
     */
    @POST("api/cast/stop")
    suspend fun castStop(): Response<Unit>

    /**
     * Set device volume, 0.0–1.0.
     *
     * `POST /api/cast/volume`
     */
    @POST("api/cast/volume")
    suspend fun castSetVolume(
        @Body body: VolumeBody,
    ): Response<Unit>

    /**
     * Proxy-fetch a remote image and return it base64-encoded, so the clients can
     * pull cover art from the web without tripping CORS.
     *
     * The URL comes from the caller, which makes this the server's one
     * caller-directed outbound request — see [`crate::urlguard`] for the guards
     * and why they are there. In short: the host must be on the allowlist, it
     * must not resolve anywhere internal, every redirect hop is re-checked, the
     * response must actually be an image, and the body is capped as it streams.
     *
     * `POST /api/fetch-image`
     */
    @POST("api/fetch-image")
    suspend fun fetchImage(
        @Body body: FetchImageBody,
    ): Response<FetchedImage>

    /**
     * Unauthenticated liveness probe. Reports `Scanning` while the startup
     * library scan is still running, so a healthcheck can tell "up but busy"
     * from "up and ready".
     *
     * `GET /api/health`
     */
    @GET("api/health")
    suspend fun health(): Response<ResponseBody>

    /** `GET /api/play-history/recent` */
    @GET("api/play-history/recent")
    suspend fun getRecentPlayHistory(
        @Query("limit") limit: Long? = null,
        @Query("days") days: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<CatalogTrack>>

    /** `GET /api/play-history/top` */
    @GET("api/play-history/top")
    suspend fun getTopPlayHistory(
        @Query("limit") limit: Long? = null,
        @Query("days") days: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<CatalogTrack>>

    /**
     * Fetch the latest state for a profile, or `null` when none is resumable.
     *
     * `GET /api/playback/state`
     */
    @GET("api/playback/state")
    suspend fun getPlaybackState(
        @Query("profile_id") profileId: Long? = null,
    ): Response<PlaybackState?>

    /**
     * Publish the latest playback state for a profile. The server stamps and
     * monotonically orders writes; device clocks are never trusted.
     *
     * `PUT /api/playback/state`
     */
    @PUT("api/playback/state")
    suspend fun putPlaybackState(
        @Body body: PlaybackStateInput,
    ): Response<PlaybackState>

    /**
     * Clear state only if the current row is owned by the calling device. A late
     * opt-out from device A therefore cannot erase device B's newer state.
     *
     * `DELETE /api/playback/state`
     */
    @HTTP(method = "DELETE", path = "api/playback/state", hasBody = true)
    suspend fun deletePlaybackState(
        @Body body: DeletePlaybackStateBody,
    ): Response<OkResponse>

    /**
     * All playlists, in user-defined order.
     *
     * `GET /api/playlists`
     */
    @GET("api/playlists")
    suspend fun listPlaylists(): Response<List<Playlist>>

    /**
     * Create an empty playlist.
     *
     * `POST /api/playlists`
     */
    @POST("api/playlists")
    suspend fun createPlaylist(
        @Body body: CreateBody,
    ): Response<Playlist>

    /**
     * Reorder the playlists themselves.
     *
     * `PUT /api/playlists/order`
     */
    @PUT("api/playlists/order")
    suspend fun reorderPlaylists(
        @Body body: ReorderBody,
    ): Response<OkResponse>

    /**
     * Pinned playlist ids, in pin order.
     *
     * `GET /api/playlists/pins`
     */
    @GET("api/playlists/pins")
    suspend fun getPlaylistPins(): Response<PlaylistPinsResponse>

    /**
     * Replace the whole pin set.
     *
     * `PUT /api/playlists/pins`
     */
    @PUT("api/playlists/pins")
    suspend fun setPlaylistPins(
        @Body body: PlaylistPinsBody,
    ): Response<OkResponse>

    /**
     * Create a rule-driven smart playlist.
     *
     * `POST /api/playlists/smart`
     */
    @POST("api/playlists/smart")
    suspend fun createSmartPlaylist(
        @Body body: SmartCreateBody,
    ): Response<Playlist>

    /**
     * Replace a smart playlist's rule set.
     *
     * `PATCH /api/playlists/smart/{id}/rules`
     */
    @PATCH("api/playlists/smart/{id}/rules")
    suspend fun updateSmartPlaylistRules(
        @Path("id") id: Long,
        @Body body: SmartRulesBody,
    ): Response<OkResponse>

    /**
     * Evaluate the rules and return the matching track ids.
     *
     * `GET /api/playlists/smart/{id}/tracks`
     */
    @GET("api/playlists/smart/{id}/tracks")
    suspend fun getSmartPlaylistTracks(
        @Path("id") id: Long,
    ): Response<List<Long>>

    /**
     * Rename a playlist and/or set its icon. The `Favorites` playlist cannot be
     * renamed — clients locate it by its exact name — but its icon can change.
     *
     * `PATCH /api/playlists/{id}`
     */
    @PATCH("api/playlists/{id}")
    suspend fun updatePlaylist(
        @Path("id") id: Long,
        @Body body: UpdateBody,
    ): Response<OkResponse>

    /**
     * Delete a playlist and its entries. The `Favorites` playlist cannot be
     * deleted — clients locate it by its exact name.
     *
     * `DELETE /api/playlists/{id}`
     */
    @DELETE("api/playlists/{id}")
    suspend fun deletePlaylist(
        @Path("id") id: Long,
    ): Response<OkResponse>

    /**
     * Playlist entries, which carry their own id so the same track can appear twice.
     *
     * `GET /api/playlists/{id}/entries`
     */
    @GET("api/playlists/{id}/entries")
    suspend fun getPlaylistEntries(
        @Path("id") id: Long,
    ): Response<List<PlaylistTrackEntry>>

    /**
     * Remove one entry, leaving other copies of the same track in place.
     *
     * `DELETE /api/playlists/{id}/entries/{entry_id}`
     */
    @DELETE("api/playlists/{id}/entries/{entry_id}")
    suspend fun removePlaylistEntry(
        @Path("id") id: Long,
        @Path("entry_id") entryId: Long,
    ): Response<OkResponse>

    /**
     * Track ids in playlist order.
     *
     * `GET /api/playlists/{id}/tracks`
     */
    @GET("api/playlists/{id}/tracks")
    suspend fun getPlaylistTracks(
        @Path("id") id: Long,
    ): Response<List<Long>>

    /**
     * Append tracks to a playlist.
     *
     * `POST /api/playlists/{id}/tracks`
     */
    @POST("api/playlists/{id}/tracks")
    suspend fun addPlaylistTracks(
        @Path("id") id: Long,
        @Body body: TrackIdsBody,
    ): Response<OkResponse>

    /**
     * Remove every entry for the given tracks.
     *
     * `DELETE /api/playlists/{id}/tracks`
     */
    @HTTP(method = "DELETE", path = "api/playlists/{id}/tracks", hasBody = true)
    suspend fun removePlaylistTracks(
        @Path("id") id: Long,
        @Body body: TrackIdsBody,
    ): Response<OkResponse>

    /**
     * Reorder entries within a playlist.
     *
     * `PUT /api/playlists/{id}/tracks/order`
     */
    @PUT("api/playlists/{id}/tracks/order")
    suspend fun reorderPlaylistTracks(
        @Path("id") id: Long,
        @Body body: ReorderBody,
    ): Response<OkResponse>

    /**
     * All listening profiles, default first.
     *
     * `GET /api/profiles`
     */
    @GET("api/profiles")
    suspend fun listProfiles(): Response<List<Profile>>

    /**
     * Create a profile. Creating the second profile is what turns the feature on
     * in clients; one profile is the invisible default.
     *
     * `POST /api/profiles`
     */
    @POST("api/profiles")
    suspend fun createProfile(
        @Body body: ProfileBody,
    ): Response<Profile>

    /**
     * Rename a profile. The default profile may be renamed; only its id is fixed,
     * because play history rows point at it.
     *
     * `PATCH /api/profiles/{id}`
     */
    @PATCH("api/profiles/{id}")
    suspend fun renameProfile(
        @Path("id") id: Long,
        @Body body: ProfileBody,
    ): Response<OkResponse>

    /**
     * Delete a profile. Its play history and rollup rows move to the default
     * profile, so no listening history is lost. The default profile and the
     * last remaining profile cannot be deleted.
     *
     * `DELETE /api/profiles/{id}`
     */
    @DELETE("api/profiles/{id}")
    suspend fun deleteProfile(
        @Path("id") id: Long,
    ): Response<OkResponse>

    /** `GET /api/roots` */
    @GET("api/roots")
    suspend fun getRoots(): Response<List<String>>

    /** `GET /api/search` */
    @GET("api/search")
    suspend fun searchTracks(
        @Query("q") q: String,
    ): Response<List<CatalogTrack>>

    /** `GET /api/stats` */
    @GET("api/stats")
    suspend fun getStats(): Response<LibraryStats>

    /**
     * How listening is spread over the hours of the day, in the server's local
     * timezone, inside the window. Only hours with plays are returned.
     *
     * `GET /api/stats/clock`
     */
    @GET("api/stats/clock")
    suspend fun getPlayClock(
        @Query("days") days: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<ClockBucket>>

    /**
     * Listening time per week, read from the daily rollup so pruning play
     * history never eats the graph. Empty weeks included, oldest first.
     *
     * `GET /api/stats/listening-time`
     */
    @GET("api/stats/listening-time")
    suspend fun getListeningTime(
        @Query("weeks") weeks: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<ListeningWeek>>

    /**
     * Listening totals for the window: plays, seconds listened, and how many
     * distinct tracks, artists and albums that covered.
     *
     * `GET /api/stats/summary`
     */
    @GET("api/stats/summary")
    suspend fun getListeningSummary(
        @Query("days") days: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<ListeningSummary>

    /**
     * Raw play events (timestamp + listened seconds) inside the window, oldest
     * first. Powers client-side streaks, session stats and weekday×hour heatmaps.
     *
     * `GET /api/stats/timeline`
     */
    @GET("api/stats/timeline")
    suspend fun getPlayTimeline(
        @Query("days") days: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<PlayEvent>>

    /**
     * Top albums inside the window, ranked by seconds listened (plays break ties).
     *
     * `GET /api/stats/top/albums`
     */
    @GET("api/stats/top/albums")
    suspend fun getTopAlbumsTime(
        @Query("days") days: Long? = null,
        @Query("limit") limit: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<TopAlbumStat>>

    /**
     * Top artists inside the window, ranked by seconds listened (plays break ties).
     *
     * `GET /api/stats/top/artists`
     */
    @GET("api/stats/top/artists")
    suspend fun getTopArtistsTime(
        @Query("days") days: Long? = null,
        @Query("limit") limit: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<TopArtistStat>>

    /**
     * Top tracks inside the window, ranked by seconds listened (plays break ties).
     *
     * `GET /api/stats/top/tracks`
     */
    @GET("api/stats/top/tracks")
    suspend fun getTopTracksTime(
        @Query("days") days: Long? = null,
        @Query("limit") limit: Long? = null,
        @Query("profiles") profiles: String? = null,
    ): Response<List<TopTrackStat>>

    /**
     * Year-end "Wrapped" report for one year, computed from the durable rollups
     * so it keeps answering long after raw play history is pruned.
     *
     * `GET /api/stats/wrapped`
     */
    @GET("api/stats/wrapped")
    suspend fun getWrapped(
        @Query("year") year: Long,
        @Query("profiles") profiles: String? = null,
    ): Response<WrappedReport>

    /** `GET /api/tracks` */
    @GET("api/tracks")
    suspend fun getTracks(
        @Query("offset") offset: Long? = null,
        @Query("limit") limit: Long? = null,
    ): Response<List<CatalogTrack>>

    /**
     * Total track count without loading rows.
     *
     * `GET /api/tracks/count`
     */
    @GET("api/tracks/count")
    suspend fun getTracksCount(): Response<CountResponse>

    /**
     * Resolve one genuine normalized artist+album+title duplicate pair.
     *
     * Chosen tags are written to the keeper first, reusing the existing local and
     * remote metadata writer. The complete catalog merge then runs in one DB
     * transaction and archives the loser by setting both `archived_at` and
     * `deleted_at`; the file stays at its current path and is hidden from normal
     * library reads. GC and purge-deleted explicitly exclude archived rows.
     *
     * Partial-failure contract: a file-write error aborts before the merge; apart
     * from an optional backup record created by the existing writer, no track,
     * history or playlist changes are made. If post-write hashing or the subsequent
     * transaction fails or detects a concurrent edit, the merge rolls back
     * completely—no archive, delete, counter/history/playlist move—but the keeper's
     * file may already contain the chosen tags. A later scan can reconcile those
     * tags. No file is moved or deleted in either case.
     *
     * `POST /api/tracks/duplicates/resolve`
     */
    @POST("api/tracks/duplicates/resolve")
    suspend fun resolveDuplicate(
        @Body body: DuplicateResolveBody,
    ): Response<DuplicateResolveResponse>

    /**
     * Apply a metadata patch to many tracks in one call.
     *
     * `POST /api/tracks/metadata/batch`
     */
    @POST("api/tracks/metadata/batch")
    suspend fun batchPatchMetadata(
        @Body body: List<BatchMetadataItem>,
    ): Response<BatchUpdateResponse>

    /** `GET /api/tracks/recently-added` */
    @GET("api/tracks/recently-added")
    suspend fun getRecentlyAdded(
        @Query("limit") limit: Long? = null,
        @Query("days") days: Long? = null,
    ): Response<List<CatalogTrack>>

    /**
     * Pre-flight for a batch rename: report the destinations that are already
     * taken on disk, or that more than one item in the batch targets. Lets a
     * client offer cancel/override before any file moves.
     *
     * `POST /api/tracks/rename/check`
     */
    @POST("api/tracks/rename/check")
    suspend fun checkRename(
        @Body body: RenameCheckBody,
    ): Response<RenameCheckResponse>

    /**
     * Apply a fully ready batch and persist its rename manifest. Any dry-run
     * problem refuses the whole request before the first file move. Finalization
     * is attempted on ordinary error exits; lazy reconciliation covers crashes.
     *
     * `POST /api/tracks/smart-transform/apply`
     */
    @POST("api/tracks/smart-transform/apply")
    suspend fun smartTransformApply(
        @Body body: SmartTransformRequest,
    ): Response<SmartTransformManifestDetail>

    /**
     * Inspect a batch without changing files or catalog state.
     *
     * `POST /api/tracks/smart-transform/dry-run`
     */
    @POST("api/tracks/smart-transform/dry-run")
    suspend fun smartTransformDryRun(
        @Body body: SmartTransformRequest,
    ): Response<SmartTransformDryRunResponse>

    /**
     * Reconcile interrupted work, then list the 100 most recent manifests.
     *
     * `GET /api/tracks/smart-transform/manifests`
     */
    @GET("api/tracks/smart-transform/manifests")
    suspend fun smartTransformListManifests(): Response<List<SmartTransformManifestSummary>>

    /**
     * Reconcile interrupted work, then get one manifest and all of its entries.
     *
     * `GET /api/tracks/smart-transform/manifests/{id}`
     */
    @GET("api/tracks/smart-transform/manifests/{id}")
    suspend fun smartTransformGetManifest(
        @Path("id") id: Long,
    ): Response<SmartTransformManifestDetail>

    /**
     * Reverse the Ready subset of applied entries and explicitly retry unresolved
     * ones when storage confirms the source. Ordinary refusals become
     * rollback-failed; divergent catalog/storage evidence stays unconfirmed with
     * its original error. Neither kind blocks healthy entries. Completed/concurrent
     * rollbacks are refused; interrupted work is reconciled before evaluation.
     *
     * `POST /api/tracks/smart-transform/manifests/{id}/rollback`
     */
    @POST("api/tracks/smart-transform/manifests/{id}/rollback")
    suspend fun smartTransformRollback(
        @Path("id") id: Long,
    ): Response<SmartTransformManifestDetail>

    /**
     * Delete a track's file from storage (local disk or its remote bucket) and
     * remove its catalog row. Playlist entries, play history and lyrics cascade
     * away with the row. Destructive and not undone by a rescan — the file is
     * gone, so clients should confirm first.
     *
     * `DELETE /api/tracks/{id}`
     */
    @DELETE("api/tracks/{id}")
    suspend fun deleteTrack(
        @Path("id") id: Long,
    ): Response<OkResponse>

    /**
     * MusicBrainz candidates for this track. With no body, the query is built from the file\u2019s own tags.
     *
     * `POST /api/tracks/{id}/auto-tag-suggestions`
     */
    @POST("api/tracks/{id}/auto-tag-suggestions")
    suspend fun autoTagSuggestions(
        @Path("id") id: Long,
        @Body body: SearchQuery,
    ): Response<AutoTagSuggestionsResponse>

    /**
     * The most recent pre-write backup of this file, if one exists.
     *
     * `GET /api/tracks/{id}/backup`
     */
    @GET("api/tracks/{id}/backup")
    suspend fun getBackup(
        @Path("id") id: Long,
    ): Response<TrackBackupRecord?>

    /**
     * Embedded album art, optionally downscaled.
     *
     * `GET /api/tracks/{id}/cover`
     */
    @GET("api/tracks/{id}/cover")
    suspend fun getCover(
        @Path("id") id: Long,
        @Query("size") size: Int? = null,
    ): Response<ResponseBody>

    /** `GET /api/tracks/{id}/lyrics` */
    @GET("api/tracks/{id}/lyrics")
    suspend fun getLyrics(
        @Path("id") id: Long,
    ): Response<TrackLyrics>

    /**
     * Tags read straight off the file, including album art and ReplayGain.
     *
     * `GET /api/tracks/{id}/metadata`
     */
    @GET("api/tracks/{id}/metadata")
    suspend fun getMetadata(
        @Path("id") id: Long,
    ): Response<TrackMetadata>

    /**
     * Write tags back to the file. Absent fields are left alone, `null` clears the tag.
     *
     * `PATCH /api/tracks/{id}/metadata`
     */
    @PATCH("api/tracks/{id}/metadata")
    suspend fun patchMetadata(
        @Path("id") id: Long,
        @Body body: PatchMetadataBody,
    ): Response<OkResponse>

    /**
     * Record a play. Bumps `play_count`/`last_played_at` and appends to play
     * history. The optional body carries the device name the play is attributed
     * to and how long was actually listened; requests with no body keep working.
     *
     * `POST /api/tracks/{id}/play`
     */
    @POST("api/tracks/{id}/play")
    suspend fun recordPlay(
        @Path("id") id: Long,
        @Body body: RecordPlayBody?,
    ): Response<OkResponse>

    /**
     * Set or clear the 1–5 star rating.
     *
     * `POST /api/tracks/{id}/rating`
     */
    @POST("api/tracks/{id}/rating")
    suspend fun setRating(
        @Path("id") id: Long,
        @Body body: RatingBody,
    ): Response<OkResponse>

    /**
     * Move the file on disk and repoint the catalog row. Refuses to overwrite an
     * existing destination unless `overwrite` is set.
     *
     * `POST /api/tracks/{id}/rename`
     */
    @POST("api/tracks/{id}/rename")
    suspend fun renameFile(
        @Path("id") id: Long,
        @Body body: RenameBody,
    ): Response<OkResponse>

    /**
     * Restore the file from its most recent backup.
     *
     * `POST /api/tracks/{id}/restore`
     */
    @POST("api/tracks/{id}/restore")
    suspend fun restoreBackup(
        @Path("id") id: Long,
    ): Response<OkResponse>

    /**
     * Mint a short-lived (8h) token for the public `/stream/{token}/{id}` URL, so
     * an `<audio src>` can play without carrying the API key.
     *
     * `GET /api/tracks/{id}/stream-token`
     */
    @GET("api/tracks/{id}/stream-token")
    suspend fun issueToken(
        @Path("id") id: Long,
    ): Response<TokenResponse>

    /**
     * Make an archived duplicate visible again without moving its file. History
     * merged into the keeper stays there; play counters are rebuilt from any raw
     * rows still pointing at this row.
     *
     * `POST /api/tracks/{id}/unarchive`
     */
    @POST("api/tracks/{id}/unarchive")
    suspend fun unarchiveTrack(
        @Path("id") id: Long,
    ): Response<CatalogTrack>

    /**
     * Proxies audio bytes from an upstream URL — the online server's tokenized
     * `/stream/{token}/{id}` — so a cast device on the LAN can play a track that
     * only exists on the remote server. Range requests are forwarded upstream;
     * the upstream status (200/206) and range headers pass through unchanged.
     *
     * `GET /castproxy/{token}`
     */
    @GET("castproxy/{token}")
    suspend fun proxyAudio(
        @Path("token") token: String,
    ): Response<ResponseBody>

    /**
     * The track's original FLAC bytes, served 1:1 with `audio/flac` and byte
     * ranges, so clients get the lossless file and can seek natively. Only
     * available when the track is a FLAC and `[transcoding] downgrade_flac_to_mp3`
     * is not set — otherwise 404, and clients fall back to the transcoded
     * `/stream/{token}/{id}`. Requestors whose user agent cannot decode FLAC
     * (Safari, and every iOS browser since they are all WebKit) are transparently
     * served the MP3 transcode instead.
     *
     * `GET /stream/flac/{token}/{id}`
     */
    @GET("stream/flac/{token}/{id}")
    suspend fun streamAudioFlac(
        @Path("token") token: String,
        @Path("id") id: Long,
    ): Response<ResponseBody>

    /**
     * The track's original WAV bytes, served 1:1 with `audio/wav` and byte ranges.
     * Only available when the track is a WAV and `[transcoding]
     * downgrade_wav_to_mp3` is not set — otherwise 404, and clients fall back to
     * the transcoded `/stream/{token}/{id}`. Every browser decodes WAV natively,
     * so no user-agent fallback is needed.
     *
     * `GET /stream/wav/{token}/{id}`
     */
    @GET("stream/wav/{token}/{id}")
    suspend fun streamAudioWav(
        @Path("token") token: String,
        @Path("id") id: Long,
    ): Response<ResponseBody>

    /**
     * Audio bytes, range-capable. Public: authorised by the `token` path segment
     * rather than the Bearer header, so browsers and cast receivers can fetch it
     * directly. The token lives in the path — not the query string — so it stays
     * out of reverse-proxy access logs, browser history and `Referer` headers.
     *
     * `GET /stream/{token}/{id}`
     */
    @GET("stream/{token}/{id}")
    suspend fun streamAudio(
        @Path("token") token: String,
        @Path("id") id: Long,
        @Query("start") start: Float? = null,
    ): Response<ResponseBody>
}
