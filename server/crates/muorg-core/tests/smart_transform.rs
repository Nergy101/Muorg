use muorg_core::catalog::{
    self as cat, Catalog, NewSmartTransformManifestEntry, SmartTransformEntryStatus,
    SmartTransformManifestStatus, SmartTransformStorageEvidence,
};
use std::collections::HashMap;

fn seed_track(conn: &rusqlite::Connection, path: &str) -> i64 {
    conn.execute(
        "INSERT INTO roots (path, added_at) VALUES ('/music', 0)",
        [],
    )
    .unwrap();
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots WHERE path = '/music'", [], |row| {
            row.get(0)
        })
        .unwrap();
    conn.execute(
        "INSERT INTO tracks (root_id, path, format, mtime_secs) VALUES (?1, ?2, 'mp3', 0)",
        rusqlite::params![root_id, path],
    )
    .unwrap();
    conn.query_row("SELECT id FROM tracks WHERE path = ?1", [path], |row| {
        row.get(0)
    })
    .unwrap()
}

fn entry(track_id: i64, old_path: &str, new_path: &str) -> NewSmartTransformManifestEntry {
    NewSmartTransformManifestEntry {
        track_id,
        old_path: old_path.to_string(),
        new_path: new_path.to_string(),
    }
}

fn evidence_for(
    conn: &rusqlite::Connection,
    manifest_id: i64,
    observations: &[SmartTransformStorageEvidence],
) -> HashMap<i64, SmartTransformStorageEvidence> {
    cat::get_smart_transform_manifest(conn, manifest_id)
        .unwrap()
        .unwrap()
        .entries
        .iter()
        .zip(observations.iter().cloned())
        .map(|(entry, evidence)| (entry.id, evidence))
        .collect()
}

#[test]
fn manifest_and_rollback_state_survive_reopening_the_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("catalog.db");
    let catalog = Catalog::new(&db_path).unwrap();
    let manifest_id = {
        let mut conn = catalog.db.lock().unwrap();
        let track_id = seed_track(&conn, "/music/old.mp3");
        let id = cat::create_smart_transform_manifest(
            &mut conn,
            &[entry(track_id, "/music/old.mp3", "/music/new.mp3")],
        )
        .unwrap();
        cat::set_smart_transform_entry_status(
            &conn,
            id,
            track_id,
            SmartTransformEntryStatus::Applied,
            None,
        )
        .unwrap();
        cat::finish_smart_transform_apply(&conn, id).unwrap();
        id
    };
    drop(catalog);

    let catalog = Catalog::new(&db_path).unwrap();
    {
        let conn = catalog.db.lock().unwrap();
        let summaries = cat::list_smart_transform_manifests(&conn).unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].status, SmartTransformManifestStatus::Applied);
        assert_eq!(summaries[0].total, 1);
        assert_eq!(summaries[0].applied, 1);

        let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
            .unwrap()
            .unwrap();
        assert_eq!(detail.entries[0].old_path, "/music/old.mp3");
        assert_eq!(detail.entries[0].new_path, "/music/new.mp3");
        assert_eq!(detail.entries[0].status, SmartTransformEntryStatus::Applied);

        assert!(cat::begin_smart_transform_rollback(
            &conn,
            manifest_id,
            SmartTransformManifestStatus::Applied
        )
        .unwrap());
        assert!(
            !cat::begin_smart_transform_rollback(
                &conn,
                manifest_id,
                SmartTransformManifestStatus::Applied
            )
            .unwrap(),
            "a concurrent/repeat claim must not succeed"
        );
        cat::set_smart_transform_entry_status(
            &conn,
            manifest_id,
            detail.entries[0].track_id,
            SmartTransformEntryStatus::RolledBack,
            None,
        )
        .unwrap();
        assert_eq!(
            cat::finish_smart_transform_rollback(&conn, manifest_id).unwrap(),
            SmartTransformManifestStatus::RolledBack
        );
        assert!(!cat::begin_smart_transform_rollback(
            &conn,
            manifest_id,
            SmartTransformManifestStatus::Applied
        )
        .unwrap());
    }
    drop(catalog);

    let catalog = Catalog::new(&db_path).unwrap();
    let conn = catalog.db.lock().unwrap();
    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::RolledBack);
    assert!(detail.rolled_back_at.is_some());
    assert_eq!(
        detail.entries[0].status,
        SmartTransformEntryStatus::RolledBack
    );
}

