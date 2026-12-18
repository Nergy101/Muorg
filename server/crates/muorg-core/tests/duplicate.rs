use muorg_core::catalog::{
    self as cat, CatalogTrack, DuplicateFieldChoice, DuplicateRatingChoice, DuplicateResolveError,
    RootUpsert, ScannedTrack,
};
use muorg_core::metadata::{MetadataUpdate, TrackMetadata};
use rusqlite::Connection;
use std::collections::BTreeMap;

struct TestCatalog {
    catalog: cat::Catalog,
    _dir: tempfile::TempDir,
}

impl TestCatalog {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let catalog = cat::Catalog::new(&dir.path().join("test.db")).expect("catalog");
        Self { catalog, _dir: dir }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.catalog.db.lock().unwrap()
    }
}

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

fn insert_track(
    conn: &Connection,
    root: &str,
    path: &str,
    metadata: &TrackMetadata,
    hash: Option<&str>,
) -> i64 {
    RootUpsert::new(conn, root)
        .unwrap()
        .upsert(&ScannedTrack {
            path,
            format: "mp3",
            mtime_secs: 1_700_000_000,
            content_hash: hash,
            file_size: Some(100),
            has_cover: false,
            meta: metadata,
        })
        .unwrap();
    conn.query_row("SELECT id FROM tracks WHERE path = ?1", [path], |row| {
        row.get(0)
    })
    .unwrap()
}

fn choices(entries: &[(&str, DuplicateFieldChoice)]) -> BTreeMap<String, DuplicateFieldChoice> {
    entries
        .iter()
        .map(|(field, choice)| ((*field).to_string(), *choice))
        .collect()
}

fn add_play(conn: &Connection, track_id: i64, played_at: i64, duration_played: Option<i64>) {
    conn.execute(
        "INSERT INTO play_history (track_id, played_at, duration_played, profile_id)
         VALUES (?1, ?2, ?3, 1)",
        rusqlite::params![track_id, played_at, duration_played],
    )
    .unwrap();
    conn.execute(
        "UPDATE tracks SET
            play_count = play_count + 1,
            last_played_at = CASE
                WHEN last_played_at IS NULL OR last_played_at < ?2 THEN ?2
                ELSE last_played_at END
         WHERE id = ?1",
        rusqlite::params![track_id, played_at],
    )
    .unwrap();
}

fn refresh_rollups(conn: &Connection) {
    cat::refresh_play_history_rollup(conn).unwrap();
    cat::refresh_wrapped_rollups(conn).unwrap();
}

fn track_pair(conn: &Connection) -> (i64, i64) {
    cat::save_roots(conn, &["/music".to_string()]).unwrap();
    let mut keeper_meta = meta(" Song ", "Artist", "Album");
    keeper_meta.genre = Some("Old genre".to_string());
    keeper_meta.year = Some(2000);
    let mut loser_meta = meta("song", " artist ", "ALBUM");
    loser_meta.genre = Some("New genre".to_string());
    loser_meta.year = Some(2001);
    loser_meta.duration_secs = Some(240);
    let keeper = insert_track(
        conn,
        "/music",
        "/music/keeper.mp3",
        &keeper_meta,
        Some("same-hash"),
    );
    let loser = insert_track(
        conn,
        "/music",
        "/music/loser.mp3",
        &loser_meta,
        Some("same-hash"),
    );
    (keeper, loser)
}

