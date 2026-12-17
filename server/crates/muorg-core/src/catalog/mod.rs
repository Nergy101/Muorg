mod db;
mod wrapped;

pub use wrapped::{
    get_wrapped_report, WrappedDay, WrappedDiscoveries, WrappedEntityStat, WrappedHeatCell,
    WrappedHourBucket, WrappedRatings, WrappedReport, WrappedStreak, WrappedTopTrack,
    WrappedTotals, WrappedWeek, WrappedWeekdayBucket,
};

pub use db::{
    add_tracks_to_playlist, batch_update_track_metadata, compute_content_hash,
    content_hash_from_parts, count_tracks, create_playlist, create_profile, create_smart_playlist,
    delete_playlist, delete_profile, delete_track, ensure_favorites_playlist,
    find_track_id_by_metadata, gc_deleted_tracks, get_latest_track_backup,
    get_library_stats, get_listening_summary, get_listening_summary_profile,
    get_listening_time_by_week, get_listening_time_by_week_profile, get_play_clock,
    get_play_clock_profile,
    get_playlist_entries, get_playlist_name, get_playlist_pins,
    get_playlist_tracks, get_playlists_for_track, get_top_albums_by_time,
    get_top_albums_by_time_profile, get_top_artists_by_time, get_top_artists_by_time_profile,
    get_top_tracks_by_time, get_top_tracks_by_time_profile, get_track_by_id, get_track_id_by_path,
    get_track_lyrics, get_track_mtime_by_path, get_track_path_and_mtime_by_id,
    get_track_path_by_id,
    list_profiles, load_most_played, load_most_played_profile, load_playlists,
    load_recently_added, load_recently_played, load_recently_played_profile,
    load_roots, load_tracks, load_tracks_paginated, profile_exists, prune_play_history,
    record_play, record_play_event, record_play_profile, record_play_with_duration, record_track_backup,
    refresh_play_history_rollup, refresh_wrapped_rollups,
    remove_playlist_entry_by_id, remove_root, remove_tracks_from_playlist,
    rename_playlist, rename_profile, reorder_playlist_tracks, reorder_playlists, rescan_root,
    resolve_smart_playlist_track_ids, save_roots, scan_and_insert, search_tracks,
    set_playlist_icon, set_playlist_pins, set_smart_playlist_rules, set_track_content_hash,
    set_track_rating, set_track_rating_event, sweep_missing_tracks, tracks_missing_content_hash, update_track_hash,
    get_play_timeline, get_play_timeline_profile, update_track_metadata, update_track_mtime,
    update_track_path, CatalogTrack, ClockBucket, LibraryStats, ListeningSummary, ListeningWeek,
    PlayEvent, Playlist, PlaylistTrackEntry, Profile,
    RootUpsert, ScannedTrack, TopAlbumStat, TopArtistStat, TopTrackStat, TrackBackupRecord,
    TrackLyrics,
    CONTENT_HASH_TAIL_BYTES, DEFAULT_PROFILE_NAME, FAVORITES_PLAYLIST_NAME,
};
use std::path::Path;
use std::sync::Mutex;

pub struct Catalog {
    pub db: Mutex<rusqlite::Connection>,
}

impl Catalog {
    pub fn new(db_path: &Path) -> Result<Self, String> {
        let conn = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
        db::init_schema(&conn)?;
        Ok(Catalog {
            db: Mutex::new(conn),
        })
    }
}
