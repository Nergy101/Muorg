//! Tests for the catalog layer — the SQLite surface every client reads through.
//!
//! `catalog/db.rs` is the widest single file in the repo and the one place a
//! regression breaks the desktop app, the web app and Android at once, since
//! all three go through it (the desktop app links `muorg-core` directly, the
//! other two over HTTP). The cases here lean towards the behaviours that have
//! actually broken: pagination bounds, soft deletes leaking into reads,
//! move detection losing a rating, and the smart-playlist rule compiler.
//!
//! Fixtures are built by inserting rows through `RootUpsert` rather than by
//! scanning a directory, so a test says what state it needs without needing
//! audio files on disk.

use muorg_core::catalog::{self as cat, CatalogTrack, RootUpsert, ScannedTrack};
use muorg_core::metadata::{MetadataUpdate, TrackMetadata};
use rusqlite::Connection;

// ---------------------------------------------------------------------------
// Fixture helpers
// ---------------------------------------------------------------------------

/// A catalog on a temp-file database.
///
/// Not `:memory:` — `Catalog::new` is the only way in from outside the crate
/// (`init_schema` is private), and it takes a path. The file goes with the
/// `TempDir`.
struct TestCatalog {
    catalog: muorg_core::catalog::Catalog,
    _dir: tempfile::TempDir,
}

impl TestCatalog {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let catalog = muorg_core::catalog::Catalog::new(&dir.path().join("test.db"))
            .expect("open catalog");
        Self { catalog, _dir: dir }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.catalog.db.lock().unwrap()
    }
}

/// Metadata with the fields the tests actually assert on set, the rest default.
fn meta(title: &str, artist: &str, album: &str) -> TrackMetadata {
    TrackMetadata {
        title: Some(title.to_string()),
        artist: Some(artist.to_string()),
        album: Some(album.to_string()),
        album_artist: Some(artist.to_string()),
        duration_secs: Some(180),
        ..TrackMetadata::default()
    }
}

/// Insert one track under `root`, returning its id.
fn insert_track(
    conn: &Connection,
    root: &str,
    path: &str,
    m: &TrackMetadata,
    content_hash: Option<&str>,
) -> i64 {
    insert_track_sized(conn, root, path, m, content_hash, None)
}

/// Insert one track with an explicit file size, for move-detection tests.
fn insert_track_sized(
    conn: &Connection,
    root: &str,
    path: &str,
    m: &TrackMetadata,
    content_hash: Option<&str>,
    file_size: Option<i64>,
) -> i64 {
    let upsert = RootUpsert::new(conn, root).expect("root must exist");
    upsert
        .upsert(&ScannedTrack {
            path,
            format: "mp3",
            mtime_secs: 1_700_000_000,
            content_hash,
            file_size,
            has_cover: false,
            meta: m,
        })
        .expect("upsert");
    conn.query_row("SELECT id FROM tracks WHERE path = ?1", [path], |r| r.get(0))
        .expect("inserted row")
}

/// A root with `n` tracks named `Track {i}`, ids returned in insertion order.
fn seed(conn: &Connection, root: &str, n: usize) -> Vec<i64> {
    cat::save_roots(conn, &[root.to_string()]).unwrap();
    (0..n)
        .map(|i| {
            let m = meta(&format!("Track {i}"), "Artist", "Album");
            insert_track(conn, root, &format!("{root}/track{i}.mp3"), &m, None)
        })
        .collect()
}

fn titles(tracks: &[CatalogTrack]) -> Vec<String> {
    tracks
        .iter()
        .map(|t| t.title.clone().unwrap_or_default())
        .collect()
}

// ---------------------------------------------------------------------------
// Roots
// ---------------------------------------------------------------------------

#[test]
fn saving_a_root_twice_keeps_one_row() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    assert_eq!(cat::load_roots(&conn).unwrap(), vec!["/music".to_string()]);
}

#[test]
fn removing_a_root_hides_it_and_its_tracks_without_deleting_them() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);
    cat::remove_root(&conn, "/music").unwrap();

    assert!(cat::load_roots(&conn).unwrap().is_empty(), "root should be hidden");
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0, "tracks should be hidden");
    // Still on disk in the DB sense: the rows are soft-deleted, which is what
    // lets re-adding the folder restore ratings and playlist membership.
    let raw: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(raw, 3, "rows should be soft-deleted, not gone");
}

#[test]
fn re_adding_a_removed_root_resurrects_it() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::remove_root(&conn, "/music").unwrap();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    assert_eq!(cat::load_roots(&conn).unwrap(), vec!["/music".to_string()]);
}

// ---------------------------------------------------------------------------
// Pagination — the desktop app loads the library in pages, and got this wrong
// ---------------------------------------------------------------------------

#[test]
fn pagination_walks_the_whole_library_without_gaps_or_repeats() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let expected = seed(&conn, "/music", 25).len();

    let mut seen: Vec<i64> = Vec::new();
    let mut offset = 0i64;
    loop {
        let (page, total) = cat::load_tracks_paginated(&conn, offset, 10).unwrap();
        assert_eq!(total, expected as i64, "total must not drift between pages");
        if page.is_empty() {
            break;
        }
        seen.extend(page.iter().map(|t| t.id));
        offset += 10;
    }

    assert_eq!(seen.len(), expected, "every track should appear exactly once");
    let mut deduped = seen.clone();
    deduped.sort_unstable();
    deduped.dedup();
    assert_eq!(deduped.len(), seen.len(), "no track should appear twice");
}

#[test]
fn pagination_breaks_equal_sort_keys_by_track_id() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let same_tags = meta("Same title", "Same artist", "Same album");
    let ids: Vec<i64> = (0..3)
        .map(|i| {
            insert_track(
                &conn,
                "/music",
                &format!("/music/copy{i}.mp3"),
                &same_tags,
                None,
            )
        })
        .collect();

    let mut paged_ids = Vec::new();
    for offset in 0..ids.len() as i64 {
        let (page, _) = cat::load_tracks_paginated(&conn, offset, 1).unwrap();
        assert_eq!(page.len(), 1);
        paged_ids.push(page[0].id);
    }

    assert_eq!(paged_ids, ids, "equal catalog sort keys must have stable page boundaries");
}

#[test]
fn pagination_past_the_end_returns_an_empty_page_not_an_error() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);
    let (page, total) = cat::load_tracks_paginated(&conn, 500, 10).unwrap();
    assert!(page.is_empty());
    assert_eq!(total, 3, "the total is still the library size");
}

#[test]
fn pagination_clamps_a_nonsense_offset_and_limit() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);
    // A negative offset means the start, and a zero limit means at least one
    // row — otherwise a client bug turns into an endless empty-page loop.
    let (page, _) = cat::load_tracks_paginated(&conn, -5, 0).unwrap();
    assert_eq!(page.len(), 1);
}

#[test]
fn a_soft_deleted_track_disappears_from_reads() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 3);
    let present: std::collections::HashSet<String> = ["/music/track0.mp3".to_string()]
        .into_iter()
        .collect();
    let swept = cat::sweep_missing_tracks(&conn, "/music", &present).unwrap();
    assert_eq!(swept, 2);

    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
    assert_eq!(cat::load_tracks(&conn).unwrap().len(), 1);
    assert!(cat::get_track_by_id(&conn, ids[1]).unwrap().is_none());
    assert!(cat::get_track_path_by_id(&conn, ids[1]).unwrap().is_none());
    assert!(cat::get_library_stats(&conn).unwrap().track_count == 1);
}

#[test]
fn sweeping_twice_reports_nothing_the_second_time() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    let none = std::collections::HashSet::new();
    assert_eq!(cat::sweep_missing_tracks(&conn, "/music", &none).unwrap(), 2);
    assert_eq!(
        cat::sweep_missing_tracks(&conn, "/music", &none).unwrap(),
        0,
        "already-deleted tracks must not be counted again"
    );
}