fn scalar(conn: &Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> i64 {
    conn.query_row(sql, params, |row| row.get(0)).unwrap()
}

#[test]
fn resolve_merges_metadata_ratings_history_playlists_and_archives_in_place() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    cat::set_track_rating(&conn, "/music/keeper.mp3", Some(2)).unwrap();
    cat::set_track_rating(&conn, "/music/loser.mp3", Some(5)).unwrap();
    for (track, at, duration) in [
        (keeper, 1_000, None),
        (keeper, 2_000, Some(30)),
        (loser, 3_000, None),
        (loser, 4_000, Some(40)),
        (loser, 5_000, None),
    ] {
        add_play(&conn, track, at, duration);
    }
    refresh_rollups(&conn);

    let a = cat::create_playlist(&conn, "Keeper only").unwrap();
    let b = cat::create_playlist(&conn, "Loser only").unwrap();
    let both = cat::create_playlist(&conn, "Both").unwrap();
    cat::add_tracks_to_playlist(&conn, a.id, &[keeper]).unwrap();
    cat::add_tracks_to_playlist(&conn, b.id, &[loser]).unwrap();
    cat::add_tracks_to_playlist(&conn, both.id, &[keeper, loser]).unwrap();

    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &choices(&[
            ("genre", DuplicateFieldChoice::Duplicate),
            ("year", DuplicateFieldChoice::Duplicate),
        ]),
        DuplicateRatingChoice::Max,
    )
    .unwrap();
    let response = cat::resolve_duplicate(&conn, &plan, &Default::default()).unwrap();

    assert_eq!(response.keeper.id, keeper);
    assert_eq!(response.keeper.title.as_deref(), Some(" Song "));
    assert_eq!(response.keeper.genre.as_deref(), Some("New genre"));
    assert_eq!(response.keeper.year, Some(2001));
    assert_eq!(response.keeper.rating, Some(5));
    assert_eq!(response.keeper.play_count, 5);
    assert_eq!(response.keeper.last_played_at, Some(5_000));
    assert_eq!(response.archived_loser.id, loser);
    assert_eq!(response.archived_loser.path, "/music/loser.mp3");
    assert!(response.archived_loser.archived_at.is_some());
    assert!(response.archived_loser.deleted_at.is_some());
    assert!(cat::get_track_by_id(&conn, loser).unwrap().is_none());
    assert_eq!(cat::load_tracks(&conn).unwrap().len(), 1);

    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&keeper]
        ),
        5
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&loser]
        ),
        0
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM rating_history WHERE track_id = ?1",
            &[&keeper]
        ),
        2
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM rating_history WHERE track_id = ?1",
            &[&loser]
        ),
        0
    );
    for playlist in [a.id, b.id, both.id] {
        assert_eq!(
            cat::get_playlist_tracks(&conn, playlist).unwrap(),
            vec![keeper]
        );
    }
    assert!(cat::get_playlists_for_track(&conn, loser)
        .unwrap()
        .is_empty());
    assert_eq!(
        scalar(&conn, "SELECT COUNT(*) FROM tracks", &[]),
        2,
        "archive is not a hard delete"
    );
}

