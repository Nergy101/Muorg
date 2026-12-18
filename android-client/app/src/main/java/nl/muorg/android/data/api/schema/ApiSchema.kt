// GENERATED FILE — do not edit.
//
// Source: server/openapi.json, itself derived from the muorg-server route
// handlers. Regenerate with ./scripts/generate-api-clients.sh after any API
// change; CI fails if this file is stale.
//
// These are the wire shapes only; the Retrofit interface that uses them is
// hand-written in MuorgApiService.kt. They live in their own package because the
// app's own models in ../ApiModels.kt still shadow some of these names while
// they are migrated onto the generated ones.

package nl.muorg.android.data.api.schema

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.JsonClassDiscriminator

/** `GET /api/admin/health` */
@Serializable
data class AdminHealthResponse(
    val server: String,
    /** `"ok"` when the catalog is readable, `"degraded"` otherwise. */
    val status: String,
    val version: String
)

/** `POST /api/tracks/{id}/auto-tag-suggestions` */
@Serializable
data class AutoTagSuggestionsResponse(
    val candidates: List<MatchCandidate>
)

/** `GET /api/admin/backup-directory` */
@Serializable
data class BackupDirectoryResponse(
    val path: String
)

@Serializable
data class BatchMetadataItem(
    val id: Long,
    val album: String? = null,
    @SerialName("album_artist") val albumArtist: String? = null,
    val artist: String? = null,
    @SerialName("disc_number") val discNumber: Int? = null,
    val featuring: String? = null,
    val genre: String? = null,
    @SerialName("picture_base64") val pictureBase64: String? = null,
    val title: String? = null,
    @SerialName("track_number") val trackNumber: Int? = null,
    val year: Int? = null
)

/** `POST /api/tracks/metadata/batch` */
@Serializable
data class BatchUpdateResponse(
    val ok: Boolean,
    /** Number of tracks whose tags were actually written. */
    val updated: Int
)

@Serializable
data class BrowseEntry(
    /**
     * True when this directory already is, or already contains, a
     * configured content root.
     */
    @SerialName("is_root") val isRoot: Boolean,
    val name: String,
    val path: String
)

@Serializable
data class BrowseResponse(
    val entries: List<BrowseEntry>,
    /**
     * True when more than [`BROWSE_ENTRY_LIMIT`] sub-directories existed and
     * the list was cut off.
     */
    val truncated: Boolean,
    /** The directory listed, or `null` for the top-level permitted roots. */
    val path: String? = null
)

@Serializable
data class CastDevice(
    val address: String,
    val id: String,
    val name: String,
    val port: Int
)