// ---------------------------------------------------------------------------
// Move and rename detection
// ---------------------------------------------------------------------------

#[test]
fn a_moved_file_keeps_its_rating_play_count_and_playlists() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let m = meta("Song", "Artist", "Album");
    let old_path = "/music/old/song.mp3";
    let id = insert_track(&conn, "/music", old_path, &m, Some("deadbeefcafe"));

    cat::set_track_rating(&conn, old_path, Some(4)).unwrap();
    cat::record_play(&conn, old_path, None).unwrap();
    let pl = cat::create_playlist(&conn, "Favourites").unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &[id]).unwrap();

    // The file moves: the old path is swept, then the scanner finds it at a new
    // path with the same content hash.
    let none = std::collections::HashSet::new();
    cat::sweep_missing_tracks(&conn, "/music", &none).unwrap();
    let new_path = "/music/new/song.mp3";
    let new_id = insert_track(&conn, "/music", new_path, &m, Some("deadbeefcafe"));

    assert_eq!(new_id, id, "the same row should be reused, not a new one");
    let track = cat::get_track_by_id(&conn, id).unwrap().expect("track is live again");
    assert_eq!(track.path, new_path);
    assert_eq!(track.rating, Some(4), "rating should survive the move");
    assert_eq!(track.play_count, 1, "play count should survive the move");
    assert_eq!(
        cat::get_playlist_tracks(&conn, pl.id).unwrap(),
        vec![id],
        "playlist membership should survive the move"
    );
}

#[test]
fn a_different_file_at_a_new_path_gets_its_own_row() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let first = insert_track(
        &conn,
        "/music",
        "/music/a.mp3",
        &meta("A", "Artist", "Album"),
        Some("1111aaaa2222"),
    );
    let second = insert_track(
        &conn,
        "/music",
        "/music/b.mp3",
        &meta("B", "Artist", "Album"),
        Some("3333bbbb4444"),
    );
    assert_ne!(first, second);
    assert_eq!(cat::count_tracks(&conn).unwrap(), 2);
}

#[test]
fn a_suffix_match_requires_the_same_file_size() {
    // The suffix fallback exists for rows scanned before content hashes were
    // recorded. The suffix already pins the file name, and the size must pin
    // the file too — otherwise a different file that happens to share a name
    // would inherit the old row's rating, play count and playlists.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let m = meta("Song", "Artist", "Album");

    let old_id = insert_track_sized(&conn, "/music", "/music/old/song.mp3", &m, None, Some(100));
    let none = std::collections::HashSet::new();
    cat::sweep_missing_tracks(&conn, "/music", &none).unwrap();

    // Same suffix, different size: no match, a fresh row is inserted.
    let other_size = insert_track_sized(
        &conn,
        "/music",
        "/music/new/old/song.mp3",
        &m,
        None,
        Some(200),
    );
    assert_ne!(other_size, old_id, "a different-sized file is not the same track");

    // Same suffix and same size: the soft-deleted row is reused.
    let same_size = insert_track_sized(
        &conn,
        "/music",
        "/music/other/old/song.mp3",
        &m,
        None,
        Some(100),
    );
    assert_eq!(same_size, old_id, "the same file at a new path is a move");
}

#[test]
fn a_suffix_match_never_fires_without_a_recorded_size() {
    // Rows scanned before the file_size column existed have NULL there; they
    // must not match on name alone.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let m = meta("Song", "Artist", "Album");

    let old_id = insert_track(&conn, "/music", "/music/old/song.mp3", &m, None);
    let none = std::collections::HashSet::new();
    cat::sweep_missing_tracks(&conn, "/music", &none).unwrap();

    let moved = insert_track_sized(
        &conn,
        "/music",
        "/music/new/old/song.mp3",
        &m,
        None,
        Some(100),
    );
    assert_ne!(moved, old_id, "a NULL-sized row must not match a sized scan");
}

#[test]
fn the_content_hash_backfill_cursor_walks_each_row_once() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);

    let first = cat::tracks_missing_content_hash(&conn, 0, 2).unwrap();
    assert_eq!(first.len(), 2, "the walk is batched");
    let cursor = first.last().unwrap().0;
    let rest = cat::tracks_missing_content_hash(&conn, cursor, 2).unwrap();
    assert_eq!(rest.len(), 1);
    assert!(
        cat::tracks_missing_content_hash(&conn, rest[0].0, 2).unwrap().is_empty(),
        "the cursor must reach the end of the table"
    );

    cat::set_track_content_hash(&conn, first[0].0, "abc123").unwrap();
    let remaining = cat::tracks_missing_content_hash(&conn, 0, 10).unwrap();
    assert!(
        remaining.iter().all(|(id, _)| *id != first[0].0),
        "a hashed row leaves the walk"
    );
}

#[test]
fn rescanning_the_same_path_updates_the_row_in_place() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let path = "/music/song.mp3";
    let id = insert_track(&conn, "/music", path, &meta("Old", "Artist", "Album"), None);
    let again = insert_track(&conn, "/music", path, &meta("New", "Artist", "Album"), None);

    assert_eq!(id, again);
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
    let track = cat::get_track_by_id(&conn, id).unwrap().unwrap();
    assert_eq!(track.title.as_deref(), Some("New"), "tags should be refreshed");
}

#[test]
fn content_hash_changes_with_size_and_with_bytes() {
    // The hash exists to recognise a moved file, so it has to be stable for the
    // same content and different for different content. Both halves of the
    // input matter: two files of the same length with different tails, and two
    // with the same tail at different lengths, must not collide.
    let a = cat::content_hash_from_parts(1024, b"tail-bytes");
    assert_eq!(a, cat::content_hash_from_parts(1024, b"tail-bytes"));
    assert_ne!(a, cat::content_hash_from_parts(1024, b"other-tail"));
    assert_ne!(a, cat::content_hash_from_parts(2048, b"tail-bytes"));
}

// ---------------------------------------------------------------------------
// Garbage collection
// ---------------------------------------------------------------------------

#[test]
fn gc_removes_old_soft_deletes_and_spares_recent_ones() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    let none = std::collections::HashSet::new();
    cat::sweep_missing_tracks(&conn, "/music", &none).unwrap();

    // Just-deleted rows are inside any sane retention window.
    cat::gc_deleted_tracks(&conn, 30 * 24 * 60 * 60).unwrap();
    let kept: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 2, "recent soft deletes must be recoverable");

    // A zero-second retention means "collect everything already deleted".
    cat::gc_deleted_tracks(&conn, -1).unwrap();
    let gone: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(gone, 0);
}

#[test]
fn gc_never_touches_live_tracks() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);
    cat::gc_deleted_tracks(&conn, -1).unwrap();
    assert_eq!(cat::count_tracks(&conn).unwrap(), 3);
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

#[test]
fn search_matches_a_title_prefix() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("Paranoid Android", "Radiohead", "OK Computer"), None);
    insert_track(&conn, "/music", "/music/b.mp3", &meta("Karma Police", "Radiohead", "OK Computer"), None);

    let hits = cat::search_tracks(&conn, "parano").unwrap();
    assert_eq!(titles(&hits), vec!["Paranoid Android".to_string()]);
}

#[test]
fn search_matches_on_artist_and_album_too() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("Paranoid Android", "Radiohead", "OK Computer"), None);
    insert_track(&conn, "/music", "/music/b.mp3", &meta("Teardrop", "Massive Attack", "Mezzanine"), None);

    assert_eq!(cat::search_tracks(&conn, "radiohead").unwrap().len(), 1);
    assert_eq!(cat::search_tracks(&conn, "mezzanine").unwrap().len(), 1);
}

#[test]
fn search_requires_every_word_to_match() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("Paranoid Android", "Radiohead", "OK Computer"), None);
    insert_track(&conn, "/music", "/music/b.mp3", &meta("Teardrop", "Massive Attack", "Mezzanine"), None);

    assert_eq!(cat::search_tracks(&conn, "radiohead paranoid").unwrap().len(), 1);
    assert!(
        cat::search_tracks(&conn, "radiohead teardrop").unwrap().is_empty(),
        "terms are ANDed, so a cross-track combination matches nothing"
    );
}