#[test]
fn resolve_merges_raw_and_track_rollups_and_preserves_pruned_wrapped_history() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    let (base, year): (i64, i64) = conn
        .query_row(
            "SELECT CAST(strftime('%s', strftime('%Y', 'now', 'localtime') || '-06-15 12:00:00', 'localtime') AS INTEGER),
                    CAST(strftime('%Y', 'now', 'localtime') AS INTEGER)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();

    add_play(&conn, keeper, base, None); // 180 before and after
    add_play(&conn, loser, base + 10, None); // 240 before, keeper's 180 after
    add_play(&conn, loser, base + 20, Some(50)); // measured, unchanged
    add_play(&conn, loser, base + 30, None); // pruned below; durable 240 must remain
    refresh_rollups(&conn);
    conn.execute(
        "DELETE FROM play_history WHERE track_id = ?1 AND played_at = ?2",
        rusqlite::params![loser, base + 30],
    )
    .unwrap();

    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &choices(&[("genre", DuplicateFieldChoice::Duplicate)]),
        DuplicateRatingChoice::Max,
    )
    .unwrap();
    cat::resolve_duplicate(&conn, &plan, &Default::default()).unwrap();

    // Four plays survive. Only the still-raw estimated loser play changes from
    // 240 to 180; the pruned play's durable 240 seconds are not recomputed.
    for table in [
        "play_history_daily",
        "play_history_daily_profiles",
        "play_history_weekly_profiles",
        "play_hour_year_profiles",
    ] {
        let (plays, seconds): (i64, i64) = conn
            .query_row(
                &format!("SELECT SUM(plays), SUM(listening_secs) FROM {table}"),
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((plays, seconds), (4, 650), "{table}");
    }
    let (track_plays, track_seconds): (i64, i64) = conn
        .query_row(
            "SELECT SUM(plays), SUM(seconds) FROM play_rollup_entities
             WHERE entity_type = 'track' AND entity_key = ?1",
            [keeper.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((track_plays, track_seconds), (4, 650));
    assert_eq!(
        scalar(&conn, "SELECT COUNT(*) FROM play_rollup_entities WHERE entity_type = 'track' AND entity_key = ?1", &[&loser.to_string()]),
        0
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM discoveries WHERE entity_type = 'track' AND entity_key = ?1",
            &[&loser.to_string()]
        ),
        0
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM discoveries WHERE entity_type = 'track' AND entity_key = ?1",
            &[&keeper.to_string()]
        ),
        1
    );
    let (genre_plays, genre_seconds): (i64, i64) = conn
        .query_row(
            "SELECT SUM(plays), SUM(seconds) FROM play_rollup_entities
             WHERE entity_type = 'genre' AND entity_key = 'New genre'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((genre_plays, genre_seconds), (4, 650));

    let wrapped = cat::get_wrapped_report(&conn, year, None).unwrap();
    assert_eq!(wrapped.totals.plays, 4);
    assert_eq!(wrapped.totals.listening_secs, 650);
    assert_eq!(wrapped.totals.distinct_tracks, 1);
    assert_eq!(wrapped.top_tracks.len(), 1);
    assert_eq!(wrapped.top_tracks[0].track_id, keeper);
    assert_eq!(wrapped.top_tracks[0].plays, 4);
    assert_eq!(wrapped.top_tracks[0].seconds, 650);
}

#[test]
fn resolve_prunes_orphaned_discoveries_and_preserves_pruned_entity_residuals() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    let (base, year): (i64, i64) = conn
        .query_row(
            "SELECT CAST(strftime('%s', strftime('%Y', 'now', 'localtime') || '-06-15 12:00:00', 'localtime') AS INTEGER),
                    CAST(strftime('%Y', 'now', 'localtime') AS INTEGER)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();

    add_play(&conn, keeper, base, None); // 180, Artist/Album/Old genre/2000
    add_play(&conn, loser, base + 10, None); // 240 -> 180 after the merge
    add_play(&conn, loser, base + 20, Some(50)); // measured, unchanged
    add_play(&conn, loser, base + 30, None); // pruned below; residual 240
    refresh_rollups(&conn);
    conn.execute(
        "DELETE FROM play_history WHERE track_id = ?1 AND played_at = ?2",
        rusqlite::params![loser, base + 30],
    )
    .unwrap();

    // Exact artist/album spellings move to the duplicate, so the keeper's old
    // buckets disappear. Genre/year stay with the keeper, deliberately leaving
    // the loser's pruned New genre/2001 contribution unattributable.
    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &choices(&[
            ("artist", DuplicateFieldChoice::Duplicate),
            ("album", DuplicateFieldChoice::Duplicate),
        ]),
        DuplicateRatingChoice::Max,
    )
    .unwrap();
    let response = cat::resolve_duplicate(&conn, &plan, &Default::default()).unwrap();
    assert_eq!(response.keeper.artist.as_deref(), Some(" artist "));
    assert_eq!(response.keeper.album.as_deref(), Some("ALBUM"));
    assert_eq!(response.keeper.genre.as_deref(), Some("Old genre"));
    assert_eq!(response.keeper.year, Some(2000));

    // Three raw rows remain, while track-keyed durable history includes the
    // pruned fourth play and is wholly merged into the keeper.
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&keeper]
        ),
        3
    );
    let track_totals: (i64, i64) = conn
        .query_row(
            "SELECT SUM(plays), SUM(seconds) FROM play_rollup_entities
             WHERE entity_type = 'track' AND entity_key = ?1",
            [keeper.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(track_totals, (4, 650));
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_rollup_entities WHERE entity_type = 'track' AND entity_key = ?1",
            &[&loser.to_string()]
        ),
        0
    );

    // The old exact artist/album buckets vanished everywhere, so their
    // discoveries are orphans and must be pruned too.
    for (entity_type, entity_key) in [("artist", "Artist"), ("album", "Album")] {
        assert_eq!(
            scalar(
                &conn,
                "SELECT COUNT(*) FROM play_rollup_entities WHERE entity_type = ?1 AND entity_key = ?2",
                &[&entity_type, &entity_key]
            ),
            0
        );
        assert_eq!(
            scalar(
                &conn,
                "SELECT COUNT(*) FROM discoveries WHERE entity_type = ?1 AND entity_key = ?2",
                &[&entity_type, &entity_key]
            ),
            0,
            "{entity_type} discovery should be pruned with its final rollup"
        );
    }

    let totals = |entity_type: &str, entity_key: &str| {
        conn.query_row(
            "SELECT SUM(plays), SUM(seconds) FROM play_rollup_entities
             WHERE entity_type = ?1 AND entity_key = ?2",
            rusqlite::params![entity_type, entity_key],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .unwrap()
    };
    // Surviving raw rows moved to the merged keeper keys...
    assert_eq!(totals("genre", "Old genre"), (3, 410));
    assert_eq!(totals("year", "2000"), (3, 410));
    // ...but the pruned loser contribution remains honestly visible under its
    // original, different keys. We do not guess a reattribution for it.
    assert_eq!(totals("genre", "New genre"), (1, 240));
    assert_eq!(totals("year", "2001"), (1, 240));
    for (entity_type, entity_key) in [
        ("genre", "Old genre"),
        ("genre", "New genre"),
        ("year", "2000"),
        ("year", "2001"),
    ] {
        assert_eq!(
            scalar(
                &conn,
                "SELECT COUNT(*) FROM discoveries WHERE entity_type = ?1 AND entity_key = ?2",
                &[&entity_type, &entity_key]
            ),
            1,
            "a residual or merged rollup still needs its discovery"
        );
    }

    let wrapped = cat::get_wrapped_report(&conn, year, None).unwrap();
    assert_eq!(wrapped.totals.plays, 4);
    assert_eq!(wrapped.totals.listening_secs, 650);
    assert_eq!(wrapped.totals.distinct_tracks, 1);
    assert_eq!(wrapped.top_tracks.len(), 1);
    assert_eq!(wrapped.top_tracks[0].track_id, keeper);
    assert_eq!(wrapped.top_tracks[0].plays, 4);
    let residual = wrapped
        .top_genres
        .iter()
        .find(|entity| entity.key == "New genre")
        .expect("the aggregate-only residual remains visible in Wrapped");
    assert_eq!((residual.plays, residual.seconds), (1, 240));
    let residual_year = wrapped
        .top_years
        .iter()
        .find(|entity| entity.key == "2001")
        .expect("the year residual remains visible in Wrapped");
    assert_eq!((residual_year.plays, residual_year.seconds), (1, 240));
}

