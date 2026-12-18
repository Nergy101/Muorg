pub(crate) mod db;
mod duplicate;
mod playback;
mod scan;
mod smart_transform;
mod wrapped;

pub use duplicate::{
    plan_duplicate_resolution, resolve_duplicate, unarchive_track, DuplicateFieldChoice,
    DuplicateFileWrite, DuplicateRatingChoice, DuplicateResolveError, DuplicateResolveResponse,
    DuplicateResolutionPlan, DUPLICATE_METADATA_FIELDS,
};

pub use playback::{
    delete_playback_state, get_playback_state, prune_playback_state,
    prune_playback_state_at, put_playback_state, put_playback_state_at,
    PlaybackState, PlaybackStateError, PlaybackStateInput, PLAYBACK_QUEUE_MAX_LEN,
    PLAYBACK_STATE_MAX_AGE_MS,
};

pub use scan::{
    clear_root_scan_pref, due_scan_roots, due_scan_roots_at, get_root_scan_pref,
    get_scan_run, latest_scan_run_for_root, list_root_scan_prefs, list_scan_runs,
    prune_scan_history, prune_scan_history_at, reconcile_interrupted_scan_runs,
    reconcile_stale_scan_runs, reconcile_stale_scan_runs_at, set_root_scan_pref,
    start_scan_run, finish_scan_run, RootScanPref, ScanFailure, ScanReport, ScanRun,
    ScanSummary, RUNNING_ROW_STALE_SECS, SCAN_HISTORY_MAX_AGE_SECS, SCAN_HISTORY_PER_ROOT,
};

pub use smart_transform::{
    begin_smart_transform_rollback, create_smart_transform_manifest,
    finish_smart_transform_apply, finish_smart_transform_rollback,
    get_smart_transform_manifest, list_smart_transform_manifests,
    reconcile_smart_transform_manifest, reconcile_smart_transform_manifests,
    set_smart_transform_entry_status, NewSmartTransformManifestEntry,
    SmartTransformEntryStatus, SmartTransformManifestDetail, SmartTransformManifestEntry,
    SmartTransformManifestStatus, SmartTransformManifestSummary, SmartTransformStorageEvidence,
};

pub use wrapped::{
    get_wrapped_report, WrappedDay, WrappedDiscoveries, WrappedEntityStat, WrappedHeatCell,
    WrappedHourBucket, WrappedRatings, WrappedReport, WrappedStreak, WrappedTopTrack,
    WrappedTotals, WrappedWeek, WrappedWeekdayBucket,
};