#[test]
fn search_survives_quotes_and_apostrophes_in_the_query() {
    // These are FTS5 syntax and SQL syntax respectively; unescaped, either one
    // turns a search box into an error or an injection.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("Dont Stop", "Fleetwood Mac", "Rumours"), None);

    for query in ["\"dont", "don't", "dont\"\" OR 1=1 --", "'; DROP TABLE tracks; --"] {
        let hits = cat::search_tracks(&conn, query);
        assert!(hits.is_ok(), "query {query:?} should not error: {hits:?}");
    }
    // The table is still there.
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
}

#[test]
fn an_empty_or_blank_search_returns_nothing() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);
    assert!(cat::search_tracks(&conn, "").unwrap().is_empty());
    assert!(cat::search_tracks(&conn, "   ").unwrap().is_empty());
}

#[test]
fn search_does_not_return_soft_deleted_tracks() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("Findable", "Artist", "Album"), None);
    assert_eq!(cat::search_tracks(&conn, "findable").unwrap().len(), 1);

    let none = std::collections::HashSet::new();
    cat::sweep_missing_tracks(&conn, "/music", &none).unwrap();
    assert!(
        cat::search_tracks(&conn, "findable").unwrap().is_empty(),
        "the FTS index must not outlive the soft delete"
    );
}

// ---------------------------------------------------------------------------
// Library stats
// ---------------------------------------------------------------------------

#[test]
fn stats_count_artists_and_albums_case_insensitively() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("A", "Radiohead", "OK Computer"), None);
    insert_track(&conn, "/music", "/music/b.mp3", &meta("B", "radiohead", "ok computer"), None);
    insert_track(&conn, "/music", "/music/c.mp3", &meta("C", "  Radiohead  ", "OK Computer"), None);

    let stats = cat::get_library_stats(&conn).unwrap();
    assert_eq!(stats.track_count, 3);
    assert_eq!(stats.artist_count, 1, "casing and padding are the same artist");
    assert_eq!(stats.album_count, 1, "casing and padding are the same album");
    assert_eq!(stats.total_duration_secs, 540, "3 × 180s");
}

#[test]
fn stats_separate_same_named_albums_by_album_artist() {
    // "Greatest Hits" by two artists is two albums, which is why the album key
    // is album + album_artist rather than album alone.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    insert_track(&conn, "/music", "/music/a.mp3", &meta("A", "Queen", "Greatest Hits"), None);
    insert_track(&conn, "/music", "/music/b.mp3", &meta("B", "Abba", "Greatest Hits"), None);

    let stats = cat::get_library_stats(&conn).unwrap();
    assert_eq!(stats.album_count, 2);
    assert_eq!(stats.artist_count, 2);
}

#[test]
fn stats_on_an_empty_library_are_zero_not_an_error() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let stats = cat::get_library_stats(&conn).unwrap();
    assert_eq!(stats.track_count, 0);
    assert_eq!(stats.total_duration_secs, 0, "SUM over no rows must be 0, not NULL");
}

// ---------------------------------------------------------------------------
// Play history
// ---------------------------------------------------------------------------

#[test]
fn recording_a_play_bumps_the_count_and_the_history() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    cat::record_play(&conn, "/music/track0.mp3", None).unwrap();
    cat::record_play(&conn, "/music/track0.mp3", None).unwrap();

    let track = cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap();
    assert_eq!(track.play_count, 2);
    assert!(track.last_played_at.is_some());

    let recent = cat::load_recently_played(&conn, 10).unwrap();
    assert_eq!(recent.len(), 1, "the same track twice is one entry, not two");
}

#[test]
fn recording_a_play_stores_the_device_name() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::record_play(&conn, "/music/track0.mp3", Some("Living room")).unwrap();
    cat::record_play(&conn, "/music/track0.mp3", None).unwrap();

    let mut stmt = conn
        .prepare("SELECT device_name FROM play_history ORDER BY id")
        .unwrap();
    let rows: Vec<Option<String>> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        rows,
        vec![Some("Living room".to_string()), None],
        "the device name is recorded per play, and stays NULL when not sent"
    );
}

#[test]
fn most_played_ranks_by_count_inside_the_window() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    cat::record_play(&conn, "/music/track1.mp3", None).unwrap();
    cat::record_play(&conn, "/music/track1.mp3", None).unwrap();
    cat::record_play(&conn, "/music/track0.mp3", None).unwrap();

    let top = cat::load_most_played(&conn, 10, 30).unwrap();
    assert_eq!(titles(&top).first().map(String::as_str), Some("Track 1"));
    assert_eq!(top.len(), 2);
}

#[test]
fn most_played_over_a_zero_day_window_still_sees_todays_plays() {
    // `days = 0` means "since midnight-ish", not "nothing" — the cutoff is
    // `now - 0`, so a play recorded a moment ago has to be at or after it.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::record_play(&conn, "/music/track0.mp3", None).unwrap();
    assert_eq!(cat::load_most_played(&conn, 10, 0).unwrap().len(), 1);
}

#[test]
fn pruning_history_drops_old_entries_and_keeps_the_play_count() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    cat::record_play(&conn, "/music/track0.mp3", None).unwrap();

    cat::prune_play_history(&conn, -1).unwrap();
    assert!(
        cat::load_recently_played(&conn, 10).unwrap().is_empty(),
        "history rows should be gone"
    );
    let track = cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap();
    assert_eq!(
        track.play_count, 1,
        "the lifetime count lives on the track and must outlive the history"
    );
}

#[test]
fn recording_a_play_for_an_unknown_path_is_a_no_op() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::record_play(&conn, "/music/does-not-exist.mp3", None).unwrap();
    assert!(cat::load_recently_played(&conn, 10).unwrap().is_empty());
}

#[test]
fn recently_added_is_newest_first() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 3);
    let added = cat::load_recently_added(&conn, 10).unwrap();
    assert_eq!(added.len(), 3);
    // Same created_at for all three, so the tiebreak is id DESC.
    assert_eq!(titles(&added).first().map(String::as_str), Some("Track 2"));
}

// ---------------------------------------------------------------------------
// Listening statistics (NER-325)
// ---------------------------------------------------------------------------

#[test]
fn listening_summary_counts_measured_and_estimated_time() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    // One play where the client reported 60s, one where it did not (so the
    // catalog duration of 180s from `meta` is the estimate).
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(60))
        .unwrap();
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, None).unwrap();

    let s = cat::get_listening_summary(&conn, 30).unwrap();
    assert_eq!(s.days, 30);
    assert_eq!(s.plays, 2);
    assert_eq!(
        s.listening_secs, 240,
        "60 measured + 180 estimated from the catalog duration"
    );
    assert_eq!(s.unique_tracks, 1);
    assert_eq!(s.unique_artists, 1);
    assert_eq!(s.unique_albums, 1);
}

#[test]
fn out_of_range_reported_durations_do_not_poison_the_row() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    // Negative is ignored (falls back to the catalog estimate), absurdly
    // large is clamped to one day.
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(-5)).unwrap();
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(900_000))
        .unwrap();

    let s = cat::get_listening_summary(&conn, 30).unwrap();
    assert_eq!(s.plays, 2);
    assert_eq!(
        s.listening_secs, 180 + 86_400,
        "the clamped play counts as exactly one day of listening"
    );
}

