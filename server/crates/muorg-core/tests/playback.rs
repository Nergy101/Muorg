use muorg_core::catalog::{
    self as cat, delete_playback_state, get_playback_state, prune_playback_state_at,
    put_playback_state_at, Catalog, PlaybackStateError, PlaybackStateInput,
};
use muorg_core::metadata::MetadataUpdate;
use std::path::Path;

fn catalog() -> Catalog {
    Catalog::new(Path::new(":memory:")).expect("open memory catalog")
}

fn add_track(conn: &rusqlite::Connection, id: i64, duration_secs: i64) {
    conn.execute(
        "INSERT OR IGNORE INTO roots (id, path, added_at) VALUES (1, '/music', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tracks (id, root_id, path, title, duration_secs, format, mtime_secs)
         VALUES (?1, 1, ?2, ?3, ?4, 'mp3', 0)",
        rusqlite::params![
            id,
            format!("/music/{id}.mp3"),
            format!("Track {id}"),
            duration_secs
        ],
    )
    .unwrap();
}

fn input(
    device_id: &str,
    track_id: i64,
    queue_ids: Vec<i64>,
    queue_index: i64,
) -> PlaybackStateInput {
    PlaybackStateInput {
        profile_id: 1,
        device_id: device_id.to_string(),
        device_name: format!("Device {device_id}"),
        track_id,
        position_secs: 12.5,
        queue_ids,
        queue_index,
    }
}

#[test]
fn round_trip_filters_unknown_queue_ids_and_bounds_position_and_index() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    add_track(&conn, 2, 200);

    let mut published = input("device-a", 2, vec![1, 999, 2], 99);
    published.position_secs = 250.25;
    // Index 99 clamps to 2, which is the current track before read filtering.
    put_playback_state_at(&conn, &published, 1_000).unwrap();

    let state = get_playback_state(&conn, 1).unwrap().unwrap();
    assert_eq!(state.device_id, "device-a");
    assert_eq!(state.track_id, 2);
    assert_eq!(state.queue_ids, vec![1, 2]);
    assert_eq!(state.queue_index, 1);
    assert_eq!(state.position_secs, 200.0);
    assert_eq!(state.updated_at, 1_000);
}

#[test]
fn invalid_current_track_is_rejected_and_mismatched_index_is_normalized() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    add_track(&conn, 2, 100);

    assert!(matches!(
        put_playback_state_at(&conn, &input("a", 999, vec![999], 0), 1_000),
        Err(PlaybackStateError::TrackNotFound(999))
    ));
    let normalized = put_playback_state_at(&conn, &input("a", 1, vec![1, 2], 1), 1_000).unwrap();
    assert_eq!(normalized.queue_index, 0);
    assert_eq!(normalized.queue_ids, vec![1, 2]);

    conn.execute("UPDATE tracks SET deleted_at = 1 WHERE id = 1", [])
        .unwrap();
    assert!(matches!(
        put_playback_state_at(&conn, &input("a", 1, vec![1], 0), 1_000),
        Err(PlaybackStateError::TrackNotFound(1))
    ));
}

#[test]
fn same_millisecond_writers_have_deterministic_strict_order() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    add_track(&conn, 2, 100);

    let first = put_playback_state_at(&conn, &input("device-a", 1, vec![1], 0), 5_000).unwrap();
    let second = put_playback_state_at(&conn, &input("device-b", 2, vec![2], 0), 5_000).unwrap();
    assert_eq!(second.device_id, "device-b");
    assert!(second.updated_at > first.updated_at);

    // Arrival order, not lexicographic device id, decides every later write.
    let third = put_playback_state_at(&conn, &input("device-a", 1, vec![1], 0), 5_000).unwrap();
    assert_eq!(third.device_id, "device-a");
    assert!(third.updated_at > second.updated_at);
    assert_eq!(
        get_playback_state(&conn, 1).unwrap().unwrap().device_id,
        "device-a"
    );
}

#[test]
fn delete_is_limited_to_the_device_that_owns_the_current_row() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    add_track(&conn, 2, 100);

    put_playback_state_at(&conn, &input("device-a", 1, vec![1], 0), 1_000).unwrap();
    put_playback_state_at(&conn, &input("device-b", 2, vec![2], 0), 1_001).unwrap();

    assert!(!delete_playback_state(&conn, 1, "device-a").unwrap());
    assert_eq!(
        get_playback_state(&conn, 1).unwrap().unwrap().device_id,
        "device-b"
    );
    assert!(delete_playback_state(&conn, 1, "device-b").unwrap());
    assert!(get_playback_state(&conn, 1).unwrap().is_none());
}

