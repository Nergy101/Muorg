use muorg_core::catalog::{self as cat, Catalog, RootUpsert, ScannedTrack};
use muorg_core::metadata::TrackMetadata;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn test_catalog() -> (tempfile::TempDir, Catalog) {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    (dir, catalog)
}

fn save_root(conn: &rusqlite::Connection, root: &Path) -> String {
    let root = root.to_str().unwrap().to_string();
    cat::save_roots(conn, std::slice::from_ref(&root)).unwrap();
    root
}

#[test]
fn unchanged_local_file_is_not_read_and_is_neither_added_nor_updated() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);

    let first = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(first.added, 1);
    assert_eq!(first.updated, 0);

    // Replace the bytes with invalid audio while restoring both identity
    // inputs. A scanner that reads the file would report a failure/updated row;
    // the mtime+size fast path must not touch it at all.
    let old = std::fs::metadata(&song).unwrap();
    let modified = old.modified().unwrap();
    let len = old.len() as usize;
    std::fs::write(&song, vec![0u8; len]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&song)
        .unwrap()
        .set_modified(modified)
        .unwrap();

    let second = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(second.added, 0);
    assert_eq!(second.updated, 0);
    assert_eq!(second.failed, 0, "unchanged file was unexpectedly read");
    assert!(second.failures.is_empty());
}

#[test]
fn edited_and_deleted_files_have_distinct_summary_counts() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    cat::rescan_root_detailed(&conn, &root_path).unwrap();

    // Trailing bytes keep the fixture readable but change size, hash, and
    // mtime, so this is an update rather than an insert.
    let old_modified = std::fs::metadata(&song).unwrap().modified().unwrap();
    std::fs::OpenOptions::new()
        .append(true)
        .open(&song)
        .unwrap()
        .write_all(b"edited")
        .unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&song)
        .unwrap()
        .set_modified(old_modified + Duration::from_secs(2))
        .unwrap();
    let edited = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(edited.added, 0);
    assert_eq!(edited.updated, 1);
    assert_eq!(edited.removed, 0);

    std::fs::remove_file(&song).unwrap();
    let deleted = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(deleted.added, 0);
    assert_eq!(deleted.updated, 0);
    assert_eq!(deleted.removed, 1);
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0);
}

#[test]
fn unreadable_files_are_failures_and_are_persisted_with_their_paths() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let bad = root.join("bad.mp3");
    std::fs::write(&bad, b"this is not an mp3").unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);

    let summary = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(summary.added, 0);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.failures[0].path, bad.to_str().unwrap());
    assert!(!summary.failures[0].error.is_empty());

    let run_id = cat::start_scan_run(&conn, &root_path, "manual").unwrap();
    cat::finish_scan_run(&conn, run_id, &summary, None).unwrap();
    let runs = cat::list_scan_runs(&conn, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");
    assert_eq!(runs[0].failed, 1);
    assert_eq!(runs[0].failures, summary.failures);
}

#[test]
fn detailed_scan_never_revives_an_archived_row() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    let path = song.to_str().unwrap();
    let meta = TrackMetadata::default();
    RootUpsert::new(&conn, &root_path)
        .unwrap()
        .upsert(&ScannedTrack {
            path,
            format: "mp3",
            mtime_secs: 1,
            content_hash: None,
            file_size: Some(std::fs::metadata(&song).unwrap().len() as i64),
            has_cover: false,
            meta: &meta,
        })
        .unwrap();
    conn.execute(
        "UPDATE tracks SET archived_at = 10, deleted_at = 10 WHERE path = ?1",
        [path],
    )
    .unwrap();

    let summary = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(summary.added, 0);
    assert_eq!(summary.updated, 0);
    assert!(cat::load_tracks(&conn).unwrap().is_empty());
    let hidden = cat::get_track_by_id_including_hidden(&conn, 1)
        .unwrap()
        .unwrap();
    assert!(hidden.archived_at.is_some());
    assert!(hidden.deleted_at.is_some());
}

