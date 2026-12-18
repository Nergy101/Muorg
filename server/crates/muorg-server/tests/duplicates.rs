mod helpers;

use helpers::TestServer;
use muorg_core::catalog::{self as cat, RootUpsert, ScannedTrack};
use muorg_core::metadata::{MetadataUpdate, TrackMetadata};
use rusqlite::Connection;
use std::sync::Arc;

fn meta(title: &str, genre: &str) -> TrackMetadata {
    TrackMetadata {
        title: Some(title.to_string()),
        artist: Some("Artist".to_string()),
        album: Some("Album".to_string()),
        album_artist: Some("Artist".to_string()),
        genre: Some(genre.to_string()),
        year: Some(2000),
        duration_secs: Some(180),
        ..TrackMetadata::default()
    }
}

fn insert_track(conn: &Connection, root: &str, path: &str, metadata: &TrackMetadata) -> i64 {
    RootUpsert::new(conn, root)
        .unwrap()
        .upsert(&ScannedTrack {
            path,
            format: "mp3",
            mtime_secs: 1_700_000_000,
            content_hash: Some("shared-hash"),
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

fn seed_pair(srv: &TestServer, root: &str, keeper_path: &str, loser_path: &str) -> (i64, i64) {
    let conn = srv.catalog.db.lock().unwrap();
    cat::save_roots(&conn, &[root.to_string()]).unwrap();
    let keeper = insert_track(&conn, root, keeper_path, &meta("Song", "Keeper genre"));
    let loser = insert_track(&conn, root, loser_path, &meta(" song ", "Loser genre"));
    (keeper, loser)
}

fn resolve_body(keeper: i64, loser: i64) -> serde_json::Value {
    serde_json::json!({
        "keeper_id": keeper,
        "duplicate_id": loser,
        "field_choices": {},
        "rating_choice": "max"
    })
}

#[tokio::test]
async fn resolve_requires_auth_and_refuses_a_non_duplicate_pair() {
    let srv = TestServer::start().await;
    let (keeper, loser) = seed_pair(&srv, "/music", "/music/a.mp3", "/music/b.mp3");
    let body = resolve_body(keeper, loser);

    let unauthenticated = srv
        .post("/api/tracks/duplicates/resolve", body.clone())
        .await;
    assert_eq!(unauthenticated.status(), 401);
    assert_eq!(
        cat::load_tracks(&srv.catalog.db.lock().unwrap())
            .unwrap()
            .len(),
        2
    );

    let other = {
        let conn = srv.catalog.db.lock().unwrap();
        insert_track(
            &conn,
            "/music",
            "/music/other.mp3",
            &meta("Different", "Genre"),
        )
    };
    let invalid = srv
        .post_auth(
            "/api/tracks/duplicates/resolve",
            resolve_body(keeper, other),
        )
        .await;
    assert_eq!(invalid.status(), 400);
    assert_eq!(
        cat::load_tracks(&srv.catalog.db.lock().unwrap())
            .unwrap()
            .len(),
        3
    );

    let missing = srv
        .post_auth(
            "/api/tracks/duplicates/resolve",
            resolve_body(keeper, 999_999),
        )
        .await;
    assert_eq!(missing.status(), 404);
    assert!(cat::get_track_by_id(&srv.catalog.db.lock().unwrap(), loser)
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn http_resolve_returns_both_states_and_purge_never_removes_the_archive() {
    let srv = TestServer::start().await;
    let (keeper, loser) = seed_pair(&srv, "/music", "/music/a.mp3", "/music/b.mp3");
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::set_track_rating(&conn, "/music/a.mp3", Some(2)).unwrap();
        cat::set_track_rating(&conn, "/music/b.mp3", Some(5)).unwrap();
        cat::record_play_with_duration(&conn, "/music/a.mp3", None, Some(30)).unwrap();
        cat::record_play_with_duration(&conn, "/music/b.mp3", None, Some(40)).unwrap();
        cat::record_play_with_duration(&conn, "/music/b.mp3", None, Some(50)).unwrap();
        let playlist = cat::create_playlist(&conn, "Mix").unwrap();
        cat::add_tracks_to_playlist(&conn, playlist.id, &[keeper, loser]).unwrap();
    }

    let response = srv
        .post_auth(
            "/api/tracks/duplicates/resolve",
            resolve_body(keeper, loser),
        )
        .await;
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["keeper"]["id"], keeper);
    assert_eq!(body["keeper"]["rating"], 5);
    assert_eq!(body["keeper"]["play_count"], 3);
    assert_eq!(body["archived_loser"]["id"], loser);
    assert_eq!(body["archived_loser"]["path"], "/music/b.mp3");
    assert!(body["archived_loser"]["archived_at"].is_number());
    assert!(body["archived_loser"]["deleted_at"].is_number());

    let visible = srv
        .get_auth("/api/tracks")
        .await
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(visible.as_array().unwrap().len(), 1);
    assert_eq!(visible[0]["id"], keeper);

    // The immediate admin purge shares the 30-day GC function and must preserve
    // the archived row and its path.
    let purge = srv.post_auth_empty("/api/admin/purge-deleted").await;
    assert_eq!(purge.status(), 200);
    {
        let conn = srv.catalog.db.lock().unwrap();
        let archived = cat::get_track_by_id_including_hidden(&conn, loser)
            .unwrap()
            .unwrap();
        assert_eq!(archived.path, "/music/b.mp3");
        assert!(archived.archived_at.is_some());
        assert_eq!(cat::get_playlist_tracks(&conn, 1).unwrap(), vec![keeper]);
    }

    let unarchive = srv
        .post_auth_empty(&format!("/api/tracks/{loser}/unarchive"))
        .await;
    assert_eq!(
        unarchive.status(),
        200,
        "{}",
        unarchive.text().await.unwrap()
    );
    let restored: serde_json::Value = unarchive.json().await.unwrap();
    assert_eq!(restored["id"], loser);
    assert!(restored["archived_at"].is_null());
    assert!(restored["deleted_at"].is_null());
    assert_eq!(
        cat::load_tracks(&srv.catalog.db.lock().unwrap())
            .unwrap()
            .len(),
        2
    );

    let conflict = srv
        .post_auth_empty(&format!("/api/tracks/{loser}/unarchive"))
        .await;
    assert_eq!(conflict.status(), 409, "a live row is not archived");
}

#[test]
fn unarchive_openapi_advertises_conflict_409() {
    let spec: serde_json::Value =
        serde_json::from_str(&muorg_server::routes::openapi::spec_json()).unwrap();
    let responses = &spec["paths"]["/api/tracks/{id}/unarchive"]["post"]["responses"];
    assert!(responses.get("409").is_some());
    assert!(responses.get("400").is_none());
}

#[tokio::test]
async fn a_failed_file_write_leaves_the_whole_catalog_untouched() {
    let srv = TestServer::start().await;
    let (keeper, loser) = seed_pair(
        &srv,
        "/music",
        "/definitely/missing/keeper.mp3",
        "/definitely/missing/loser.mp3",
    );
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::record_play_with_duration(&conn, "/definitely/missing/loser.mp3", None, Some(25))
            .unwrap();
    }
    let body = serde_json::json!({
        "keeper_id": keeper,
        "duplicate_id": loser,
        "field_choices": { "genre": "duplicate" },
        "rating_choice": "max"
    });
    let response = srv.post_auth("/api/tracks/duplicates/resolve", body).await;
    assert_eq!(response.status(), 500);

    let conn = srv.catalog.db.lock().unwrap();
    assert!(cat::get_track_by_id(&conn, keeper).unwrap().is_some());
    assert!(cat::get_track_by_id(&conn, loser).unwrap().is_some());
    let loser_plays: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM play_history WHERE track_id = ?1",
            [loser],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(loser_plays, 1);
}

#[tokio::test]
async fn chosen_tags_are_written_only_to_the_keeper_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let keeper_path = dir.path().join("keeper.mp3");
    let loser_path = dir.path().join("loser.mp3");
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../muorg-core/tests/fixtures/cover_front.mp3");
    std::fs::copy(&fixture, &keeper_path).unwrap();
    std::fs::copy(&fixture, &loser_path).unwrap();
    for (path, genre) in [(&keeper_path, "Keeper genre"), (&loser_path, "Loser genre")] {
        let mut update = MetadataUpdate::default();
        update.title = Some(Some("Song".to_string()));
        update.artist = Some(Some("Artist".to_string()));
        update.album = Some(Some("Album".to_string()));
        update.album_artist = Some(Some("Artist".to_string()));
        update.genre = Some(Some(genre.to_string()));
        update.year = Some(Some(2000));
        muorg_core::metadata::write_metadata(path, &update).unwrap();
    }
    let loser_bytes_before = std::fs::read(&loser_path).unwrap();

    let srv = TestServer::start().await;
    let (keeper, loser) = {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, &[root.clone()]).unwrap();
        let keeper_meta = muorg_core::metadata::read_metadata(&keeper_path).unwrap();
        let loser_meta = muorg_core::metadata::read_metadata(&loser_path).unwrap();
        let keeper = insert_track(&conn, &root, keeper_path.to_str().unwrap(), &keeper_meta);
        let loser = insert_track(&conn, &root, loser_path.to_str().unwrap(), &loser_meta);
        (keeper, loser)
    };
    let body = serde_json::json!({
        "keeper_id": keeper,
        "duplicate_id": loser,
        "field_choices": { "genre": "duplicate" },
        "rating_choice": "keeper"
    });
    let response = srv.post_auth("/api/tracks/duplicates/resolve", body).await;
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());

    let keeper_meta = muorg_core::metadata::read_metadata(&keeper_path).unwrap();
    assert_eq!(keeper_meta.genre.as_deref(), Some("Loser genre"));
    assert_eq!(std::fs::read(&loser_path).unwrap(), loser_bytes_before);
    let conn = srv.catalog.db.lock().unwrap();
    assert_eq!(
        cat::get_track_by_id(&conn, keeper)
            .unwrap()
            .unwrap()
            .genre
            .as_deref(),
        Some("Loser genre")
    );
    assert!(cat::get_track_by_id(&conn, loser).unwrap().is_none());
}