#[test]
fn top_tracks_rank_by_listening_time_not_by_plays() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    // Track 0 gets two short plays (2 x 120 = 240s), track 1 one long one
    // (300s). By play count track 0 would win; by seconds track 1 must.
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(120))
        .unwrap();
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(120))
        .unwrap();
    cat::record_play_with_duration(&conn, "/music/track1.mp3", None, Some(300))
        .unwrap();

    let top = cat::get_top_tracks_by_time(&conn, 10, 30).unwrap();
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].title, "Track 1");
    assert_eq!(top[0].plays, 1);
    assert_eq!(top[0].listening_secs, 300);
    assert_eq!(top[1].title, "Track 0");
    assert_eq!(top[1].plays, 2);
    assert_eq!(top[1].listening_secs, 240);

    // The old by-count view must keep its own ranking.
    let by_count = cat::load_most_played(&conn, 10, 30).unwrap();
    assert_eq!(titles(&by_count).first().map(String::as_str), Some("Track 0"));
}

#[test]
fn top_artists_and_albums_rank_by_listening_time() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let m0 = meta("Track A", "Alpha", "Album A");
    let m1 = meta("Track B", "Beta", "Album B");
    insert_track(&conn, "/music", "/music/a.mp3", &m0, None);
    insert_track(&conn, "/music", "/music/b.mp3", &m1, None);
    // Alpha: one estimate play (180s). Beta: one measured play (400s).
    cat::record_play_with_duration(&conn, "/music/a.mp3", None, None).unwrap();
    cat::record_play_with_duration(&conn, "/music/b.mp3", None, Some(400)).unwrap();

    let artists = cat::get_top_artists_by_time(&conn, 10, 30).unwrap();
    assert_eq!(artists.len(), 2);
    assert_eq!(artists[0].artist, "Beta");
    assert_eq!(artists[0].listening_secs, 400);
    assert_eq!(artists[1].artist, "Alpha");

    let albums = cat::get_top_albums_by_time(&conn, 10, 30).unwrap();
    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].album, "Album B");
    assert_eq!(albums[0].album_artist, "Beta");
    assert_eq!(albums[1].album, "Album A");
}

#[test]
fn weekly_buckets_cover_the_window_and_survive_pruning() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(205))
        .unwrap();

    let weeks = cat::get_listening_time_by_week(&conn, 12).unwrap();
    assert_eq!(weeks.len(), 12, "the window has one bucket per week");
    assert_eq!(
        weeks.iter().filter(|w| w.plays == 0).count(),
        11,
        "empty weeks are included so a chart can draw a continuous line"
    );
    let current = weeks.last().expect("current week bucket");
    assert_eq!(current.plays, 1);
    assert_eq!(current.listening_secs, 205);

    // Pruning the raw history must not touch the rollup the graph reads.
    cat::prune_play_history(&conn, -1).unwrap();
    let after = cat::get_listening_time_by_week(&conn, 12).unwrap();
    assert_eq!(
        after.iter().map(|w| w.listening_secs).sum::<i64>(),
        205,
        "the rollup keeps the listening graph after pruning"
    );
}

#[test]
fn refresh_rollup_backfills_estimates_from_the_catalog() {
    // Rows that predate `duration_played` have NULL in it; a refresh must
    // estimate them from the track's catalog duration instead of counting 0.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let played_at: i64 = conn
        .query_row("SELECT CAST(strftime('%s', 'now') AS INTEGER)", [], |r| r.get(0))
        .unwrap();
    conn.execute(
        "INSERT INTO play_history (track_id, played_at, device_name, duration_played)
         VALUES (?1, ?2, NULL, NULL)",
        rusqlite::params![ids[0], played_at],
    )
    .unwrap();

    cat::refresh_play_history_rollup(&conn).unwrap();
    let day = played_at - (played_at % 86_400);
    let (plays, secs): (i64, i64) = conn
        .query_row(
            "SELECT plays, listening_secs FROM play_history_daily WHERE day_unix = ?1",
            [day],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(plays, 1);
    assert_eq!(secs, 180, "NULL duration falls back to the catalog estimate");

    // And the summary reads the same estimate through the rollup's logic.
    let s = cat::get_listening_summary(&conn, 30).unwrap();
    assert_eq!(s.listening_secs, 180);
}

#[test]
fn refresh_wrapped_rollups_backfills_hour_weekday_and_entity_stats() {
    // Plays recorded before the Wrapped rollups existed live only in
    // play_history; the refresh must project them into the rollup tables.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let m = TrackMetadata {
        title: Some("Old Track".to_string()),
        artist: Some("Old Artist".to_string()),
        album: Some("Old Album".to_string()),
        genre: Some("Jazz".to_string()),
        year: Some(1999),
        duration_secs: Some(200),
        ..TrackMetadata::default()
    };
    let id = insert_track(&conn, "/music", "/music/old.mp3", &m, None);

    // Two plays at known local times, one with a reported duration, one NULL
    // (estimated from the catalog duration), one with a device name.
    let played_at: i64 = conn
        .query_row("SELECT CAST(strftime('%s', 'now') AS INTEGER)", [], |r| r.get(0))
        .unwrap();
    for (offset, duration, device) in [(0, Some(120), Some("Living room")), (-3600, None, None)] {
        conn.execute(
            "INSERT INTO play_history (track_id, played_at, device_name, duration_played)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![id, played_at + offset, device, duration],
        )
        .unwrap();
    }

    cat::refresh_wrapped_rollups(&conn).unwrap();

    // Hour-of-day rollup covers both plays, seconds = reported + estimate.
    let (hour_plays, hour_secs): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(plays), 0), COALESCE(SUM(listening_secs), 0) FROM play_hour_year_profiles",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(hour_plays, 2);
    assert_eq!(hour_secs, 320, "NULL duration falls back to the catalog estimate");

    // The bucket for played_at itself matches the server-local weekday/hour.
    let (want_wd, want_h): (i64, i64) = conn
        .query_row(
            "SELECT CAST(strftime('%w', ?1, 'unixepoch', 'localtime') AS INTEGER),
                    CAST(strftime('%H', ?1, 'unixepoch', 'localtime') AS INTEGER)",
            [played_at],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let (weekday, hour, bucket_secs): (i64, i64, i64) = conn
        .query_row(
            "SELECT weekday, hour, listening_secs FROM play_hour_year_profiles
             WHERE weekday = ?1 AND hour = ?2",
            [want_wd, want_h],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((weekday, hour), (want_wd, want_h));
    assert_eq!(bucket_secs, 120);

    // The weekday axis of the same table sums to the same two plays.
    let wd_sum: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(plays), 0) FROM (SELECT weekday, SUM(plays) AS plays FROM play_hour_year_profiles GROUP BY weekday)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(wd_sum, 2);

    // Entity rollup: one row per entity the plays touch, seconds summed.
    let artist: (i64, i64) = conn
        .query_row(
            "SELECT seconds, plays FROM play_rollup_entities WHERE entity_type = 'artist'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(artist, (320, 2));
    let device: String = conn
        .query_row(
            "SELECT entity_key FROM play_rollup_entities WHERE entity_type = 'device' AND plays = 1 ORDER BY entity_key LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(device, "Living room");
    let year_key: String = conn
        .query_row(
            "SELECT entity_key FROM play_rollup_entities WHERE entity_type = 'year'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(year_key, "1999");

    // Daily + weekly profile rollups and discoveries got seeded too.
    let daily_plays: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(plays), 0) FROM play_history_daily_profiles",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(daily_plays, 2);
    let weekly_plays: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(plays), 0) FROM play_history_weekly_profiles",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(weekly_plays, 2);
    let disc: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM discoveries WHERE entity_type = 'track'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(disc, 1);

    // Re-running the backfill is idempotent — no double counting.
    cat::refresh_wrapped_rollups(&conn).unwrap();
    let again: (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(plays), 0), COALESCE(SUM(listening_secs), 0) FROM play_hour_year_profiles",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(again, (2, 320));

    // A play recorded after the feature (raw row + rollups) is not double
    // counted by another refresh: the bucket is recomputed from raw rows.
    cat::record_play_event(&conn, "/music/old.mp3", Some("Living room"), Some(60), 1, Some("evt-1")).unwrap();
    cat::refresh_wrapped_rollups(&conn).unwrap();
    let after: (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(plays), 0), COALESCE(SUM(listening_secs), 0) FROM play_hour_year_profiles",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(after, (3, 380));
}

#[test]
fn play_clock_buckets_by_local_hour() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::record_play_with_duration(&conn, "/music/track0.mp3", None, Some(150))
        .unwrap();

    let buckets = cat::get_play_clock(&conn, 30).unwrap();
    assert_eq!(buckets.len(), 1, "one bucket: one play, one hour");
    let played_at: i64 = conn
        .query_row("SELECT MAX(played_at) FROM play_history", [], |r| r.get(0))
        .unwrap();
    let hour: i64 = conn
        .query_row(
            "SELECT CAST(strftime('%H', ?1, 'unixepoch', 'localtime') AS INTEGER)",
            [played_at],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(buckets[0].hour, hour);
    assert_eq!(buckets[0].plays, 1);
    assert_eq!(buckets[0].listening_secs, 150);

}

// ---------------------------------------------------------------------------
// Playlists
// ---------------------------------------------------------------------------

#[test]
fn a_playlist_keeps_insertion_order_and_allows_the_same_track_twice() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 3);
    let pl = cat::create_playlist(&conn, "Mix").unwrap();

    cat::add_tracks_to_playlist(&conn, pl.id, &[ids[2], ids[0]]).unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &[ids[2]]).unwrap();

    assert_eq!(
        cat::get_playlist_tracks(&conn, pl.id).unwrap(),
        vec![ids[2], ids[0], ids[2]],
        "a manual playlist is a sequence, so a repeat is legitimate"
    );
    let entries = cat::get_playlist_entries(&conn, pl.id).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries.iter().map(|e| e.entry_id).collect::<std::collections::HashSet<_>>().len(),
        3,
        "each occurrence needs its own entry id so one copy can be removed"
    );
}