#[test]
fn explicit_zero_root_pref_overrides_global_and_db_roots_are_due() {
    let (_dir, catalog) = test_catalog();
    let conn = catalog.db.lock().unwrap();
    cat::save_roots(&conn, &["/db-only".to_string(), "/off".to_string()]).unwrap();
    cat::set_root_scan_pref(&conn, "/off", 0).unwrap();

    let due = cat::due_scan_roots_at(&conn, 60, 1_000).unwrap();
    assert_eq!(due, vec!["/db-only".to_string()]);

    cat::set_root_scan_pref(&conn, "/db-only", 30).unwrap();
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let run = cat::start_scan_run(&conn, "/db-only", "schedule").unwrap();
    assert!(
        cat::due_scan_roots_at(&conn, 60, now).unwrap().is_empty(),
        "a fresh persistent running row suppresses duplicate discovery"
    );
    cat::finish_scan_run(&conn, run, &cat::ScanSummary::default(), None).unwrap();
    assert!(cat::due_scan_roots_at(&conn, 60, now).unwrap().is_empty());
    assert_eq!(
        cat::due_scan_roots_at(&conn, 60, now + 30).unwrap(),
        vec!["/db-only".to_string()]
    );
}

#[test]
fn nonexistent_root_aborts_before_removal_and_preserves_every_live_row() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    assert_eq!(
        cat::rescan_root_detailed(&conn, &root_path).unwrap().added,
        1
    );

    std::fs::remove_dir_all(&root).unwrap();
    let report = cat::rescan_root_report(&conn, &root_path).unwrap();
    assert!(report.root_error.is_some());
    assert!(!report.removal_safe);
    assert_eq!(report.summary.removed, 0);
    assert!(report.summary.failed >= 1);
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
    let row = cat::get_track_by_id_including_hidden(&conn, 1)
        .unwrap()
        .unwrap();
    assert_eq!(
        row.deleted_at, None,
        "an unavailable root soft-deleted its row"
    );
    assert_eq!(row.archived_at, None);
    assert!(cat::rescan_root_detailed(&conn, &root_path).is_err());
}

#[cfg(unix)]
#[test]
fn mode_unreadable_root_aborts_before_removal_even_for_a_privileged_process() {
    use std::os::unix::fs::PermissionsExt;

    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    cat::rescan_root_detailed(&conn, &root_path).unwrap();

    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0)).unwrap();
    let report = cat::rescan_root_report(&conn, &root_path).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(report.root_error.is_some());
    assert_eq!(report.summary.removed, 0);
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
    assert_eq!(
        cat::get_track_by_id_including_hidden(&conn, 1)
            .unwrap()
            .unwrap()
            .deleted_at,
        None
    );
}

#[test]
fn local_sweep_distinguishes_metadata_errors_from_confirmed_missing_files() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    cat::rescan_root_detailed(&conn, &root_path).unwrap();

    // A regular file where a parent directory should be produces a reliable
    // NotADirectory/metadata error on all platforms, unlike a permission test
    // that a privileged test runner could bypass.
    let blocker = root.join("blocker");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let invalid_path = blocker.join("song.mp3");
    conn.execute(
        "UPDATE tracks SET path = ?1 WHERE id = 1",
        [invalid_path.to_str().unwrap()],
    )
    .unwrap();
    std::fs::remove_file(&song).unwrap();

    let summary = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(summary.removed, 0);
    assert_eq!(summary.added, 0);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.failures[0].path, invalid_path.to_str().unwrap());
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
    assert_eq!(
        cat::get_track_by_id_including_hidden(&conn, 1)
            .unwrap()
            .unwrap()
            .deleted_at,
        None
    );
}

#[test]
fn detailed_local_scan_cannot_revive_a_removed_root_or_its_tracks() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    cat::rescan_root_detailed(&conn, &root_path).unwrap();
    cat::remove_root(&conn, &root_path).unwrap();
    let before: (i64, i64) = conn
        .query_row(
            "SELECT (SELECT deleted_at FROM roots WHERE path = ?1),
                    (SELECT deleted_at FROM tracks WHERE id = 1)",
            [&root_path],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();

    assert!(cat::rescan_root_report(&conn, &root_path).is_err());
    let after: (i64, i64) = conn
        .query_row(
            "SELECT (SELECT deleted_at FROM roots WHERE path = ?1),
                    (SELECT deleted_at FROM tracks WHERE id = 1)",
            [&root_path],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(after, before, "retry changed a removed root or track");
    assert!(cat::load_roots(&conn).unwrap().is_empty());
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0);
    let raw: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
        .unwrap();
    assert_eq!(raw, 1, "the hidden row must not be replaced or reinserted");
}