#[tokio::test]
async fn manual_rescan_waits_for_the_rename_resolve_critical_section() {
    let srv = TestServer::start().await;
    let move_guard = srv.state.rename_lock.lock().await;
    let request = srv.post_auth_empty("/api/admin/rescan");
    tokio::pin!(request);

    let early = tokio::time::timeout(std::time::Duration::from_millis(50), &mut request).await;
    assert!(
        early.is_err(),
        "rescan completed while rename/duplicate resolution held rename_lock"
    );

    drop(move_guard);
    let response = tokio::time::timeout(std::time::Duration::from_secs(2), request)
        .await
        .expect("rescan did not finish after rename_lock was released");
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn an_actual_remote_rescan_does_not_revive_or_delete_the_archived_object() {
    use object_store::memory::InMemory;
    use object_store::path::Path as ObjectPath;
    use object_store::ObjectStoreExt;

    let srv = TestServer::start().await;
    let store = Arc::new(InMemory::new());
    let remote = Arc::new(muorg_server::storage::RemoteStore {
        name: "cloud".to_string(),
        store: store.clone(),
        prefix: "music".to_string(),
    });
    let root = remote.root_uri();
    let keeper_uri = remote.uri_for("music/keeper.mp3");
    let loser_uri = remote.uri_for("music/loser.mp3");
    let (keeper, loser) = seed_pair(&srv, &root, &keeper_uri, &loser_uri);
    let response = srv
        .post_auth(
            "/api/tracks/duplicates/resolve",
            resolve_body(keeper, loser),
        )
        .await;
    assert_eq!(response.status(), 200);

    let fixture = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../muorg-core/tests/fixtures/cover_front.mp3"),
    )
    .unwrap();
    store
        .put(
            &ObjectPath::from("music/keeper.mp3"),
            fixture.clone().into(),
        )
        .await
        .unwrap();
    store
        .put(&ObjectPath::from("music/loser.mp3"), fixture.into())
        .await
        .unwrap();

    let move_guard = srv.state.rename_lock.lock().await;
    muorg_server::storage::scan::scan_remote_root(&srv.state, &remote, 2)
        .await
        .unwrap();
    drop(move_guard);
    let conn = srv.catalog.db.lock().unwrap();
    assert_eq!(cat::load_tracks(&conn).unwrap().len(), 1);
    let archived = cat::get_track_by_id_including_hidden(&conn, loser)
        .unwrap()
        .unwrap();
    assert!(archived.archived_at.is_some());
    assert!(archived.deleted_at.is_some());
    assert_eq!(archived.path, loser_uri);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2);
    drop(conn);

    let preserved = store
        .get(&ObjectPath::from("music/loser.mp3"))
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert!(!preserved.is_empty());
}