#[test]
fn removing_one_entry_leaves_the_other_copy() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let pl = cat::create_playlist(&conn, "Mix").unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &[ids[0], ids[0]]).unwrap();

    let first = cat::get_playlist_entries(&conn, pl.id).unwrap()[0].entry_id;
    cat::remove_playlist_entry_by_id(&conn, first).unwrap();
    assert_eq!(cat::get_playlist_tracks(&conn, pl.id).unwrap(), vec![ids[0]]);
}

#[test]
fn removing_a_track_by_id_removes_every_copy() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 2);
    let pl = cat::create_playlist(&conn, "Mix").unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &[ids[0], ids[1], ids[0]]).unwrap();

    cat::remove_tracks_from_playlist(&conn, pl.id, &[ids[0]]).unwrap();
    assert_eq!(cat::get_playlist_tracks(&conn, pl.id).unwrap(), vec![ids[1]]);
}

#[test]
fn playlist_track_count_ignores_soft_deleted_tracks() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 2);
    let pl = cat::create_playlist(&conn, "Mix").unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &ids).unwrap();
    assert_eq!(cat::load_playlists(&conn).unwrap()[0].track_count, 2);

    let present: std::collections::HashSet<String> =
        ["/music/track0.mp3".to_string()].into_iter().collect();
    cat::sweep_missing_tracks(&conn, "/music", &present).unwrap();
    assert_eq!(
        cat::load_playlists(&conn).unwrap()[0].track_count,
        1,
        "a playlist should not advertise tracks the library no longer has"
    );
}

#[test]
fn reordering_a_playlist_rewrites_positions() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 3);
    let pl = cat::create_playlist(&conn, "Mix").unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &ids).unwrap();

    let reversed: Vec<i64> = ids.iter().rev().copied().collect();
    cat::reorder_playlist_tracks(&conn, pl.id, &reversed).unwrap();
    assert_eq!(cat::get_playlist_tracks(&conn, pl.id).unwrap(), reversed);
}

#[test]
fn playlists_come_back_in_their_sort_order() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let a = cat::create_playlist(&conn, "A").unwrap();
    let b = cat::create_playlist(&conn, "B").unwrap();
    let c = cat::create_playlist(&conn, "C").unwrap();

    cat::reorder_playlists(&conn, &[c.id, a.id, b.id]).unwrap();
    let names: Vec<String> = cat::load_playlists(&conn).unwrap().into_iter().map(|p| p.name).collect();
    assert_eq!(names, vec!["C", "A", "B"]);
}

#[test]
fn ensure_favorites_playlist_creates_it_exactly_once() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::ensure_favorites_playlist(&conn).unwrap();
    cat::ensure_favorites_playlist(&conn).unwrap();

    let favorites: Vec<_> = cat::load_playlists(&conn)
        .unwrap()
        .into_iter()
        .filter(|p| p.name == cat::FAVORITES_PLAYLIST_NAME)
        .collect();
    assert_eq!(favorites.len(), 1, "idempotent: one Favorites playlist, by exact name");
}

#[test]
fn playlist_pins_are_stored_in_order_and_replaced_as_a_set() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let a = cat::create_playlist(&conn, "A").unwrap();
    let b = cat::create_playlist(&conn, "B").unwrap();

    assert!(cat::get_playlist_pins(&conn).unwrap().is_empty());
    cat::set_playlist_pins(&conn, &[b.id, a.id]).unwrap();
    assert_eq!(cat::get_playlist_pins(&conn).unwrap(), vec![b.id, a.id]);

    // Replacing the set drops pins that are not in the new list.
    cat::set_playlist_pins(&conn, &[a.id]).unwrap();
    assert_eq!(cat::get_playlist_pins(&conn).unwrap(), vec![a.id]);

    // Deleting a playlist drops its pin (ON DELETE CASCADE).
    cat::delete_playlist(&conn, a.id).unwrap();
    assert!(cat::get_playlist_pins(&conn).unwrap().is_empty());
}

#[test]
fn playlist_icon_accepts_lucide_format_and_legacy_emoji() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let p = cat::create_playlist(&conn, "A").unwrap();

    // New format: "<lucide-name>:#RRGGBB".
    cat::set_playlist_icon(&conn, p.id, Some("guitar:#F87171")).unwrap();
    let icon = cat::load_playlists(&conn)
        .unwrap()
        .into_iter()
        .find(|pl| pl.id == p.id)
        .unwrap()
        .icon;
    assert_eq!(icon.as_deref(), Some("guitar:#F87171"));

    // Legacy emoji values (written by older clients) still round-trip.
    cat::set_playlist_icon(&conn, p.id, Some("🎵")).unwrap();
    let icon = cat::load_playlists(&conn)
        .unwrap()
        .into_iter()
        .find(|pl| pl.id == p.id)
        .unwrap()
        .icon;
    assert_eq!(icon.as_deref(), Some("🎵"));

    // Clearing works.
    cat::set_playlist_icon(&conn, p.id, None).unwrap();
    let icon = cat::load_playlists(&conn)
        .unwrap()
        .into_iter()
        .find(|pl| pl.id == p.id)
        .unwrap()
        .icon;
    assert_eq!(icon, None);
}

#[test]
fn playlist_icon_rejects_malformed_lucide_format() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let p = cat::create_playlist(&conn, "A").unwrap();

    for bad in [
        "guitar:F87171",      // missing '#'
        "guitar:#F871",       // too short
        "guitar:#GGGGGG",     // non-hex
        "Guitar:#F87171",     // uppercase name
        ":#F87171",           // empty name
        &"x".repeat(65),      // too long
    ] {
        assert!(
            cat::set_playlist_icon(&conn, p.id, Some(bad)).is_err(),
            "should reject {bad:?}"
        );
    }
}

#[test]
fn setting_pins_collapses_duplicate_ids() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let a = cat::create_playlist(&conn, "A").unwrap();
    cat::set_playlist_pins(&conn, &[a.id, a.id]).unwrap();
    assert_eq!(cat::get_playlist_pins(&conn).unwrap(), vec![a.id]);
}

