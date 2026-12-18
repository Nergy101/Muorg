mod helpers;

use helpers::TestServer;
use muorg_core::catalog as cat;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../muorg-core/tests/fixtures")
        .join(name)
}

async fn remote_server() -> (
    TestServer,
    Arc<muorg_server::storage::RemoteStore>,
    Arc<object_store::memory::InMemory>,
) {
    let store = Arc::new(object_store::memory::InMemory::new());
    let remote = Arc::new(muorg_server::storage::RemoteStore {
        name: "cloud".to_string(),
        store: store.clone(),
        prefix: "music".to_string(),
    });
    let stores = muorg_server::storage::RemoteStores::from_stores(vec![remote.clone()]);
    let srv = TestServer::start_with(|state| {
        state.remotes = Arc::new(stores);
    })
    .await;
    (srv, remote, store)
}

async fn history(srv: &TestServer) -> Value {
    let response = srv.get_auth("/api/admin/scans").await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn manual_summary_preserves_tracks_added_and_retry_creates_a_new_run() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let bad = root.join("bad.mp3");
    std::fs::write(&bad, b"not an mp3").unwrap();
    let root_path = root.to_str().unwrap().to_string();

    let response = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(response.status(), 200);
    let first: Value = response.json().await.unwrap();
    assert_eq!(first["added"], 0);
    assert_eq!(first["tracks_added"], first["added"]);
    assert_eq!(first["updated"], 0);
    assert_eq!(first["removed"], 0);
    assert_eq!(first["failed"], 1);
    assert_eq!(first["failures"][0]["path"], bad.to_str().unwrap());

    let before = history(&srv).await;
    let old_id = before["runs"][0]["id"].as_i64().unwrap();
    assert_eq!(before["runs"][0]["status"], "failed");
    assert_eq!(
        before["runs"][0]["failures"][0]["path"],
        bad.to_str().unwrap()
    );

    // Fix the unreadable file; retry scans the root again rather than editing
    // the old history row.
    std::fs::copy(fixture("cover_front.mp3"), &bad).unwrap();
    let response = srv
        .post_auth_empty(&format!("/api/admin/scans/{old_id}/retry"))
        .await;
    assert_eq!(response.status(), 200);
    let retried: Value = response.json().await.unwrap();
    assert_eq!(retried["added"], 1);
    assert_eq!(retried["tracks_added"], 1);
    assert_eq!(retried["failed"], 0);
    assert!(retried["failures"].as_array().unwrap().is_empty());

    let after = history(&srv).await;
    assert_eq!(after["runs"].as_array().unwrap().len(), 2);
    assert_eq!(after["runs"][0]["trigger"], "retry");
    assert_ne!(after["runs"][0]["id"].as_i64().unwrap(), old_id);
    assert_eq!(after["runs"][0]["status"], "completed");
    assert_eq!(
        after["runs"][1]["failed"], 1,
        "old failure history is retained"
    );
}

