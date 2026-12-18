use crate::metadata;
use super::scan::{ScanReport, ScanSummary};
use rusqlite::OptionalExtension;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read as IoRead, Seek, SeekFrom};
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub track_count: i64,
    pub icon: Option<String>,
    pub smart_rules: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CatalogTrack {
    pub id: i64,
    pub path: String,
    pub root_id: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub featuring: Option<String>,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    pub duration_secs: Option<i64>,
    pub format: String,
    pub mtime_secs: i64,
    pub has_cover: bool,
    pub rating: Option<i64>,
    pub play_count: i64,
    pub last_played_at: Option<i64>,
    /// Set only for the explicit duplicate-resolution archive. The file stays
    /// at `path`; `deleted_at` hides the row from all existing library reads.
    pub archived_at: Option<i64>,
    /// Soft-deletion marker. Archived rows carry both markers so GC can tell
    /// them apart from ordinary deleted rows and never purge them.
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TrackBackupRecord {
    pub id: i64,
    pub track_path: String,
    pub backup_path: String,
    pub created_at: i64,
}


const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS roots (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    added_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tracks (
    id INTEGER PRIMARY KEY,
    root_id INTEGER NOT NULL REFERENCES roots(id),
    path TEXT NOT NULL,
    title TEXT,
    artist TEXT,
    album TEXT,
    album_artist TEXT,
    year INTEGER,
    genre TEXT,
    track_number INTEGER,
    disc_number INTEGER,
    duration_secs INTEGER,
    format TEXT NOT NULL,
    mtime_secs INTEGER NOT NULL,
    UNIQUE(root_id, path)
);
CREATE INDEX IF NOT EXISTS idx_tracks_root ON tracks(root_id);
CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album);
CREATE TABLE IF NOT EXISTS playlists (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS playlist_tracks (
    id INTEGER PRIMARY KEY,
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    position INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_playlist_tracks_playlist ON playlist_tracks(playlist_id);
CREATE TABLE IF NOT EXISTS track_backups (
    id INTEGER PRIMARY KEY,
    track_path TEXT NOT NULL,
    backup_path TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_track_backups_track_path ON track_backups(track_path);
CREATE TABLE IF NOT EXISTS profiles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS play_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    played_at INTEGER NOT NULL,
    duration_played INTEGER
);
CREATE INDEX IF NOT EXISTS idx_play_history_track ON play_history(track_id);
CREATE INDEX IF NOT EXISTS idx_play_history_played ON play_history(played_at);
CREATE TABLE IF NOT EXISTS play_history_daily (
    day_unix INTEGER PRIMARY KEY,
    plays INTEGER NOT NULL,
    listening_secs INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS play_history_daily_profiles (
    day_unix INTEGER NOT NULL,
    profile_id INTEGER NOT NULL DEFAULT 1,
    plays INTEGER NOT NULL,
    listening_secs INTEGER NOT NULL,
    PRIMARY KEY (day_unix, profile_id)
);
-- Wrapped (2027+): durable rollups that survive prune_play_history, so a
-- year-end reel can be computed years later. All per-profile; all-profiles
-- queries sum over the profile rows. Written incrementally by the record paths.
CREATE TABLE IF NOT EXISTS play_history_weekly_profiles (
    week_unix INTEGER NOT NULL,
    profile_id INTEGER NOT NULL DEFAULT 1,
    plays INTEGER NOT NULL,
    listening_secs INTEGER NOT NULL,
    PRIMARY KEY (week_unix, profile_id)
);
CREATE TABLE IF NOT EXISTS play_hour_year_profiles (
    year INTEGER NOT NULL,
    profile_id INTEGER NOT NULL DEFAULT 1,
    weekday INTEGER NOT NULL,
    hour INTEGER NOT NULL,
    plays INTEGER NOT NULL,
    listening_secs INTEGER NOT NULL,
    PRIMARY KEY (year, profile_id, weekday, hour)
);
CREATE TABLE IF NOT EXISTS play_rollup_entities (
    month_unix INTEGER NOT NULL,
    profile_id INTEGER NOT NULL DEFAULT 1,
    entity_type TEXT NOT NULL,
    entity_key TEXT NOT NULL,
    seconds INTEGER NOT NULL,
    plays INTEGER NOT NULL,
    PRIMARY KEY (month_unix, profile_id, entity_type, entity_key)
);
CREATE INDEX IF NOT EXISTS idx_play_rollup_entities_lookup ON play_rollup_entities(entity_type, entity_key);
CREATE TABLE IF NOT EXISTS discoveries (
    profile_id INTEGER NOT NULL DEFAULT 1,
    entity_type TEXT NOT NULL,
    entity_key TEXT NOT NULL,
    first_played_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, entity_type, entity_key)
);
CREATE TABLE IF NOT EXISTS rating_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    rating INTEGER,
    rated_at INTEGER NOT NULL,
    client_event_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_rating_history_track ON rating_history(track_id);
CREATE INDEX IF NOT EXISTS idx_rating_history_rated ON rating_history(rated_at);
CREATE UNIQUE INDEX IF NOT EXISTS idx_rating_history_client_event ON rating_history(client_event_id);
";

fn schema_has_column(
    conn: &rusqlite::Connection,
    table: &str,
    column: &str,
) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({})", table))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?;
    for row in rows {
        if row.map_err(|e| e.to_string())? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// SQL suffix for writes that must affect only live catalog rows. Keep the
/// column checks for databases opened before either lifecycle marker existed.
fn live_track_filter(conn: &rusqlite::Connection) -> Result<String, String> {
    let mut conditions = Vec::new();
    if schema_has_column(conn, "tracks", "deleted_at")? {
        conditions.push("deleted_at IS NULL");
    }
    if schema_has_column(conn, "tracks", "archived_at")? {
        conditions.push("archived_at IS NULL");
    }
    Ok(if conditions.is_empty() {
        String::new()
    } else {
        format!(" AND {}", conditions.join(" AND "))
    })
}

pub fn init_schema(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch("PRAGMA foreign_keys = ON;").map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA journal_mode = WAL;").map_err(|e| e.to_string())?;
    conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    if !schema_has_column(conn, "tracks", "has_cover")? {
        conn.execute(
            "ALTER TABLE tracks ADD COLUMN has_cover INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "featuring")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN featuring TEXT", [])
            .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "content_hash")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN content_hash TEXT", [])
            .map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_tracks_content_hash ON tracks(content_hash);",
        )
        .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "deleted_at")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN deleted_at INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    // Explicit duplicate-resolution archive is distinct from ordinary soft
    // deletion: both markers hide the row, but only deleted_at without
    // archived_at is eligible for the 30-day GC and manual purge.
    if !schema_has_column(conn, "tracks", "archived_at")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN archived_at INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tracks_archived ON tracks(archived_at);",
    )
    .map_err(|e| e.to_string())?;
    if !schema_has_column(conn, "roots", "deleted_at")? {
        conn.execute("ALTER TABLE roots ADD COLUMN deleted_at INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "rating")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN rating INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "playlists", "icon")? {
        conn.execute("ALTER TABLE playlists ADD COLUMN icon TEXT", [])
            .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "play_count")? {
        conn.execute(
            "ALTER TABLE tracks ADD COLUMN play_count INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "last_played_at")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN last_played_at INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "tracks", "created_at")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN created_at INTEGER", [])
            .map_err(|e| e.to_string())?;
        // Backfill from mtime so recently-added ordering works for existing libraries
        conn.execute(
            "UPDATE tracks SET created_at = COALESCE(created_at, mtime_secs) WHERE created_at IS NULL",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "playlists", "smart_rules")? {
        conn.execute("ALTER TABLE playlists ADD COLUMN smart_rules TEXT", [])
            .map_err(|e| e.to_string())?;
    }
    if !schema_has_column(conn, "playlists", "sort_order")? {
        conn.execute(
            "ALTER TABLE playlists ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute_batch(
            "UPDATE playlists SET sort_order = (
                SELECT COUNT(*) FROM playlists p2 WHERE p2.created_at < playlists.created_at
            )",
        )
        .map_err(|e| e.to_string())?;
    }
    // Which device a play was recorded from (Q19: per-device "device name").
    if !schema_has_column(conn, "play_history", "device_name")? {
        conn.execute("ALTER TABLE play_history ADD COLUMN device_name TEXT", [])
            .map_err(|e| e.to_string())?;
    }
    // Seconds actually listened per play (NER-325). NULL when the client did
    // not report it; statistics then estimate from the track's catalog duration.
    if !schema_has_column(conn, "play_history", "duration_played")? {
        conn.execute("ALTER TABLE play_history ADD COLUMN duration_played INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    // Profiles (NER-326): optional per-person scoping of play history and
    // listening stats. Profile 1 always exists and is the default; while it is
    // the only one, clients hide every trace of profiles.
    conn.execute_batch("INSERT OR IGNORE INTO profiles (id, name, created_at) VALUES (1, 'You', 0)")
        .map_err(|e| e.to_string())?;
    if !schema_has_column(conn, "play_history", "profile_id")? {
        conn.execute(
            "ALTER TABLE play_history ADD COLUMN profile_id INTEGER NOT NULL DEFAULT 1",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_play_history_profile ON play_history(profile_id);",
        )
        .map_err(|e| e.to_string())?;
        // Seed the per-profile rollup from the aggregate one: every play that
        // pre-dates profiles belongs to profile 1.
        conn.execute_batch(
            "INSERT OR IGNORE INTO play_history_daily_profiles
                 (day_unix, profile_id, plays, listening_secs)
             SELECT day_unix, 1, plays, listening_secs FROM play_history_daily;",
        )
        .map_err(|e| e.to_string())?;
    }
    // Id of the play event on the client that reported it (Wrapped sync), so
    // re-sent events dedup instead of double-counting. NULL for plays that
    // pre-date the column; NULLs are distinct under the unique index.
    if !schema_has_column(conn, "play_history", "client_event_id")? {
        conn.execute("ALTER TABLE play_history ADD COLUMN client_event_id TEXT", [])
            .map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_play_history_client_event ON play_history(client_event_id);",
        )
        .map_err(|e| e.to_string())?;
    }
    // When a track was added to a playlist (Wrapped: playlist activity).
    if !schema_has_column(conn, "playlist_tracks", "added_at")? {
        conn.execute("ALTER TABLE playlist_tracks ADD COLUMN added_at INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    // Id of the rating event on the client that sent it (Wrapped sync), so
    // re-sent events dedup in rating_history. NULLs are distinct.
    if !schema_has_column(conn, "rating_history", "client_event_id")? {
        conn.execute("ALTER TABLE rating_history ADD COLUMN client_event_id TEXT", [])
            .map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_rating_history_client_event ON rating_history(client_event_id);",
        )
        .map_err(|e| e.to_string())?;
    }
    // Seed the daily rollup from existing history so the weekly listening
    // graph has a past before the table existed. Going forward, record_play
    // keeps the rollup per play; refresh_play_history_rollup() can re-run this.
    refresh_play_history_rollup(conn)?;
    // Same for the Wrapped rollups (2027+): hour-of-day, weekday, heatmap and
    // entity stats only existed from the feature on, so backfill them from the
    // raw rows that are still around.
    refresh_wrapped_rollups(conn)?;
    // File size at scan time, so suffix-based move detection can require it.
    if !schema_has_column(conn, "tracks", "file_size")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN file_size INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    // Full Unix-epoch mtime in nanoseconds. NULL on legacy rows deliberately
    // disables the unchanged-file fast path until one detailed scan refreshes
    // it; mtime_secs remains for cover/cache and older caller compatibility.
    if !schema_has_column(conn, "tracks", "mtime_nanos")? {
        conn.execute("ALTER TABLE tracks ADD COLUMN mtime_nanos INTEGER", [])
            .map_err(|e| e.to_string())?;
    }
    // Server-side playlist pins (Q24), one row per pinned playlist.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS playlist_pins (
            playlist_id INTEGER PRIMARY KEY REFERENCES playlists(id) ON DELETE CASCADE,
            position INTEGER NOT NULL
        );",
    )
    .map_err(|e| e.to_string())?;
    // Embedded lyrics, written during a scan and served back to clients.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS track_lyrics (
            track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
            lyrics TEXT NOT NULL,
            sync_format TEXT NOT NULL DEFAULT 'plain',
            updated_at INTEGER
        );",
    )
    .map_err(|e| e.to_string())?;
    let fts_needs_setup: bool = conn
        .query_row(
            "SELECT v FROM fts_tracks_config WHERE k = 'content'",
            [],
            |r| r.get::<_, String>(0),
        )
        .map(|v| v == "tracks")
        .unwrap_or(true);

    if fts_needs_setup {
        let _ = conn.execute_batch(
            "DROP TABLE IF EXISTS fts_tracks;
             DROP TRIGGER IF EXISTS tracks_ai;
             DROP TRIGGER IF EXISTS tracks_au;
             DROP TRIGGER IF EXISTS tracks_ad;",
        );

        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS fts_tracks USING fts5(
                 title, artist, album, album_artist, genre,
                 tokenize='unicode61 remove_diacritics 1'
             );
             CREATE TRIGGER IF NOT EXISTS tracks_ai AFTER INSERT ON tracks BEGIN
                 INSERT INTO fts_tracks(rowid, title, artist, album, album_artist, genre)
                 VALUES(new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
             END;
             CREATE TRIGGER IF NOT EXISTS tracks_au
                 AFTER UPDATE OF title, artist, album, album_artist, genre ON tracks BEGIN
                 DELETE FROM fts_tracks WHERE rowid = old.id;
                 INSERT INTO fts_tracks(rowid, title, artist, album, album_artist, genre)
                 VALUES(new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
             END;
             CREATE TRIGGER IF NOT EXISTS tracks_ad AFTER DELETE ON tracks BEGIN
                 DELETE FROM fts_tracks WHERE rowid = old.id;
             END;",
        )
        .map_err(|e| e.to_string())?;

        conn.execute_batch(
            "INSERT INTO fts_tracks(rowid, title, artist, album, album_artist, genre)
             SELECT id, title, artist, album, album_artist, genre
             FROM tracks WHERE deleted_at IS NULL AND archived_at IS NULL",
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Number of trailing bytes of a track that feed the content hash.
pub const CONTENT_HASH_TAIL_BYTES: u64 = 65_536;

/// Content hash from its two inputs: the total size and the last
/// [`CONTENT_HASH_TAIL_BYTES`] bytes (fewer for a shorter file).
///
/// Split out of [`compute_content_hash`] so sources without a local file —
/// object storage — produce byte-identical hashes, which is what makes
/// hash-based move detection work across backends.
pub fn content_hash_from_parts(file_size: u64, tail: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(file_size.to_le_bytes());
    hasher.update(tail);
    hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn compute_content_hash(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let file_size = file.metadata().map_err(|e| e.to_string())?.len();
    let offset = file_size.saturating_sub(CONTENT_HASH_TAIL_BYTES);
    file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(CONTENT_HASH_TAIL_BYTES as usize);
    file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(content_hash_from_parts(file_size, &buf))
}

pub fn update_track_hash(
    conn: &rusqlite::Connection,
    path: &str,
    hash: &str,
) -> Result<(), String> {
    conn.execute(
        "UPDATE tracks SET content_hash = ?1 WHERE path = ?2",
        rusqlite::params![hash, path],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// `(id, path)` of up to `limit` tracks with no content hash and an id greater
/// than `after_id`, ordered by id. The startup backfill walks the table with
/// this cursor: a row whose file is missing keeps its NULL hash but is not
/// revisited, so the walk always terminates. Archived rows are included so an
/// existing file can be hashed without changing its path or lifecycle markers.
pub fn tracks_missing_content_hash(
    conn: &rusqlite::Connection,
    after_id: i64,
    limit: i64,
) -> Result<Vec<(i64, String)>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, path FROM tracks \
             WHERE content_hash IS NULL AND id > ?1 \
             ORDER BY id LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![after_id, limit], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Set a track's content hash by row id, but only while it is still missing —
/// a concurrent scan may have computed it first, and that value wins.
pub fn set_track_content_hash(
    conn: &rusqlite::Connection,
    id: i64,
    hash: &str,
) -> Result<(), String> {
    conn.execute(
        "UPDATE tracks SET content_hash = ?1 WHERE id = ?2 AND content_hash IS NULL",
        rusqlite::params![hash, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Number of ordinary soft-deleted rows awaiting purge. Archived duplicates
/// are permanent tombstones until unarchived, not pending-purge work. Older
/// schemas without lifecycle columns simply report no collectible rows.
pub fn count_pending_purge_tracks(conn: &rusqlite::Connection) -> Result<i64, String> {
    if !schema_has_column(conn, "tracks", "deleted_at")? {
        return Ok(0);
    }
    let archived_filter = if schema_has_column(conn, "tracks", "archived_at")? {
        " AND archived_at IS NULL"
    } else {
        ""
    };
    conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM tracks \
             WHERE deleted_at IS NOT NULL{archived_filter}"
        ),
        [],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

/// Purge ordinary soft-deleted rows. Explicitly archived duplicates are
/// permanent catalog tombstones until unarchived: neither this 30-day GC nor
/// the immediate admin purge may remove them or their preserved file path.
pub fn gc_deleted_tracks(
    conn: &rusqlite::Connection,
    older_than_secs: i64,
) -> Result<(), String> {
    let cutoff = now_secs()? - older_than_secs;
    let archived_filter = if schema_has_column(conn, "tracks", "archived_at")? {
        " AND archived_at IS NULL"
    } else {
        ""
    };
    conn.execute(
        &format!(
            "DELETE FROM tracks \
             WHERE deleted_at IS NOT NULL AND deleted_at < ?1{archived_filter}"
        ),
        [cutoff],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM roots \
         WHERE deleted_at IS NOT NULL AND deleted_at < ?1 \
         AND id NOT IN (SELECT DISTINCT root_id FROM tracks)",
        [cutoff],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn now_secs() -> Result<i64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .map_err(|_| "time error".to_string())
}

/// Prove that a root is registered and has not been removed. Scheduled and
/// retry scans call this before creating a run or writing any catalog rows.
pub fn require_active_root(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<(), String> {
    if schema_has_column(conn, "roots", "deleted_at")? {
        let deleted_at: Option<Option<i64>> = conn
            .query_row(
                "SELECT deleted_at FROM roots WHERE path = ?1",
                [root_path],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match deleted_at {
            None => Err("library root is not registered".to_string()),
            Some(Some(_)) => Err("library root was removed".to_string()),
            Some(None) => Ok(()),
        }
    } else {
        let exists: i64 = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM roots WHERE path = ?1)",
                [root_path],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if exists == 0 {
            Err("library root is not registered".to_string())
        } else {
            Ok(())
        }
    }
}

fn require_active_root_id(
    conn: &rusqlite::Connection,
    root_id: i64,
    roots_deleted_at_col: bool,
) -> Result<(), String> {
    let active: i64 = if roots_deleted_at_col {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE id = ?1 AND deleted_at IS NULL)",
            [root_id],
            |row| row.get(0),
        )
    } else {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE id = ?1)",
            [root_id],
            |row| row.get(0),
        )
    }
    .map_err(|e| e.to_string())?;
    if active == 0 {
        Err("library root was removed".to_string())
    } else {
        Ok(())
    }
}

/// Manual add-folder intentionally upserts and may resurrect a removed root.
pub fn save_roots(conn: &rusqlite::Connection, paths: &[String]) -> Result<(), String> {
    let now = now_secs()?;
    let mut stmt = conn
        .prepare(
            "INSERT INTO roots (path, added_at) VALUES (?1, ?2) \
             ON CONFLICT(path) DO UPDATE SET deleted_at = NULL, added_at = excluded.added_at",
        )
        .map_err(|e| e.to_string())?;
    for p in paths {
        stmt.execute(rusqlite::params![p, now])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Startup registration is insert-if-new: configured roots that a user already
/// removed stay removed, and existing roots keep their original `added_at`.
pub fn register_roots_if_new(
    conn: &rusqlite::Connection,
    paths: &[String],
) -> Result<(), String> {
    let now = now_secs()?;
    let mut stmt = conn
        .prepare(
            "INSERT INTO roots (path, added_at) VALUES (?1, ?2) \
             ON CONFLICT(path) DO NOTHING",
        )
        .map_err(|e| e.to_string())?;
    for path in paths {
        stmt.execute(rusqlite::params![path, now])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn load_roots(conn: &rusqlite::Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT path FROM roots WHERE deleted_at IS NULL ORDER BY added_at")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn load_tracks(conn: &rusqlite::Connection) -> Result<Vec<CatalogTrack>, String> {
    load_tracks_filtered(conn, None, None)
}

pub fn count_tracks(conn: &rusqlite::Connection) -> Result<i64, String> {
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
    let mut conditions = Vec::new();
    if deleted_at_col { conditions.push("deleted_at IS NULL"); }
    if archived_at_col { conditions.push("archived_at IS NULL"); }
    let filter = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    conn.query_row(&format!("SELECT COUNT(*) FROM tracks{filter}"), [], |r| r.get(0))
        .map_err(|e| e.to_string())
}

pub fn load_tracks_paginated(
    conn: &rusqlite::Connection,
    offset: i64,
    limit: i64,
) -> Result<(Vec<CatalogTrack>, i64), String> {
    let total = count_tracks(conn)?;
    let limit = limit.clamp(1, 5000);
    let offset = offset.max(0);
    let tracks = load_tracks_filtered(conn, None, Some((limit, offset)))?;
    Ok((tracks, total))
}

pub fn get_track_by_id(conn: &rusqlite::Connection, id: i64) -> Result<Option<CatalogTrack>, String> {
    let tracks = load_tracks_filtered(conn, Some(&[id]), None)?;
    Ok(tracks.into_iter().next())
}

/// Load a row even when soft-deleted or archived. This is only for explicit
/// archive management and resolve responses; normal library reads must use
/// [`get_track_by_id`] so hidden rows stay hidden.
pub fn get_track_by_id_including_hidden(
    conn: &rusqlite::Connection,
    id: i64,
) -> Result<Option<CatalogTrack>, String> {
    let tracks = load_tracks_filtered_mode(conn, Some(&[id]), None, true)?;
    Ok(tracks.into_iter().next())
}

pub fn get_track_path_by_id(conn: &rusqlite::Connection, id: i64) -> Result<Option<String>, String> {
    let result = conn.query_row(
        "SELECT path FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
        [id],
        |r| r.get::<_, String>(0),
    );
    match result {
        Ok(path) => Ok(Some(path)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Resolve a live track together with the root that must contain any Smart
/// Transform destination. Keeping the root lookup in the catalog avoids
/// trusting a client-supplied path or choosing an unrelated configured root.
pub fn get_track_path_and_root_by_id(
    conn: &rusqlite::Connection,
    id: i64,
) -> Result<Option<(String, String)>, String> {
    let result = conn.query_row(
        "SELECT t.path, r.path FROM tracks t
         JOIN roots r ON r.id = t.root_id
         WHERE t.id = ?1 AND t.deleted_at IS NULL AND t.archived_at IS NULL",
        [id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    );
    match result {
        Ok(row) => Ok(Some(row)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Hard-delete one track row. Playlist entries, play history and lyrics
/// cascade via their `ON DELETE CASCADE` foreign keys; backup records are
/// keyed by path rather than id, so they are removed explicitly. Returns
/// whether a live row was deleted.
pub fn delete_track(conn: &rusqlite::Connection, id: i64) -> Result<bool, String> {
    if let Some(path) = get_track_path_by_id(conn, id)? {
        conn.execute("DELETE FROM track_backups WHERE track_path = ?1", [&path])
            .map_err(|e| e.to_string())?;
    }
    let removed = conn
        .execute(
            "DELETE FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
            [id],
        )
        .map_err(|e| e.to_string())?;
    Ok(removed > 0)
}

/// The id of the track row at `path`, if any. Soft-deleted rows count: the
/// `UNIQUE(root_id, path)` constraint covers them, so a rename onto a path any
/// row still holds would fail the catalog update after the file already moved.
pub fn get_track_id_by_path(conn: &rusqlite::Connection, path: &str) -> Result<Option<i64>, String> {
    let result = conn.query_row(
        "SELECT id FROM tracks WHERE path = ?1",
        [path],
        |r| r.get::<_, i64>(0),
    );
    match result {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Resolve a track in this library by metadata: title + artist, ranked by
/// album agreement and then duration closeness. Track ids are per-database,
/// so a caller holding a track id from a *different* library (e.g. the online
/// account) cannot use the id here — it would miss or hit the wrong file.
/// Returns the best matching live track id, if any.
pub fn find_track_id_by_metadata(
    conn: &rusqlite::Connection,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: Option<i64>,
) -> Result<Option<i64>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, album, duration_secs FROM tracks
             WHERE deleted_at IS NULL AND archived_at IS NULL
               AND lower(title) = lower(?1)
               AND lower(coalesce(artist, '')) = lower(?2)",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([title, artist], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut best: Option<(i64, i64)> = None;
    for row in rows {
        let (id, row_album, row_dur) = row.map_err(|e| e.to_string())?;
        let album_rank = match album {
            Some(a) if row_album.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(a)) => 0,
            _ => 1,
        };
        let dur_rank = match (duration_secs, row_dur) {
            (Some(want), Some(got)) => (want - got).abs(),
            _ => 0,
        };
        let rank = album_rank * 1_000_000 + dur_rank;
        if best.as_ref().is_none_or(|(r, _)| rank < *r) {
            best = Some((rank, id));
        }
    }
    Ok(best.map(|(_, id)| id))
}

/// `(path, mtime_secs)` for a live track. Lets callers that need both avoid a
/// second query — the cover cache keys on `mtime_secs`.
pub fn get_track_path_and_mtime_by_id(
    conn: &rusqlite::Connection,
    id: i64,
) -> Result<Option<(String, i64)>, String> {
    let result = conn.query_row(
        "SELECT path, mtime_secs FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
        [id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    );
    match result {
        Ok(row) => Ok(Some(row)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// `mtime_secs` of a live track by path; `None` when absent or soft-deleted.
pub fn get_track_mtime_by_path(
    conn: &rusqlite::Connection,
    path: &str,
) -> Result<Option<i64>, String> {
    let result = conn.query_row(
        "SELECT mtime_secs FROM tracks WHERE path = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
        [path],
        |r| r.get::<_, i64>(0),
    );
    match result {
        Ok(mtime) => Ok(Some(mtime)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn update_track_mtime(
    conn: &rusqlite::Connection,
    path: &str,
    mtime_secs: i64,
) -> Result<(), String> {
    if schema_has_column(conn, "tracks", "mtime_nanos")? {
        conn.execute(
            "UPDATE tracks SET mtime_secs = ?1, mtime_nanos = NULL WHERE path = ?2",
            rusqlite::params![mtime_secs, path],
        )
    } else {
        conn.execute(
            "UPDATE tracks SET mtime_secs = ?1 WHERE path = ?2",
            rusqlite::params![mtime_secs, path],
        )
    }
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn load_tracks_filtered(
    conn: &rusqlite::Connection,
    id_order: Option<&[i64]>,
    pagination: Option<(i64, i64)>,
) -> Result<Vec<CatalogTrack>, String> {
    load_tracks_filtered_mode(conn, id_order, pagination, false)
}

fn load_tracks_filtered_mode(
    conn: &rusqlite::Connection,
    id_order: Option<&[i64]>,
    pagination: Option<(i64, i64)>, // (limit, offset)
    include_hidden: bool,
) -> Result<Vec<CatalogTrack>, String> {
    let has_cover_col = schema_has_column(conn, "tracks", "has_cover")?;
    let featuring_col = schema_has_column(conn, "tracks", "featuring")?;
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
    let rating_col = schema_has_column(conn, "tracks", "rating")?;
    let play_count_col = schema_has_column(conn, "tracks", "play_count")?;
    let last_played_at_col = schema_has_column(conn, "tracks", "last_played_at")?;

    let mut cols: Vec<&str> = Vec::with_capacity(22);
    cols.extend_from_slice(&["id", "path", "root_id", "title", "artist", "album", "album_artist"]);
    let feat_idx: Option<usize> = if featuring_col {
        let i = cols.len(); cols.push("featuring"); Some(i)
    } else { None };
    cols.extend_from_slice(&["year", "genre", "track_number", "disc_number", "duration_secs", "format", "mtime_secs"]);
    let cover_idx: Option<usize> = if has_cover_col {
        let i = cols.len(); cols.push("has_cover"); Some(i)
    } else { None };
    let rating_idx: Option<usize> = if rating_col {
        let i = cols.len(); cols.push("rating"); Some(i)
    } else { None };
    let play_count_idx: Option<usize> = if play_count_col {
        let i = cols.len(); cols.push("play_count"); Some(i)
    } else { None };
    let last_played_idx: Option<usize> = if last_played_at_col {
        let i = cols.len(); cols.push("last_played_at"); Some(i)
    } else { None };
    let archived_idx: Option<usize> = if archived_at_col {
        let i = cols.len(); cols.push("archived_at"); Some(i)
    } else { None };
    let deleted_idx: Option<usize> = if deleted_at_col {
        let i = cols.len(); cols.push("deleted_at"); Some(i)
    } else { None };

    let year_base: usize = if featuring_col { 8 } else { 7 };

    let mut hidden_conditions = Vec::new();
    if !include_hidden {
        if deleted_at_col { hidden_conditions.push("deleted_at IS NULL"); }
        if archived_at_col { hidden_conditions.push("archived_at IS NULL"); }
    }
    let where_filter = if hidden_conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", hidden_conditions.join(" AND "))
    };
    let and_filter = if hidden_conditions.is_empty() {
        String::new()
    } else {
        format!(" AND {}", hidden_conditions.join(" AND "))
    };

    let mut sql = match id_order {
        None => {
            format!(
                "SELECT {} FROM tracks{} ORDER BY artist, album, track_number, title, id",
                cols.join(", "), where_filter
            )
        }
        Some(ids) => {
            let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            format!(
                "SELECT {} FROM tracks WHERE id IN ({}){}",
                cols.join(", "), placeholders, and_filter
            )
        }
    };
    if let Some((limit, offset)) = pagination {
        sql.push_str(&format!(" LIMIT {limit} OFFSET {offset}"));
    }

    let map_row = move |r: &rusqlite::Row| {
        let featuring = feat_idx.and_then(|i| r.get::<_, Option<String>>(i).ok().flatten());
        let has_cover = cover_idx
            .and_then(|i| r.get::<_, i64>(i).ok())
            .map(|n| n != 0)
            .unwrap_or(false);
        let rating = rating_idx.and_then(|i| r.get::<_, Option<i64>>(i).ok().flatten());
        let play_count = play_count_idx
            .and_then(|i| r.get::<_, i64>(i).ok())
            .unwrap_or(0);
        let last_played_at = last_played_idx.and_then(|i| r.get::<_, Option<i64>>(i).ok().flatten());
        let archived_at = archived_idx.and_then(|i| r.get::<_, Option<i64>>(i).ok().flatten());
        let deleted_at = deleted_idx.and_then(|i| r.get::<_, Option<i64>>(i).ok().flatten());
        Ok(CatalogTrack {
            id: r.get(0)?,
            path: r.get(1)?,
            root_id: r.get(2)?,
            title: r.get(3)?,
            artist: r.get(4)?,
            album: r.get(5)?,
            album_artist: r.get(6)?,
            featuring,
            year: r.get(year_base)?,
            genre: r.get(year_base + 1)?,
            track_number: r.get(year_base + 2)?,
            disc_number: r.get(year_base + 3)?,
            duration_secs: r.get(year_base + 4)?,
            format: r.get(year_base + 5)?,
            mtime_secs: r.get(year_base + 6)?,
            has_cover,
            rating,
            play_count,
            last_played_at,
            archived_at,
            deleted_at,
        })
    };

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = match id_order {
        None => stmt.query_map([], map_row).map_err(|e| e.to_string())?,
        Some(ids) => {
            let params: Vec<rusqlite::types::Value> =
                ids.iter().map(|&id| rusqlite::types::Value::Integer(id)).collect();
            stmt.query_map(rusqlite::params_from_iter(params.iter()), map_row)
                .map_err(|e| e.to_string())?
        }
    };

    let mut out: Vec<CatalogTrack> = rows
        .filter_map(|r| r.ok())
        .collect();

    if let Some(ids) = id_order {
        let pos: std::collections::HashMap<i64, usize> =
            ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        out.sort_by_key(|t| pos.get(&t.id).copied().unwrap_or(usize::MAX));
    }

    Ok(out)
}

fn format_from_path(path: &Path) -> Option<&'static str> {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(metadata::format_from_ext)
        .map(metadata::AudioFormat::as_str)
}

/// The row-level result used by detailed scans. `Skipped` is used for an
/// archived row (which must stay hidden) or an update suppressed by a lifecycle
/// filter; unchanged files are normally filtered before reaching the upsert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanUpsertOutcome {
    Inserted,
    Updated,
    Skipped,
}

/// One track as observed by a scanner, ready to be upserted.
pub struct ScannedTrack<'a> {
    /// Local absolute path or `remote://` URI, stored verbatim.
    pub path: &'a str,
    /// `"mp3"`, `"flac"` or `"wav"`.
    pub format: &'a str,
    pub mtime_secs: i64,
    pub content_hash: Option<&'a str>,
    /// File size in bytes at scan time. Move detection's suffix fallback
    /// requires it to match, so a same-named file of a different size is
    /// never mistaken for a move.
    pub file_size: Option<i64>,
    /// Carried explicitly rather than derived from `meta` so scanners can drop
    /// large embedded pictures before batching rows.
    pub has_cover: bool,
    pub meta: &'a metadata::TrackMetadata,
}

/// The persisted identity used to avoid re-reading an unchanged file. New
/// rows store full Unix-epoch nanoseconds in `mtime_nanos`; NULL means legacy
/// and never qualifies for the fast path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackScanIdentity {
    pub mtime_secs: i64,
    pub mtime_nanos: Option<i64>,
    pub file_size: Option<i64>,
}

impl TrackScanIdentity {
    pub fn matches(
        &self,
        mtime_secs: i64,
        mtime_nanos: Option<i64>,
        file_size: i64,
    ) -> bool {
        self.mtime_secs == mtime_secs
            && self.mtime_nanos.is_some()
            && self.mtime_nanos == mtime_nanos
            && self.file_size == Some(file_size)
    }
}

pub fn mtime_nanos_from_parts(seconds: i64, subsecond_nanos: u32) -> Option<i64> {
    seconds
        .checked_mul(1_000_000_000)
        .and_then(|nanos| nanos.checked_add(i64::from(subsecond_nanos)))
}

fn load_scan_identities_for_root(
    conn: &rusqlite::Connection,
    root_id: i64,
    deleted_at_col: bool,
    archived_at_col: bool,
    file_size_col: bool,
    mtime_nanos_col: bool,
) -> Result<HashMap<String, TrackScanIdentity>, String> {
    let mut conditions = vec!["root_id = ?1".to_string()];
    if deleted_at_col {
        conditions.push("deleted_at IS NULL".to_string());
    }
    if archived_at_col {
        conditions.push("archived_at IS NULL".to_string());
    }
    let size_expr = if file_size_col { "file_size" } else { "NULL" };
    let nanos_expr = if mtime_nanos_col {
        "mtime_nanos"
    } else {
        "NULL"
    };
    let sql = format!(
        "SELECT path, mtime_secs, {nanos_expr}, {size_expr} FROM tracks \
         WHERE {}",
        conditions.join(" AND ")
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([root_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                TrackScanIdentity {
                    mtime_secs: row.get(1)?,
                    mtime_nanos: row.get(2)?,
                    file_size: row.get(3)?,
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut identities = HashMap::new();
    for row in rows {
        let (path, identity) = row.map_err(|e| e.to_string())?;
        identities.insert(path, identity);
    }
    Ok(identities)
}

/// Load all live identities for a root in one short DB section. Schema flags
/// and the root id are resolved once per scan, not once per file.
pub fn load_scan_identities(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<HashMap<String, TrackScanIdentity>, String> {
    require_active_root(conn, root_path)?;
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots WHERE path = ?1", [root_path], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    load_scan_identities_for_root(
        conn,
        root_id,
        schema_has_column(conn, "tracks", "deleted_at")?,
        schema_has_column(conn, "tracks", "archived_at")?,
        schema_has_column(conn, "tracks", "file_size")?,
        schema_has_column(conn, "tracks", "mtime_nanos")?,
    )
}

/// Per-root upsert context: resolves the root id and schema capability flags
/// once, then applies the move/rename detection to each scanned track.
pub struct RootUpsert<'c> {
    conn: &'c rusqlite::Connection,
    root_id: i64,
    featuring_col: bool,
    deleted_at_col: bool,
    archived_at_col: bool,
    roots_deleted_at_col: bool,
    file_size_col: bool,
    mtime_nanos_col: bool,
    use_smart_upsert: bool,
}

impl<'c> RootUpsert<'c> {
    pub fn new(conn: &'c rusqlite::Connection, root_path: &str) -> Result<Self, String> {
        require_active_root(conn, root_path)?;
        let root_id: i64 = conn
            .query_row("SELECT id FROM roots WHERE path = ?1", [root_path], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
        let featuring_col = schema_has_column(conn, "tracks", "featuring")?;
        let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
        let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
        let roots_deleted_at_col = schema_has_column(conn, "roots", "deleted_at")?;
        let file_size_col = schema_has_column(conn, "tracks", "file_size")?;
        let mtime_nanos_col = schema_has_column(conn, "tracks", "mtime_nanos")?;
        let content_hash_col = schema_has_column(conn, "tracks", "content_hash")?;
        Ok(Self {
            conn,
            root_id,
            featuring_col,
            deleted_at_col,
            archived_at_col,
            roots_deleted_at_col,
            file_size_col,
            mtime_nanos_col,
            use_smart_upsert: deleted_at_col && content_hash_col,
        })
    }

    /// Persist only a scanner-observed hash on an archived row. In particular,
    /// do not refresh tags, mtime, path, or either lifecycle marker: a scan of
    /// the preserved file must not make it live again.
    fn backfill_archived_hash(&self, id: i64, hash: Option<&str>) -> Result<(), String> {
        if let Some(hash) = hash {
            self.conn
                .execute(
                    "UPDATE tracks SET content_hash = ?1
                     WHERE id = ?2 AND archived_at IS NOT NULL AND content_hash IS NULL",
                    rusqlite::params![hash, id],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// True when this scanned object is the preserved file of an archived row.
    /// Path and hash matching prevent reinsertion at a new local/remote path.
    /// When an archived row's hash is unknown, the same conservative
    /// file_size + root-relative path-suffix evidence used by live move
    /// detection is enough to keep a moved file hidden.
    fn archived_match(
        &self,
        path: &str,
        hash: Option<&str>,
        file_size: Option<i64>,
    ) -> Result<bool, String> {
        if !self.archived_at_col { return Ok(false); }
        let by_path: Option<i64> = self.conn
            .query_row(
                "SELECT id FROM tracks WHERE path = ?1 AND archived_at IS NOT NULL LIMIT 1",
                [path],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(id) = by_path {
            self.backfill_archived_hash(id, hash)?;
            return Ok(true);
        }
        if self.use_smart_upsert {
            if let Some(hash) = hash {
                let by_hash: i64 = self.conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM tracks WHERE content_hash = ?1 AND archived_at IS NOT NULL)",
                        [hash],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                if by_hash != 0 { return Ok(true); }
            }
            if let Some(size) = file_size {
                let by_suffix: i64 = self.conn
                    .query_row(
                        "SELECT EXISTS(
                             SELECT 1 FROM tracks t
                             JOIN roots r ON r.id = t.root_id
                             WHERE t.archived_at IS NOT NULL
                               AND t.content_hash IS NULL
                               AND t.file_size IS NOT NULL
                               AND t.file_size = ?2
                               AND ?1 LIKE '%' || SUBSTR(t.path, LENGTH(r.path) + 2)
                         )",
                        rusqlite::params![path, size],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                if by_suffix != 0 { return Ok(true); }
            }
        }
        Ok(false)
    }

    /// Compatibility wrapper for callers that only need the upsert to succeed.
    pub fn upsert(&self, t: &ScannedTrack<'_>) -> Result<(), String> {
        self.upsert_detailed(t).map(|_| ())
    }

    /// Compatibility wrapper for scanners that only have second-resolution
    /// mtimes. Writing through it clears the fine-grained identity so the next
    /// detailed scan reads the file once rather than trusting stale nanos.
    pub fn upsert_detailed(&self, t: &ScannedTrack<'_>) -> Result<ScanUpsertOutcome, String> {
        self.upsert_detailed_with_mtime_nanos(t, None)
    }

    /// Inserts or updates one track and reports whether a row was inserted,
    /// updated, or deliberately skipped. On a schema with soft deletes and
    /// content hashes this reuses an existing row when the track merely moved,
    /// so playlists, ratings and play counts survive a rename: exact
    /// `root_id + path`, then the same path in any active root, then an identical
    /// content hash, then a matching path suffix with the same file size.
    pub fn upsert_detailed_with_mtime_nanos(
        &self,
        t: &ScannedTrack<'_>,
        mtime_nanos: Option<i64>,
    ) -> Result<ScanUpsertOutcome, String> {
        let conn = self.conn;
        let root_id = self.root_id;
        let featuring_col = self.featuring_col;
        require_active_root_id(conn, root_id, self.roots_deleted_at_col)?;
        let ScannedTrack { path: path_str, format, mtime_secs, content_hash: hash, file_size, has_cover, meta } = *t;

        if self.use_smart_upsert {
            let by_path: Option<i64> = conn
                .query_row(
                    "SELECT id FROM tracks WHERE root_id = ?1 AND path = ?2",
                    rusqlite::params![root_id, path_str],
                    |r| r.get(0),
                )
                .ok();

            if let Some(track_id) = by_path {
                if self.archived_at_col {
                    let archived: i64 = conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM tracks WHERE id = ?1 AND archived_at IS NOT NULL)",
                            [track_id],
                            |r| r.get(0),
                        )
                        .map_err(|e| e.to_string())?;
                    if archived != 0 {
                        self.backfill_archived_hash(track_id, hash)?;
                        return Ok(ScanUpsertOutcome::Skipped);
                    }
                }
                return update_track_row(conn, track_id, root_id, path_str, meta, format, mtime_secs, mtime_nanos, file_size, has_cover, hash, featuring_col, self.archived_at_col, self.mtime_nanos_col)
                    .map(|changed| if changed { ScanUpsertOutcome::Updated } else { ScanUpsertOutcome::Skipped });
            }

            // An exact live row was handled above, so the keeper still scans
            // normally even when its archived duplicate has the same hash.
            if self.archived_match(path_str, hash, file_size)? { return Ok(ScanUpsertOutcome::Skipped); }

            let archive_filter = if self.archived_at_col { " AND archived_at IS NULL" } else { "" };
            let active_source_filter = if self.roots_deleted_at_col {
                " AND root_id IN (SELECT id FROM roots WHERE deleted_at IS NULL)"
            } else {
                ""
            };
            let active_source_alias_filter = if self.roots_deleted_at_col {
                " AND r.deleted_at IS NULL"
            } else {
                ""
            };
            let by_path_any_root: Option<i64> = conn
                .query_row(
                    &format!(
                        "SELECT id FROM tracks \
                         WHERE path = ?1 AND deleted_at IS NOT NULL{archive_filter}{active_source_filter} LIMIT 1"
                    ),
                    [path_str],
                    |r| r.get(0),
                )
                .ok();

            if let Some(track_id) = by_path_any_root {
                return update_track_row(conn, track_id, root_id, path_str, meta, format, mtime_secs, mtime_nanos, file_size, has_cover, hash, featuring_col, self.archived_at_col, self.mtime_nanos_col)
                    .map(|changed| if changed { ScanUpsertOutcome::Updated } else { ScanUpsertOutcome::Skipped });
            }

            if let Some(h) = hash {
                let by_hash: Option<i64> = conn
                    .query_row(
                        &format!(
                            "SELECT id FROM tracks \
                             WHERE content_hash = ?1 AND deleted_at IS NOT NULL{archive_filter}{active_source_filter} LIMIT 1"
                        ),
                        [h],
                        |r| r.get(0),
                    )
                    .ok();

                if let Some(track_id) = by_hash {
                    return update_track_row(conn, track_id, root_id, path_str, meta, format, mtime_secs, mtime_nanos, file_size, has_cover, hash, featuring_col, self.archived_at_col, self.mtime_nanos_col)
                    .map(|changed| if changed { ScanUpsertOutcome::Updated } else { ScanUpsertOutcome::Skipped });
                }
            }

            // Last resort: the same path suffix under the same root. The file
            // name is implied by the suffix, and the size must match too —
            // without it, a different file that happens to share a name would
            // inherit this row's rating, play count and playlist membership.
            // Rows with no recorded size (scanned before the column existed)
            // never match here.
            let by_suffix: Option<i64> = match file_size {
                Some(size) => conn
                    .query_row(
                        &format!(
                            "SELECT t.id FROM tracks t \
                             JOIN roots r ON r.id = t.root_id \
                             WHERE t.deleted_at IS NOT NULL{archive_filter}{active_source_alias_filter} \
                             AND t.content_hash IS NULL \
                             AND t.file_size IS NOT NULL \
                             AND t.file_size = ?2 \
                             AND ?1 LIKE '%' || SUBSTR(t.path, LENGTH(r.path) + 2) \
                             ORDER BY LENGTH(t.path) DESC \
                             LIMIT 1"
                        ),
                        rusqlite::params![path_str, size],
                        |r| r.get(0),
                    )
                    .ok(),
                None => None,
            };

            if let Some(track_id) = by_suffix {
                return update_track_row(conn, track_id, root_id, path_str, meta, format, mtime_secs, mtime_nanos, file_size, has_cover, hash, featuring_col, self.archived_at_col, self.mtime_nanos_col)
                    .map(|changed| if changed { ScanUpsertOutcome::Updated } else { ScanUpsertOutcome::Skipped });
            }

            return insert_track_row(conn, root_id, path_str, meta, format, mtime_secs, mtime_nanos, file_size, has_cover, hash, featuring_col, self.mtime_nanos_col)
                .map(|_| ScanUpsertOutcome::Inserted);
        }

        // Legacy schemas cannot move-detect, but must still never replace an
        // archived row through INSERT OR REPLACE.
        if self.archived_match(path_str, hash, file_size)? { return Ok(ScanUpsertOutcome::Skipped); }

        let existed: i64 = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tracks WHERE root_id = ?1 AND path = ?2)",
                rusqlite::params![root_id, path_str],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        let insert_sql = if featuring_col {
            "INSERT OR REPLACE INTO tracks (root_id, path, title, artist, album, album_artist, featuring, year, genre, track_number, disc_number, duration_secs, format, mtime_secs, has_cover) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
        } else {
            "INSERT OR REPLACE INTO tracks (root_id, path, title, artist, album, album_artist, year, genre, track_number, disc_number, duration_secs, format, mtime_secs, has_cover) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"
        };
        let mut legacy_insert = conn.prepare_cached(insert_sql).map_err(|e| e.to_string())?;
        if featuring_col {
            legacy_insert
                .execute(rusqlite::params![
                    root_id, path_str, meta.title, meta.artist, meta.album, meta.album_artist,
                    meta.featuring, meta.year.map(|y| y as i64), meta.genre,
                    meta.track_number.map(|n| n as i64), meta.disc_number.map(|n| n as i64),
                    meta.duration_secs.map(|d| d as i64), format, mtime_secs,
                    if has_cover { 1i64 } else { 0i64 },
                ])
                .map_err(|e| e.to_string())?;
        } else {
            legacy_insert
                .execute(rusqlite::params![
                    root_id, path_str, meta.title, meta.artist, meta.album, meta.album_artist,
                    meta.year.map(|y| y as i64), meta.genre,
                    meta.track_number.map(|n| n as i64), meta.disc_number.map(|n| n as i64),
                    meta.duration_secs.map(|d| d as i64), format, mtime_secs,
                    if has_cover { 1i64 } else { 0i64 },
                ])
                .map_err(|e| e.to_string())?;
        }
        write_track_lyrics(conn, conn.last_insert_rowid(), meta)?;
        Ok(if existed != 0 {
            ScanUpsertOutcome::Updated
        } else {
            ScanUpsertOutcome::Inserted
        })
    }
}

/// Soft-deletes (hard-deletes on a legacy schema) live tracks of `root_path`
/// whose path is not in `present`, and returns how many were removed.
///
/// The counterpart to [`rescan_root`]'s `Path::exists()` sweep for backends
/// where presence comes from a listing rather than the filesystem.
pub fn sweep_missing_tracks(
    conn: &rusqlite::Connection,
    root_path: &str,
    present: &std::collections::HashSet<String>,
) -> Result<u64, String> {
    require_active_root(conn, root_path)?;
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots WHERE path = ?1", [root_path], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let mut stmt = conn
        .prepare("SELECT id, path FROM tracks WHERE root_id = ?1 AND deleted_at IS NULL AND archived_at IS NULL")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(i64, String)> = stmt
        .query_map([root_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut removed = 0u64;
    if deleted_at_col {
        let now = now_secs()?;
        let mut soft_del = conn
            .prepare("UPDATE tracks SET deleted_at = ?1 WHERE id = ?2")
            .map_err(|e| e.to_string())?;
        for (id, path) in rows {
            if !present.contains(&path) {
                soft_del.execute(rusqlite::params![now, id]).map_err(|e| e.to_string())?;
                removed += 1;
            }
        }
    } else {
        let mut del = conn
            .prepare("DELETE FROM tracks WHERE id = ?1")
            .map_err(|e| e.to_string())?;
        for (id, path) in rows {
            if !present.contains(&path) {
                del.execute([id]).map_err(|e| e.to_string())?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Compatibility wrapper retaining the original `u64` return type. Detailed
/// callers should use [`scan_and_insert_detailed`] to distinguish inserts from
/// updates and to receive unreadable-file failures.
pub fn scan_and_insert(conn: &rusqlite::Connection, root_path: &str) -> Result<u64, String> {
    let summary = scan_and_insert_detailed(conn, root_path)?;
    Ok(summary.added + summary.updated)
}

/// Check the root itself before walking or sweeping. The Unix mode-bit check
/// is intentionally conservative: even a privileged process must not treat a
/// directory with no read/traverse bits as a valid empty library.
fn ensure_readable_directory(root_path: &str) -> Result<(), String> {
    let root = Path::new(root_path);
    let meta = std::fs::metadata(root)
        .map_err(|error| format!("cannot access library root {root_path}: {error}"))?;
    if !meta.is_dir() {
        return Err(format!("library root is not a directory: {root_path}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if mode & 0o444 == 0 || mode & 0o111 == 0 {
            return Err(format!("library root is not readable: {root_path}"));
        }
    }
    let mut entries = std::fs::read_dir(root)
        .map_err(|error| format!("cannot list library root {root_path}: {error}"))?;
    if let Some(entry) = entries.next() {
        entry
            .map_err(|error| format!("cannot list library root {root_path}: {error}"))?;
    }
    Ok(())
}

fn local_mtime(meta: &std::fs::Metadata) -> Result<(i64, Option<i64>), String> {
    let modified = meta.modified().map_err(|error| error.to_string())?;
    match modified.duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => {
            let seconds = i64::try_from(duration.as_secs()).unwrap_or(i64::MAX);
            let nanos = mtime_nanos_from_parts(seconds, duration.subsec_nanos());
            Ok((seconds, nanos))
        }
        // Preserve the legacy pre-epoch seconds fallback, but disable the fast
        // path because a full non-negative nanosecond identity is unavailable.
        Err(_) => Ok((0, None)),
    }
}

/// Walk one local root without ever allowing an incomplete walk to authorize
/// removals. Filesystem/tag/hash failures are collected in the summary; a
/// root-level or traversal error also sets `root_error` and preserves any
/// partial counts collected before the error.
pub fn scan_and_insert_report(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<ScanReport, String> {
    require_active_root(conn, root_path)?;
    if let Err(error) = ensure_readable_directory(root_path) {
        return Ok(ScanReport::root_failure(root_path, error));
    }

    let up = RootUpsert::new(conn, root_path)?;
    let identities = load_scan_identities_for_root(
        conn,
        up.root_id,
        up.deleted_at_col,
        up.archived_at_col,
        up.file_size_col,
        up.mtime_nanos_col,
    )?;
    let mut report = ScanReport::new(ScanSummary::default());

    for entry in WalkDir::new(root_path).follow_links(false) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let path = error
                    .path()
                    .unwrap_or_else(|| Path::new(root_path))
                    .display()
                    .to_string();
                report.summary.record_failure(path, error.to_string());
                report.removal_safe = false;
                if report.root_error.is_none() {
                    report.root_error = Some(format!(
                        "directory traversal incomplete for {root_path}: {error}"
                    ));
                }
                continue;
            }
        };
        let path = entry.path();
        if !entry.file_type().is_file() {
            continue;
        }
        let format = match format_from_path(path) {
            Some(format) => format,
            None => continue,
        };
        let path_str = match path.to_str() {
            Some(path) => path.to_string(),
            None => {
                report
                    .summary
                    .record_failure(path.display().to_string(), "Invalid path encoding");
                continue;
            }
        };
        let fs_meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(error) => {
                report.summary.record_failure(path_str, error.to_string());
                continue;
            }
        };
        let (mtime_secs, mtime_nanos) = match local_mtime(&fs_meta) {
            Ok(identity) => identity,
            Err(error) => {
                report.summary.record_failure(path_str, error);
                continue;
            }
        };
        let file_size = match i64::try_from(fs_meta.len()) {
            Ok(size) => size,
            Err(_) => {
                report
                    .summary
                    .record_failure(path_str, "file is too large for the catalog");
                continue;
            }
        };

        if identities.get(&path_str).is_some_and(|old| {
            old.matches(mtime_secs, mtime_nanos, file_size)
        }) {
            continue;
        }

        let meta = match metadata::read_metadata(path) {
            Ok(meta) => meta,
            Err(error) => {
                report.summary.record_failure(path_str, error.to_string());
                continue;
            }
        };
        let hash = if up.use_smart_upsert {
            match compute_content_hash(path) {
                Ok(hash) => Some(hash),
                Err(error) => {
                    report.summary.record_failure(path_str, error);
                    continue;
                }
            }
        } else {
            None
        };

        match up.upsert_detailed_with_mtime_nanos(
            &ScannedTrack {
                path: &path_str,
                format,
                mtime_secs,
                content_hash: hash.as_deref(),
                file_size: Some(file_size),
                has_cover: meta.picture_base64.as_ref().is_some_and(|s| !s.is_empty()),
                meta: &meta,
            },
            mtime_nanos,
        )? {
            ScanUpsertOutcome::Inserted => report.summary.added += 1,
            ScanUpsertOutcome::Updated => report.summary.updated += 1,
            ScanUpsertOutcome::Skipped => {}
        }
    }
    Ok(report)
}

/// Compatibility detailed wrapper. Per-file failures remain a successful
/// summary; fatal root/traversal failures remain errors for older callers.
pub fn scan_and_insert_detailed(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<ScanSummary, String> {
    scan_and_insert_report(conn, root_path)?.into_detailed_result()
}

/// Writes (or clears) a track's stored lyrics from scanned metadata. An
/// absent lyrics blob removes any stale row so edits/removals stay accurate.
fn write_track_lyrics(
    conn: &rusqlite::Connection,
    track_id: i64,
    meta: &metadata::TrackMetadata,
) -> Result<(), String> {
    match &meta.lyrics {
        Some(text) => {
            let fmt = meta.lyrics_format.as_deref().unwrap_or("plain");
            conn.execute(
                "INSERT INTO track_lyrics (track_id, lyrics, sync_format, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(track_id) DO UPDATE SET
                     lyrics = excluded.lyrics,
                     sync_format = excluded.sync_format,
                     updated_at = excluded.updated_at",
                rusqlite::params![track_id, text, fmt, now_secs().unwrap_or(0)],
            )
            .map_err(|e| e.to_string())?;
        }
        None => {
            conn.execute("DELETE FROM track_lyrics WHERE track_id = ?1", [track_id])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Stored lyrics for a track, if any.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TrackLyrics {
    pub track_id: i64,
    pub lyrics: String,
    pub sync_format: String,
}

pub fn get_track_lyrics(
    conn: &rusqlite::Connection,
    track_id: i64,
) -> Result<Option<TrackLyrics>, String> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT track_id, lyrics, sync_format FROM track_lyrics WHERE track_id = ?1",
        [track_id],
        |r| {
            Ok(TrackLyrics {
                track_id: r.get(0)?,
                lyrics: r.get(1)?,
                sync_format: r.get(2)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
fn update_track_row(
    conn: &rusqlite::Connection,
    track_id: i64,
    root_id: i64,
    path_str: &str,
    meta: &metadata::TrackMetadata,
    format: &str,
    mtime_secs: i64,
    mtime_nanos: Option<i64>,
    file_size: Option<i64>,
    has_cover: bool,
    content_hash: Option<&str>,
    featuring_col: bool,
    archived_at_col: bool,
    mtime_nanos_col: bool,
) -> Result<bool, String> {
    let mut sets: Vec<&str> = vec![
        "deleted_at = NULL",
        "root_id = ?",
        "path = ?",
        "title = ?",
        "artist = ?",
        "album = ?",
        "album_artist = ?",
        "year = ?",
        "genre = ?",
        "track_number = ?",
        "disc_number = ?",
        "duration_secs = ?",
        "format = ?",
        "mtime_secs = ?",
        "has_cover = ?",
    ];
    if featuring_col {
        sets.push("featuring = ?");
    }
    if mtime_nanos_col {
        sets.push("mtime_nanos = ?");
    }
    if file_size.is_some() {
        sets.push("file_size = ?");
    }
    if content_hash.is_some() {
        sets.push("content_hash = ?");
    }
    let archive_filter = if archived_at_col {
        " AND archived_at IS NULL"
    } else {
        ""
    };
    // deleted_at is intentionally cleared for ordinary move detection, but an
    // archived row can never be revived by a scanner.
    let sql = format!(
        "UPDATE tracks SET {} WHERE id = ?{archive_filter}",
        sets.join(", ")
    );

    let mut params: Vec<rusqlite::types::Value> = vec![
        rusqlite::types::Value::Integer(root_id),
        rusqlite::types::Value::Text(path_str.to_string()),
        meta.title.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.artist.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.album.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.album_artist.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.year.map(|y| rusqlite::types::Value::Integer(y as i64)).unwrap_or(rusqlite::types::Value::Null),
        meta.genre.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.track_number.map(|n| rusqlite::types::Value::Integer(n as i64)).unwrap_or(rusqlite::types::Value::Null),
        meta.disc_number.map(|n| rusqlite::types::Value::Integer(n as i64)).unwrap_or(rusqlite::types::Value::Null),
        meta.duration_secs.map(|d| rusqlite::types::Value::Integer(d as i64)).unwrap_or(rusqlite::types::Value::Null),
        rusqlite::types::Value::Text(format.to_string()),
        rusqlite::types::Value::Integer(mtime_secs),
        rusqlite::types::Value::Integer(if has_cover { 1 } else { 0 }),
    ];
    if featuring_col {
        params.push(meta.featuring.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null));
    }
    if mtime_nanos_col {
        params.push(mtime_nanos.map(rusqlite::types::Value::Integer).unwrap_or(rusqlite::types::Value::Null));
    }
    if let Some(size) = file_size {
        params.push(rusqlite::types::Value::Integer(size));
    }
    if let Some(h) = content_hash {
        params.push(rusqlite::types::Value::Text(h.to_string()));
    }
    params.push(rusqlite::types::Value::Integer(track_id));

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let changed = stmt
        .execute(rusqlite::params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    if changed == 0 { return Ok(false); }
    write_track_lyrics(conn, track_id, meta)?;
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
fn insert_track_row(
    conn: &rusqlite::Connection,
    root_id: i64,
    path_str: &str,
    meta: &metadata::TrackMetadata,
    format: &str,
    mtime_secs: i64,
    mtime_nanos: Option<i64>,
    file_size: Option<i64>,
    has_cover: bool,
    content_hash: Option<&str>,
    featuring_col: bool,
    mtime_nanos_col: bool,
) -> Result<(), String> {
    let mut cols = vec![
        "root_id", "path", "title", "artist", "album", "album_artist",
        "year", "genre", "track_number", "disc_number", "duration_secs",
        "format", "mtime_secs", "has_cover", "created_at",
    ];
    if featuring_col { cols.push("featuring"); }
    if mtime_nanos_col { cols.push("mtime_nanos"); }
    if file_size.is_some() { cols.push("file_size"); }
    if content_hash.is_some() { cols.push("content_hash"); }
    let placeholders: Vec<&str> = (0..cols.len()).map(|_| "?").collect();
    let sql = format!(
        "INSERT INTO tracks ({}) VALUES ({})",
        cols.join(", "),
        placeholders.join(", ")
    );

    let now = now_secs().unwrap_or(0);
    let mut params: Vec<rusqlite::types::Value> = vec![
        rusqlite::types::Value::Integer(root_id),
        rusqlite::types::Value::Text(path_str.to_string()),
        meta.title.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.artist.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.album.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.album_artist.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.year.map(|y| rusqlite::types::Value::Integer(y as i64)).unwrap_or(rusqlite::types::Value::Null),
        meta.genre.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null),
        meta.track_number.map(|n| rusqlite::types::Value::Integer(n as i64)).unwrap_or(rusqlite::types::Value::Null),
        meta.disc_number.map(|n| rusqlite::types::Value::Integer(n as i64)).unwrap_or(rusqlite::types::Value::Null),
        meta.duration_secs.map(|d| rusqlite::types::Value::Integer(d as i64)).unwrap_or(rusqlite::types::Value::Null),
        rusqlite::types::Value::Text(format.to_string()),
        rusqlite::types::Value::Integer(mtime_secs),
        rusqlite::types::Value::Integer(if has_cover { 1 } else { 0 }),
        rusqlite::types::Value::Integer(now),
    ];
    if featuring_col {
        params.push(meta.featuring.clone().map(rusqlite::types::Value::Text).unwrap_or(rusqlite::types::Value::Null));
    }
    if mtime_nanos_col {
        params.push(mtime_nanos.map(rusqlite::types::Value::Integer).unwrap_or(rusqlite::types::Value::Null));
    }
    if let Some(size) = file_size {
        params.push(rusqlite::types::Value::Integer(size));
    }
    if let Some(h) = content_hash {
        params.push(rusqlite::types::Value::Text(h.to_string()));
    }

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    stmt.execute(rusqlite::params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    write_track_lyrics(conn, id, meta)?;
    Ok(())
}

/// Compatibility wrapper for Tauri and other existing callers. The legacy
/// rows-written value is always added + updated, never added alone.
pub fn rescan_root(conn: &rusqlite::Connection, root_path: &str) -> Result<u64, String> {
    let summary = rescan_root_detailed(conn, root_path)?;
    Ok(summary.added + summary.updated)
}

/// Detailed local rescan with explicit removal-safety metadata for the shared
/// server coordinator. A failed walk/list never reaches the removal sweep.
pub fn rescan_root_report(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<ScanReport, String> {
    let mut report = scan_and_insert_report(conn, root_path)?;
    if !report.removal_safe || report.root_error.is_some() {
        report.summary.removed = 0;
        return Ok(report);
    }

    let sweep = sweep_missing_local_tracks_report(conn, root_path)?;
    report.summary.removed = sweep.summary.removed;
    report.summary.failures.extend(sweep.summary.failures);
    report.summary.failed = report.summary.failures.len() as u64;
    if sweep.root_error.is_some() {
        report.root_error = sweep.root_error;
        report.removal_safe = false;
    }
    Ok(report)
}

pub fn rescan_root_detailed(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<ScanSummary, String> {
    rescan_root_report(conn, root_path)?.into_detailed_result()
}

/// Roll back the whole sweep when the root is or becomes unavailable, or when
/// metadata errors coincide with a large removal set. This conservative guard
/// is deliberately independent of the number of rows in the library.
const MAX_REMOVALS_WITH_ERRORS: u64 = 10;

pub fn sweep_missing_local_tracks_report(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<ScanReport, String> {
    require_active_root(conn, root_path)?;
    if let Err(error) = ensure_readable_directory(root_path) {
        return Ok(ScanReport::root_failure(root_path, error));
    }
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots WHERE path = ?1", [root_path], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
    let mut conditions = vec!["root_id = ?1".to_string()];
    if deleted_at_col {
        conditions.push("deleted_at IS NULL".to_string());
    }
    if archived_at_col {
        conditions.push("archived_at IS NULL".to_string());
    }
    let live_filter = conditions.join(" AND ");
    let mutation_filter = {
        let mut filters = Vec::new();
        if deleted_at_col {
            filters.push("deleted_at IS NULL");
        }
        if archived_at_col {
            filters.push("archived_at IS NULL");
        }
        if filters.is_empty() {
            String::new()
        } else {
            format!(" AND {}", filters.join(" AND "))
        }
    };
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, path FROM tracks WHERE {live_filter}"
            ))
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([root_id], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };

    // Filesystem I/O stays outside the write transaction. Only IDs confirmed
    // missing while the root was readable are collected here.
    let mut report = ScanReport::new(ScanSummary::default());
    let mut missing = Vec::new();
    for (id, path) in rows {
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => continue,
            Ok(_) => {
                report.summary.record_failure(
                    path,
                    "catalog path is no longer a regular file; keeping the row",
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Err(root_error) = ensure_readable_directory(root_path) {
                    report.summary.record_failure(root_path, root_error.clone());
                    report.root_error = Some(root_error);
                    report.removal_safe = false;
                    return Ok(report);
                }
                missing.push(id);
            }
            Err(error) => {
                // Permission, I/O, not-a-directory, and all other metadata
                // errors are not evidence of absence.
                report.summary.record_failure(path, error.to_string());
            }
        }
    }
    if let Err(error) = ensure_readable_directory(root_path) {
        report.summary.record_failure(root_path, error.clone());
        report.root_error = Some(error);
        report.removal_safe = false;
        return Ok(report);
    }
    if !report.summary.failures.is_empty() && missing.len() as u64 > MAX_REMOVALS_WITH_ERRORS {
        let error = format!(
            "removal aborted: metadata errors coincided with {} missing files",
            missing.len()
        );
        report.summary.record_failure(root_path, error.clone());
        report.root_error = Some(error);
        report.removal_safe = false;
        return Ok(report);
    }
    if missing.is_empty() {
        return Ok(report);
    }

    let mutation_sql = if deleted_at_col {
        format!("UPDATE tracks SET deleted_at = ?1 WHERE id = ?2{mutation_filter}")
    } else {
        format!("DELETE FROM tracks WHERE id = ?1{mutation_filter}")
    };
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| e.to_string())?;
    let outcome = (|| -> Result<ScanReport, String> {
        if let Err(error) = require_active_root(conn, root_path) {
            report.summary.record_failure(root_path, error.clone());
            report.root_error = Some(error);
            report.removal_safe = false;
            return Ok(report);
        }
        if let Err(error) = ensure_readable_directory(root_path) {
            report.summary.record_failure(root_path, error.clone());
            report.root_error = Some(error);
            report.removal_safe = false;
            return Ok(report);
        }
        let now = now_secs()?;
        for id in missing {
            let changed = if deleted_at_col {
                conn.execute(&mutation_sql, rusqlite::params![now, id])
            } else {
                conn.execute(&mutation_sql, [id])
            }
            .map_err(|e| e.to_string())?;
            report.summary.removed += changed as u64;
        }
        // A root that disappeared while rows were being written invalidates
        // the whole sweep; the match below rolls back every removal.
        if let Err(error) = ensure_readable_directory(root_path) {
            report.summary.record_failure(root_path, error.clone());
            report.root_error = Some(error);
            report.removal_safe = false;
        }
        Ok(report)
    })();

    match outcome {
        Ok(report) if report.root_error.is_none() => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error.to_string());
            }
            Ok(report)
        }
        Ok(mut report) => {
            conn.execute_batch("ROLLBACK")
                .map_err(|e| e.to_string())?;
            report.summary.removed = 0;
            Ok(report)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Numeric compatibility wrapper. Detailed callers use the report so metadata
/// failures are not lost; fatal root errors remain errors here.
pub fn sweep_missing_local_tracks(
    conn: &rusqlite::Connection,
    root_path: &str,
) -> Result<u64, String> {
    Ok(sweep_missing_local_tracks_report(conn, root_path)?
        .into_detailed_result()?
        .removed)
}

pub fn remove_root(conn: &rusqlite::Connection, root_path: &str) -> Result<(), String> {
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots WHERE path = ?1", [root_path], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let roots_deleted_at_col = schema_has_column(conn, "roots", "deleted_at")?;
    let archive_filter = if schema_has_column(conn, "tracks", "archived_at")? {
        " AND archived_at IS NULL"
    } else {
        ""
    };
    if deleted_at_col && roots_deleted_at_col {
        let now = now_secs()?;
        conn.execute(
            &format!("UPDATE tracks SET deleted_at = ?1 WHERE root_id = ?2{archive_filter}"),
            rusqlite::params![now, root_id],
        ).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE roots SET deleted_at = ?1 WHERE id = ?2",
            rusqlite::params![now, root_id],
        ).map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            &format!("DELETE FROM tracks WHERE root_id = ?1{archive_filter}"),
            [root_id],
        )
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM roots WHERE id = ?1", [root_id])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PlaylistTrackEntry {
    pub entry_id: i64,
    pub track_id: i64,
}

pub fn create_playlist(conn: &rusqlite::Connection, name: &str) -> Result<Playlist, String> {
    let now = now_secs()?;
    let next_order: i64 = conn
        .query_row("SELECT COALESCE(MAX(sort_order) + 1, 0) FROM playlists", [], |r| r.get(0))
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO playlists (name, created_at, sort_order) VALUES (?1, ?2, ?3)",
        rusqlite::params![name, now, next_order],
    ).map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(Playlist { id, name: name.to_string(), track_count: 0, icon: None, smart_rules: None })
}

pub fn load_playlists(conn: &rusqlite::Connection) -> Result<Vec<Playlist>, String> {
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let sql = if deleted_at_col {
        "SELECT p.id, p.name, COUNT(t.id) as track_count, p.icon, p.smart_rules \
         FROM playlists p \
         LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id \
         LEFT JOIN tracks t ON t.id = pt.track_id AND t.deleted_at IS NULL AND t.archived_at IS NULL \
         GROUP BY p.id, p.name, p.icon, p.smart_rules \
         ORDER BY p.sort_order, p.created_at"
    } else {
        "SELECT p.id, p.name, COUNT(pt.id) as track_count, p.icon, p.smart_rules \
         FROM playlists p \
         LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id \
         GROUP BY p.id, p.name, p.icon, p.smart_rules \
         ORDER BY p.sort_order, p.created_at"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                track_count: r.get(2)?,
                icon: r.get(3)?,
                smart_rules: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    for playlist in &mut out {
        if let Some(rules_json) = &playlist.smart_rules.clone() {
            playlist.track_count = count_smart_playlist_tracks(conn, rules_json).unwrap_or(0);
        }
    }
    Ok(out)
}

pub fn rename_playlist(conn: &rusqlite::Connection, id: i64, name: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE playlists SET name = ?1 WHERE id = ?2",
        rusqlite::params![name, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

/// Validate a playlist icon value. New clients store `"<lucide-name>:#RRGGBB"`
/// (e.g. `"guitar:#F87171"`); legacy emoji strings are still accepted so old
/// clients and pre-existing rows keep working — clients render those as the
/// default icon.
fn validate_playlist_icon(icon: &str) -> Result<(), String> {
    if icon.chars().count() > 64 {
        return Err("playlist icon too long".to_string());
    }
    if let Some((name, color)) = icon.split_once(':') {
        let valid_name = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        let valid_color = color.len() == 7
            && color.starts_with('#')
            && color[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !valid_name || !valid_color {
            return Err(format!("invalid playlist icon format: {icon:?}"));
        }
    }
    Ok(())
}

pub fn set_playlist_icon(conn: &rusqlite::Connection, id: i64, icon: Option<&str>) -> Result<(), String> {
    if let Some(icon) = icon {
        validate_playlist_icon(icon)?;
    }
    conn.execute(
        "UPDATE playlists SET icon = ?1 WHERE id = ?2",
        rusqlite::params![icon, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_playlist(conn: &rusqlite::Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM playlists WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Name of the server-side favorites playlist. Clients locate it by this exact
/// name in the playlists list, so it can be neither deleted nor renamed.
pub const FAVORITES_PLAYLIST_NAME: &str = "Favorites";

/// Create the favorites playlist if no playlist with that name exists.
/// Idempotent: safe to call on every startup.
pub fn ensure_favorites_playlist(conn: &rusqlite::Connection) -> Result<(), String> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM playlists WHERE name = ?1)",
            [FAVORITES_PLAYLIST_NAME],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !exists {
        create_playlist(conn, FAVORITES_PLAYLIST_NAME)?;
    }
    Ok(())
}

/// Name of a playlist, or `None` when no playlist has this id.
pub fn get_playlist_name(conn: &rusqlite::Connection, id: i64) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    conn.query_row("SELECT name FROM playlists WHERE id = ?1", [id], |r| {
        r.get::<_, String>(0)
    })
    .optional()
    .map_err(|e| e.to_string())
}

/// Pinned playlist ids, in pin order.
pub fn get_playlist_pins(conn: &rusqlite::Connection) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare("SELECT playlist_id FROM playlist_pins ORDER BY position")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(out)
}

/// Replace the whole pin set with `ids`, in the order given. Duplicate ids are
/// collapsed to their first occurrence, since the table keys on playlist id.
pub fn set_playlist_pins(conn: &rusqlite::Connection, ids: &[i64]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect();
    conn.execute_batch("BEGIN DEFERRED")
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        conn.execute("DELETE FROM playlist_pins", [])
            .map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("INSERT INTO playlist_pins (playlist_id, position) VALUES (?1, ?2)")
            .map_err(|e| e.to_string())?;
        for (i, id) in unique.iter().enumerate() {
            stmt.execute(rusqlite::params![id, i as i64])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error.to_string());
            }
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

pub fn get_playlist_tracks(conn: &rusqlite::Connection, playlist_id: i64) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([playlist_id], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(out)
}

pub fn get_playlists_for_track(conn: &rusqlite::Connection, track_id: i64) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare("SELECT DISTINCT playlist_id FROM playlist_tracks WHERE track_id = ?1")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([track_id], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(out)
}

pub fn get_playlist_entries(conn: &rusqlite::Connection, playlist_id: i64) -> Result<Vec<PlaylistTrackEntry>, String> {
    let mut stmt = conn
        .prepare("SELECT id, track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([playlist_id], |r| {
            Ok(PlaylistTrackEntry { entry_id: r.get(0)?, track_id: r.get(1)? })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(out)
}

pub fn remove_playlist_entry_by_id(conn: &rusqlite::Connection, entry_id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM playlist_tracks WHERE id = ?1", [entry_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn add_tracks_to_playlist(conn: &rusqlite::Connection, playlist_id: i64, track_ids: &[i64]) -> Result<(), String> {
    if track_ids.is_empty() { return Ok(()); }
    let max_pos: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(position), -1) FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
            |r| r.get(0),
        ).map_err(|e| e.to_string())?;
    let now = now_secs()?;
    let mut stmt = conn
        .prepare("INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at) VALUES (?1, ?2, ?3, ?4)")
        .map_err(|e| e.to_string())?;
    for (i, &track_id) in track_ids.iter().enumerate() {
        let pos = max_pos + 1 + i as i64;
        stmt.execute(rusqlite::params![playlist_id, track_id, pos, now])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn remove_tracks_from_playlist(conn: &rusqlite::Connection, playlist_id: i64, track_ids: &[i64]) -> Result<(), String> {
    for &track_id in track_ids {
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            rusqlite::params![playlist_id, track_id],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn update_track_metadata(
    conn: &rusqlite::Connection,
    path: &str,
    update: &crate::metadata::MetadataUpdate,
) -> Result<(), String> {
    update_track_metadata_inner(
        conn,
        update,
        "path",
        rusqlite::types::Value::Text(path.to_string()),
    )
}

/// Id-scoped form for operations where two roots may legitimately contain the
/// same path. It shares the exact field mapping with the existing path helper.
pub(crate) fn update_track_metadata_by_id(
    conn: &rusqlite::Connection,
    id: i64,
    update: &crate::metadata::MetadataUpdate,
) -> Result<(), String> {
    update_track_metadata_inner(
        conn,
        update,
        "id",
        rusqlite::types::Value::Integer(id),
    )
}

fn update_track_metadata_inner(
    conn: &rusqlite::Connection,
    update: &crate::metadata::MetadataUpdate,
    where_column: &str,
    where_value: rusqlite::types::Value,
) -> Result<(), String> {
    let mut sets = Vec::new();
    let mut params: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(v) = &update.title {
        sets.push("title = ?");
        params.push(match v { Some(s) => rusqlite::types::Value::Text(s.clone()), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = &update.artist {
        sets.push("artist = ?");
        params.push(match v { Some(s) => rusqlite::types::Value::Text(s.clone()), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = &update.album {
        sets.push("album = ?");
        params.push(match v { Some(s) => rusqlite::types::Value::Text(s.clone()), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = &update.album_artist {
        sets.push("album_artist = ?");
        params.push(match v { Some(s) => rusqlite::types::Value::Text(s.clone()), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = &update.featuring {
        if schema_has_column(conn, "tracks", "featuring")? {
            sets.push("featuring = ?");
            params.push(match v { Some(s) => rusqlite::types::Value::Text(s.clone()), None => rusqlite::types::Value::Null });
        }
    }
    if let Some(v) = update.year {
        sets.push("year = ?");
        params.push(match v { Some(y) => rusqlite::types::Value::Integer(y as i64), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = &update.genre {
        sets.push("genre = ?");
        params.push(match v { Some(s) => rusqlite::types::Value::Text(s.clone()), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = update.track_number {
        sets.push("track_number = ?");
        params.push(match v { Some(n) => rusqlite::types::Value::Integer(n as i64), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = update.disc_number {
        sets.push("disc_number = ?");
        params.push(match v { Some(n) => rusqlite::types::Value::Integer(n as i64), None => rusqlite::types::Value::Null });
    }
    if let Some(v) = &update.picture_base64 {
        let has = match v { Some(b64) => if b64.is_empty() { 0 } else { 1 }, None => 0 };
        sets.push("has_cover = ?");
        params.push(rusqlite::types::Value::Integer(has));
    }

    if sets.is_empty() { return Ok(()); }

    let hidden_filter = live_track_filter(conn)?;
    let sql = format!(
        "UPDATE tracks SET {} WHERE {where_column} = ?{hidden_filter}",
        sets.join(", ")
    );
    params.push(where_value);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    stmt.execute(rusqlite::params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Update metadata for multiple tracks in a single transaction.
/// This is significantly faster than calling update_track_metadata in a loop
/// when updating many tracks at once.
pub fn batch_update_track_metadata(
    conn: &rusqlite::Connection,
    updates: &[(&str, &crate::metadata::MetadataUpdate)],
) -> Result<(), String> {
    if updates.is_empty() {
        return Ok(());
    }
    // Use a deferred transaction to batch all updates. The closure scope drops
    // each statement before commit and gives every error one rollback path.
    conn.execute_batch("BEGIN DEFERRED")
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        for (path, update) in updates {
            update_track_metadata(conn, path, update)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error.to_string());
            }
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

pub fn set_track_rating(conn: &rusqlite::Connection, path: &str, rating: Option<i64>) -> Result<(), String> {
    set_track_rating_event(conn, path, rating, None)
}

/// [`set_track_rating`] with the client's event id (Wrapped sync): the history
/// row is skipped when the id was already recorded, so a re-sent rating does
/// not double-count in rating_history. The current rating on the track is
/// always set — replaying it is harmless.
pub fn set_track_rating_event(
    conn: &rusqlite::Connection,
    path: &str,
    rating: Option<i64>,
    client_event_id: Option<&str>,
) -> Result<(), String> {
    let hidden_filter = live_track_filter(conn)?;
    conn.execute(
        &format!("UPDATE tracks SET rating = ?1 WHERE path = ?2{hidden_filter}"),
        rusqlite::params![rating, path],
    ).map_err(|e| e.to_string())?;
    // Keep the timestamped history (Wrapped: ratings given over time). A
    // cleared rating is recorded with a NULL value so the timeline knows.
    // Hidden/archived paths are a no-op, matching record_play_event: neither
    // the current rating nor durable history may be mutated behind the library.
    if let Ok(track_id) = conn.query_row(
        &format!("SELECT id FROM tracks WHERE path = ?1{hidden_filter}"),
        [path],
        |r| r.get::<_, i64>(0),
    ) {
        let now = now_secs()?;
        conn.execute(
            "INSERT INTO rating_history (track_id, rating, rated_at, client_event_id) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(client_event_id) DO NOTHING",
            rusqlite::params![track_id, rating, now, client_event_id],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn update_track_path(conn: &rusqlite::Connection, old_path: &str, new_path: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE tracks SET path = ?1 WHERE path = ?2",
        rusqlite::params![new_path, old_path],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

/// Checked rename update used by the serialized move critical section. The id
/// and expected old path prevent a stale resolver from updating a different
/// generation of the track, and `rows_affected == 1` makes a silent no-op an
/// error that can trigger compensation after the file move.
pub fn update_track_path_checked(
    conn: &rusqlite::Connection,
    id: i64,
    old_path: &str,
    new_path: &str,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE tracks SET path = ?1
             WHERE id = ?2 AND path = ?3 AND deleted_at IS NULL AND archived_at IS NULL",
            rusqlite::params![new_path, id, old_path],
        )
        .map_err(|e| e.to_string())?;
    if changed != 1 {
        return Err(format!(
            "Track {id} changed from expected path {old_path} before its catalog update"
        ));
    }
    Ok(())
}

pub fn record_track_backup(conn: &rusqlite::Connection, track_path: &str, backup_path: &str) -> Result<(), String> {
    let created_at = now_secs()?;
    conn.execute(
        "INSERT INTO track_backups (track_path, backup_path, created_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![track_path, backup_path, created_at],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_latest_track_backup(conn: &rusqlite::Connection, track_path: &str) -> Result<Option<TrackBackupRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, track_path, backup_path, created_at FROM track_backups \
             WHERE track_path = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
        ).map_err(|e| e.to_string())?;
    let mut rows = stmt.query(rusqlite::params![track_path]).map_err(|e| e.to_string())?;
    if let Some(r) = rows.next().map_err(|e| e.to_string())? {
        return Ok(Some(TrackBackupRecord {
            id: r.get(0).map_err(|e| e.to_string())?,
            track_path: r.get(1).map_err(|e| e.to_string())?,
            backup_path: r.get(2).map_err(|e| e.to_string())?,
            created_at: r.get(3).map_err(|e| e.to_string())?,
        }));
    }
    Ok(None)
}

/// Record a play of the track at `path`. `device_name` is the optional
/// per-device name the play is attributed to in play history.
pub fn record_play(
    conn: &rusqlite::Connection,
    path: &str,
    device_name: Option<&str>,
) -> Result<(), String> {
    record_play_with_duration(conn, path, device_name, None)
}

/// Record a play with the seconds actually listened (NER-325). A `duration_secs`
/// of `None` means the client did not report one, and the row stays NULL so
/// statistics can estimate it from the track's catalog duration; the daily
/// rollup always gets a number, falling back to that same estimate.
pub fn record_play_with_duration(
    conn: &rusqlite::Connection,
    path: &str,
    device_name: Option<&str>,
    duration_secs: Option<i64>,
) -> Result<(), String> {
    record_play_profile(conn, path, device_name, duration_secs, 1)
}

/// Record a play attributed to a profile (NER-326). Unknown profile ids fall
/// back to the default profile rather than being rejected, so a client whose
/// profile list is stale can still record the play.
pub fn record_play_profile(
    conn: &rusqlite::Connection,
    path: &str,
    device_name: Option<&str>,
    duration_secs: Option<i64>,
    profile_id: i64,
) -> Result<(), String> {
    record_play_event(conn, path, device_name, duration_secs, profile_id, None)
}

/// [`record_play_profile`] with the client's event id (Wrapped sync). A play
/// whose `client_event_id` was already recorded is a replay: the history row
/// insert is a no-op and no counters or rollups move, so syncing is idempotent.
pub fn record_play_event(
    conn: &rusqlite::Connection,
    path: &str,
    device_name: Option<&str>,
    duration_secs: Option<i64>,
    profile_id: i64,
    client_event_id: Option<&str>,
) -> Result<(), String> {
    let profile_id = if profile_exists(conn, profile_id)? { profile_id } else { 1 };
    let now = now_secs()?;
    // (id, catalog duration, artist, album, genre, year) of the track, if it
    // exists. The extra columns feed the Wrapped entity rollups.
    type TrackRow = (
        i64,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
    );
    let track: Option<TrackRow> = conn
        .query_row(
            "SELECT id, duration_secs, artist, album, genre, year FROM tracks WHERE path = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
            [path],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .ok();
    if let Some((id, track_duration, artist, album, genre, year)) = track {
        let reported = duration_secs
            .filter(|d| *d >= 0)
            .map(|d| d.min(86_400));
        let estimated = reported
            .or(track_duration)
            .unwrap_or(0)
            .min(86_400);
        let inserted = conn.execute(
            "INSERT INTO play_history (track_id, played_at, device_name, duration_played, profile_id, client_event_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(client_event_id) DO NOTHING",
            rusqlite::params![id, now, device_name, reported, profile_id, client_event_id],
        ).map_err(|e| e.to_string())?;
        if inserted == 0 {
            // Replay of an event this server already recorded: leave every
            // counter and rollup untouched.
            return Ok(());
        }
        conn.execute(
            "UPDATE tracks SET play_count = COALESCE(play_count, 0) + 1, last_played_at = ?1 WHERE path = ?2",
            rusqlite::params![now, path],
        ).map_err(|e| e.to_string())?;
        // Daily rollup (NER-325): keep one totals row per day so
        // prune_play_history can drop old rows without losing the weekly
        // listening graph. Increment-only — the rollup mirrors live rows.
        let day = now - (now % 86_400);
        conn.execute(
            "INSERT INTO play_history_daily (day_unix, plays, listening_secs)
             VALUES (?1, 1, ?2)
             ON CONFLICT(day_unix) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            rusqlite::params![day, estimated],
        ).map_err(|e| e.to_string())?;
        // The same totals per profile (NER-326), so the weekly graph can be
        // scoped to one profile or a set of them. The aggregate table above
        // keeps covering the "all profiles" case untouched.
        conn.execute(
            "INSERT INTO play_history_daily_profiles (day_unix, profile_id, plays, listening_secs)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(day_unix, profile_id) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            rusqlite::params![day, profile_id, estimated],
        ).map_err(|e| e.to_string())?;
        // Wrapped rollups (2027+): week, year×weekday×hour and month×entity
        // aggregates that survive prune_play_history. All use server-local
        // time, same as the clock endpoint, and epoch-aligned weeks, same as
        // the weekly graph.
        let week = now - (now % (7 * 86_400));
        conn.execute(
            "INSERT INTO play_history_weekly_profiles (week_unix, profile_id, plays, listening_secs)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(week_unix, profile_id) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            rusqlite::params![week, profile_id, estimated],
        ).map_err(|e| e.to_string())?;
        let (local_year, weekday, hour, month_unix): (i64, i64, i64, i64) = conn
            .query_row(
                "SELECT CAST(strftime('%Y', ?1, 'unixepoch', 'localtime') AS INTEGER),
                        CAST(strftime('%w', ?1, 'unixepoch', 'localtime') AS INTEGER),
                        CAST(strftime('%H', ?1, 'unixepoch', 'localtime') AS INTEGER),
                        CAST(strftime('%s', ?1, 'unixepoch', 'localtime', 'start of month', 'utc') AS INTEGER)",
                [now],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO play_hour_year_profiles (year, profile_id, weekday, hour, plays, listening_secs)
             VALUES (?1, ?2, ?3, ?4, 1, ?5)
             ON CONFLICT(year, profile_id, weekday, hour) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            rusqlite::params![local_year, profile_id, weekday, hour, estimated],
        ).map_err(|e| e.to_string())?;
        // One row per entity the play touches: track, artist, album, genre,
        // release year and device. Empty artist/album/genre are skipped;
        // a play with no device name counts under "unknown".
        let mut entities: Vec<(&str, String)> = vec![("track", id.to_string())];
        if let Some(a) = artist.filter(|s| !s.trim().is_empty()) {
            entities.push(("artist", a));
        }
        if let Some(a) = album.filter(|s| !s.trim().is_empty()) {
            entities.push(("album", a));
        }
        if let Some(g) = genre.filter(|s| !s.trim().is_empty()) {
            entities.push(("genre", g));
        }
        if let Some(y) = year {
            entities.push(("year", y.to_string()));
        }
        entities.push((
            "device",
            device_name
                .map(|d| d.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
        ));
        for (entity_type, entity_key) in &entities {
            conn.execute(
                "INSERT INTO play_rollup_entities (month_unix, profile_id, entity_type, entity_key, seconds, plays)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1)
                 ON CONFLICT(month_unix, profile_id, entity_type, entity_key) DO UPDATE SET
                    seconds = seconds + excluded.seconds,
                    plays = plays + excluded.plays",
                rusqlite::params![month_unix, profile_id, entity_type, entity_key, estimated],
            ).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT OR IGNORE INTO discoveries (profile_id, entity_type, entity_key, first_played_at)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![profile_id, entity_type, entity_key, now],
            ).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ── Profiles (NER-326) ────────────────────────────────────────────────────

/// One listening profile. Profiles scope play history and listening stats to
/// a person; the library, playlists and ratings stay shared.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Profile {
    pub id: i64,
    pub name: String,
    /// True for profile 1, the default that cannot be deleted.
    pub is_default: bool,
}

/// Name of the default profile created for every database.
pub const DEFAULT_PROFILE_NAME: &str = "You";

/// All profiles, default first.
pub fn list_profiles(conn: &rusqlite::Connection) -> Result<Vec<Profile>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name FROM profiles ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Profile {
                id: r.get(0)?,
                name: r.get(1)?,
                is_default: r.get::<_, i64>(0)? == 1,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Whether a profile with this id exists.
pub fn profile_exists(conn: &rusqlite::Connection, id: i64) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?1)",
        [id],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n != 0)
    .map_err(|e| e.to_string())
}

/// Create a profile. The name is trimmed and must be 1..=64 characters.
pub fn create_profile(conn: &rusqlite::Connection, name: &str) -> Result<Profile, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err("Profile name must be 1 to 64 characters".to_string());
    }
    let now = now_secs()?;
    conn.execute(
        "INSERT INTO profiles (name, created_at) VALUES (?1, ?2)",
        rusqlite::params![name, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(Profile {
        id: conn.last_insert_rowid(),
        name: name.to_string(),
        is_default: false,
    })
}

/// Rename a profile. The default profile can be renamed too; only its id is
/// fixed, because play history rows point at it.
pub fn rename_profile(conn: &rusqlite::Connection, id: i64, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err("Profile name must be 1 to 64 characters".to_string());
    }
    if !profile_exists(conn, id)? {
        return Err(format!("Profile {id} not found"));
    }
    conn.execute(
        "UPDATE profiles SET name = ?1 WHERE id = ?2",
        rusqlite::params![name, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Delete a profile and move its play history to the default profile. The
/// default profile itself cannot be deleted, and the last remaining profile
/// cannot be either — with one profile the feature is off, not broken.
pub fn delete_profile(conn: &rusqlite::Connection, id: i64) -> Result<(), String> {
    if id == 1 {
        return Err("The default profile cannot be deleted".to_string());
    }
    if !profile_exists(conn, id)? {
        return Err(format!("Profile {id} not found"));
    }
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if count <= 1 {
        return Err("The last profile cannot be deleted".to_string());
    }
    conn.execute_batch("BEGIN DEFERRED")
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        conn.execute(
            "UPDATE play_history SET profile_id = 1 WHERE profile_id = ?1",
            [id],
        )
        .map_err(|e| e.to_string())?;
        // Merge the per-profile daily rollup rows into the default profile's so
        // the weekly graph keeps its history after the profile is gone.
        conn.execute(
            "INSERT INTO play_history_daily_profiles (day_unix, profile_id, plays, listening_secs)
             SELECT day_unix, 1, plays, listening_secs
             FROM play_history_daily_profiles WHERE profile_id = ?1
             ON CONFLICT(day_unix, profile_id) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM play_history_daily_profiles WHERE profile_id = ?1",
            [id],
        )
        .map_err(|e| e.to_string())?;
        // Merge the Wrapped rollups into the default profile too, so year-end
        // stats survive the profile being deleted.
        conn.execute(
            "INSERT INTO play_history_weekly_profiles (week_unix, profile_id, plays, listening_secs)
             SELECT week_unix, 1, plays, listening_secs
             FROM play_history_weekly_profiles WHERE profile_id = ?1
             ON CONFLICT(week_unix, profile_id) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM play_history_weekly_profiles WHERE profile_id = ?1",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO play_hour_year_profiles (year, profile_id, weekday, hour, plays, listening_secs)
             SELECT year, 1, weekday, hour, plays, listening_secs
             FROM play_hour_year_profiles WHERE profile_id = ?1
             ON CONFLICT(year, profile_id, weekday, hour) DO UPDATE SET
                plays = plays + excluded.plays,
                listening_secs = listening_secs + excluded.listening_secs",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM play_hour_year_profiles WHERE profile_id = ?1",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO play_rollup_entities (month_unix, profile_id, entity_type, entity_key, seconds, plays)
             SELECT month_unix, 1, entity_type, entity_key, seconds, plays
             FROM play_rollup_entities WHERE profile_id = ?1
             ON CONFLICT(month_unix, profile_id, entity_type, entity_key) DO UPDATE SET
                seconds = seconds + excluded.seconds,
                plays = plays + excluded.plays",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM play_rollup_entities WHERE profile_id = ?1",
            [id],
        )
        .map_err(|e| e.to_string())?;
        // Keep the earliest first-play date when both profiles discovered it.
        conn.execute(
            "INSERT INTO discoveries (profile_id, entity_type, entity_key, first_played_at)
             SELECT 1, entity_type, entity_key, first_played_at
             FROM discoveries WHERE profile_id = ?1
             ON CONFLICT(profile_id, entity_type, entity_key) DO UPDATE SET
                first_played_at = MIN(discoveries.first_played_at, excluded.first_played_at)",
            [id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM discoveries WHERE profile_id = ?1", [id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM profiles WHERE id = ?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error.to_string());
            }
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

// ── Play history ──────────────────────────────────────────────────────────

pub fn prune_play_history(conn: &rusqlite::Connection, older_than_secs: i64) -> Result<(), String> {
    let cutoff = now_secs()? - older_than_secs;
    conn.execute("DELETE FROM play_history WHERE played_at < ?1", [cutoff])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Rebuild `play_history_daily` from the rows that are still in
/// `play_history`. Days whose rows were pruned keep their rollup totals, so
/// this only ever grows (or corrects) the past — it never shrinks it.
pub fn refresh_play_history_rollup(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "INSERT INTO play_history_daily (day_unix, plays, listening_secs)
         SELECT ph.played_at - (ph.played_at % 86400),
                COUNT(*),
                COALESCE(SUM(COALESCE(ph.duration_played, t.duration_secs, 0)), 0)
         FROM play_history ph
         JOIN tracks t ON t.id = ph.track_id
         GROUP BY ph.played_at - (ph.played_at % 86400)
         ON CONFLICT(day_unix) DO UPDATE SET
            plays = excluded.plays,
            listening_secs = excluded.listening_secs",
    )
    .map_err(|e| e.to_string())
}

/// Seed the Wrapped rollups (2027+) from the rows that are still in
/// `play_history`, so hour-of-day / weekday / heatmap / entity stats cover
/// history recorded before those tables existed. Buckets whose raw rows were
/// pruned keep their rollup totals (the SELECT produces no row for them, so
/// the ON CONFLICT never fires); buckets with remaining rows are recomputed
/// from those rows, which matches what record_play_event already accumulated
/// — so re-running this is idempotent and never double-counts. Server-local
/// time everywhere, same as record_play_event.
pub fn refresh_wrapped_rollups(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "INSERT INTO play_history_daily_profiles (day_unix, profile_id, plays, listening_secs)
         SELECT ph.played_at - (ph.played_at % 86400), ph.profile_id, COUNT(*),
                COALESCE(SUM(COALESCE(ph.duration_played, t.duration_secs, 0)), 0)
         FROM play_history ph JOIN tracks t ON t.id = ph.track_id
         GROUP BY ph.played_at - (ph.played_at % 86400), ph.profile_id
         ON CONFLICT(day_unix, profile_id) DO UPDATE SET
            plays = excluded.plays,
            listening_secs = excluded.listening_secs;

         INSERT INTO play_history_weekly_profiles (week_unix, profile_id, plays, listening_secs)
         SELECT ph.played_at - (ph.played_at % (7 * 86400)), ph.profile_id, COUNT(*),
                COALESCE(SUM(COALESCE(ph.duration_played, t.duration_secs, 0)), 0)
         FROM play_history ph JOIN tracks t ON t.id = ph.track_id
         GROUP BY ph.played_at - (ph.played_at % (7 * 86400)), ph.profile_id
         ON CONFLICT(week_unix, profile_id) DO UPDATE SET
            plays = excluded.plays,
            listening_secs = excluded.listening_secs;

         INSERT INTO play_hour_year_profiles (year, profile_id, weekday, hour, plays, listening_secs)
         SELECT CAST(strftime('%Y', ph.played_at, 'unixepoch', 'localtime') AS INTEGER),
                ph.profile_id,
                CAST(strftime('%w', ph.played_at, 'unixepoch', 'localtime') AS INTEGER),
                CAST(strftime('%H', ph.played_at, 'unixepoch', 'localtime') AS INTEGER),
                COUNT(*),
                COALESCE(SUM(COALESCE(ph.duration_played, t.duration_secs, 0)), 0)
         FROM play_history ph JOIN tracks t ON t.id = ph.track_id
         GROUP BY 1, 2, 3, 4
         ON CONFLICT(year, profile_id, weekday, hour) DO UPDATE SET
            plays = excluded.plays,
            listening_secs = excluded.listening_secs;

         INSERT INTO play_rollup_entities (month_unix, profile_id, entity_type, entity_key, seconds, plays)
         WITH base AS (
             SELECT CAST(strftime('%s', ph.played_at, 'unixepoch', 'localtime', 'start of month', 'utc') AS INTEGER) AS month_unix,
                    ph.profile_id,
                    ph.played_at,
                    COALESCE(ph.duration_played, t.duration_secs, 0) AS secs,
                    t.id AS track_id, t.artist, t.album, t.genre, t.year, ph.device_name
             FROM play_history ph JOIN tracks t ON t.id = ph.track_id
         ),
         ents AS (
             SELECT month_unix, profile_id, 'track' AS entity_type, CAST(track_id AS TEXT) AS entity_key, played_at, secs FROM base
             UNION ALL SELECT month_unix, profile_id, 'artist', artist, played_at, secs FROM base WHERE artist IS NOT NULL AND trim(artist) <> ''
             UNION ALL SELECT month_unix, profile_id, 'album', album, played_at, secs FROM base WHERE album IS NOT NULL AND trim(album) <> ''
             UNION ALL SELECT month_unix, profile_id, 'genre', genre, played_at, secs FROM base WHERE genre IS NOT NULL AND trim(genre) <> ''
             UNION ALL SELECT month_unix, profile_id, 'year', CAST(year AS TEXT), played_at, secs FROM base WHERE year IS NOT NULL
             UNION ALL SELECT month_unix, profile_id, 'device', CASE WHEN device_name IS NULL THEN 'unknown' ELSE device_name END, played_at, secs FROM base
         )
         SELECT month_unix, profile_id, entity_type, entity_key, SUM(secs), COUNT(*)
         FROM ents
         GROUP BY month_unix, profile_id, entity_type, entity_key
         ON CONFLICT(month_unix, profile_id, entity_type, entity_key) DO UPDATE SET
            seconds = excluded.seconds,
            plays = excluded.plays;

         INSERT OR IGNORE INTO discoveries (profile_id, entity_type, entity_key, first_played_at)
         WITH base AS (
             SELECT ph.profile_id, ph.played_at,
                    t.id AS track_id, t.artist, t.album, t.genre, t.year, ph.device_name
             FROM play_history ph JOIN tracks t ON t.id = ph.track_id
         ),
         ents AS (
             SELECT profile_id, 'track' AS entity_type, CAST(track_id AS TEXT) AS entity_key, played_at FROM base
             UNION ALL SELECT profile_id, 'artist', artist, played_at FROM base WHERE artist IS NOT NULL AND trim(artist) <> ''
             UNION ALL SELECT profile_id, 'album', album, played_at FROM base WHERE album IS NOT NULL AND trim(album) <> ''
             UNION ALL SELECT profile_id, 'genre', genre, played_at FROM base WHERE genre IS NOT NULL AND trim(genre) <> ''
             UNION ALL SELECT profile_id, 'year', CAST(year AS TEXT), played_at FROM base WHERE year IS NOT NULL
             UNION ALL SELECT profile_id, 'device', CASE WHEN device_name IS NULL THEN 'unknown' ELSE device_name END, played_at FROM base
         )
         SELECT profile_id, entity_type, entity_key, MIN(played_at)
         FROM ents
         GROUP BY profile_id, entity_type, entity_key",
    )
    .map_err(|e| e.to_string())
}

// ── Listening statistics (NER-325) ──────────────────────────────────────────────

/// Seconds counted for one play: the client-reported listening time when the
/// client sent one, otherwise the track's catalog duration as an estimate
/// (rows recorded before `duration_played` existed have no measured value).
const LISTENED_SECS_SQL: &str = "COALESCE(ph.duration_played, t.duration_secs, 0)";

fn window_cutoff(days: i64) -> Result<i64, String> {
    Ok(now_secs()? - days.max(0) * 86_400)
}

/// SQL fragment that restricts a play-history query to a set of profiles.
/// Empty when no filter is given — the query then covers all profiles, which
/// is what every pre-profiles caller expects (NER-326).
fn profile_in_clause(profiles: Option<&[i64]>) -> String {
    match profiles {
        None | Some([]) => String::new(),
        Some(ids) => format!(
            " AND ph.profile_id IN ({})",
            ids.iter().map(|_| "?").collect::<Vec<_>>().join(",")
        ),
    }
}

/// The bound values that pair with [`profile_in_clause`], in placeholder order.
fn profile_params(profiles: Option<&[i64]>) -> Vec<rusqlite::types::Value> {
    match profiles {
        None | Some([]) => Vec::new(),
        Some(ids) => ids
            .iter()
            .map(|&id| rusqlite::types::Value::Integer(id))
            .collect(),
    }
}
/// Listening totals over a look-back window.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ListeningSummary {
    /// The look-back window the numbers were computed over, in days.
    pub days: i64,
    /// Plays recorded inside the window.
    pub plays: i64,
    /// Total listening time in seconds (measured, or estimated per row).
    pub listening_secs: i64,
    /// Distinct tracks played inside the window.
    pub unique_tracks: i64,
    /// Distinct artists played inside the window.
    pub unique_artists: i64,
    /// Distinct albums played inside the window.
    pub unique_albums: i64,
}

pub fn get_listening_summary(
    conn: &rusqlite::Connection,
    days: i64,
) -> Result<ListeningSummary, String> {
    get_listening_summary_profile(conn, days, None)
}

/// [`get_listening_summary`] restricted to a set of profiles (NER-326).
/// `None` or an empty slice covers all profiles.
pub fn get_listening_summary_profile(
    conn: &rusqlite::Connection,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<ListeningSummary, String> {
    let cutoff = window_cutoff(days)?;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    conn.query_row(
        &format!(
            "SELECT COUNT(*), \
                    COALESCE(SUM({lis}), 0), \
                    COUNT(DISTINCT ph.track_id), \
                    COUNT(DISTINCT LOWER(TRIM(COALESCE(t.artist, '')))), \
                    COUNT(DISTINCT LOWER(TRIM(COALESCE(t.album, ''))) || '|||' || LOWER(TRIM(COALESCE(t.album_artist, '')))) \
             FROM play_history ph \
             JOIN tracks t ON t.id = ph.track_id \
             WHERE ph.played_at >= ?1{profiles}",
            lis = LISTENED_SECS_SQL,
            profiles = profile_in_clause(profiles)
        ),
        rusqlite::params_from_iter(params.iter()),
        |r| {
            Ok(ListeningSummary {
                days: days.max(0),
                plays: r.get(0)?,
                listening_secs: r.get(1)?,
                unique_tracks: r.get(2)?,
                unique_artists: r.get(3)?,
                unique_albums: r.get(4)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

/// One track's play and listening totals over the window.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TopTrackStat {
    pub track_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub plays: i64,
    pub listening_secs: i64,
}

pub fn get_top_tracks_by_time(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
) -> Result<Vec<TopTrackStat>, String> {
    get_top_tracks_by_time_profile(conn, limit, days, None)
}

/// [`get_top_tracks_by_time`] restricted to a set of profiles (NER-326).
pub fn get_top_tracks_by_time_profile(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<TopTrackStat>, String> {
    let cutoff = window_cutoff(days)?;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    params.push(rusqlite::types::Value::Integer(limit.clamp(1, 500)));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT ph.track_id, \
                    COALESCE(t.title, ''), COALESCE(t.artist, ''), COALESCE(t.album, ''), \
                    COUNT(*) AS plays, \
                    COALESCE(SUM({lis}), 0) AS secs \
             FROM play_history ph \
             JOIN tracks t ON t.id = ph.track_id \
             WHERE ph.played_at >= ?1{profiles} \
             GROUP BY ph.track_id \
             ORDER BY secs DESC, plays DESC, MAX(ph.played_at) DESC \
             LIMIT ?",
            lis = LISTENED_SECS_SQL,
            profiles = profile_in_clause(profiles)
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(TopTrackStat {
                track_id: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                album: r.get(3)?,
                plays: r.get(4)?,
                listening_secs: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

/// One artist's play and listening totals over the window.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TopArtistStat {
    pub artist: String,
    pub plays: i64,
    pub listening_secs: i64,
}

pub fn get_top_artists_by_time(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
) -> Result<Vec<TopArtistStat>, String> {
    get_top_artists_by_time_profile(conn, limit, days, None)
}

/// [`get_top_artists_by_time`] restricted to a set of profiles (NER-326).
pub fn get_top_artists_by_time_profile(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<TopArtistStat>, String> {
    let cutoff = window_cutoff(days)?;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    params.push(rusqlite::types::Value::Integer(limit.clamp(1, 500)));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT MAX(COALESCE(t.artist, '')) AS artist, \
                    COUNT(*) AS plays, \
                    COALESCE(SUM({lis}), 0) AS secs \
             FROM play_history ph \
             JOIN tracks t ON t.id = ph.track_id \
             WHERE ph.played_at >= ?1{profiles} \
             GROUP BY LOWER(TRIM(COALESCE(t.artist, ''))) \
             ORDER BY secs DESC, plays DESC, MIN(ph.played_at) DESC \
             LIMIT ?",
            lis = LISTENED_SECS_SQL,
            profiles = profile_in_clause(profiles)
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(TopArtistStat {
                artist: r.get(0)?,
                plays: r.get(1)?,
                listening_secs: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

/// One album's play and listening totals over the window.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TopAlbumStat {
    pub album: String,
    pub album_artist: String,
    pub plays: i64,
    pub listening_secs: i64,
}

pub fn get_top_albums_by_time(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
) -> Result<Vec<TopAlbumStat>, String> {
    get_top_albums_by_time_profile(conn, limit, days, None)
}

/// [`get_top_albums_by_time`] restricted to a set of profiles (NER-326).
pub fn get_top_albums_by_time_profile(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<TopAlbumStat>, String> {
    let cutoff = window_cutoff(days)?;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    params.push(rusqlite::types::Value::Integer(limit.clamp(1, 500)));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT CASE WHEN TRIM(COALESCE(t.album, '')) = '' THEN 'Unknown Album' ELSE TRIM(t.album) END AS album, \
                    CASE WHEN TRIM(COALESCE(t.album_artist, t.artist, '')) = '' THEN 'Unknown Artist' ELSE TRIM(COALESCE(t.album_artist, t.artist, '')) END AS album_artist, \
                    COUNT(*) AS plays, \
                    COALESCE(SUM({lis}), 0) AS secs \
             FROM play_history ph \
             JOIN tracks t ON t.id = ph.track_id \
             WHERE ph.played_at >= ?1{profiles} \
             GROUP BY LOWER(CASE WHEN TRIM(COALESCE(t.album, '')) = '' THEN 'Unknown Album' ELSE TRIM(t.album) END) \
                    || '|||' || \
                      LOWER(CASE WHEN TRIM(COALESCE(t.album_artist, t.artist, '')) = '' THEN 'Unknown Artist' ELSE TRIM(COALESCE(t.album_artist, t.artist, '')) END) \
             ORDER BY secs DESC, plays DESC, MIN(ph.played_at) DESC \
             LIMIT ?",
            lis = LISTENED_SECS_SQL,
            profiles = profile_in_clause(profiles)
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(TopAlbumStat {
                album: r.get(0)?,
                album_artist: r.get(1)?,
                plays: r.get(2)?,
                listening_secs: r.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

/// One bucket of the weekly listening graph.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ListeningWeek {
    /// Start of the week as a Unix timestamp. Weeks are 7-day buckets aligned
    /// to the Unix epoch (a Thursday), so bucket edges stay stable for charts.
    pub week_start: i64,
    pub plays: i64,
    pub listening_secs: i64,
}

/// Listening time per week for the last `weeks` weeks, oldest first, empty
/// weeks included so a chart can plot a continuous line. Reads the daily
/// rollup, which survives `prune_play_history`.
pub fn get_listening_time_by_week(
    conn: &rusqlite::Connection,
    weeks: i64,
) -> Result<Vec<ListeningWeek>, String> {
    get_listening_time_by_week_profile(conn, weeks, None)
}

/// [`get_listening_time_by_week`] restricted to a set of profiles (NER-326).
/// With no filter the aggregate rollup is read, exactly as before; a filter
/// reads the per-profile rollup so weeks keep totals per person.
pub fn get_listening_time_by_week_profile(
    conn: &rusqlite::Connection,
    weeks: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<ListeningWeek>, String> {
    let weeks = weeks.clamp(1, 104);
    let now = now_secs()?;
    let week_secs: i64 = 7 * 86_400;
    let this_week_start = now - (now % week_secs);
    let window_start = this_week_start - (weeks - 1) * week_secs;

    let (sql, params): (String, Vec<rusqlite::types::Value>) = match profiles {
        None | Some([]) => (
            "SELECT day_unix, plays, listening_secs FROM play_history_daily WHERE day_unix >= ?1"
                .to_string(),
            vec![rusqlite::types::Value::Integer(window_start)],
        ),
        Some(ids) => (
            format!(
                "SELECT day_unix, plays, listening_secs \
                 FROM play_history_daily_profiles WHERE day_unix >= ?1 AND profile_id IN ({})",
                ids.iter().map(|_| "?").collect::<Vec<_>>().join(",")
            ),
            std::iter::once(rusqlite::types::Value::Integer(window_start))
                .chain(ids.iter().map(|&id| rusqlite::types::Value::Integer(id)))
                .collect(),
        ),
    };

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let daily: Vec<(i64, i64, i64)> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut buckets: std::collections::HashMap<i64, (i64, i64)> =
        std::collections::HashMap::new();
    for (day, plays, secs) in daily {
        let week_start = day - (day % week_secs);
        let entry = buckets.entry(week_start).or_insert((0, 0));
        entry.0 += plays;
        entry.1 += secs;
    }

    let mut out = Vec::with_capacity(weeks as usize);
    for w in 0..weeks {
        let week_start = window_start + w * week_secs;
        let (plays, secs) = buckets.get(&week_start).copied().unwrap_or((0, 0));
        out.push(ListeningWeek {
            week_start,
            plays,
            listening_secs: secs,
        });
    }
    Ok(out)
}

/// One hour-of-day bucket of the listening clock.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ClockBucket {
    /// Hour of the day, 0-23, in the server's local timezone.
    pub hour: i64,
    pub plays: i64,
    pub listening_secs: i64,
}

/// A single play event: unix timestamp + how much of the track was listened to.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PlayEvent {
    /// Unix timestamp (seconds) of when the play started.
    pub played_at: i64,
    pub listening_secs: i64,
}

/// Raw play events inside the window, oldest first — enough to build streaks,
/// session stats and weekday×hour heatmaps client-side.
pub fn get_play_timeline_profile(
    conn: &rusqlite::Connection,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<PlayEvent>, String> {
    let cutoff = window_cutoff(days)?;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT ph.played_at, COALESCE({lis}, 0) \
             FROM play_history ph \
             JOIN tracks t ON t.id = ph.track_id \
             WHERE ph.played_at >= ?1{profiles} \
             ORDER BY ph.played_at",
            lis = LISTENED_SECS_SQL,
            profiles = profile_in_clause(profiles)
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(PlayEvent {
                played_at: r.get(0)?,
                listening_secs: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// [`get_play_timeline_profile`] without profile scoping.
pub fn get_play_timeline(conn: &rusqlite::Connection, days: i64) -> Result<Vec<PlayEvent>, String> {
    get_play_timeline_profile(conn, days, None)
}

/// How listening is spread over the hours of the day, inside the window.
pub fn get_play_clock(conn: &rusqlite::Connection, days: i64) -> Result<Vec<ClockBucket>, String> {
    get_play_clock_profile(conn, days, None)
}

/// [`get_play_clock`] restricted to a set of profiles (NER-326).
pub fn get_play_clock_profile(
    conn: &rusqlite::Connection,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<ClockBucket>, String> {
    let cutoff = window_cutoff(days)?;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT CAST(strftime('%H', ph.played_at, 'unixepoch', 'localtime') AS INTEGER) AS hour, \
                    COUNT(*) AS plays, \
                    COALESCE(SUM({lis}), 0) AS secs \
             FROM play_history ph \
             JOIN tracks t ON t.id = ph.track_id \
             WHERE ph.played_at >= ?1{profiles} \
             GROUP BY hour \
             ORDER BY hour",
            lis = LISTENED_SECS_SQL,
            profiles = profile_in_clause(profiles)
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(ClockBucket {
                hour: r.get(0)?,
                plays: r.get(1)?,
                listening_secs: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

/// Last N distinct played tracks, most recent first.
pub fn load_recently_played(conn: &rusqlite::Connection, limit: i64) -> Result<Vec<CatalogTrack>, String> {
    load_recently_played_profile(conn, limit, None)
}

/// [`load_recently_played`] restricted to a set of profiles (NER-326).
pub fn load_recently_played_profile(
    conn: &rusqlite::Connection,
    limit: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<CatalogTrack>, String> {
    // Placeholder order in the SQL is the WHERE IN (?)s first, LIMIT ? last.
    let mut params: Vec<rusqlite::types::Value> = profile_params(profiles);
    params.push(rusqlite::types::Value::Integer(limit.clamp(1, 500)));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT track_id FROM play_history{filter} \
             GROUP BY track_id \
             ORDER BY MAX(played_at) DESC \
             LIMIT ?",
            filter = match profiles {
                None | Some([]) => String::new(),
                Some(ids) => format!(
                    " WHERE profile_id IN ({})",
                    ids.iter().map(|_| "?").collect::<Vec<_>>().join(",")
                ),
            }
        ))
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if ids.is_empty() { return Ok(Vec::new()); }
    load_tracks_filtered(conn, Some(&ids), None)
}

/// Most played tracks in the last N days.
pub fn load_most_played(conn: &rusqlite::Connection, limit: i64, days: i64) -> Result<Vec<CatalogTrack>, String> {
    load_most_played_profile(conn, limit, days, None)
}

/// [`load_most_played`] restricted to a set of profiles (NER-326).
pub fn load_most_played_profile(
    conn: &rusqlite::Connection,
    limit: i64,
    days: i64,
    profiles: Option<&[i64]>,
) -> Result<Vec<CatalogTrack>, String> {
    let cutoff = now_secs()? - days.max(0) * 86_400;
    let mut params: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(cutoff)];
    params.extend(profile_params(profiles));
    params.push(rusqlite::types::Value::Integer(limit.clamp(1, 500)));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT track_id FROM play_history \
             WHERE played_at >= ?1{profiles} \
             GROUP BY track_id \
             ORDER BY COUNT(*) DESC, MAX(played_at) DESC \
             LIMIT ?",
            profiles = match profiles {
                None | Some([]) => String::new(),
                Some(ids) => format!(
                    " AND profile_id IN ({})",
                    ids.iter().map(|_| "?").collect::<Vec<_>>().join(",")
                ),
            }
        ))
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if ids.is_empty() { return Ok(Vec::new()); }
    load_tracks_filtered(conn, Some(&ids), None)
}

/// Newest tracks first (created_at, falling back to mtime).
pub fn load_recently_added(conn: &rusqlite::Connection, limit: i64) -> Result<Vec<CatalogTrack>, String> {
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
    let mut conditions = Vec::new();
    if deleted_at_col { conditions.push("deleted_at IS NULL"); }
    if archived_at_col { conditions.push("archived_at IS NULL"); }
    let filter = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT id FROM tracks{filter} \
             ORDER BY COALESCE(created_at, mtime_secs) DESC, id DESC \
             LIMIT ?"
        ))
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = stmt
        .query_map([limit.clamp(1, 500)], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if ids.is_empty() { return Ok(Vec::new()); }
    load_tracks_filtered(conn, Some(&ids), None)
}

pub fn search_tracks(conn: &rusqlite::Connection, query: &str) -> Result<Vec<CatalogTrack>, String> {
    let q = query.trim();
    if q.is_empty() { return Ok(Vec::new()); }
    let fts_query: String = q
        .split_whitespace()
        .map(|w| format!("\"{}\"*", w.replace(['"', '\''], "")))
        .collect::<Vec<_>>()
        .join(" ");
    if fts_query.is_empty() { return Ok(Vec::new()); }
    let mut stmt = conn
        .prepare("SELECT rowid FROM fts_tracks WHERE fts_tracks MATCH ? ORDER BY rank LIMIT 500")
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = stmt
        .query_map([&fts_query], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if ids.is_empty() { return Ok(Vec::new()); }
    load_tracks_filtered(conn, Some(&ids), None)
}

#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LibraryStats {
    pub track_count: i64,
    pub artist_count: i64,
    pub album_count: i64,
    pub total_duration_secs: i64,
}

pub fn get_library_stats(conn: &rusqlite::Connection) -> Result<LibraryStats, String> {
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
    let mut conditions = Vec::new();
    if deleted_at_col { conditions.push("deleted_at IS NULL"); }
    if archived_at_col { conditions.push("archived_at IS NULL"); }
    let filter = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };
    let sql = format!(
        "SELECT COUNT(*), \
            COUNT(DISTINCT LOWER(TRIM(COALESCE(artist, '')))), \
            COUNT(DISTINCT LOWER(TRIM(COALESCE(album, ''))) || '|||' || LOWER(TRIM(COALESCE(album_artist, '')))), \
            COALESCE(SUM(duration_secs), 0) \
         FROM tracks {}",
        filter
    );
    conn.query_row(&sql, [], |r| {
        Ok(LibraryStats {
            track_count: r.get(0)?,
            artist_count: r.get(1)?,
            album_count: r.get(2)?,
            total_duration_secs: r.get(3)?,
        })
    }).map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
struct SmartRule {
    field: String,
    op: String,
    value: Option<serde_json::Value>,
}

const ALLOWED_SMART_FIELDS: &[&str] = &[
    "title", "artist", "album", "album_artist", "genre", "year",
    "rating", "play_count", "last_played_at", "has_cover",
];

fn smart_value_to_sqlite(v: &Option<serde_json::Value>) -> Result<rusqlite::types::Value, String> {
    match v {
        None => Err("Missing value".to_string()),
        Some(serde_json::Value::String(s)) => Ok(rusqlite::types::Value::Text(s.clone())),
        Some(serde_json::Value::Number(n)) => {
            if let Some(i) = n.as_i64() { Ok(rusqlite::types::Value::Integer(i)) }
            else if let Some(f) = n.as_f64() { Ok(rusqlite::types::Value::Real(f)) }
            else { Err("Invalid number".to_string()) }
        }
        Some(serde_json::Value::Bool(b)) => Ok(rusqlite::types::Value::Integer(if *b { 1 } else { 0 })),
        _ => Err("Unsupported value type".to_string()),
    }
}

fn build_smart_where(
    conn: &rusqlite::Connection,
    rules_json: &str,
) -> Result<(String, Vec<rusqlite::types::Value>), String> {
    let rules: Vec<SmartRule> =
        serde_json::from_str(rules_json).map_err(|e| format!("Invalid rules: {e}"))?;
    let deleted_at_col = schema_has_column(conn, "tracks", "deleted_at")?;
    let archived_at_col = schema_has_column(conn, "tracks", "archived_at")?;
    let mut field_order: Vec<String> = Vec::new();
    let mut field_groups: std::collections::HashMap<String, Vec<(String, Option<rusqlite::types::Value>)>> =
        std::collections::HashMap::new();

    for rule in &rules {
        if !ALLOWED_SMART_FIELDS.contains(&rule.field.as_str()) {
            return Err(format!("Unknown field: {}", rule.field));
        }
        let (sql, param) = match rule.op.as_str() {
            "eq" => (format!("{} = ?", rule.field), Some(smart_value_to_sqlite(&rule.value)?)),
            "neq" => (format!("{} != ?", rule.field), Some(smart_value_to_sqlite(&rule.value)?)),
            "gt" => (format!("{} > ?", rule.field), Some(smart_value_to_sqlite(&rule.value)?)),
            "gte" => (format!("{} >= ?", rule.field), Some(smart_value_to_sqlite(&rule.value)?)),
            "lt" => (format!("{} < ?", rule.field), Some(smart_value_to_sqlite(&rule.value)?)),
            "lte" => (format!("{} <= ?", rule.field), Some(smart_value_to_sqlite(&rule.value)?)),
            "is_null" => (format!("{} IS NULL", rule.field), None),
            "is_not_null" => (format!("{} IS NOT NULL", rule.field), None),
            "contains" => {
                let s = rule.value.as_ref().and_then(|v| v.as_str()).unwrap_or("");
                let escaped = s.replace('%', "\\%").replace('_', "\\_");
                (format!("{} LIKE ? ESCAPE '\\'", rule.field), Some(rusqlite::types::Value::Text(format!("%{escaped}%"))))
            }
            other => return Err(format!("Unknown operator: {other}")),
        };
        if !field_order.contains(&rule.field) { field_order.push(rule.field.clone()); }
        field_groups.entry(rule.field.clone()).or_default().push((sql, param));
    }

    let mut and_parts: Vec<String> = Vec::new();
    if deleted_at_col { and_parts.push("deleted_at IS NULL".to_string()); }
    if archived_at_col { and_parts.push("archived_at IS NULL".to_string()); }
    let mut params: Vec<rusqlite::types::Value> = Vec::new();

    for field in &field_order {
        let group = &field_groups[field];
        let sqls: Vec<&str> = group.iter().map(|(s, _)| s.as_str()).collect();
        if sqls.len() == 1 { and_parts.push(sqls[0].to_string()); }
        else { and_parts.push(format!("({})", sqls.join(" OR "))); }
        for (_, param) in group {
            if let Some(p) = param { params.push(p.clone()); }
        }
    }

    let where_sql = if and_parts.is_empty() { String::new() } else { format!("WHERE {}", and_parts.join(" AND ")) };
    Ok((where_sql, params))
}

fn count_smart_playlist_tracks(conn: &rusqlite::Connection, rules_json: &str) -> Result<i64, String> {
    let (where_sql, params) = build_smart_where(conn, rules_json)?;
    let sql = format!("SELECT COUNT(*) FROM tracks {where_sql}");
    conn.query_row(&sql, rusqlite::params_from_iter(params.iter()), |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())
}

pub fn resolve_smart_playlist_track_ids(conn: &rusqlite::Connection, rules_json: &str) -> Result<Vec<i64>, String> {
    let (where_sql, params) = build_smart_where(conn, rules_json)?;
    let sql = format!("SELECT id FROM tracks {where_sql} ORDER BY artist, album, track_number, title");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let ids: Vec<i64> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(ids)
}

pub fn create_smart_playlist(conn: &rusqlite::Connection, name: &str, rules_json: &str) -> Result<Playlist, String> {
    let now = now_secs()?;
    let next_order: i64 = conn
        .query_row("SELECT COALESCE(MAX(sort_order) + 1, 0) FROM playlists", [], |r| r.get(0))
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO playlists (name, created_at, smart_rules, sort_order) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![name, now, rules_json, next_order],
    ).map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    let track_count = count_smart_playlist_tracks(conn, rules_json).unwrap_or(0);
    Ok(Playlist { id, name: name.to_string(), track_count, icon: None, smart_rules: Some(rules_json.to_string()) })
}

pub fn set_smart_playlist_rules(conn: &rusqlite::Connection, id: i64, rules_json: Option<&str>) -> Result<(), String> {
    conn.execute(
        "UPDATE playlists SET smart_rules = ?1 WHERE id = ?2",
        rusqlite::params![rules_json, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn reorder_playlists(conn: &rusqlite::Connection, ids: &[i64]) -> Result<(), String> {
    for (i, id) in ids.iter().enumerate() {
        conn.execute(
            "UPDATE playlists SET sort_order = ?1 WHERE id = ?2",
            rusqlite::params![i as i64, id],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn reorder_playlist_tracks(conn: &rusqlite::Connection, playlist_id: i64, track_ids: &[i64]) -> Result<(), String> {
    for (i, &track_id) in track_ids.iter().enumerate() {
        conn.execute(
            "UPDATE playlist_tracks SET position = ?1 WHERE playlist_id = ?2 AND track_id = ?3",
            rusqlite::params![i as i64, playlist_id, track_id],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::TrackMetadata;

    fn mem_conn() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        // Track IDs are synthetic here; drop FK enforcement so we can test
        // lyrics storage against a track that has no catalog row.
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn
    }

    #[test]
    fn lyrics_roundtrip_and_clear() {
        let conn = mem_conn();
        let mut meta = TrackMetadata::default();
        meta.lyrics = Some("[00:01.00]line one\n[00:02.00]line two".to_string());
        meta.lyrics_format = Some("lrc".to_string());
        write_track_lyrics(&conn, 7, &meta).unwrap();
        let got = get_track_lyrics(&conn, 7).unwrap().unwrap();
        assert_eq!(got.track_id, 7);
        assert_eq!(got.lyrics, "[00:01.00]line one\n[00:02.00]line two");
        assert_eq!(got.sync_format, "lrc");

        // A rescan with no lyrics clears the stale row.
        let empty = TrackMetadata::default();
        write_track_lyrics(&conn, 7, &empty).unwrap();
        assert!(get_track_lyrics(&conn, 7).unwrap().is_none());
    }

    #[test]
    fn lyrics_absent_for_unknown_track() {
        let conn = mem_conn();
        assert!(get_track_lyrics(&conn, 999).unwrap().is_none());
    }
}