@Serializable
data class CastPlayResponse(
    /**
     * Id of the started session. While polling `GET /api/cast/status`, an
     * active session whose `session_id` differs from this one means another
     * device took the session over.
     */
    @SerialName("session_id") val sessionId: String
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("status")
sealed interface CastSessionStatus {
    @Serializable
    @SerialName("idle")
    object Idle : CastSessionStatus

    @Serializable
    @SerialName("connecting")
    object Connecting : CastSessionStatus

    @Serializable
    @SerialName("transcoding")
    object Transcoding : CastSessionStatus

    @Serializable
    @SerialName("playing")
    data class Playing(@SerialName("position_secs") val positionSecs: Float? = null) : CastSessionStatus

    @Serializable
    @SerialName("paused")
    data class Paused(@SerialName("position_secs") val positionSecs: Float? = null) : CastSessionStatus

    @Serializable
    @SerialName("stopped")
    data class Stopped(val finished: Boolean) : CastSessionStatus

    @Serializable
    @SerialName("error")
    data class Error(val message: String) : CastSessionStatus
}

@Serializable
data class CastStatusResponse(
    val session: CastSessionStatus,
    /**
     * Id of the current cast session, empty when idle. A client that started
     * a cast remembers its own id; an active session carrying a different id
     * means another device took the session over.
     */
    @SerialName("session_id") val sessionId: String,
    val volume: Float
)

@Serializable
data class CatalogTrack(
    val format: String,
    @SerialName("has_cover") val hasCover: Boolean,
    val id: Long,
    @SerialName("mtime_secs") val mtimeSecs: Long,
    val path: String,
    @SerialName("play_count") val playCount: Long,
    @SerialName("root_id") val rootId: Long,
    val album: String? = null,
    @SerialName("album_artist") val albumArtist: String? = null,
    /**
     * Set only for the explicit duplicate-resolution archive. The file stays
     * at `path`; `deleted_at` hides the row from all existing library reads.
     */
    @SerialName("archived_at") val archivedAt: Long? = null,
    val artist: String? = null,
    /**
     * Soft-deletion marker. Archived rows carry both markers so GC can tell
     * them apart from ordinary deleted rows and never purge them.
     */
    @SerialName("deleted_at") val deletedAt: Long? = null,
    @SerialName("disc_number") val discNumber: Long? = null,
    @SerialName("duration_secs") val durationSecs: Long? = null,
    val featuring: String? = null,
    val genre: String? = null,
    @SerialName("last_played_at") val lastPlayedAt: Long? = null,
    val rating: Long? = null,
    val title: String? = null,
    @SerialName("track_number") val trackNumber: Long? = null,
    val year: Long? = null
)

/** One hour-of-day bucket of the listening clock. */
@Serializable
data class ClockBucket(
    /** Hour of the day, 0-23, in the server's local timezone. */
    val hour: Long,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long
)

@Serializable
data class ConfigEntry(
    val key: String,
    val secret: Boolean,
    /**
     * Plain value, or — when `secret` is true — asterisks plus the last 3
     * characters. The full secret is never serialized.
     */
    val value: String
)

@Serializable
data class ConfigSectionView(
    val entries: List<ConfigEntry>,
    val name: String
)

/** `GET /api/tracks/count` */
@Serializable
data class CountResponse(
    val count: Long
)

@Serializable
data class CreateBody(
    val name: String
)

@Serializable
data class DeletePlaybackStateBody(
    /** Only the device that owns the current row may delete it. */
    @SerialName("device_id") val deviceId: String,
    /** Listening profile; omitted means the default profile (1). */
    @SerialName("profile_id") val profileId: Long? = null
)

@Serializable
data class DeleteScanPrefsBody(
    @SerialName("root_path") val rootPath: String
)

@Serializable
enum class DuplicateFieldChoice {
    @SerialName("keeper") KEEPER,
    @SerialName("duplicate") DUPLICATE
}

@Serializable
enum class DuplicateRatingChoice {
    @SerialName("max") MAX,
    @SerialName("keeper") KEEPER,
    @SerialName("duplicate") DUPLICATE,
    @SerialName("clear") CLEAR
}

@Serializable
data class DuplicateResolveBody(
    /** Live duplicate that will be archived, never file-deleted. */
    @SerialName("duplicate_id") val duplicateId: Long,
    /** Live track that remains in the library. */
    @SerialName("keeper_id") val keeperId: Long,
    /** Passed through to the existing local/remote metadata writer. */
    @SerialName("backup_before_write") val backupBeforeWrite: Boolean? = null,
    /**
     * Metadata field name -> `keeper` or `duplicate`. Missing fields stay with
     * the keeper; unknown fields are rejected.
     */
    @SerialName("field_choices") val fieldChoices: Map<String, DuplicateFieldChoice>? = null,
    @SerialName("rating_choice") val ratingChoice: DuplicateRatingChoice? = null
)

@Serializable
data class DuplicateResolveResponse(
    /**
     * Loaded through the explicit hidden-row path, so its archive markers and
     * original local/remote path are returned even though normal reads hide it.
     */
    @SerialName("archived_loser") val archivedLoser: CatalogTrack,
    val keeper: CatalogTrack
)

/** Body of every non-2xx response. */
@Serializable
data class ErrorResponse(
    val error: String
)

@Serializable
data class FetchImageBody(
    val url: String
)

@Serializable
data class FetchedImage(
    val base64: String,
    val mime: String
)

@Serializable
data class LibraryStats(
    @SerialName("album_count") val albumCount: Long,
    @SerialName("artist_count") val artistCount: Long,
    @SerialName("total_duration_secs") val totalDurationSecs: Long,
    @SerialName("track_count") val trackCount: Long
)

/** Listening totals over a look-back window. */
@Serializable
data class ListeningSummary(
    /** The look-back window the numbers were computed over, in days. */
    val days: Long,
    /** Total listening time in seconds (measured, or estimated per row). */
    @SerialName("listening_secs") val listeningSecs: Long,
    /** Plays recorded inside the window. */
    val plays: Long,
    /** Distinct albums played inside the window. */
    @SerialName("unique_albums") val uniqueAlbums: Long,
    /** Distinct artists played inside the window. */
    @SerialName("unique_artists") val uniqueArtists: Long,
    /** Distinct tracks played inside the window. */
    @SerialName("unique_tracks") val uniqueTracks: Long
)

/** One bucket of the weekly listening graph. */
@Serializable
data class ListeningWeek(
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long,
    /**
     * Start of the week as a Unix timestamp. Weeks are 7-day buckets aligned
     * to the Unix epoch (a Thursday), so bucket edges stay stable for charts.
     */
    @SerialName("week_start") val weekStart: Long
)

/** A single candidate match from MusicBrainz. */
@Serializable
data class MatchCandidate(
    val artist: String,
    /** Confidence score 0.0–1.0 computed by comparing query against results. */
    val confidence: Double,
    /** MusicBrainz recording MBID. */
    val mbid: String,
    val title: String,
    val album: String? = null,
    @SerialName("album_artist") val albumArtist: String? = null,
    @SerialName("track_number") val trackNumber: Int? = null,
    val year: Int? = null
)

/**
 * Patch document for `PATCH /api/tracks/{id}/metadata`.
 *
 * Every field is `Option<Option<T>>`: absent means "leave this tag alone",
 * `null` means "clear it". `ToSchema` flattens that to a plain nullable
 * optional, which is the right shape for a JSON patch body.
 */
@Serializable
data class MetadataUpdate(
    val album: String? = null,
    @SerialName("album_artist") val albumArtist: String? = null,
    val artist: String? = null,
    @SerialName("disc_number") val discNumber: Int? = null,
    val featuring: String? = null,
    val genre: String? = null,
    @SerialName("picture_base64") val pictureBase64: String? = null,
    val title: String? = null,
    @SerialName("track_number") val trackNumber: Int? = null,
    val year: Int? = null
)

/** The uniform acknowledgement for mutations that return no data. */
@Serializable
data class OkResponse(
    /** Always `true`; failures come back as an [`ErrorResponse`] with a 4xx/5xx. */
    val ok: Boolean
)

@Serializable
data class PatchMetadataBody(
    val album: String? = null,
    @SerialName("album_artist") val albumArtist: String? = null,
    val artist: String? = null,
    @SerialName("disc_number") val discNumber: Int? = null,
    val featuring: String? = null,
    val genre: String? = null,
    @SerialName("picture_base64") val pictureBase64: String? = null,
    val title: String? = null,
    @SerialName("track_number") val trackNumber: Int? = null,
    val year: Int? = null,
    @SerialName("backup_before_write") val backupBeforeWrite: Boolean? = null
)

@Serializable
data class PlayBody(
    @SerialName("device_address") val deviceAddress: String,
    @SerialName("device_port") val devicePort: Int,
    @SerialName("track_id") val trackId: Long,
    val album: String? = null,
    val artist: String? = null,
    @SerialName("duration_secs") val durationSecs: Long? = null,
    @SerialName("source_url") val sourceUrl: String? = null,
    val title: String? = null
)

/** A single play event: unix timestamp + how much of the track was listened to. */
@Serializable
data class PlayEvent(
    @SerialName("listening_secs") val listeningSecs: Long,
    /** Unix timestamp (seconds) of when the play started. */
    @SerialName("played_at") val playedAt: Long
)

/** Latest Continue Listening state for one profile. */
@Serializable
data class PlaybackState(
    @SerialName("device_id") val deviceId: String,
    @SerialName("device_name") val deviceName: String,
    @SerialName("position_secs") val positionSecs: Double,
    @SerialName("profile_id") val profileId: Long,
    /** Live queue ids in their original order, with unknown ids removed. */
    @SerialName("queue_ids") val queueIds: List<Long>,
    /** Index of `track_id` after unknown queue ids were removed. */
    @SerialName("queue_index") val queueIndex: Long,
    @SerialName("track_id") val trackId: Long,
    /** Server-assigned Unix epoch milliseconds, strictly increasing per write. */
    @SerialName("updated_at") val updatedAt: Long
)

/** Client-published portion of a Continue Listening state. */
@Serializable
data class PlaybackStateInput(
    /** Stable per-installation UUID generated by the client. */
    @SerialName("device_id") val deviceId: String,
    /** Human-readable device label shown on the Continue Listening card. */
    @SerialName("device_name") val deviceName: String,
    /** Current offset in seconds. Clamped to the live track's duration. */
    @SerialName("position_secs") val positionSecs: Double,
    /** Ordered queue, including the current track at `queue_index`. */
    @SerialName("queue_ids") val queueIds: List<Long>,
    /** Index of `track_id` in `queue_ids`. Clamped into the queue bounds. */
    @SerialName("queue_index") val queueIndex: Long,
    /** Current catalog track id. */
    @SerialName("track_id") val trackId: Long,
    /** Listening profile. Omitted means the invisible default profile (1). */
    @SerialName("profile_id") val profileId: Long? = null
)

@Serializable
data class Playlist(
    val id: Long,
    val name: String,
    @SerialName("track_count") val trackCount: Long,
    val icon: String? = null,
    @SerialName("smart_rules") val smartRules: String? = null
)

@Serializable
data class PlaylistPinsBody(
    /** The full pin set, in pin order. Replaces whatever was pinned before. */
    val ids: List<Long>
)

@Serializable
data class PlaylistPinsResponse(
    /** Pinned playlist ids, in pin order. */
    val ids: List<Long>
)

@Serializable
data class PlaylistTrackEntry(
    @SerialName("entry_id") val entryId: Long,
    @SerialName("track_id") val trackId: Long
)

/**
 * One listening profile. Profiles scope play history and listening stats to
 * a person; the library, playlists and ratings stay shared.
 */
@Serializable
data class Profile(
    val id: Long,
    /** True for profile 1, the default that cannot be deleted. */
    @SerialName("is_default") val isDefault: Boolean,
    val name: String
)

@Serializable
data class ProfileBody(
    /** Display name, 1 to 64 characters. Trimmed server-side. */
    val name: String
)

@Serializable
data class RatingBody(
    /**
     * Id of the event on the client that sent the rating (Wrapped sync).
     * Re-sending an already-recorded id does not add a second history row.
     */
    @SerialName("client_event_id") val clientEventId: String? = null,
    val rating: Long? = null
)

@Serializable
data class RecordPlayBody(
    /**
     * Id of the event on the client that reported the play (Wrapped sync).
     * Re-sending an already-recorded id is a no-op, so sync retries are safe.
     */
    @SerialName("client_event_id") val clientEventId: String? = null,
    /** Optional per-device name the play is attributed to in play history. */
    @SerialName("device_name") val deviceName: String? = null,
    /**
     * Optional seconds actually listened (NER-325). When omitted the row
     * keeps no measured time and statistics estimate it from the track's
     * catalog duration.
     */
    @SerialName("duration_secs") val durationSecs: Long? = null,
    /**
     * Profile the play is attributed to (NER-326). Omitted or unknown ids
     * fall back to the default profile.
     */
    @SerialName("profile_id") val profileId: Long? = null
)

@Serializable
data class RemoveFolderBody(
    @SerialName("root_path") val rootPath: String
)

@Serializable
data class RenameBody(
    @SerialName("new_path") val newPath: String,
    /**
     * Replace a file that already sits at the destination. Default false: a
     * rename onto an existing path is refused instead of clobbering it.
     */
    val overwrite: Boolean? = null
)

@Serializable
data class RenameCheckBody(
    val items: List<RenameCheckItem>
)

@Serializable
data class RenameCheckItem(
    val id: Long,
    @SerialName("new_path") val newPath: String
)

@Serializable
data class RenameCheckResponse(
    val collisions: List<RenameCollision>
)

@Serializable
data class RenameCollision(
    val id: Long,
    @SerialName("new_path") val newPath: String,
    /**
     * Why the destination collides: "exists" — a file already sits there;
     * "duplicate" — another item in the same batch targets it too.
     */
    val reason: String
)

@Serializable
data class ReorderBody(
    val ids: List<Long>
)

@Serializable
data class RescanBody(
    @SerialName("root_path") val rootPath: String? = null,
    /**
     * Legacy requests default to true for add-folder compatibility. Manual
     * Rescan controls send false so they can never resurrect a removed root.
     */
    @SerialName("save_root") val saveRoot: Boolean? = null
)

@Serializable
data class RescanResult(
    val added: Long,
    val failed: Long,
    val failures: List<ScanFailure>,
    val removed: Long,
    /**
     * Legacy rows-written alias: added + updated. It remains present for older
     * desktop/web/Android callers; new clients should use the detailed counts.
     */
    @SerialName("tracks_added") val tracksAdded: Long,
    val updated: Long
)

@Serializable
data class RootScanPref(
    /** Zero is an explicit per-root opt-out. No row means inherit the global. */
    @SerialName("interval_secs") val intervalSecs: Long,
    @SerialName("root_path") val rootPath: String
)

@Serializable
data class ScanFailure(
    val error: String,
    /** The local path or remote URI that could not be read. */
    val path: String
)

@Serializable
data class ScanHistoryResponse(
    /** The TOML default inherited by roots without an explicit preference. */
    @SerialName("global_interval_secs") val globalIntervalSecs: Long,
    @SerialName("root_prefs") val rootPrefs: List<RootScanPref>,
    /** Recent runs, newest first, including running rows and failure details. */
    val runs: List<ScanRun>
)

@Serializable
data class ScanPrefsBody(
    /** Zero explicitly disables this root, even when the global default is on. */
    @SerialName("interval_secs") val intervalSecs: Long,
    @SerialName("root_path") val rootPath: String
)

@Serializable
data class ScanRun(
    val added: Long,
    val failed: Long,
    val failures: List<ScanFailure>,
    val id: Long,
    val removed: Long,
    @SerialName("root_path") val rootPath: String,
    @SerialName("started_at") val startedAt: Long,
    /** `running`, `completed`, or `failed`. */
    val status: String,
    /** `manual`, `startup`, `schedule`, or `retry`. */
    val trigger: String,
    val updated: Long,
    /**
     * A root-level error, if the scan could not complete. Per-file errors are
     * in `failures` instead.
     */
    val error: String? = null,
    @SerialName("finished_at") val finishedAt: Long? = null
)

/** Query parameters for searching MusicBrainz. */
@Serializable
data class SearchQuery(
    val album: String? = null,
    val artist: String? = null,
    @SerialName("duration_secs") val durationSecs: Int? = null,
    val title: String? = null
)

@Serializable
data class SeekBody(
    @SerialName("position_secs") val positionSecs: Float,
    @SerialName("was_playing") val wasPlaying: Boolean
)

@Serializable
data class SmartCreateBody(
    val name: String,
    @SerialName("rules_json") val rulesJson: String
)

@Serializable
data class SmartRulesBody(
    @SerialName("rules_json") val rulesJson: String
)

@Serializable
data class SmartTransformDiffItem(
    @SerialName("new_path") val newPath: String,
    @SerialName("old_path") val oldPath: String,
    val status: SmartTransformEntryStatus,
    @SerialName("track_id") val trackId: Long,
    val detail: String? = null
)

@Serializable
data class SmartTransformDryRunResponse(
    val items: List<SmartTransformDiffItem>
)

@Serializable
enum class SmartTransformEntryStatus {
    @SerialName("pending") PENDING,
    @SerialName("ready") READY,
    @SerialName("noop") NOOP,
    @SerialName("source-missing") SOURCE_MISSING,
    @SerialName("exists") EXISTS,
    @SerialName("duplicate") DUPLICATE,
    @SerialName("catalog-owned") CATALOG_OWNED,
    @SerialName("outside-root") OUTSIDE_ROOT,
    @SerialName("error") ERROR,
    @SerialName("applied") APPLIED,
    @SerialName("unconfirmed") UNCONFIRMED,
    @SerialName("failed") FAILED,
    @SerialName("rolled-back") ROLLED_BACK,
    @SerialName("rollback-failed") ROLLBACK_FAILED
}

@Serializable
data class SmartTransformItem(
    @SerialName("new_path") val newPath: String,
    @SerialName("track_id") val trackId: Long
)

@Serializable
data class SmartTransformManifestDetail(
    @SerialName("created_at") val createdAt: Long,
    val entries: List<SmartTransformManifestEntry>,
    val id: Long,
    val status: SmartTransformManifestStatus,
    @SerialName("rolled_back_at") val rolledBackAt: Long? = null
)

@Serializable
data class SmartTransformManifestEntry(
    val id: Long,
    @SerialName("new_path") val newPath: String,
    @SerialName("old_path") val oldPath: String,
    val status: SmartTransformEntryStatus,
    @SerialName("track_id") val trackId: Long,
    val error: String? = null
)

@Serializable
enum class SmartTransformManifestStatus {
    @SerialName("applying") APPLYING,
    @SerialName("applied") APPLIED,
    @SerialName("partial") PARTIAL,
    @SerialName("unconfirmed") UNCONFIRMED,
    @SerialName("failed") FAILED,
    @SerialName("rolling-back") ROLLING_BACK,
    @SerialName("rolled-back") ROLLED_BACK,
    @SerialName("rollback-failed") ROLLBACK_FAILED
}

@Serializable
data class SmartTransformManifestSummary(
    val applied: Long,
    @SerialName("created_at") val createdAt: Long,
    val failed: Long,
    val id: Long,
    @SerialName("rolled_back") val rolledBack: Long,
    val status: SmartTransformManifestStatus,
    val total: Long,
    val unconfirmed: Long,
    @SerialName("rolled_back_at") val rolledBackAt: Long? = null
)

@Serializable
data class SmartTransformRequest(
    val items: List<SmartTransformItem>
)

@Serializable
data class TokenResponse(
    /**
     * Whether `GET /stream/flac/{token}/{id}` will serve this track's original
     * FLAC — false when `[transcoding] downgrade_flac_to_mp3 = true`.
     */
    val flac: Boolean,
    val token: String,
    /**
     * Whether `GET /stream/wav/{token}/{id}` will serve this track's original
     * WAV — false when `[transcoding] downgrade_wav_to_mp3 = true`.
     */
    val wav: Boolean
)

/** One album's play and listening totals over the window. */
@Serializable
data class TopAlbumStat(
    val album: String,
    @SerialName("album_artist") val albumArtist: String,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long
)

/** One artist's play and listening totals over the window. */
@Serializable
data class TopArtistStat(
    val artist: String,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long
)

/** One track's play and listening totals over the window. */
@Serializable
data class TopTrackStat(
    val album: String,
    val artist: String,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long,
    val title: String,
    @SerialName("track_id") val trackId: Long
)

@Serializable
data class TrackBackupRecord(
    @SerialName("backup_path") val backupPath: String,
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    @SerialName("track_path") val trackPath: String
)

@Serializable
data class TrackIdsBody(
    @SerialName("track_ids") val trackIds: List<Long>
)

/** Stored lyrics for a track, if any. */
@Serializable
data class TrackLyrics(
    val lyrics: String,
    @SerialName("sync_format") val syncFormat: String,
    @SerialName("track_id") val trackId: Long
)

@Serializable
data class TrackMetadata(
    val album: String? = null,
    @SerialName("album_artist") val albumArtist: String? = null,
    val artist: String? = null,
    @SerialName("disc_number") val discNumber: Int? = null,
    @SerialName("duration_secs") val durationSecs: Long? = null,
    val featuring: String? = null,
    val genre: String? = null,
    /** Embedded lyrics text (USLT / UNSYNCEDLYRICS, or synced when available). */
    val lyrics: String? = null,
    /**
     * `"lrc"` when the lyrics text carries `[mm:ss.xx]` timing lines, else
     * `"plain"`. Absent when there are no embedded lyrics.
     */
    @SerialName("lyrics_format") val lyricsFormat: String? = null,
    @SerialName("picture_base64") val pictureBase64: String? = null,
    @SerialName("picture_mime") val pictureMime: String? = null,
    @SerialName("picture_size_bytes") val pictureSizeBytes: Int? = null,
    @SerialName("replaygain_album_gain_db") val replaygainAlbumGainDb: Float? = null,
    @SerialName("replaygain_album_peak") val replaygainAlbumPeak: Float? = null,
    @SerialName("replaygain_track_gain_db") val replaygainTrackGainDb: Float? = null,
    @SerialName("replaygain_track_peak") val replaygainTrackPeak: Float? = null,
    val title: String? = null,
    @SerialName("track_number") val trackNumber: Int? = null,
    val year: Int? = null
)

@Serializable
data class UpdateBody(
    val icon: String? = null,
    val name: String? = null
)

@Serializable
data class UpdateStatusResponse(
    @SerialName("current_version") val currentVersion: String,
    /** `"up_to_date"`, `"update_available"`, or `"check_failed"`. */
    val status: String,
    /**
     * How to apply the update. The server ships as a Docker image, so a
     * running container cannot pull its own replacement image.
     */
    val instructions: String? = null,
    @SerialName("latest_version") val latestVersion: String? = null,
    @SerialName("release_url") val releaseUrl: String? = null
)

@Serializable
data class VolumeBody(
    val level: Float
)

/** One day of the year with listening in it. */
@Serializable
data class WrappedDay(
    @SerialName("day_unix") val dayUnix: Long,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long
)

/** Entities first played inside the year ("new to you"). */
@Serializable
data class WrappedDiscoveries(
    val albums: List<String>,
    val artists: List<String>,
    val genres: List<String>,
    @SerialName("track_count") val trackCount: Long
)

/**
 * One ranked entry for a non-track entity (artist, album, genre, release
 * year, device). `key` is the entity name, the year as a string, or the
 * device name.
 */
@Serializable
data class WrappedEntityStat(
    val key: String,
    val plays: Long,
    val seconds: Long
)

/** One cell of the weekday×hour heatmap, server-local. */
@Serializable
data class WrappedHeatCell(
    val hour: Long,
    @SerialName("listening_secs") val listeningSecs: Long,
    val weekday: Long
)

/** Plays and seconds per hour of day (0–23, server-local) for the year. */
@Serializable
data class WrappedHourBucket(
    val hour: Long,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long
)

/** Rating activity for the year (library-global, not per profile). */
@Serializable
data class WrappedRatings(
    /** Rating events in the year, including clears. */
    val events: Long,
    @SerialName("five_stars") val fiveStars: Long,
    /** Average of the non-NULL ratings given in the year. */
    @SerialName("average_rating") val averageRating: Double? = null
)

/** The full year-end report for one year. */
@Serializable
data class WrappedReport(
    /** Days with plays, oldest first — the daily calendar heatmap. */
    val daily: List<WrappedDay>,
    val devices: List<WrappedEntityStat>,
    val discoveries: WrappedDiscoveries,
    val heatmap: List<WrappedHeatCell>,
    val hours: List<WrappedHourBucket>,
    @SerialName("playlists_created") val playlistsCreated: Long,
    val ratings: WrappedRatings,
    @SerialName("songs_added_to_playlists") val songsAddedToPlaylists: Long,
    val streak: WrappedStreak,
    @SerialName("top_albums") val topAlbums: List<WrappedEntityStat>,
    @SerialName("top_artists") val topArtists: List<WrappedEntityStat>,
    @SerialName("top_genres") val topGenres: List<WrappedEntityStat>,
    @SerialName("top_tracks") val topTracks: List<WrappedTopTrack>,
    @SerialName("top_years") val topYears: List<WrappedEntityStat>,
    val totals: WrappedTotals,
    @SerialName("tracks_added_to_library") val tracksAddedToLibrary: Long,
    val weekdays: List<WrappedWeekdayBucket>,
    /** Weeks with plays, oldest first — the year week-calendar heatmap. */
    val weekly: List<WrappedWeek>,
    val year: Long
)

/** Streak and peak-day facts for the year. */
@Serializable
data class WrappedStreak(
    @SerialName("best_day_secs") val bestDaySecs: Long,
    /** Longest run of consecutive days with at least one play. */
    @SerialName("longest_run_days") val longestRunDays: Long,
    @SerialName("best_day_unix") val bestDayUnix: Long? = null
)

/** One ranked track, resolved to its catalog title and artist. */
@Serializable
data class WrappedTopTrack(
    val plays: Long,
    val seconds: Long,
    @SerialName("track_id") val trackId: Long,
    val artist: String? = null,
    val title: String? = null
)

/** Listening totals for the year. */
@Serializable
data class WrappedTotals(
    @SerialName("distinct_albums") val distinctAlbums: Long,
    @SerialName("distinct_artists") val distinctArtists: Long,
    @SerialName("distinct_tracks") val distinctTracks: Long,
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long
)

/** One (epoch-aligned) week of the year with listening in it. */
@Serializable
data class WrappedWeek(
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long,
    @SerialName("week_unix") val weekUnix: Long
)

/** Plays and seconds per weekday (0 = Sunday … 6 = Saturday, server-local). */
@Serializable
data class WrappedWeekdayBucket(
    @SerialName("listening_secs") val listeningSecs: Long,
    val plays: Long,
    val weekday: Long
)