#[test]
fn rollback_ignores_entries_whose_apply_failed() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let first = seed_track(&conn, "/music/first-old.mp3");
    conn.execute(
        "INSERT INTO tracks (root_id, path, format, mtime_secs)
         SELECT root_id, '/music/second-old.mp3', 'mp3', 0 FROM tracks WHERE id = ?1",
        [first],
    )
    .unwrap();
    let second: i64 = conn
        .query_row(
            "SELECT id FROM tracks WHERE path = '/music/second-old.mp3'",
            [],
            |row| row.get(0),
        )
        .unwrap();

    let manifest_id = cat::create_smart_transform_manifest(
        &mut conn,
        &[
            entry(first, "/music/first-old.mp3", "/music/first-new.mp3"),
            entry(second, "/music/second-old.mp3", "/music/second-new.mp3"),
        ],
    )
    .unwrap();
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        first,
        SmartTransformEntryStatus::Applied,
        None,
    )
    .unwrap();
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        second,
        SmartTransformEntryStatus::Failed,
        Some("move failed"),
    )
    .unwrap();
    cat::finish_smart_transform_apply(&conn, manifest_id).unwrap();
    assert_eq!(
        cat::get_smart_transform_manifest(&conn, manifest_id)
            .unwrap()
            .unwrap()
            .status,
        SmartTransformManifestStatus::Partial
    );

    assert!(cat::begin_smart_transform_rollback(
        &conn,
        manifest_id,
        SmartTransformManifestStatus::Partial
    )
    .unwrap());
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        first,
        SmartTransformEntryStatus::RolledBack,
        None,
    )
    .unwrap();
    assert_eq!(
        cat::finish_smart_transform_rollback(&conn, manifest_id).unwrap(),
        SmartTransformManifestStatus::RolledBack
    );

    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        detail.entries[0].status,
        SmartTransformEntryStatus::RolledBack
    );
    assert_eq!(detail.entries[1].status, SmartTransformEntryStatus::Failed);
    assert_eq!(detail.entries[1].error.as_deref(), Some("move failed"));
}

#[test]
fn interrupted_apply_is_reconciled_from_current_catalog_paths() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let first = seed_track(&conn, "/music/first-old.mp3");
    conn.execute(
        "INSERT INTO tracks (root_id, path, format, mtime_secs)
         SELECT root_id, '/music/second-old.mp3', 'mp3', 0 FROM tracks WHERE id = ?1",
        [first],
    )
    .unwrap();
    let second: i64 = conn
        .query_row(
            "SELECT id FROM tracks WHERE path = '/music/second-old.mp3'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let manifest_id = cat::create_smart_transform_manifest(
        &mut conn,
        &[
            entry(first, "/music/first-old.mp3", "/music/first-new.mp3"),
            entry(second, "/music/second-old.mp3", "/music/second-new.mp3"),
        ],
    )
    .unwrap();

    // Simulate a crash after the first catalog update but before either entry
    // status or the parent manifest could be finalized.
    conn.execute(
        "UPDATE tracks SET path = '/music/first-new.mp3' WHERE id = ?1",
        [first],
    )
    .unwrap();
    let evidence = evidence_for(
        &conn,
        manifest_id,
        &[
            SmartTransformStorageEvidence::NewPathOnly,
            SmartTransformStorageEvidence::OldPathOnly,
        ],
    );
    assert_eq!(
        cat::reconcile_smart_transform_manifests(&mut conn, &evidence).unwrap(),
        1
    );

    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::Partial);
    assert_eq!(detail.entries[0].status, SmartTransformEntryStatus::Applied);
    assert_eq!(detail.entries[1].status, SmartTransformEntryStatus::Failed);
    assert_eq!(
        cat::reconcile_smart_transform_manifests(&mut conn, &HashMap::new()).unwrap(),
        0
    );
}