#[tokio::test]
async fn scheduler_scans_a_short_interval_db_only_root() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("db-only");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
    }
    let response = srv
        .put_auth(
            "/api/admin/scan-prefs",
            json!({ "root_path": root_path, "interval_secs": 1 }),
        )
        .await;
    assert_eq!(response.status(), 200);

    let scheduler = muorg_server::scans::start_scan_scheduler_with_tick(
        srv.state.clone(),
        Duration::from_millis(40),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut found = false;
    while Instant::now() < deadline {
        let current = history(&srv).await;
        if current["runs"].as_array().unwrap().iter().any(|run| {
            run["trigger"] == "schedule"
                && run["root_path"] == json!(root_path)
                && run["added"] == 1
        }) {
            found = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    scheduler.abort();
    assert!(
        found,
        "scheduler did not scan the DB-only root: {}",
        history(&srv).await
    );
}

#[tokio::test]
async fn concurrent_scans_of_one_root_coalesce_to_one_persistent_run() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
    }

    // Hold the lock so both callers overlap deterministically. The second
    // caller joins the active root instead of creating another running row.
    let guard = srv.state.rename_lock.lock().await;
    let first_state = srv.state.clone();
    let first_root = root_path.clone();
    let first = tokio::spawn(async move {
        muorg_server::scans::scan_root(&first_state, &first_root, "manual").await
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    let second_state = srv.state.clone();
    let second_root = root_path.clone();
    let second = tokio::spawn(async move {
        muorg_server::scans::scan_root(&second_state, &second_root, "schedule").await
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(srv.state.scan_coordinator.is_scan_active(&root_path).await);
    drop(guard);

    let first = tokio::time::timeout(Duration::from_secs(3), first)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let second = tokio::time::timeout(Duration::from_secs(3), second)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(first.added, 1);
    assert_eq!(second.added, 1, "follower receives the leader's summary");
    let current = history(&srv).await;
    assert_eq!(current["runs"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn scan_admin_routes_require_auth_and_have_unique_openapi_operations() {
    let srv = TestServer::start().await;
    assert_eq!(srv.get("/api/admin/scans").await.status(), 401);
    let response = srv
        .client
        .post(srv.url("/api/admin/scans/1/retry"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let response = srv
        .client
        .put(srv.url("/api/admin/scan-prefs"))
        .json(&json!({ "root_path": "/music", "interval_secs": 60 }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let response = srv
        .client
        .delete(srv.url("/api/admin/scan-prefs"))
        .json(&json!({ "root_path": "/music" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);

    let spec = muorg_server::routes::openapi::spec();
    assert_eq!(
        spec["paths"]["/api/admin/scans"]["get"]["operationId"],
        "list_scans"
    );
    assert_eq!(
        spec["paths"]["/api/admin/scans/{id}/retry"]["post"]["operationId"],
        "retry_scan"
    );
    assert_eq!(
        spec["paths"]["/api/admin/scan-prefs"]["put"]["operationId"],
        "set_scan_prefs"
    );
    assert_eq!(
        spec["paths"]["/api/admin/scan-prefs"]["delete"]["operationId"],
        "delete_scan_prefs"
    );
}

#[tokio::test]
async fn unchanged_manual_rescan_returns_zero_added_and_updated() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let first = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(first.status(), 200);
    let second = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(second.status(), 200);
    let summary: Value = second.json().await.unwrap();
    assert_eq!(summary["added"], 0);
    assert_eq!(summary["updated"], 0);
    assert_eq!(summary["tracks_added"], 0);
    assert_eq!(summary["failed"], 0);
}

#[tokio::test]
async fn manual_history_persists_added_updated_and_removed_counts() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let song = root.join("song.mp3");
    std::fs::copy(fixture("cover_front.mp3"), &song).unwrap();
    let root_path = root.to_str().unwrap().to_string();

    let added = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(added.status(), 200);
    assert_eq!(added.json::<Value>().await.unwrap()["added"], 1);

    // A size change is sufficient to bypass the mtime+size fast path even on
    // filesystems whose timestamp granularity is one second.
    let mut bytes = std::fs::read(&song).unwrap();
    bytes.extend_from_slice(b"edited");
    std::fs::write(&song, bytes).unwrap();
    let updated = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(updated.status(), 200);
    let updated = updated.json::<Value>().await.unwrap();
    assert_eq!(updated["added"], 0);
    assert_eq!(updated["updated"], 1);
    assert_eq!(
        updated["tracks_added"],
        json!(updated["added"].as_u64().unwrap() + updated["updated"].as_u64().unwrap()),
        "legacy tracks_added means rows written (added + updated)"
    );

    std::fs::remove_file(&song).unwrap();
    let removed = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(removed.status(), 200);
    assert_eq!(removed.json::<Value>().await.unwrap()["removed"], 1);

    let current = history(&srv).await;
    let runs = current["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 3);
    assert_eq!(runs[0]["removed"], 1);
    assert_eq!(runs[1]["updated"], 1);
    assert_eq!(runs[2]["added"], 1);
    assert!(runs.iter().all(|run| run["status"] == "completed"));
}

#[tokio::test]
async fn malformed_rescan_bodies_return_400_and_create_zero_runs() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
    }

    let valid_json = serde_json::to_string(&json!({ "root_path": root_path })).unwrap();
    let cases = [
        ("application/json", "{".to_string()),
        ("application/json", "{\"root_path\":42}".to_string()),
        ("application/json", "{\"save_root\":\"no\"}".to_string()),
        ("application/json", "null".to_string()),
        ("text/plain", valid_json),
    ];
    for (content_type, body) in cases {
        let response = srv
            .client
            .post(srv.url("/api/admin/rescan"))
            .header("Authorization", format!("Bearer {}", srv.api_key))
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400, "body was accepted as rescan-all");
        assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 0);
    }

    // Zero bytes are genuinely different from malformed input and retain the
    // original rescan-all behavior, with or without a JSON content-type header.
    let empty = srv.post_auth_empty("/api/admin/rescan").await;
    assert_eq!(empty.status(), 200);
    assert_eq!(empty.json::<Value>().await.unwrap()["added"], 1);
    let empty_json = srv
        .client
        .post(srv.url("/api/admin/rescan"))
        .header("Authorization", format!("Bearer {}", srv.api_key))
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body("")
        .send()
        .await
        .unwrap();
    assert_eq!(empty_json.status(), 200);
    assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn unavailable_root_records_failure_with_zero_removals_and_live_rows() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let first = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(first.status(), 200);
    let old_id = history(&srv).await["runs"][0]["id"].as_i64().unwrap();

    std::fs::remove_dir_all(&root).unwrap();
    let retry = srv
        .post_auth_empty(&format!("/api/admin/scans/{old_id}/retry"))
        .await;
    assert!(!retry.status().is_success());
    let current = history(&srv).await;
    let runs = current["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["status"], "failed");
    assert_eq!(runs[0]["removed"], 0);
    assert!(runs[0]["failed"].as_u64().unwrap() >= 1);
    assert!(!runs[0]["failures"].as_array().unwrap().is_empty());

    let conn = srv.catalog.db.lock().unwrap();
    assert_eq!(cat::count_tracks(&conn).unwrap(), 1);
    let deleted_at: Option<i64> = conn
        .query_row("SELECT deleted_at FROM tracks WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(
        deleted_at, None,
        "root failure mass-soft-deleted the library"
    );
}

#[tokio::test]
async fn retry_after_remove_folder_creates_no_run_and_revives_no_local_rows() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let first = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(first.status(), 200);
    let old_id = history(&srv).await["runs"][0]["id"].as_i64().unwrap();
    let removed = srv
        .post_auth(
            "/api/admin/remove-folder",
            json!({ "root_path": root_path }),
        )
        .await;
    assert_eq!(removed.status(), 200);

    let retry = srv
        .post_auth_empty(&format!("/api/admin/scans/{old_id}/retry"))
        .await;
    assert!(!retry.status().is_success());
    assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 1);
    let manual = srv
        .post_auth(
            "/api/admin/rescan",
            json!({ "root_path": root_path, "save_root": false }),
        )
        .await;
    assert_eq!(manual.status(), 409);
    assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 1);
    let conn = srv.catalog.db.lock().unwrap();
    let root_deleted: Option<i64> = conn
        .query_row(
            "SELECT deleted_at FROM roots WHERE path = ?1",
            [&root_path],
            |row| row.get(0),
        )
        .unwrap();
    assert!(root_deleted.is_some(), "retry resurrected the removed root");
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0);
    let raw: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
        .unwrap();
    assert_eq!(raw, 1, "retry replaced or reinserted a hidden track");
}

#[tokio::test]
async fn remote_diff_detects_subsecond_and_size_only_identity_changes() {
    use object_store::path::Path as ObjectPath;
    use object_store::ObjectStoreExt as _;

    let (srv, remote, store) = remote_server().await;
    let key = ObjectPath::from("music/song.mp3");
    let original = std::fs::read(fixture("cover_front.mp3")).unwrap();
    store.put(&key, original.clone().into()).await.unwrap();
    let root_path = remote.root_uri();
    let track_path = remote.uri_for("music/song.mp3");
    let first = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(first.status(), 200);
    assert_eq!(first.json::<Value>().await.unwrap()["added"], 1);

    // Simulate a legacy/stale row with the same second and size but different
    // sub-second identity. The object itself has not changed.
    let head = store.head(&key).await.unwrap();
    let head_nanos = cat::mtime_nanos_from_parts(
        head.last_modified.timestamp(),
        head.last_modified.timestamp_subsec_nanos(),
    )
    .unwrap();
    {
        let conn = srv.catalog.db.lock().unwrap();
        conn.execute(
            "UPDATE tracks SET mtime_secs = ?1, mtime_nanos = ?2, file_size = ?3
             WHERE path = ?4",
            rusqlite::params![
                head.last_modified.timestamp(),
                head_nanos - 1,
                head.size as i64,
                track_path
            ],
        )
        .unwrap();
    }
    let move_guard = srv.state.rename_lock.lock().await;
    let subsecond = muorg_server::storage::scan::scan_remote_root(&srv.state, &remote, 2)
        .await
        .unwrap();
    drop(move_guard);
    assert_eq!(subsecond, (1, 0), "sub-second update was skipped");
    {
        let conn = srv.catalog.db.lock().unwrap();
        let stored: i64 = conn
            .query_row(
                "SELECT mtime_nanos FROM tracks WHERE path = ?1",
                [&track_path],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, head_nanos);
    }

    // Change only size in the comparison: stamp the row with the new object's
    // exact mtime while retaining its old size.
    let mut larger = original;
    larger.extend_from_slice(b"remote-size-change");
    store.put(&key, larger.into()).await.unwrap();
    let larger_head = store.head(&key).await.unwrap();
    let larger_nanos = cat::mtime_nanos_from_parts(
        larger_head.last_modified.timestamp(),
        larger_head.last_modified.timestamp_subsec_nanos(),
    )
    .unwrap();
    {
        let conn = srv.catalog.db.lock().unwrap();
        conn.execute(
            "UPDATE tracks SET mtime_secs = ?1, mtime_nanos = ?2 WHERE path = ?3",
            rusqlite::params![
                larger_head.last_modified.timestamp(),
                larger_nanos,
                track_path
            ],
        )
        .unwrap();
    }
    let move_guard = srv.state.rename_lock.lock().await;
    let size_change = muorg_server::storage::scan::scan_remote_root(&srv.state, &remote, 2)
        .await
        .unwrap();
    drop(move_guard);
    assert_eq!(size_change, (1, 0), "size-only update was skipped");
    {
        let conn = srv.catalog.db.lock().unwrap();
        let stored: i64 = conn
            .query_row(
                "SELECT file_size FROM tracks WHERE path = ?1",
                [&track_path],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, larger_head.size as i64);
    }

    let move_guard = srv.state.rename_lock.lock().await;
    let unchanged =
        muorg_server::storage::scan::scan_remote_root_report(&srv.state, &remote, 2, false)
            .await
            .unwrap();
    drop(move_guard);
    assert_eq!(unchanged.summary.added, 0);
    assert_eq!(unchanged.summary.updated, 0);
    assert_eq!(unchanged.summary.failed, 0);
}

#[tokio::test]
async fn retry_and_direct_remote_scan_cannot_revive_a_removed_root() {
    use object_store::path::Path as ObjectPath;
    use object_store::ObjectStoreExt as _;

    let (srv, remote, store) = remote_server().await;
    let key = ObjectPath::from("music/song.mp3");
    store
        .put(
            &key,
            std::fs::read(fixture("cover_front.mp3")).unwrap().into(),
        )
        .await
        .unwrap();
    let root_path = remote.root_uri();
    let first = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(first.status(), 200);
    let old_id = history(&srv).await["runs"][0]["id"].as_i64().unwrap();
    let removed = srv
        .post_auth(
            "/api/admin/remove-folder",
            json!({ "root_path": root_path }),
        )
        .await;
    assert_eq!(removed.status(), 200);

    let retry = srv
        .post_auth_empty(&format!("/api/admin/scans/{old_id}/retry"))
        .await;
    assert!(!retry.status().is_success());
    assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 1);

    // Even a direct detailed call with save_root=false must not call
    // save_roots or resurrect the root/track behind the coordinator's back.
    let move_guard = srv.state.rename_lock.lock().await;
    let direct =
        muorg_server::storage::scan::scan_remote_root_report(&srv.state, &remote, 2, false).await;
    let detailed =
        muorg_server::storage::scan::scan_remote_root_detailed(&srv.state, &remote, 2).await;
    drop(move_guard);
    assert!(direct.is_err());
    assert!(
        detailed.is_err(),
        "the detailed wrapper must default to save_root=false"
    );

    let conn = srv.catalog.db.lock().unwrap();
    let root_deleted: Option<i64> = conn
        .query_row(
            "SELECT deleted_at FROM roots WHERE path = ?1",
            [&root_path],
            |row| row.get(0),
        )
        .unwrap();
    assert!(root_deleted.is_some());
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0);
    let raw: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
        .unwrap();
    assert_eq!(raw, 1);
    drop(conn);
    assert!(
        store.get(&key).await.is_ok(),
        "the remote object remains intact"
    );
}

#[tokio::test]
async fn remote_list_error_preserves_partial_counts_and_skips_removal_sweep() {
    use object_store::path::Path as ObjectPath;
    use object_store::ObjectStoreExt as _;

    let inner = Arc::new(object_store::memory::InMemory::new());
    let failing = Arc::new(failing_list::FailingListStore::new(inner.clone()));
    let remote = Arc::new(muorg_server::storage::RemoteStore {
        name: "cloud".to_string(),
        store: failing.clone(),
        prefix: "music".to_string(),
    });
    let stores = muorg_server::storage::RemoteStores::from_stores(vec![remote.clone()]);
    let srv = TestServer::start_with(|state| {
        state.remotes = Arc::new(stores);
    })
    .await;
    let fixture_bytes = std::fs::read(fixture("cover_front.mp3")).unwrap();
    let gone_key = ObjectPath::from("music/gone.mp3");
    let keeper_key = ObjectPath::from("music/keeper.mp3");
    inner
        .put(&gone_key, fixture_bytes.clone().into())
        .await
        .unwrap();
    inner
        .put(&keeper_key, fixture_bytes.clone().into())
        .await
        .unwrap();
    let root_path = remote.root_uri();
    let first = srv
        .post_auth("/api/admin/rescan", json!({ "root_path": root_path }))
        .await;
    assert_eq!(first.status(), 200);
    assert_eq!(first.json::<Value>().await.unwrap()["added"], 2);
    let old_id = history(&srv).await["runs"][0]["id"].as_i64().unwrap();

    // The next listing yields the current objects and then fails. One new row
    // is therefore readable, while the deleted object's old row must survive.
    inner.delete(&gone_key).await.unwrap();
    inner
        .put(&ObjectPath::from("music/new.mp3"), fixture_bytes.into())
        .await
        .unwrap();
    failing.set_fail(true);
    let retry = srv
        .post_auth_empty(&format!("/api/admin/scans/{old_id}/retry"))
        .await;
    assert!(!retry.status().is_success());

    let current = history(&srv).await;
    let latest = &current["runs"][0];
    assert_eq!(latest["status"], "failed");
    assert_eq!(latest["added"], 1, "partial counts were discarded");
    assert_eq!(
        latest["removed"], 0,
        "incomplete listing authorized removals"
    );
    assert!(latest["failed"].as_u64().unwrap() >= 1);
    let conn = srv.catalog.db.lock().unwrap();
    let tracks = cat::load_tracks(&conn).unwrap();
    assert_eq!(tracks.len(), 3);
    assert!(tracks
        .iter()
        .any(|track| track.path == remote.uri_for("music/gone.mp3")));
    assert!(tracks
        .iter()
        .any(|track| track.path == remote.uri_for("music/new.mp3")));
}

mod failing_list {
    use object_store::memory::InMemory;
    use object_store::path::Path;
    use object_store::{
        CopyOptions, GetOptions, GetResult, ListResult, MultipartUpload, ObjectMeta, ObjectStore,
        PutMultipartOptions, PutOptions, PutPayload, PutResult, Result,
    };
    use std::fmt;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tokio_stream::{Stream, StreamExt as _};

    type BoxStream<T> = Pin<Box<dyn Stream<Item = T> + Send + 'static>>;

    #[derive(Debug)]
    pub struct FailingListStore {
        inner: Arc<InMemory>,
        fail: AtomicBool,
    }

    impl FailingListStore {
        pub fn new(inner: Arc<InMemory>) -> Self {
            Self {
                inner,
                fail: AtomicBool::new(false),
            }
        }

        pub fn set_fail(&self, fail: bool) {
            self.fail.store(fail, Ordering::SeqCst);
        }
    }

    impl fmt::Display for FailingListStore {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("FailingListStore")
        }
    }

    #[async_trait::async_trait]
    impl ObjectStore for FailingListStore {
        async fn put_opts(
            &self,
            location: &Path,
            payload: PutPayload,
            opts: PutOptions,
        ) -> Result<PutResult> {
            self.inner.put_opts(location, payload, opts).await
        }

        async fn put_multipart_opts(
            &self,
            location: &Path,
            opts: PutMultipartOptions,
        ) -> Result<Box<dyn MultipartUpload>> {
            self.inner.put_multipart_opts(location, opts).await
        }

        async fn get_opts(&self, location: &Path, options: GetOptions) -> Result<GetResult> {
            self.inner.get_opts(location, options).await
        }

        fn delete_stream(&self, locations: BoxStream<Result<Path>>) -> BoxStream<Result<Path>> {
            self.inner.delete_stream(locations)
        }

        fn list(&self, prefix: Option<&Path>) -> BoxStream<Result<ObjectMeta>> {
            let listing = self.inner.list(prefix);
            if self.fail.load(Ordering::SeqCst) {
                let error = object_store::Error::Generic {
                    store: "FailingListStore",
                    source: std::io::Error::other("injected listing failure").into(),
                };
                Box::pin(listing.chain(tokio_stream::iter(vec![Err(error)])))
            } else {
                listing
            }
        }

        async fn list_with_delimiter(&self, prefix: Option<&Path>) -> Result<ListResult> {
            self.inner.list_with_delimiter(prefix).await
        }

        async fn copy_opts(&self, from: &Path, to: &Path, options: CopyOptions) -> Result<()> {
            self.inner.copy_opts(from, to, options).await
        }
    }
}

#[tokio::test]
async fn cancelled_leader_wakes_followers_and_concurrent_health_is_refcounted() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut roots = Vec::new();
    for name in ["a", "b"] {
        let root = dir.path().join(name);
        std::fs::create_dir(&root).unwrap();
        std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
        roots.push(root.to_str().unwrap().to_string());
    }
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, &roots).unwrap();
    }

    let move_guard = srv.state.rename_lock.lock().await;
    let leader_a = {
        let state = srv.state.clone();
        let root = roots[0].clone();
        tokio::spawn(async move { muorg_server::scans::scan_root(&state, &root, "manual").await })
    };
    let leader_b = {
        let state = srv.state.clone();
        let root = roots[1].clone();
        tokio::spawn(async move { muorg_server::scans::scan_root(&state, &root, "schedule").await })
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while srv.state.scan_coordinator.active_scan_count().await != 2 {
        assert!(Instant::now() < deadline, "leaders did not become active");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(srv.state.scanning.load(std::sync::atomic::Ordering::SeqCst));

    let follower = {
        let state = srv.state.clone();
        let root = roots[0].clone();
        tokio::spawn(async move { muorg_server::scans::scan_root(&state, &root, "retry").await })
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while srv
        .state
        .scan_coordinator
        .active_scan_receiver_count(&roots[0])
        .await
        != 1
    {
        assert!(Instant::now() < deadline, "follower did not attach");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    leader_a.abort();
    assert!(leader_a.await.is_err());
    let follower_result = tokio::time::timeout(Duration::from_secs(1), follower)
        .await
        .expect("follower hung after leader cancellation")
        .unwrap();
    assert!(
        follower_result
            .unwrap_err()
            .contains("ended without a result"),
        "follower did not receive the leader's terminal error"
    );
    assert_eq!(srv.state.scan_coordinator.active_scan_count().await, 1);
    assert!(
        srv.state.scanning.load(std::sync::atomic::Ordering::SeqCst),
        "one cancelled root cleared another root's health activity"
    );

    leader_b.abort();
    assert!(leader_b.await.is_err());
    assert_eq!(srv.state.scan_coordinator.active_scan_count().await, 0);
    assert!(!srv.state.scanning.load(std::sync::atomic::Ordering::SeqCst));
    drop(move_guard);

    // The aborted leaders never reached run creation, and the registry is clear
    // enough for a completely new leader to scan successfully.
    let summary = muorg_server::scans::scan_root(&srv.state, &roots[0], "manual")
        .await
        .unwrap();
    assert_eq!(summary.added, 1);
    assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn startup_reconciles_even_a_fresh_persistent_running_row() {
    let srv = TestServer::start().await;
    let run_id = {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, &["/music".to_string()]).unwrap();
        cat::start_scan_run(&conn, "/music", "startup").unwrap()
    };

    assert_eq!(
        muorg_server::scans::reconcile_scan_runs(&srv.state, true)
            .await
            .unwrap(),
        1
    );
    let conn = srv.catalog.db.lock().unwrap();
    let run = cat::get_scan_run(&conn, run_id).unwrap().unwrap();
    assert_eq!(run.status, "failed");
    assert_eq!(run.failed, 1);
    assert_eq!(run.failures[0].path, "/music");
}

#[tokio::test]
async fn scheduler_reconciles_a_seeded_stale_row_and_retry_can_replace_it() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let run_id = {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
        let run_id = cat::start_scan_run(&conn, &root_path, "schedule").unwrap();
        conn.execute(
            "UPDATE scan_runs SET started_at = started_at - 3600 WHERE id = ?1",
            [run_id],
        )
        .unwrap();
        run_id
    };
    let pref = srv
        .put_auth(
            "/api/admin/scan-prefs",
            json!({ "root_path": root_path, "interval_secs": 3600 }),
        )
        .await;
    assert_eq!(pref.status(), 200);

    let scheduler = muorg_server::scans::start_scan_scheduler_with_tick(
        srv.state.clone(),
        Duration::from_millis(20),
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let current = history(&srv).await;
        if current["runs"][0]["status"] == "failed" {
            break;
        }
        assert!(Instant::now() < deadline, "stale row was not reconciled");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    scheduler.abort();
    let current = history(&srv).await;
    assert_eq!(current["runs"].as_array().unwrap().len(), 1);
    assert_eq!(current["runs"][0]["failed"], 1);
    assert_eq!(current["runs"][0]["failures"][0]["path"], json!(root_path));

    let retry = srv
        .post_auth_empty(&format!("/api/admin/scans/{run_id}/retry"))
        .await;
    assert_eq!(retry.status(), 200);
    let current = history(&srv).await;
    assert_eq!(current["runs"].as_array().unwrap().len(), 2);
    assert_eq!(current["runs"][0]["status"], "completed");
    assert_eq!(current["runs"][0]["trigger"], "retry");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn catalog_reads_remain_responsive_during_a_local_scan() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    for index in 0..800 {
        std::fs::copy(
            fixture("cover_front.mp3"),
            root.join(format!("song-{index}.mp3")),
        )
        .unwrap();
    }
    let root_path = root.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
    }

    let scan = {
        let state = srv.state.clone();
        tokio::spawn(
            async move { muorg_server::scans::scan_root(&state, &root_path, "manual").await },
        )
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while !srv
        .state
        .scan_coordinator
        .is_scan_active(&root.to_str().unwrap().to_string())
        .await
    {
        assert!(Instant::now() < deadline, "local scan did not start");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }

    let mut observed_concurrent_read = false;
    for _ in 0..200 {
        if scan.is_finished() {
            break;
        }
        let catalog = srv.catalog.clone();
        let read = tokio::task::spawn_blocking(move || {
            let conn = catalog.db.lock().unwrap();
            cat::count_tracks(&conn).unwrap()
        });
        let result = tokio::time::timeout(Duration::from_millis(200), read)
            .await
            .expect("catalog read was blocked by local filesystem/tag I/O");
        result.unwrap();
        if !scan.is_finished() {
            observed_concurrent_read = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    assert!(
        observed_concurrent_read,
        "test did not overlap a catalog read with the active scan"
    );
    let summary = tokio::time::timeout(Duration::from_secs(30), scan)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(summary.added, 800);
}

#[tokio::test]
async fn scan_prefs_validate_active_roots_and_delete_restores_inheritance() {
    let srv = TestServer::start().await;
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, &["/active".to_string(), "/removed".to_string()]).unwrap();
    }

    let unknown = srv
        .put_auth(
            "/api/admin/scan-prefs",
            json!({ "root_path": "/unknown", "interval_secs": 60 }),
        )
        .await;
    assert_eq!(unknown.status(), 400);
    {
        let conn = srv.catalog.db.lock().unwrap();
        assert!(cat::get_root_scan_pref(&conn, "/unknown")
            .unwrap()
            .is_none());
    }

    let set = srv
        .put_auth(
            "/api/admin/scan-prefs",
            json!({ "root_path": "/active", "interval_secs": 15 }),
        )
        .await;
    assert_eq!(set.status(), 200);
    let cleared = srv
        .client
        .delete(srv.url("/api/admin/scan-prefs"))
        .header("Authorization", format!("Bearer {}", srv.api_key))
        .json(&json!({ "root_path": "/active" }))
        .send()
        .await
        .unwrap();
    assert_eq!(cleared.status(), 200);
    {
        let conn = srv.catalog.db.lock().unwrap();
        assert!(cat::get_root_scan_pref(&conn, "/active").unwrap().is_none());
        assert_eq!(
            cat::due_scan_roots_at(&conn, 60, 1_000).unwrap(),
            vec!["/active".to_string(), "/removed".to_string()],
            "clearing the row makes the global default effective again"
        );
    }

    let removed = srv
        .post_auth(
            "/api/admin/remove-folder",
            json!({ "root_path": "/removed" }),
        )
        .await;
    assert_eq!(removed.status(), 200);
    let set_removed = srv
        .put_auth(
            "/api/admin/scan-prefs",
            json!({ "root_path": "/removed", "interval_secs": 60 }),
        )
        .await;
    assert_eq!(set_removed.status(), 400);
    let clear_removed = srv
        .client
        .delete(srv.url("/api/admin/scan-prefs"))
        .header("Authorization", format!("Bearer {}", srv.api_key))
        .json(&json!({ "root_path": "/removed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(clear_removed.status(), 400);
}

#[tokio::test]
async fn startup_scans_active_db_roots_without_resurrecting_removed_roots() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let db_only = dir.path().join("db-only");
    let new_root = dir.path().join("new");
    let removed = dir.path().join("removed");
    for root in [&db_only, &new_root, &removed] {
        std::fs::create_dir(root).unwrap();
        std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    }
    let db_only = db_only.to_str().unwrap().to_string();
    let new_root = new_root.to_str().unwrap().to_string();
    let removed = removed.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, &[db_only.clone(), removed.clone()]).unwrap();
        assert_eq!(
            cat::rescan_root_detailed(&conn, &removed).unwrap().added,
            1,
            "seed a hidden track under the removed root"
        );
        cat::remove_root(&conn, &removed).unwrap();
    }

    let roots = muorg_server::scans::prepare_startup_roots(
        &srv.state,
        &[new_root.clone(), removed.clone()],
    )
    .await
    .unwrap();
    assert_eq!(roots.len(), 2);
    assert!(roots.contains(&db_only), "DB-only root was omitted");
    assert!(
        roots.contains(&new_root),
        "new TOML root was not registered"
    );
    assert!(!roots.contains(&removed), "removed root was resurrected");

    for root in roots {
        let summary = muorg_server::scans::scan_root(&srv.state, &root, "startup")
            .await
            .unwrap();
        assert_eq!(summary.added, 1);
    }
    let current = history(&srv).await;
    assert_eq!(current["runs"].as_array().unwrap().len(), 2);
    assert!(current["runs"]
        .as_array()
        .unwrap()
        .iter()
        .all(|run| run["trigger"] == "startup"));
    let conn = srv.catalog.db.lock().unwrap();
    let root_deleted: Option<i64> = conn
        .query_row(
            "SELECT deleted_at FROM roots WHERE path = ?1",
            [&removed],
            |row| row.get(0),
        )
        .unwrap();
    assert!(root_deleted.is_some());
    let track_deleted: Option<i64> = conn
        .query_row(
            "SELECT deleted_at FROM tracks WHERE path = ?1",
            [format!("{removed}/song.mp3")],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        track_deleted.is_some(),
        "startup revived a removed root's track"
    );
    assert_eq!(cat::count_tracks(&conn).unwrap(), 2);
}

#[tokio::test]
async fn scheduler_is_silent_with_the_default_off_configuration() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
    }

    let scheduler = muorg_server::scans::start_scan_scheduler_with_tick(
        srv.state.clone(),
        Duration::from_millis(20),
    );
    tokio::time::sleep(Duration::from_millis(120)).await;
    scheduler.abort();
    assert_eq!(history(&srv).await["runs"].as_array().unwrap().len(), 0);
    let conn = srv.catalog.db.lock().unwrap();
    assert_eq!(cat::count_tracks(&conn).unwrap(), 0);
}

#[tokio::test]
async fn stale_reconciliation_excludes_a_live_leader_then_recovers_after_it_exits() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    std::fs::create_dir(&root).unwrap();
    std::fs::copy(fixture("cover_front.mp3"), root.join("song.mp3")).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::save_roots(&conn, std::slice::from_ref(&root_path)).unwrap();
    }

    let move_guard = srv.state.rename_lock.lock().await;
    let leader = {
        let state = srv.state.clone();
        let root = root_path.clone();
        tokio::spawn(async move { muorg_server::scans::scan_root(&state, &root, "manual").await })
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while !srv.state.scan_coordinator.is_scan_active(&root_path).await {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let run_id = {
        let conn = srv.catalog.db.lock().unwrap();
        let run_id = cat::start_scan_run(&conn, &root_path, "schedule").unwrap();
        conn.execute(
            "UPDATE scan_runs SET started_at = started_at - 3600 WHERE id = ?1",
            [run_id],
        )
        .unwrap();
        run_id
    };
    assert_eq!(
        muorg_server::scans::reconcile_scan_runs(&srv.state, false)
            .await
            .unwrap(),
        0,
        "a live leader was incorrectly marked stale"
    );
    {
        let conn = srv.catalog.db.lock().unwrap();
        assert_eq!(
            cat::get_scan_run(&conn, run_id).unwrap().unwrap().status,
            "running"
        );
    }

    leader.abort();
    assert!(leader.await.is_err());
    drop(move_guard);
    assert_eq!(
        muorg_server::scans::reconcile_scan_runs(&srv.state, false)
            .await
            .unwrap(),
        1
    );
    let conn = srv.catalog.db.lock().unwrap();
    assert_eq!(
        cat::get_scan_run(&conn, run_id).unwrap().unwrap().status,
        "failed"
    );
}