#[test]
fn deleting_a_playlist_takes_its_entries_but_not_the_tracks() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 2);
    let pl = cat::create_playlist(&conn, "Mix").unwrap();
    cat::add_tracks_to_playlist(&conn, pl.id, &ids).unwrap();

    cat::delete_playlist(&conn, pl.id).unwrap();
    assert!(cat::load_playlists(&conn).unwrap().is_empty());
    assert_eq!(cat::count_tracks(&conn).unwrap(), 2);
    let orphans: i64 = conn
        .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(orphans, 0, "entries should not outlive their playlist");
}

#[test]
fn renaming_and_icons_round_trip() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let pl = cat::create_playlist(&conn, "Old").unwrap();
    cat::rename_playlist(&conn, pl.id, "New").unwrap();
    cat::set_playlist_icon(&conn, pl.id, Some("skull")).unwrap();

    let loaded = &cat::load_playlists(&conn).unwrap()[0];
    assert_eq!(loaded.name, "New");
    assert_eq!(loaded.icon.as_deref(), Some("skull"));

    cat::set_playlist_icon(&conn, pl.id, None).unwrap();
    assert!(cat::load_playlists(&conn).unwrap()[0].icon.is_none());
}

#[test]
fn a_tracks_playlist_memberships_are_reported_once_each() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let a = cat::create_playlist(&conn, "A").unwrap();
    let b = cat::create_playlist(&conn, "B").unwrap();
    cat::add_tracks_to_playlist(&conn, a.id, &[ids[0], ids[0]]).unwrap();
    cat::add_tracks_to_playlist(&conn, b.id, &[ids[0]]).unwrap();

    let mut memberships = cat::get_playlists_for_track(&conn, ids[0]).unwrap();
    memberships.sort_unstable();
    assert_eq!(memberships, vec![a.id, b.id], "twice in A is still one membership");
}

// ---------------------------------------------------------------------------
// Smart playlists — the rule compiler builds SQL, so its edges matter
// ---------------------------------------------------------------------------

/// Three tracks with distinct genres, years and ratings for rule tests.
fn seed_for_rules(conn: &Connection) -> Vec<i64> {
    cat::save_roots(conn, &["/music".to_string()]).unwrap();
    let specs = [
        ("Alpha", "Artist A", "Rock", 1995u32, Some(5i64)),
        ("Beta", "Artist B", "Jazz", 2005, Some(3)),
        ("Gamma", "Artist C", "Rock", 2015, None),
    ];
    specs
        .iter()
        .enumerate()
        .map(|(i, (title, artist, genre, year, rating))| {
            let m = TrackMetadata {
                title: Some(title.to_string()),
                artist: Some(artist.to_string()),
                album: Some("Album".to_string()),
                album_artist: Some(artist.to_string()),
                genre: Some(genre.to_string()),
                year: Some(*year),
                duration_secs: Some(180),
                ..TrackMetadata::default()
            };
            let path = format!("/music/track{i}.mp3");
            let id = insert_track(conn, "/music", &path, &m, None);
            cat::set_track_rating(conn, &path, *rating).unwrap();
            id
        })
        .collect()
}

fn resolve(conn: &Connection, rules: &str) -> Vec<i64> {
    cat::resolve_smart_playlist_track_ids(conn, rules).expect("rules should compile")
}

#[test]
fn smart_rules_on_different_fields_are_anded() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed_for_rules(&conn);
    let matched = resolve(
        &conn,
        r#"[{"field":"genre","op":"eq","value":"Rock"},{"field":"year","op":"gte","value":2000}]"#,
    );
    assert_eq!(matched, vec![ids[2]], "only Gamma is Rock and from 2000 on");
}

#[test]
fn smart_rules_on_the_same_field_are_ored() {
    // Two `genre = ?` rules mean "either genre", not the empty set — this is
    // the whole reason rules are grouped by field before being joined.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed_for_rules(&conn);
    let mut matched = resolve(
        &conn,
        r#"[{"field":"genre","op":"eq","value":"Rock"},{"field":"genre","op":"eq","value":"Jazz"}]"#,
    );
    matched.sort_unstable();
    let mut all = ids.clone();
    all.sort_unstable();
    assert_eq!(matched, all);
}

#[test]
fn smart_contains_treats_percent_and_underscore_as_literal_text() {
    // Unescaped, `_` is LIKE's single-character wildcard, so a search for
    // "A_pha" would match "Alpha" and the rule would quietly over-select.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed_for_rules(&conn);
    assert!(
        resolve(&conn, r#"[{"field":"title","op":"contains","value":"A_pha"}]"#).is_empty(),
        "`_` must not act as a wildcard"
    );
    assert!(
        resolve(&conn, r#"[{"field":"title","op":"contains","value":"%pha"}]"#).is_empty(),
        "`%` must not act as a wildcard"
    );
    assert_eq!(
        resolve(&conn, r#"[{"field":"title","op":"contains","value":"lph"}]"#).len(),
        1,
        "a genuine substring should still match"
    );
}

#[test]
fn smart_null_operators_find_unset_fields() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed_for_rules(&conn);
    assert_eq!(
        resolve(&conn, r#"[{"field":"rating","op":"is_null"}]"#),
        vec![ids[2]]
    );
    assert_eq!(
        resolve(&conn, r#"[{"field":"rating","op":"is_not_null"}]"#).len(),
        2
    );
}

#[test]
fn smart_rules_reject_an_unknown_field_or_operator() {
    // The field name is interpolated into SQL, so anything outside the
    // allowlist has to be refused rather than passed through.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed_for_rules(&conn);
    for rules in [
        r#"[{"field":"path","op":"eq","value":"/etc/passwd"}]"#,
        r#"[{"field":"id) OR 1=1 --","op":"eq","value":1}]"#,
        r#"[{"field":"title","op":"regexp","value":"x"}]"#,
    ] {
        assert!(
            cat::resolve_smart_playlist_track_ids(&conn, rules).is_err(),
            "{rules} should be rejected"
        );
    }
}

#[test]
fn smart_rules_reject_malformed_json_and_missing_values() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed_for_rules(&conn);
    assert!(cat::resolve_smart_playlist_track_ids(&conn, "not json").is_err());
    assert!(
        cat::resolve_smart_playlist_track_ids(&conn, r#"[{"field":"year","op":"eq"}]"#).is_err(),
        "an operator that needs a value must not compile without one"
    );
}

#[test]
fn an_empty_rule_set_selects_the_whole_live_library() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed_for_rules(&conn);
    assert_eq!(resolve(&conn, "[]").len(), ids.len());
}

#[test]
fn smart_playlists_never_include_soft_deleted_tracks() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed_for_rules(&conn);
    let present: std::collections::HashSet<String> =
        ["/music/track0.mp3".to_string()].into_iter().collect();
    cat::sweep_missing_tracks(&conn, "/music", &present).unwrap();

    assert_eq!(resolve(&conn, r#"[{"field":"genre","op":"eq","value":"Rock"}]"#).len(), 1);
    assert_eq!(resolve(&conn, "[]").len(), 1);
}

#[test]
fn a_smart_playlists_count_follows_the_library() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed_for_rules(&conn);
    let rules = r#"[{"field":"genre","op":"eq","value":"Rock"}]"#;
    let pl = cat::create_smart_playlist(&conn, "Rock", rules).unwrap();
    assert_eq!(pl.track_count, 2);

    // A new Rock track should show up without touching the playlist.
    let m = TrackMetadata {
        title: Some("Delta".to_string()),
        genre: Some("Rock".to_string()),
        ..meta("Delta", "Artist D", "Album")
    };
    insert_track(&conn, "/music", "/music/track3.mp3", &m, None);
    let loaded = cat::load_playlists(&conn).unwrap();
    assert_eq!(loaded[0].track_count, 3);
    assert_eq!(loaded[0].smart_rules.as_deref(), Some(rules));
}

#[test]
fn clearing_the_rules_turns_a_smart_playlist_back_into_a_manual_one() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed_for_rules(&conn);
    let pl = cat::create_smart_playlist(&conn, "Rock", r#"[{"field":"genre","op":"eq","value":"Rock"}]"#).unwrap();
    cat::set_smart_playlist_rules(&conn, pl.id, None).unwrap();

    let loaded = &cat::load_playlists(&conn).unwrap()[0];
    assert!(loaded.smart_rules.is_none());
    assert_eq!(loaded.track_count, 0, "it has no manual entries");
}

// ---------------------------------------------------------------------------
// Metadata writes
// ---------------------------------------------------------------------------

#[test]
fn a_metadata_update_touches_only_the_fields_it_names() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let path = "/music/track0.mp3";

    cat::update_track_metadata(
        &conn,
        path,
        &MetadataUpdate { title: Some(Some("Renamed".into())), ..Default::default() },
    )
    .unwrap();

    let track = cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap();
    assert_eq!(track.title.as_deref(), Some("Renamed"));
    assert_eq!(track.artist.as_deref(), Some("Artist"), "artist was not in the update");
    assert_eq!(track.album.as_deref(), Some("Album"));
}

#[test]
fn an_explicit_null_clears_a_field_and_an_absent_key_does_not() {
    // The double `Option` is what separates "set to nothing" from "don't
    // touch", and it is the difference between clearing a year and losing one.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let path = "/music/track0.mp3";
    cat::update_track_metadata(
        &conn,
        path,
        &MetadataUpdate { year: Some(Some(1999)), genre: Some(Some("Rock".into())), ..Default::default() },
    )
    .unwrap();

    cat::update_track_metadata(
        &conn,
        path,
        &MetadataUpdate { year: Some(None), ..Default::default() },
    )
    .unwrap();

    let track = cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap();
    assert!(track.year.is_none(), "an explicit null should clear the year");
    assert_eq!(track.genre.as_deref(), Some("Rock"), "genre was untouched");
}

#[test]
fn an_empty_update_is_a_no_op_rather_than_invalid_sql() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    cat::update_track_metadata(&conn, "/music/track0.mp3", &MetadataUpdate::default()).unwrap();
    let track = cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap();
    assert_eq!(track.title.as_deref(), Some("Track 0"));
}

#[test]
fn a_batch_update_applies_every_row() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 3);
    let update = MetadataUpdate { album: Some(Some("Compilation".into())), ..Default::default() };
    let paths: Vec<String> = (0..3).map(|i| format!("/music/track{i}.mp3")).collect();
    let batch: Vec<(&str, &MetadataUpdate)> =
        paths.iter().map(|p| (p.as_str(), &update)).collect();

    cat::batch_update_track_metadata(&conn, &batch).unwrap();
    for id in ids {
        let track = cat::get_track_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(track.album.as_deref(), Some("Compilation"));
    }
}