#[test]
fn archived_rows_survive_scans_gc_and_can_be_unarchived() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &BTreeMap::new(),
        DuplicateRatingChoice::Max,
    )
    .unwrap();
    cat::resolve_duplicate(&conn, &plan, &Default::default()).unwrap();
    conn.execute(
        "UPDATE tracks SET archived_at = 1, deleted_at = 1 WHERE id = ?1",
        [loser],
    )
    .unwrap();

    // Ordinary soft deletes are still collectible, archived rows are not.
    let ordinary_meta = meta("Other", "Other", "Other");
    let ordinary = insert_track(&conn, "/music", "/music/ordinary.mp3", &ordinary_meta, None);
    conn.execute("UPDATE tracks SET deleted_at = 1 WHERE id = ?1", [ordinary])
        .unwrap();
    cat::gc_deleted_tracks(&conn, 0).unwrap();
    assert!(cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .is_some());
    assert!(cat::get_track_by_id_including_hidden(&conn, ordinary)
        .unwrap()
        .is_none());

    // Same-path and same-hash move detection cannot revive/reinsert the loser.
    let mut changed = meta("Revived", "Revived", "Revived");
    changed.duration_secs = Some(999);
    let upsert = RootUpsert::new(&conn, "/music").unwrap();
    upsert
        .upsert(&ScannedTrack {
            path: "/music/loser.mp3",
            format: "mp3",
            mtime_secs: 1_800_000_000,
            content_hash: Some("same-hash"),
            file_size: Some(100),
            has_cover: false,
            meta: &changed,
        })
        .unwrap();
    upsert
        .upsert(&ScannedTrack {
            path: "/music/new-copy.mp3",
            format: "mp3",
            mtime_secs: 1_800_000_000,
            content_hash: Some("same-hash"),
            file_size: Some(100),
            has_cover: false,
            meta: &changed,
        })
        .unwrap();
    let archived = cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .unwrap();
    assert_eq!(archived.title.as_deref(), Some("song"));
    assert_eq!(archived.archived_at, Some(1));
    assert_eq!(archived.deleted_at, Some(1));
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM tracks WHERE path = '/music/new-copy.mp3'",
            &[]
        ),
        0
    );

    // The live keeper still scans even though the archived loser shares its hash.
    upsert
        .upsert(&ScannedTrack {
            path: "/music/keeper.mp3",
            format: "mp3",
            mtime_secs: 1_800_000_000,
            content_hash: Some("same-hash"),
            file_size: Some(100),
            has_cover: false,
            meta: &changed,
        })
        .unwrap();
    assert_eq!(
        cat::get_track_by_id(&conn, keeper)
            .unwrap()
            .unwrap()
            .title
            .as_deref(),
        Some("Revived")
    );
    assert!(cat::get_track_by_id(&conn, loser).unwrap().is_none());

    let restored = cat::unarchive_track(&conn, loser).unwrap();
    assert_eq!(restored.path, "/music/loser.mp3");
    assert_eq!(restored.archived_at, None);
    assert_eq!(restored.deleted_at, None);
    assert_eq!(
        restored.play_count, 0,
        "merged history stays with the keeper"
    );
}