#[test]
fn unknown_profiles_are_rejected_and_old_rows_are_pruned() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);

    let mut unknown_profile = input("device-a", 1, vec![1], 0);
    unknown_profile.profile_id = 999;
    assert!(matches!(
        put_playback_state_at(&conn, &unknown_profile, 1_000),
        Err(PlaybackStateError::ProfileNotFound(999))
    ));
    assert!(matches!(
        get_playback_state(&conn, 999),
        Err(PlaybackStateError::ProfileNotFound(999))
    ));

    put_playback_state_at(&conn, &input("device-a", 1, vec![1], 0), 1_000).unwrap();
    assert_eq!(prune_playback_state_at(&conn, 1_000).unwrap(), 0);
    assert_eq!(prune_playback_state_at(&conn, 1_001).unwrap(), 1);
    assert!(get_playback_state(&conn, 1).unwrap().is_none());
}

#[test]
fn a_non_live_current_track_is_not_returned_for_resume() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    put_playback_state_at(&conn, &input("device-a", 1, vec![1], 0), 1_000).unwrap();

    conn.execute("UPDATE tracks SET archived_at = 1 WHERE id = 1", [])
        .unwrap();
    assert!(get_playback_state(&conn, 1).unwrap().is_none());
}

fn assert_playback_put_after_error(conn: &rusqlite::Connection, device_id: &str) {
    let published = put_playback_state_at(conn, &input(device_id, 1, vec![1], 0), 2_000)
        .expect("playback PUT recovers after the forced transaction error");
    assert_eq!(published.device_id, device_id);
    assert!(conn.is_autocommit());
}

#[test]
fn playback_put_recovers_an_abandoned_mid_transaction_error() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);

    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(conn
        .execute(
            "INSERT INTO roots (id, path, added_at) VALUES (1, '/duplicate', 0)",
            [],
        )
        .is_err());
    assert!(!conn.is_autocommit());

    assert_playback_put_after_error(&conn, "device-after-abandoned-transaction");
}

#[test]
fn playlist_pin_error_rolls_back_before_a_later_playback_put() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    let first = cat::create_playlist(&conn, "First").unwrap();
    let second = cat::create_playlist(&conn, "Second").unwrap();
    cat::set_playlist_pins(&conn, &[first.id]).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER force_pin_error BEFORE INSERT ON playlist_pins
         BEGIN SELECT RAISE(ABORT, 'forced pin error'); END;",
    )
    .unwrap();

    assert!(cat::set_playlist_pins(&conn, &[second.id]).is_err());
    assert!(conn.is_autocommit());
    assert_eq!(cat::get_playlist_pins(&conn).unwrap(), vec![first.id]);
    conn.execute_batch("DROP TRIGGER force_pin_error").unwrap();

    assert_playback_put_after_error(&conn, "device-after-pin-error");
}

#[test]
fn batch_metadata_error_rolls_back_before_a_later_playback_put() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    conn.execute_batch(
        "CREATE TRIGGER force_metadata_error BEFORE UPDATE ON tracks
         BEGIN SELECT RAISE(ABORT, 'forced metadata error'); END;",
    )
    .unwrap();
    let update = MetadataUpdate {
        title: Some(Some("Changed".to_string())),
        ..Default::default()
    };

    assert!(cat::batch_update_track_metadata(&conn, &[("/music/1.mp3", &update)]).is_err());
    assert!(conn.is_autocommit());
    let title: String = conn
        .query_row("SELECT title FROM tracks WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(title, "Track 1");
    conn.execute_batch("DROP TRIGGER force_metadata_error")
        .unwrap();

    assert_playback_put_after_error(&conn, "device-after-metadata-error");
}

#[test]
fn profile_delete_error_rolls_back_before_a_later_playback_put() {
    let catalog = catalog();
    let conn = catalog.db.lock().unwrap();
    add_track(&conn, 1, 100);
    let profile = cat::create_profile(&conn, "Partner").unwrap();
    conn.execute_batch(&format!(
        "CREATE TRIGGER force_profile_delete_error BEFORE DELETE ON profiles
         WHEN OLD.id = {} BEGIN SELECT RAISE(ABORT, 'forced profile error'); END;",
        profile.id
    ))
    .unwrap();

    assert!(cat::delete_profile(&conn, profile.id).is_err());
    assert!(conn.is_autocommit());
    assert!(cat::profile_exists(&conn, profile.id).unwrap());
    conn.execute_batch("DROP TRIGGER force_profile_delete_error")
        .unwrap();

    assert_playback_put_after_error(&conn, "device-after-profile-error");
}