#[test]
fn an_empty_batch_does_not_open_a_transaction() {
    // It used to be possible to leave a `BEGIN DEFERRED` open on an empty
    // batch, which wedges the next writer.
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    cat::batch_update_track_metadata(&conn, &[]).unwrap();
    cat::set_track_rating(&conn, "/music/track0.mp3", Some(1)).unwrap();
}

#[test]
fn setting_a_cover_flips_has_cover_and_clearing_it_flips_back() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let path = "/music/track0.mp3";

    cat::update_track_metadata(
        &conn,
        path,
        &MetadataUpdate { picture_base64: Some(Some("AAAA".into())), ..Default::default() },
    )
    .unwrap();
    assert!(cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap().has_cover);

    cat::update_track_metadata(
        &conn,
        path,
        &MetadataUpdate { picture_base64: Some(None), ..Default::default() },
    )
    .unwrap();
    assert!(!cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap().has_cover);
}

#[test]
fn an_empty_picture_string_counts_as_no_cover() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    cat::update_track_metadata(
        &conn,
        "/music/track0.mp3",
        &MetadataUpdate { picture_base64: Some(Some(String::new())), ..Default::default() },
    )
    .unwrap();
    assert!(!cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap().has_cover);
}

#[test]
fn a_rating_can_be_set_and_cleared() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    cat::set_track_rating(&conn, "/music/track0.mp3", Some(5)).unwrap();
    assert_eq!(cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap().rating, Some(5));
    cat::set_track_rating(&conn, "/music/track0.mp3", None).unwrap();
    assert!(cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap().rating.is_none());
}

#[test]
fn renaming_a_file_moves_the_row_to_the_new_path() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    cat::update_track_path(&conn, "/music/track0.mp3", "/music/renamed.mp3").unwrap();

    let track = cat::get_track_by_id(&conn, ids[0]).unwrap().unwrap();
    assert_eq!(track.path, "/music/renamed.mp3");
    assert_eq!(
        cat::get_track_path_by_id(&conn, ids[0]).unwrap().as_deref(),
        Some("/music/renamed.mp3")
    );
}

#[test]
fn mtime_round_trips_by_path_and_by_id() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let ids = seed(&conn, "/music", 1);
    let path = "/music/track0.mp3";
    cat::update_track_mtime(&conn, path, 1_800_000_000).unwrap();

    assert_eq!(cat::get_track_mtime_by_path(&conn, path).unwrap(), Some(1_800_000_000));
    assert_eq!(
        cat::get_track_path_and_mtime_by_id(&conn, ids[0]).unwrap(),
        Some((path.to_string(), 1_800_000_000))
    );
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

#[test]
fn the_latest_backup_for_a_track_is_the_most_recent_one() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    let path = "/music/track0.mp3";

    assert!(cat::get_latest_track_backup(&conn, path).unwrap().is_none());
    cat::record_track_backup(&conn, path, "/backups/first.mp3").unwrap();
    cat::record_track_backup(&conn, path, "/backups/second.mp3").unwrap();

    let latest = cat::get_latest_track_backup(&conn, path).unwrap().unwrap();
    assert_eq!(latest.backup_path, "/backups/second.mp3");
    assert_eq!(latest.track_path, path);
}

#[test]
fn backups_are_kept_per_track() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    cat::record_track_backup(&conn, "/music/track0.mp3", "/backups/a.mp3").unwrap();
    cat::record_track_backup(&conn, "/music/track1.mp3", "/backups/b.mp3").unwrap();

    assert_eq!(
        cat::get_latest_track_backup(&conn, "/music/track0.mp3").unwrap().unwrap().backup_path,
        "/backups/a.mp3"
    );
    assert_eq!(
        cat::get_latest_track_backup(&conn, "/music/track1.mp3").unwrap().unwrap().backup_path,
        "/backups/b.mp3"
    );
}

// ---------------------------------------------------------------------------
// Scanning a real directory
// ---------------------------------------------------------------------------

#[test]
fn scanning_a_directory_indexes_audio_and_ignores_everything_else() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(fixtures.join("cover_front.mp3"), dir.path().join("song.mp3")).unwrap();
    std::fs::copy(fixtures.join("no_cover.flac"), dir.path().join("song.flac")).unwrap();
    std::fs::copy(fixtures.join("silence.wav"), dir.path().join("song.WAV")).unwrap();
    std::fs::write(dir.path().join("cover.jpg"), b"not audio").unwrap();
    std::fs::write(dir.path().join("notes.txt"), b"not audio").unwrap();

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone()]).unwrap();
    let added = cat::scan_and_insert(&conn, &root).unwrap();

    assert_eq!(added, 3, "only the mp3, the flac and the wav are audio");
    let formats: std::collections::HashSet<String> = cat::load_tracks(&conn)
        .unwrap()
        .into_iter()
        .map(|t| t.format)
        .collect();
    assert_eq!(
        formats,
        ["mp3".to_string(), "flac".to_string(), "wav".to_string()]
            .into_iter()
            .collect()
    );
}

#[test]
fn a_rescan_after_a_deletion_soft_deletes_the_missing_track() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let song = dir.path().join("song.mp3");
    std::fs::copy(fixtures.join("cover_front.mp3"), &song).unwrap();

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone()]).unwrap();
    cat::rescan_root(&conn, &root).unwrap();
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);

    std::fs::remove_file(&song).unwrap();
    cat::rescan_root(&conn, &root).unwrap();
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0);
}