#[test]
fn interrupted_rollback_recovers_completed_entries_and_repeat_safety() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let track_id = seed_track(&conn, "/music/old.mp3");
    let manifest_id = cat::create_smart_transform_manifest(
        &mut conn,
        &[entry(track_id, "/music/old.mp3", "/music/new.mp3")],
    )
    .unwrap();
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        track_id,
        SmartTransformEntryStatus::Applied,
        None,
    )
    .unwrap();
    cat::finish_smart_transform_apply(&conn, manifest_id).unwrap();
    conn.execute(
        "UPDATE tracks SET path = '/music/new.mp3' WHERE id = ?1",
        [track_id],
    )
    .unwrap();
    assert!(cat::begin_smart_transform_rollback(
        &conn,
        manifest_id,
        SmartTransformManifestStatus::Applied
    )
    .unwrap());

    // The file/catalog move completed, but the process died before recording
    // the entry or parent status.
    conn.execute(
        "UPDATE tracks SET path = '/music/old.mp3' WHERE id = ?1",
        [track_id],
    )
    .unwrap();
    let evidence = evidence_for(
        &conn,
        manifest_id,
        &[SmartTransformStorageEvidence::OldPathOnly],
    );
    assert_eq!(
        cat::reconcile_smart_transform_manifests(&mut conn, &evidence).unwrap(),
        1
    );
    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::RolledBack);
    assert_eq!(
        detail.entries[0].status,
        SmartTransformEntryStatus::RolledBack
    );
    assert_eq!(
        cat::reconcile_smart_transform_manifests(&mut conn, &HashMap::new()).unwrap(),
        0
    );
}

#[test]
fn reconciliation_preserves_unconfirmed_moves_as_rollback_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let track_id = seed_track(&conn, "/music/old.mp3");
    let manifest_id = cat::create_smart_transform_manifest(
        &mut conn,
        &[entry(track_id, "/music/old.mp3", "/music/new.mp3")],
    )
    .unwrap();
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        track_id,
        SmartTransformEntryStatus::Applied,
        Some("catalog outcome unconfirmed"),
    )
    .unwrap();
    let evidence = evidence_for(
        &conn,
        manifest_id,
        &[SmartTransformStorageEvidence::OldPathOnly],
    );

    assert!(cat::reconcile_smart_transform_manifest(&mut conn, manifest_id, &evidence).unwrap());
    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::Unconfirmed);
    assert_eq!(
        detail.entries[0].status,
        SmartTransformEntryStatus::Unconfirmed
    );
    assert_eq!(
        detail.entries[0].error.as_deref(),
        Some("catalog outcome unconfirmed")
    );
    let summary = cat::list_smart_transform_manifests(&conn).unwrap();
    assert_eq!(summary[0].applied, 0);
    assert_eq!(summary[0].unconfirmed, 1);
}

#[test]
fn error_bearing_rollback_never_reconciles_to_clean_rolled_back() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let track_id = seed_track(&conn, "/music/old.mp3");
    let manifest_id = cat::create_smart_transform_manifest(
        &mut conn,
        &[entry(track_id, "/music/old.mp3", "/music/new.mp3")],
    )
    .unwrap();
    let original_error = "Rollback preflight source-missing: moved_without_catalog";
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        track_id,
        SmartTransformEntryStatus::RollbackFailed,
        Some(original_error),
    )
    .unwrap();
    assert!(cat::begin_smart_transform_rollback(
        &conn,
        manifest_id,
        SmartTransformManifestStatus::Applying
    )
    .unwrap());
    // The object is at new_path while the catalog still says old_path.
    let evidence = evidence_for(
        &conn,
        manifest_id,
        &[SmartTransformStorageEvidence::NewPathOnly],
    );

    assert!(cat::reconcile_smart_transform_manifest(&mut conn, manifest_id, &evidence).unwrap());
    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::RollbackFailed);
    assert!(detail.rolled_back_at.is_none());
    assert_eq!(
        detail.entries[0].status,
        SmartTransformEntryStatus::RollbackFailed
    );
    assert_eq!(detail.entries[0].error.as_deref(), Some(original_error));
}