#[test]
fn subsecond_mtime_is_persisted_and_distinct_within_the_same_second() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let initial = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 100_000_000);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&song)
        .unwrap()
        .set_modified(initial)
        .unwrap();
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    assert_eq!(
        cat::rescan_root_detailed(&conn, &root_path).unwrap().added,
        1
    );
    let stored: i64 = conn
        .query_row("SELECT mtime_nanos FROM tracks WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(stored, 1_700_000_000_100_000_000);

    // Same bytes, size, and mtime second; only the sub-second identity changes.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&song)
        .unwrap()
        .set_modified(initial + Duration::from_millis(100))
        .unwrap();
    assert_eq!(
        cat::rescan_root(&conn, &root_path).unwrap(),
        1,
        "legacy rows-written must include this update"
    );
    let stored: i64 = conn
        .query_row("SELECT mtime_nanos FROM tracks WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(stored, 1_700_000_000_200_000_000);

    let unchanged = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(
        (unchanged.added, unchanged.updated, unchanged.failed),
        (0, 0, 0)
    );

    // Legacy/second-only writers invalidate nanos, forcing one safe re-read
    // rather than trusting an incomplete identity.
    conn.execute("UPDATE tracks SET mtime_nanos = NULL WHERE id = 1", [])
        .unwrap();
    let legacy = cat::rescan_root_detailed(&conn, &root_path).unwrap();
    assert_eq!(legacy.updated, 1);
    assert_eq!(legacy.added, 0);
}

#[test]
fn stale_running_row_is_marked_interrupted_with_a_retryable_failure() {
    let (_dir, catalog) = test_catalog();
    let conn = catalog.db.lock().unwrap();
    cat::save_roots(&conn, &["/music".to_string()]).unwrap();
    let run_id = cat::start_scan_run(&conn, "/music", "schedule").unwrap();
    conn.execute(
        "UPDATE scan_runs SET started_at = 1_000 WHERE id = ?1",
        [run_id],
    )
    .unwrap();

    assert_eq!(
        cat::reconcile_stale_scan_runs_at(&conn, 2_000, 3_000, &[]).unwrap(),
        1
    );
    let run = cat::get_scan_run(&conn, run_id).unwrap().unwrap();
    assert_eq!(run.status, "failed");
    assert_eq!(run.finished_at, Some(3_000));
    assert_eq!(run.failed, 1);
    assert!(run.error.unwrap().contains("interrupted"));
    assert_eq!(run.failures.len(), 1);
    assert_eq!(run.failures[0].path, "/music");
    assert!(run.failures[0].error.contains("interrupted"));
    assert_eq!(
        cat::reconcile_stale_scan_runs_at(&conn, 2_000, 3_000, &[]).unwrap(),
        0,
        "reconciliation is idempotent and does not duplicate failures"
    );
}

#[test]
fn finish_scan_run_is_transactional_and_preserves_partial_counts() {
    let (_dir, catalog) = test_catalog();
    let conn = catalog.db.lock().unwrap();
    let run_id = cat::start_scan_run(&conn, "/music", "manual").unwrap();
    conn.execute_batch(
        "CREATE TRIGGER reject_scan_failure BEFORE INSERT ON scan_failures
         BEGIN SELECT RAISE(ABORT, 'injected failure insert error'); END;",
    )
    .unwrap();
    let mut summary = cat::ScanSummary {
        added: 2,
        updated: 3,
        removed: 4,
        ..cat::ScanSummary::default()
    };
    summary.record_failure("/music/bad.mp3", "unreadable");

    assert!(cat::finish_scan_run(&conn, run_id, &summary, Some("root failed")).is_err());
    let running = cat::get_scan_run(&conn, run_id).unwrap().unwrap();
    assert_eq!(running.status, "running");
    assert_eq!(running.finished_at, None);
    assert_eq!((running.added, running.updated, running.removed), (0, 0, 0));
    assert!(running.failures.is_empty());

    conn.execute_batch("DROP TRIGGER reject_scan_failure")
        .unwrap();
    cat::finish_scan_run(&conn, run_id, &summary, Some("root failed")).unwrap();
    let finished = cat::get_scan_run(&conn, run_id).unwrap().unwrap();
    assert_eq!(finished.status, "failed");
    assert_eq!(
        (finished.added, finished.updated, finished.removed),
        (2, 3, 4)
    );
    assert_eq!(finished.error.as_deref(), Some("root failed"));
    assert_eq!(finished.failures, summary.failures);
}

#[test]
fn scan_history_is_bounded_and_prunes_failure_rows() {
    let (_dir, catalog) = test_catalog();
    let conn = catalog.db.lock().unwrap();
    for index in 0..105 {
        let run_id = cat::start_scan_run(&conn, "/music", "schedule").unwrap();
        let mut summary = cat::ScanSummary::default();
        summary.record_failure(format!("/music/bad-{index}.mp3"), "unreadable");
        cat::finish_scan_run(&conn, run_id, &summary, None).unwrap();
    }

    let runs = cat::list_scan_runs(&conn, 200).unwrap();
    assert_eq!(runs.len(), 100);
    assert_eq!(runs.first().unwrap().id, 105);
    assert_eq!(runs.last().unwrap().id, 6);
    assert!(runs.iter().all(|run| run.failures.len() == 1));
    let failure_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM scan_failures", [], |row| row.get(0))
        .unwrap();
    assert_eq!(failure_count, 100, "orphaned failure rows were retained");

    conn.execute(
        "UPDATE scan_runs SET started_at = 0, finished_at = 0 WHERE id = 105",
        [],
    )
    .unwrap();
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!(cat::prune_scan_history_at(&conn, now).unwrap() >= 1);
    assert!(cat::get_scan_run(&conn, 105).unwrap().is_none());
}

#[test]
fn in_memory_scan_connections_share_only_their_own_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let catalog = Catalog::new(Path::new(":memory:")).unwrap();
    let root_path = {
        let conn = catalog.db.lock().unwrap();
        save_root(&conn, &root)
    };
    let scan = catalog.scan_connection().unwrap();
    assert_eq!(cat::load_roots(&scan).unwrap(), vec![root_path.clone()]);
    assert_eq!(
        cat::rescan_root_report(&scan, &root_path)
            .unwrap()
            .summary
            .added,
        1,
        "a secondary connection must see and write the same in-memory DB"
    );
    drop(scan);
    assert_eq!(cat::count_tracks(&catalog.db.lock().unwrap()).unwrap(), 1);

    let other = Catalog::new(Path::new(":memory:")).unwrap();
    let other_scan = other.scan_connection().unwrap();
    assert!(
        cat::load_roots(&other_scan).unwrap().is_empty(),
        "independent in-memory catalogs must not share a database"
    );
}