#[test]
fn scanning_sets_has_cover_from_the_embedded_picture() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(fixtures.join("cover_front.mp3"), dir.path().join("with.mp3")).unwrap();
    std::fs::copy(fixtures.join("no_cover.flac"), dir.path().join("without.flac")).unwrap();

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone()]).unwrap();
    cat::scan_and_insert(&conn, &root).unwrap();

    let tracks = cat::load_tracks(&conn).unwrap();
    let with = tracks.iter().find(|t| t.path.ends_with("with.mp3")).unwrap();
    let without = tracks.iter().find(|t| t.path.ends_with("without.flac")).unwrap();
    assert!(with.has_cover, "the mp3 fixture has embedded art");
    assert!(!without.has_cover, "the flac fixture has none");
}

// ---------------------------------------------------------------------------
// Listening profiles (NER-326)
// ---------------------------------------------------------------------------

#[test]
fn a_fresh_database_has_exactly_the_default_profile() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let profiles = cat::list_profiles(&conn).unwrap();
    assert_eq!(profiles.len(), 1, "a fresh server is single-profile");
    assert_eq!(profiles[0].id, 1);
    assert_eq!(profiles[0].name, "You");
    assert!(profiles[0].is_default);
}

#[test]
fn creating_renaming_and_deleting_profiles() {
    let tc = TestCatalog::new();
    let conn = tc.conn();

    let p = cat::create_profile(&conn, "  Partner  ").unwrap();
    assert_eq!(p.name, "Partner", "the name is trimmed");
    assert!(!p.is_default);
    let profiles = cat::list_profiles(&conn).unwrap();
    assert_eq!(
        profiles.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
        vec!["You", "Partner"],
        "the default profile stays first"
    );

    cat::rename_profile(&conn, p.id, "Sam").unwrap();
    assert_eq!(cat::list_profiles(&conn).unwrap()[1].name, "Sam");

    // The default profile cannot be deleted; unknown ids are an error.
    assert!(cat::delete_profile(&conn, 1).is_err());
    assert!(cat::rename_profile(&conn, 999, "X").is_err());

    cat::delete_profile(&conn, p.id).unwrap();
    assert_eq!(cat::list_profiles(&conn).unwrap().len(), 1);
}

#[test]
fn profile_names_must_be_1_to_64_characters() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    assert!(cat::create_profile(&conn, "").is_err());
    assert!(cat::create_profile(&conn, "   ").is_err());
    assert!(cat::create_profile(&conn, &"x".repeat(65)).is_err());
    assert!(cat::create_profile(&conn, &"x".repeat(64)).is_ok());
}

#[test]
fn plays_are_scoped_to_their_profile() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    let partner = cat::create_profile(&conn, "Partner").unwrap();

    cat::record_play_profile(&conn, "/music/track0.mp3", None, Some(60), 1).unwrap();
    cat::record_play_profile(&conn, "/music/track1.mp3", None, Some(60), partner.id).unwrap();

    // Per-profile views only see their own plays.
    let mine = cat::load_recently_played_profile(&conn, 10, Some(&[1])).unwrap();
    assert_eq!(titles(&mine), vec!["Track 0".to_string()]);
    let theirs = cat::load_recently_played_profile(&conn, 10, Some(&[partner.id])).unwrap();
    assert_eq!(titles(&theirs), vec!["Track 1".to_string()]);

    // No filter (and an empty slice) covers all profiles together.
    assert_eq!(cat::load_recently_played_profile(&conn, 10, None).unwrap().len(), 2);
    assert_eq!(
        cat::load_recently_played_profile(&conn, 10, Some(&[])).unwrap().len(),
        2
    );

    // A multi-profile selection is the union, e.g. for stats comparisons.
    let both = cat::load_recently_played_profile(&conn, 10, Some(&[1, partner.id])).unwrap();
    assert_eq!(both.len(), 2);

    // The unfiltered entry points keep behaving exactly as before NER-326.
    assert_eq!(cat::load_recently_played(&conn, 10).unwrap().len(), 2);
}

#[test]
fn recording_with_an_unknown_profile_id_falls_back_to_the_default() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    // A client with a stale profile list must not lose the play.
    cat::record_play_profile(&conn, "/music/track0.mp3", None, None, 999).unwrap();
    let mine = cat::load_recently_played_profile(&conn, 10, Some(&[1])).unwrap();
    assert_eq!(mine.len(), 1, "the play landed on the default profile");
}

#[test]
fn listening_stats_are_scoped_to_the_selected_profiles() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    let partner = cat::create_profile(&conn, "Partner").unwrap();

    cat::record_play_profile(&conn, "/music/track0.mp3", None, Some(120), 1).unwrap();
    cat::record_play_profile(&conn, "/music/track0.mp3", None, Some(120), 1).unwrap();
    cat::record_play_profile(&conn, "/music/track1.mp3", None, Some(300), partner.id).unwrap();

    let mine = cat::get_listening_summary_profile(&conn, 30, Some(&[1])).unwrap();
    assert_eq!(mine.plays, 2);
    assert_eq!(mine.listening_secs, 240);
    assert_eq!(mine.unique_tracks, 1);

    let theirs = cat::get_listening_summary_profile(&conn, 30, Some(&[partner.id])).unwrap();
    assert_eq!(theirs.plays, 1);
    assert_eq!(theirs.listening_secs, 300);

    let all = cat::get_listening_summary_profile(&conn, 30, None).unwrap();
    assert_eq!(all.plays, 3, "the default view is everyone together");
    assert_eq!(all.listening_secs, 540);

    // Top lists follow the same scoping.
    let top =
        cat::get_top_tracks_by_time_profile(&conn, 10, 30, Some(&[partner.id])).unwrap();
    assert_eq!(top.len(), 1);
    assert_eq!(top[0].title, "Track 1");
}

#[test]
fn deleting_a_profile_merges_its_history_into_the_default() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 1);
    let partner = cat::create_profile(&conn, "Partner").unwrap();
    cat::record_play_profile(&conn, "/music/track0.mp3", None, Some(120), partner.id).unwrap();

    cat::delete_profile(&conn, partner.id).unwrap();

    // The play row survives, now attributed to the default profile, and the
    // per-profile daily rollup was merged the same way.
    let mine = cat::get_listening_summary_profile(&conn, 30, Some(&[1])).unwrap();
    assert_eq!(mine.plays, 1, "the deleted profile's plays moved to profile 1");
    assert_eq!(mine.listening_secs, 120);
    let weeks = cat::get_listening_time_by_week_profile(&conn, 12, Some(&[1])).unwrap();
    assert_eq!(
        weeks.iter().map(|w| w.listening_secs).sum::<i64>(),
        120,
        "the weekly rollup kept the history after the merge"
    );
}

#[test]
fn the_weekly_graph_and_play_clock_follow_the_profile_filter() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    seed(&conn, "/music", 2);
    let partner = cat::create_profile(&conn, "Partner").unwrap();

    cat::record_play_profile(&conn, "/music/track0.mp3", None, Some(60), 1).unwrap();
    cat::record_play_profile(&conn, "/music/track1.mp3", None, Some(60), partner.id).unwrap();

    let mine_weeks = cat::get_listening_time_by_week_profile(&conn, 12, Some(&[1])).unwrap();
    assert_eq!(mine_weeks.iter().map(|w| w.listening_secs).sum::<i64>(), 60);
    let clock = cat::get_play_clock_profile(&conn, 30, Some(&[partner.id])).unwrap();
    assert_eq!(clock.iter().map(|c| c.plays).sum::<i64>(), 1);
    let all_clock = cat::get_play_clock_profile(&conn, 30, None).unwrap();
    assert_eq!(all_clock.iter().map(|c| c.plays).sum::<i64>(), 2);
}