#[test]
fn a_real_local_rescan_never_revives_an_archived_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cover_front.mp3");
    std::fs::copy(&fixture, dir.path().join("a.mp3")).unwrap();
    std::fs::copy(&fixture, dir.path().join("b.mp3")).unwrap();
    let loser_bytes = std::fs::read(dir.path().join("b.mp3")).unwrap();

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone()]).unwrap();
    cat::scan_and_insert(&conn, &root).unwrap();
    let tracks = cat::load_tracks(&conn).unwrap();
    assert_eq!(tracks.len(), 2);
    let keeper = tracks[0].id;
    let loser = tracks[1].id;
    // This fixture is intentionally untagged. Give the catalog rows a genuine
    // duplicate key; the second scan must still leave the archived row alone.
    let mut tags = muorg_core::metadata::MetadataUpdate::default();
    tags.title = Some(Some("Song".to_string()));
    tags.artist = Some(Some("Artist".to_string()));
    tags.album = Some(Some("Album".to_string()));
    for track in &tracks {
        cat::update_track_metadata(&conn, &track.path, &tags).unwrap();
    }
    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &BTreeMap::new(),
        DuplicateRatingChoice::Max,
    )
    .unwrap();
    cat::resolve_duplicate(&conn, &plan, &Default::default()).unwrap();

    cat::scan_and_insert(&conn, &root).unwrap();
    assert_eq!(cat::load_tracks(&conn).unwrap().len(), 1);
    let archived = cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .unwrap();
    assert!(archived.archived_at.is_some());
    assert!(archived.deleted_at.is_some());
    assert_eq!(scalar(&conn, "SELECT COUNT(*) FROM tracks", &[]), 2);
    assert_eq!(
        std::fs::read(dir.path().join("b.mp3")).unwrap(),
        loser_bytes
    );
}

#[test]
fn archived_hash_backfill_preserves_hidden_state_for_local_and_remote_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cover_front.mp3");
    let local_path = dir.path().join("a.mp3");
    std::fs::copy(&fixture, &local_path).unwrap();
    let local_path = local_path.to_str().unwrap().to_string();
    let remote_root = "remote://bucket/music";
    let remote_path = "remote://bucket/music/a.mp3";

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone(), remote_root.to_string()]).unwrap();
    let original = meta("Original", "Artist", "Album");
    for (root, path, size) in [
        (
            root.as_str(),
            local_path.as_str(),
            std::fs::metadata(&local_path).unwrap().len() as i64,
        ),
        (remote_root, remote_path, 100),
    ] {
        RootUpsert::new(&conn, root)
            .unwrap()
            .upsert(&ScannedTrack {
                path,
                format: "mp3",
                mtime_secs: 1_700_000_000,
                content_hash: None,
                file_size: Some(size),
                has_cover: false,
                meta: &original,
            })
            .unwrap();
        conn.execute(
            "UPDATE tracks SET archived_at = 1, deleted_at = 1 WHERE path = ?1",
            [path],
        )
        .unwrap();
    }
    let local_id: i64 = conn
        .query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            [&local_path],
            |row| row.get(0),
        )
        .unwrap();
    let remote_id: i64 = conn
        .query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            [remote_path],
            |row| row.get(0),
        )
        .unwrap();
    let missing = cat::tracks_missing_content_hash(&conn, 0, 10).unwrap();
    assert!(missing.iter().any(|(id, _)| *id == local_id));
    assert!(missing.iter().any(|(id, _)| *id == remote_id));

    // Startup-style local backfill touches only the missing hash.
    let local_hash = cat::compute_content_hash(std::path::Path::new(&local_path)).unwrap();
    cat::set_track_content_hash(&conn, local_id, &local_hash).unwrap();

    // A remote scanner has already read the object, so its exact-URI upsert can
    // backfill the hash too. Changed tags must not be applied to the hidden row.
    let changed = meta("Changed", "Changed", "Changed");
    RootUpsert::new(&conn, remote_root)
        .unwrap()
        .upsert(&ScannedTrack {
            path: remote_path,
            format: "mp3",
            mtime_secs: 1_800_000_000,
            content_hash: Some("remote-hash"),
            file_size: Some(100),
            has_cover: false,
            meta: &changed,
        })
        .unwrap();

    assert!(cat::load_tracks(&conn).unwrap().is_empty());
    assert!(cat::tracks_missing_content_hash(&conn, 0, 10)
        .unwrap()
        .is_empty());
    for (id, path, expected_hash) in [
        (local_id, local_path.as_str(), local_hash.as_str()),
        (remote_id, remote_path, "remote-hash"),
    ] {
        let archived = cat::get_track_by_id_including_hidden(&conn, id)
            .unwrap()
            .unwrap();
        assert_eq!(archived.path, path);
        assert_eq!(archived.title.as_deref(), Some("Original"));
        assert_eq!(archived.archived_at, Some(1));
        assert_eq!(archived.deleted_at, Some(1));
        let hash: String = conn
            .query_row(
                "SELECT content_hash FROM tracks WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(hash, expected_hash);
    }
}