pub use db::{
    add_tracks_to_playlist, batch_update_track_metadata, compute_content_hash,
    content_hash_from_parts, count_tracks, create_playlist, create_profile, create_smart_playlist,
    count_pending_purge_tracks, delete_playlist, delete_profile, delete_track,
    ensure_favorites_playlist,
    find_track_id_by_metadata, gc_deleted_tracks, get_latest_track_backup,
    get_library_stats, get_listening_summary, get_listening_summary_profile,
    get_listening_time_by_week, get_listening_time_by_week_profile, get_play_clock,
    get_play_clock_profile,
    get_playlist_entries, get_playlist_name, get_playlist_pins,
    get_playlist_tracks, get_playlists_for_track, get_top_albums_by_time,
    get_top_albums_by_time_profile, get_top_artists_by_time, get_top_artists_by_time_profile,
    get_top_tracks_by_time, get_top_tracks_by_time_profile, get_track_by_id,
    get_track_by_id_including_hidden, get_track_id_by_path,
    get_track_lyrics, get_track_mtime_by_path, get_track_path_and_mtime_by_id,
    get_track_path_and_root_by_id, get_track_path_by_id,
    list_profiles, load_most_played, load_most_played_profile, load_playlists,
    load_recently_added, load_recently_played, load_recently_played_profile,
    load_roots, load_scan_identities, load_tracks, load_tracks_paginated,
    profile_exists, prune_play_history, mtime_nanos_from_parts,
    record_play, record_play_event, record_play_profile, record_play_with_duration, record_track_backup,
    refresh_play_history_rollup, refresh_wrapped_rollups, register_roots_if_new,
    remove_playlist_entry_by_id, remove_root, remove_tracks_from_playlist,
    rename_playlist, rename_profile, reorder_playlist_tracks, reorder_playlists, require_active_root,
    rescan_root, rescan_root_detailed, rescan_root_report,
    resolve_smart_playlist_track_ids, save_roots, scan_and_insert,
    scan_and_insert_detailed, scan_and_insert_report, search_tracks,
    set_playlist_icon, set_playlist_pins,
    set_smart_playlist_rules, set_track_content_hash, set_track_rating, set_track_rating_event,
    sweep_missing_local_tracks, sweep_missing_local_tracks_report, sweep_missing_tracks,
    tracks_missing_content_hash, update_track_hash,
    get_play_timeline, get_play_timeline_profile, update_track_metadata, update_track_mtime,
    update_track_path, update_track_path_checked, CatalogTrack, ClockBucket, LibraryStats,
    ListeningSummary, ListeningWeek,
    PlayEvent, Playlist, PlaylistTrackEntry, Profile,
    RootUpsert, ScanUpsertOutcome, ScannedTrack, TopAlbumStat, TopArtistStat, TopTrackStat,
    TrackBackupRecord, TrackLyrics, TrackScanIdentity,
    CONTENT_HASH_TAIL_BYTES, DEFAULT_PROFILE_NAME, FAVORITES_PLAYLIST_NAME,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static NEXT_MEMORY_CATALOG_ID: AtomicU64 = AtomicU64::new(1);

pub struct Catalog {
    pub db: Mutex<rusqlite::Connection>,
    db_path: PathBuf,
    /// Unique shared-cache URI when the caller requested `:memory:`. The
    /// primary connection keeps this database alive for secondary scanners.
    memory_uri: Option<String>,
}

impl Catalog {
    pub fn new(db_path: &Path) -> Result<Self, String> {
        let memory_uri = if db_path.as_os_str() == ":memory:" {
            let id = NEXT_MEMORY_CATALOG_ID.fetch_add(1, Ordering::Relaxed);
            Some(format!(
                "file:muorg-memory-{}-{id}?mode=memory&cache=shared",
                std::process::id()
            ))
        } else {
            None
        };
        let conn = match &memory_uri {
            Some(uri) => rusqlite::Connection::open_with_flags(
                uri,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
                    | rusqlite::OpenFlags::SQLITE_OPEN_CREATE
                    | rusqlite::OpenFlags::SQLITE_OPEN_URI,
            ),
            None => rusqlite::Connection::open(db_path),
        }
        .map_err(|e| e.to_string())?;
        conn.busy_timeout(Duration::from_secs(30))
            .map_err(|e| e.to_string())?;
        db::init_schema(&conn)?;
        playback::init_schema(&conn)?;
        smart_transform::init_schema(&conn)?;
        scan::init_schema(&conn)?;
        Ok(Catalog {
            db: Mutex::new(conn),
            db_path: db_path.to_path_buf(),
            memory_uri,
        })
    }

    pub fn is_in_memory(&self) -> bool {
        self.memory_uri.is_some()
    }

    /// Open an independent connection for a blocking local scan. File-backed
    /// catalogs use WAL; `:memory:` catalogs use their unique shared-cache URI.
    /// File I/O never requires the primary catalog std mutex, and writers use a
    /// busy timeout. The schema is initialized once by `Catalog::new`.
    pub fn scan_connection(&self) -> Result<rusqlite::Connection, String> {
        let conn = match &self.memory_uri {
            Some(uri) => rusqlite::Connection::open_with_flags(
                uri,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
                    | rusqlite::OpenFlags::SQLITE_OPEN_CREATE
                    | rusqlite::OpenFlags::SQLITE_OPEN_URI,
            ),
            None => rusqlite::Connection::open(&self.db_path),
        }
        .map_err(|e| e.to_string())?;
        conn.busy_timeout(Duration::from_secs(30))
            .map_err(|e| e.to_string())?;
        if self.memory_uri.is_some() {
            conn.execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA synchronous = NORMAL;",
            )
        } else {
            conn.execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;",
            )
        }
        .map_err(|e| e.to_string())?;
        Ok(conn)
    }
}