#[test]
fn metadata_errors_with_a_large_removal_set_roll_back_the_whole_sweep() {
    let (dir, catalog) = test_catalog();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    for index in 0..12 {
        std::fs::copy(
            fixture("cover_front.mp3"),
            root.join(format!("song-{index}.mp3")),
        )
        .unwrap();
    }
    let conn = catalog.db.lock().unwrap();
    let root_path = save_root(&conn, &root);
    assert_eq!(
        cat::rescan_root_detailed(&conn, &root_path).unwrap().added,
        12
    );

    let blocker = root.join("blocker");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let invalid_path = blocker.join("song-11.mp3");
    conn.execute(
        "UPDATE tracks SET path = ?1 WHERE id = 12",
        [invalid_path.to_str().unwrap()],
    )
    .unwrap();
    for index in 0..12 {
        std::fs::remove_file(root.join(format!("song-{index}.mp3"))).unwrap();
    }

    let report = cat::rescan_root_report(&conn, &root_path).unwrap();
    assert!(
        report
            .root_error
            .as_deref()
            .is_some_and(|error| error.contains("removal aborted")),
        "large error-bearing removal set was not rejected: {report:?}"
    );
    assert_eq!(report.summary.removed, 0);
    assert!(report.summary.failed >= 2);
    assert_eq!(cat::count_tracks(&conn).unwrap(), 12);
    let live: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracks WHERE deleted_at IS NULL AND archived_at IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(live, 12, "every existing row must remain live");
}