#[test]
fn an_archived_null_hash_local_move_is_not_reinserted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cover_front.mp3");
    let original = dir.path().join("loser.mp3");
    std::fs::copy(&fixture, &original).unwrap();

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone()]).unwrap();
    cat::scan_and_insert(&conn, &root).unwrap();
    let loser: i64 = conn
        .query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            [original.to_str().unwrap()],
            |row| row.get(0),
        )
        .unwrap();
    conn.execute(
        "UPDATE tracks SET content_hash = NULL, archived_at = 1, deleted_at = 1 WHERE id = ?1",
        [loser],
    )
    .unwrap();

    // Move behind the catalog's back, retaining both size and the old
    // root-relative suffix, then perform a real local rescan.
    let nested = dir.path().join("nested");
    std::fs::create_dir(&nested).unwrap();
    let moved = nested.join("loser.mp3");
    std::fs::rename(&original, &moved).unwrap();
    assert!(cat::tracks_missing_content_hash(&conn, 0, 10)
        .unwrap()
        .iter()
        .any(|(id, _)| *id == loser));
    cat::rescan_root(&conn, &root).unwrap();

    assert_eq!(scalar(&conn, "SELECT COUNT(*) FROM tracks", &[]), 1);
    assert!(cat::load_tracks(&conn).unwrap().is_empty());
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM tracks WHERE path = ?1",
            &[&moved.to_str().unwrap().to_string()]
        ),
        0
    );
    let archived = cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .unwrap();
    assert_eq!(archived.path, original.to_str().unwrap());
    assert_eq!(archived.archived_at, Some(1));
    assert_eq!(archived.deleted_at, Some(1));
    assert_eq!(
        scalar(
            &conn,
            "SELECT content_hash IS NULL FROM tracks WHERE id = ?1",
            &[&loser]
        ),
        1
    );
}

#[test]
fn an_archived_null_hash_remote_move_is_not_reinserted() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let root = "remote://bucket/music";
    let original = "remote://bucket/music/loser.mp3";
    let moved = "remote://bucket/music/nested/loser.mp3";
    cat::save_roots(&conn, &[root.to_string()]).unwrap();
    let original_meta = meta("Original", "Artist", "Album");
    RootUpsert::new(&conn, root)
        .unwrap()
        .upsert(&ScannedTrack {
            path: original,
            format: "mp3",
            mtime_secs: 1_700_000_000,
            content_hash: None,
            file_size: Some(100),
            has_cover: false,
            meta: &original_meta,
        })
        .unwrap();
    let loser: i64 = conn
        .query_row("SELECT id FROM tracks WHERE path = ?1", [original], |row| {
            row.get(0)
        })
        .unwrap();
    conn.execute(
        "UPDATE tracks SET archived_at = 1, deleted_at = 1 WHERE id = ?1",
        [loser],
    )
    .unwrap();

    let changed = meta("Changed", "Changed", "Changed");
    RootUpsert::new(&conn, root)
        .unwrap()
        .upsert(&ScannedTrack {
            path: moved,
            format: "mp3",
            mtime_secs: 1_800_000_000,
            content_hash: Some("moved-hash"),
            file_size: Some(100),
            has_cover: false,
            meta: &changed,
        })
        .unwrap();
    assert_eq!(scalar(&conn, "SELECT COUNT(*) FROM tracks", &[]), 1);
    assert!(cat::load_tracks(&conn).unwrap().is_empty());
    let archived = cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .unwrap();
    assert_eq!(archived.path, original);
    assert_eq!(archived.title.as_deref(), Some("Original"));
    assert_eq!(archived.archived_at, Some(1));
    assert_eq!(archived.deleted_at, Some(1));

    // The fallback requires size evidence too; a different-sized object at the
    // same moved URI is not suppressed as the archived file.
    RootUpsert::new(&conn, root)
        .unwrap()
        .upsert(&ScannedTrack {
            path: moved,
            format: "mp3",
            mtime_secs: 1_800_000_000,
            content_hash: Some("different-object"),
            file_size: Some(101),
            has_cover: false,
            meta: &changed,
        })
        .unwrap();
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM tracks WHERE path = ?1 AND archived_at IS NULL",
            &[&moved]
        ),
        1
    );
}