#[test]
fn crash_before_move_never_becomes_applied() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let track_id = seed_track(&conn, "/music/old.mp3");
    let manifest_id = cat::create_smart_transform_manifest(
        &mut conn,
        &[entry(track_id, "/music/old.mp3", "/music/new.mp3")],
    )
    .unwrap();
    let original_error = "Move outcome unconfirmed; crash before rename";
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        track_id,
        SmartTransformEntryStatus::Unconfirmed,
        Some(original_error),
    )
    .unwrap();
    let evidence = evidence_for(
        &conn,
        manifest_id,
        &[SmartTransformStorageEvidence::OldPathOnly],
    );

    assert!(cat::reconcile_smart_transform_manifest(&mut conn, manifest_id, &evidence).unwrap());
    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::Failed);
    assert_eq!(detail.entries[0].status, SmartTransformEntryStatus::Failed);
    assert_eq!(detail.entries[0].error.as_deref(), Some(original_error));
    let summary = cat::list_smart_transform_manifests(&conn).unwrap();
    assert_eq!(summary[0].applied, 0);
    assert_eq!(summary[0].rolled_back, 0);
}

#[test]
fn remote_shaped_unconfirmed_evidence_never_auto_confirms_a_success() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let mut conn = catalog.db.lock().unwrap();
    let old_path = "remote://cloud/music/old.mp3";
    let new_path = "remote://cloud/music/new.mp3";
    let track_id = seed_track(&conn, old_path);
    let manifest_id =
        cat::create_smart_transform_manifest(&mut conn, &[entry(track_id, old_path, new_path)])
            .unwrap();
    let original_error = "remote move outcome unconfirmed";
    cat::set_smart_transform_entry_status(
        &conn,
        manifest_id,
        track_id,
        SmartTransformEntryStatus::Unconfirmed,
        Some(original_error),
    )
    .unwrap();
    let evidence = evidence_for(
        &conn,
        manifest_id,
        &[SmartTransformStorageEvidence::NewPathOnly],
    );

    assert!(cat::reconcile_smart_transform_manifest(&mut conn, manifest_id, &evidence).unwrap());
    assert!(cat::begin_smart_transform_rollback(
        &conn,
        manifest_id,
        SmartTransformManifestStatus::Unconfirmed
    )
    .unwrap());
    assert!(cat::reconcile_smart_transform_manifest(&mut conn, manifest_id, &evidence).unwrap());
    let detail = cat::get_smart_transform_manifest(&conn, manifest_id)
        .unwrap()
        .unwrap();
    assert_eq!(detail.status, SmartTransformManifestStatus::Unconfirmed);
    assert!(detail.rolled_back_at.is_none());
    assert_eq!(
        detail.entries[0].status,
        SmartTransformEntryStatus::Unconfirmed
    );
    assert_eq!(detail.entries[0].error.as_deref(), Some(original_error));
    let summary = cat::list_smart_transform_manifests(&conn).unwrap();
    assert_eq!(summary[0].applied, 0);
    assert_eq!(summary[0].rolled_back, 0);
    assert_eq!(summary[0].unconfirmed, 1);
}

#[test]
fn checked_track_path_update_rejects_stale_or_missing_rows() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(&dir.path().join("catalog.db")).unwrap();
    let conn = catalog.db.lock().unwrap();
    let track_id = seed_track(&conn, "/music/old.mp3");
    assert!(
        cat::update_track_path_checked(&conn, track_id, "/music/wrong.mp3", "/music/new.mp3")
            .is_err()
    );
    cat::update_track_path_checked(&conn, track_id, "/music/old.mp3", "/music/new.mp3").unwrap();
    assert!(
        cat::update_track_path_checked(&conn, track_id, "/music/old.mp3", "/music/other.mp3")
            .is_err()
    );
}