#[test]
fn path_keyed_metadata_and_rating_writes_ignore_hidden_rows() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    let ordinary = insert_track(
        &conn,
        "/music",
        "/music/ordinary.mp3",
        &meta("Other", "Other", "Other"),
        None,
    );
    cat::set_track_rating(&conn, "/music/loser.mp3", Some(4)).unwrap();
    cat::set_track_rating(&conn, "/music/ordinary.mp3", Some(3)).unwrap();
    conn.execute(
        "UPDATE tracks SET archived_at = 1, deleted_at = 1 WHERE id = ?1",
        [loser],
    )
    .unwrap();
    conn.execute("UPDATE tracks SET deleted_at = 1 WHERE id = ?1", [ordinary])
        .unwrap();

    let mut update = MetadataUpdate::default();
    update.title = Some(Some("Changed".to_string()));
    for (path, event) in [
        ("/music/loser.mp3", "archived-event"),
        ("/music/ordinary.mp3", "deleted-event"),
    ] {
        cat::update_track_metadata(&conn, path, &update).unwrap();
        cat::set_track_rating_event(&conn, path, Some(1), Some(event)).unwrap();
    }

    let archived = cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .unwrap();
    assert_eq!(archived.title.as_deref(), Some("song"));
    assert_eq!(archived.rating, Some(4));
    let deleted = cat::get_track_by_id_including_hidden(&conn, ordinary)
        .unwrap()
        .unwrap();
    assert_eq!(deleted.title.as_deref(), Some("Other"));
    assert_eq!(deleted.rating, Some(3));
    for id in [loser, ordinary] {
        assert_eq!(
            scalar(
                &conn,
                "SELECT COUNT(*) FROM rating_history WHERE track_id = ?1",
                &[&id]
            ),
            1,
            "hidden writes must not add rating history"
        );
    }
    for event in ["archived-event", "deleted-event"] {
        assert_eq!(
            scalar(
                &conn,
                "SELECT COUNT(*) FROM rating_history WHERE client_event_id = ?1",
                &[&event]
            ),
            0
        );
    }

    // The same filters still permit ordinary live-catalog writes.
    cat::update_track_metadata(&conn, "/music/keeper.mp3", &update).unwrap();
    cat::set_track_rating_event(&conn, "/music/keeper.mp3", Some(5), Some("live-event")).unwrap();
    let live = cat::get_track_by_id(&conn, keeper).unwrap().unwrap();
    assert_eq!(live.title.as_deref(), Some("Changed"));
    assert_eq!(live.rating, Some(5));
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM rating_history WHERE client_event_id = 'live-event'",
            &[]
        ),
        1
    );
}

#[test]
fn pending_purge_count_excludes_archives_and_guards_the_archived_column() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    conn.execute(
        "INSERT INTO roots(id, path, added_at) VALUES(1, '/music', 0)",
        [],
    )
    .unwrap();
    for (path, deleted_at, archived_at) in [
        ("/music/live.mp3", None, None),
        ("/music/deleted.mp3", Some(1), None),
        ("/music/archived.mp3", Some(1), Some(1)),
    ] {
        conn.execute(
            "INSERT INTO tracks(root_id, path, format, mtime_secs, deleted_at, archived_at)
             VALUES(1, ?1, 'mp3', 0, ?2, ?3)",
            rusqlite::params![path, deleted_at, archived_at],
        )
        .unwrap();
    }
    assert_eq!(cat::count_pending_purge_tracks(&conn).unwrap(), 1);

    // A pre-archive schema remains readable and counts every soft-deleted row.
    conn.execute("DROP INDEX idx_tracks_archived", []).unwrap();
    conn.execute("ALTER TABLE tracks DROP COLUMN archived_at", [])
        .unwrap();
    assert_eq!(cat::count_pending_purge_tracks(&conn).unwrap(), 2);
}

#[test]
fn non_duplicates_unknown_fields_and_stale_plans_are_refused_without_merging() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    let other = insert_track(
        &conn,
        "/music",
        "/music/other.mp3",
        &meta("Different", "Artist", "Album"),
        None,
    );

    assert!(matches!(
        cat::plan_duplicate_resolution(
            &conn,
            keeper,
            other,
            &BTreeMap::new(),
            DuplicateRatingChoice::Max
        ),
        Err(DuplicateResolveError::NotDuplicate)
    ));
    assert!(matches!(
        cat::plan_duplicate_resolution(
            &conn,
            keeper,
            keeper,
            &BTreeMap::new(),
            DuplicateRatingChoice::Max
        ),
        Err(DuplicateResolveError::NotDuplicate)
    ));
    assert!(matches!(
        cat::plan_duplicate_resolution(
            &conn,
            keeper,
            loser,
            &choices(&[("path", DuplicateFieldChoice::Duplicate)]),
            DuplicateRatingChoice::Max,
        ),
        Err(DuplicateResolveError::InvalidChoice(_))
    ));

    add_play(&conn, loser, 1_000, Some(10));
    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &BTreeMap::new(),
        DuplicateRatingChoice::Max,
    )
    .unwrap();
    let mut concurrent = muorg_core::metadata::MetadataUpdate::default();
    concurrent.genre = Some(Some("Concurrent edit".to_string()));
    cat::update_track_metadata(&conn, "/music/keeper.mp3", &concurrent).unwrap();
    assert!(matches!(
        cat::resolve_duplicate(&conn, &plan, &Default::default()),
        Err(DuplicateResolveError::Conflict(_))
    ));
    assert!(cat::get_track_by_id(&conn, loser).unwrap().is_some());
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&loser]
        ),
        1
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&keeper]
        ),
        0
    );
}

#[test]
fn a_db_conflict_after_a_real_file_write_rolls_back_all_catalog_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let keeper_path = dir.path().join("keeper.mp3");
    let loser_path = dir.path().join("loser.mp3");
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cover_front.mp3");
    std::fs::copy(&fixture, &keeper_path).unwrap();
    std::fs::copy(&fixture, &loser_path).unwrap();
    for (path, genre) in [(&keeper_path, "Old genre"), (&loser_path, "New genre")] {
        let mut update = muorg_core::metadata::MetadataUpdate::default();
        update.title = Some(Some("Song".to_string()));
        update.artist = Some(Some("Artist".to_string()));
        update.album = Some(Some("Album".to_string()));
        update.genre = Some(Some(genre.to_string()));
        muorg_core::metadata::write_metadata(path, &update).unwrap();
    }
    let loser_bytes = std::fs::read(&loser_path).unwrap();

    let tc = TestCatalog::new();
    let conn = tc.conn();
    cat::save_roots(&conn, &[root.clone()]).unwrap();
    let keeper_meta = muorg_core::metadata::read_metadata(&keeper_path).unwrap();
    let loser_meta = muorg_core::metadata::read_metadata(&loser_path).unwrap();
    let keeper = insert_track(
        &conn,
        &root,
        keeper_path.to_str().unwrap(),
        &keeper_meta,
        None,
    );
    let loser = insert_track(
        &conn,
        &root,
        loser_path.to_str().unwrap(),
        &loser_meta,
        None,
    );
    add_play(&conn, loser, 1_000, Some(25));
    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &choices(&[("genre", DuplicateFieldChoice::Duplicate)]),
        DuplicateRatingChoice::Max,
    )
    .unwrap();

    // This is the HTTP phase boundary: the chosen tag write succeeds first.
    muorg_core::metadata::write_metadata(&keeper_path, &plan.metadata).unwrap();
    assert_eq!(
        muorg_core::metadata::read_metadata(&keeper_path)
            .unwrap()
            .genre
            .as_deref(),
        Some("New genre")
    );
    let mut concurrent = muorg_core::metadata::MetadataUpdate::default();
    concurrent.genre = Some(Some("Concurrent DB edit".to_string()));
    cat::update_track_metadata(&conn, keeper_path.to_str().unwrap(), &concurrent).unwrap();

    assert!(matches!(
        cat::resolve_duplicate(&conn, &plan, &Default::default()),
        Err(DuplicateResolveError::Conflict(_))
    ));
    assert!(cat::get_track_by_id(&conn, loser).unwrap().is_some());
    assert_eq!(
        cat::get_track_by_id(&conn, keeper)
            .unwrap()
            .unwrap()
            .genre
            .as_deref(),
        Some("Concurrent DB edit")
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&loser]
        ),
        1
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            &[&keeper]
        ),
        0
    );
    assert_eq!(std::fs::read(&loser_path).unwrap(), loser_bytes);
    assert!(
        keeper_path.exists(),
        "the keeper file is never removed as compensation"
    );
}

#[test]
fn normalized_case_and_padding_are_accepted_but_completely_untagged_rows_are_not() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    assert!(cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &BTreeMap::new(),
        DuplicateRatingChoice::Max
    )
    .is_ok());

    let blank = TrackMetadata::default();
    let blank_a = insert_track(&conn, "/music", "/music/blank-a.mp3", &blank, None);
    let blank_b = insert_track(&conn, "/music", "/music/blank-b.mp3", &blank, None);
    assert!(matches!(
        cat::plan_duplicate_resolution(
            &conn,
            blank_a,
            blank_b,
            &BTreeMap::new(),
            DuplicateRatingChoice::Max
        ),
        Err(DuplicateResolveError::NotDuplicate)
    ));
}

#[test]
fn response_keeper_contains_the_merged_catalog_state() {
    let tc = TestCatalog::new();
    let conn = tc.conn();
    let (keeper, loser) = track_pair(&conn);
    let plan = cat::plan_duplicate_resolution(
        &conn,
        keeper,
        loser,
        &BTreeMap::new(),
        DuplicateRatingChoice::Clear,
    )
    .unwrap();
    let response = cat::resolve_duplicate(&conn, &plan, &Default::default()).unwrap();
    let loaded: CatalogTrack = cat::get_track_by_id(&conn, keeper).unwrap().unwrap();
    assert_eq!(response.keeper, loaded);
    assert_eq!(response.keeper.rating, None);
}
