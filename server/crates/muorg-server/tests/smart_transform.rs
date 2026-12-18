mod helpers;

use helpers::TestServer;
use muorg_core::catalog as cat;
use serde_json::{json, Value};

fn seed_track(srv: &TestServer, path: &str) -> i64 {
    let conn = srv.catalog.db.lock().unwrap();
    let root = std::path::Path::new(path)
        .parent()
        .expect("track path has a parent")
        .to_string_lossy()
        .into_owned();
    conn.execute(
        "INSERT OR IGNORE INTO roots (path, added_at) VALUES (?1, 0)",
        [&root],
    )
    .unwrap();
    let root_id: i64 = conn
        .query_row("SELECT id FROM roots WHERE path = ?1", [&root], |row| {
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

fn catalog_paths(srv: &TestServer) -> Vec<(i64, String)> {
    let conn = srv.catalog.db.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT id, path FROM tracks ORDER BY id")
        .unwrap();
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

fn catalog_path(srv: &TestServer, track_id: i64) -> String {
    let conn = srv.catalog.db.lock().unwrap();
    conn.query_row("SELECT path FROM tracks WHERE id = ?1", [track_id], |row| {
        row.get(0)
    })
    .unwrap()
}

fn status_for(body: &Value, track_id: i64) -> &str {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["track_id"].as_i64() == Some(track_id))
        .unwrap_or_else(|| panic!("missing dry-run item for track {track_id}: {body}"))["status"]
        .as_str()
        .unwrap()
}

fn request(items: Vec<(i64, String)>) -> Value {
    json!({
        "items": items
            .into_iter()
            .map(|(track_id, new_path)| json!({ "track_id": track_id, "new_path": new_path }))
            .collect::<Vec<_>>()
    })
}

#[tokio::test]
async fn dry_run_reports_every_status_without_changing_disk_or_catalog() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();

    for name in [
        "noop.mp3",
        "exists-source.mp3",
        "occupied.mp3",
        "catalog-source.mp3",
        "owned.mp3",
        "duplicate-a.mp3",
        "duplicate-b.mp3",
        "ready.mp3",
    ] {
        std::fs::write(dir.path().join(name), name.as_bytes()).unwrap();
    }

    let noop = seed_track(&srv, &path("noop.mp3"));
    let missing = seed_track(&srv, &path("missing.mp3"));
    let exists = seed_track(&srv, &path("exists-source.mp3"));
    let catalog_source = seed_track(&srv, &path("catalog-source.mp3"));
    let _owned = seed_track(&srv, &path("owned.mp3"));
    let duplicate_a = seed_track(&srv, &path("duplicate-a.mp3"));
    let duplicate_b = seed_track(&srv, &path("duplicate-b.mp3"));
    let ready = seed_track(&srv, &path("ready.mp3"));
    let before = catalog_paths(&srv);

    let response = srv
        .post_auth(
            "/api/tracks/smart-transform/dry-run",
            request(vec![
                (noop, path("noop.mp3")),
                (missing, path("missing-new.mp3")),
                (exists, path("occupied.mp3")),
                (catalog_source, path("owned.mp3")),
                (duplicate_a, path("duplicate.mp3")),
                (duplicate_b, path("duplicate.mp3")),
                (ready, path("ready-new.mp3")),
            ]),
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(status_for(&body, noop), "noop");
    assert_eq!(status_for(&body, missing), "source-missing");
    assert_eq!(status_for(&body, exists), "exists");
    assert_eq!(status_for(&body, catalog_source), "catalog-owned");
    assert_eq!(status_for(&body, duplicate_a), "duplicate");
    assert_eq!(status_for(&body, duplicate_b), "duplicate");
    assert_eq!(status_for(&body, ready), "ready");

    assert_eq!(catalog_paths(&srv), before);
    assert!(!dir.path().join("ready-new.mp3").exists());
    assert!(!dir.path().join("duplicate.mp3").exists());
    for name in [
        "noop.mp3",
        "exists-source.mp3",
        "occupied.mp3",
        "catalog-source.mp3",
        "owned.mp3",
        "duplicate-a.mp3",
        "duplicate-b.mp3",
        "ready.mp3",
    ] {
        assert_eq!(
            std::fs::read(dir.path().join(name)).unwrap(),
            name.as_bytes(),
            "dry-run changed {name}"
        );
    }
    let manifests = srv.get_auth("/api/tracks/smart-transform/manifests").await;
    assert_eq!(manifests.status(), 200);
    assert_eq!(manifests.json::<Value>().await.unwrap(), json!([]));
}

#[tokio::test]
async fn apply_refuses_an_occupied_destination_without_creating_a_manifest() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.mp3");
    let destination = dir.path().join("destination.mp3");
    std::fs::write(&source, b"source").unwrap();
    std::fs::write(&destination, b"destination").unwrap();
    let track_id = seed_track(&srv, source.to_str().unwrap());
    let before = catalog_paths(&srv);

    let response = srv
        .post_auth(
            "/api/tracks/smart-transform/apply",
            request(vec![(track_id, destination.to_string_lossy().into_owned())]),
        )
        .await;
    assert_eq!(response.status(), 400);
    assert_eq!(std::fs::read(&source).unwrap(), b"source");
    assert_eq!(std::fs::read(&destination).unwrap(), b"destination");
    assert_eq!(catalog_paths(&srv), before);
    let manifests = srv
        .get_auth("/api/tracks/smart-transform/manifests")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(manifests, json!([]));
}

#[tokio::test]
async fn apply_list_detail_and_rollback_form_a_persistent_round_trip() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let first_old = dir.path().join("first-old.mp3");
    let second_old = dir.path().join("second-old.mp3");
    let first_new = dir.path().join("nested/first-new.mp3");
    let second_new = dir.path().join("nested/second-new.mp3");
    std::fs::write(&first_old, b"first").unwrap();
    std::fs::write(&second_old, b"second").unwrap();
    let first = seed_track(&srv, first_old.to_str().unwrap());
    let second = seed_track(&srv, second_old.to_str().unwrap());

    let response = srv
        .post_auth(
            "/api/tracks/smart-transform/apply",
            request(vec![
                (first, first_new.to_string_lossy().into_owned()),
                (second, second_new.to_string_lossy().into_owned()),
            ]),
        )
        .await;
    assert_eq!(response.status(), 200);
    let applied: Value = response.json().await.unwrap();
    assert_eq!(applied["status"], "applied");
    let manifest_id = applied["id"].as_i64().unwrap();
    assert_eq!(applied["entries"].as_array().unwrap().len(), 2);
    assert!(applied["entries"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry["status"] == "applied"));
    assert!(!first_old.exists());
    assert!(!second_old.exists());
    assert_eq!(std::fs::read(&first_new).unwrap(), b"first");
    assert_eq!(std::fs::read(&second_new).unwrap(), b"second");
    assert_eq!(catalog_path(&srv, first), first_new.to_string_lossy());
    assert_eq!(catalog_path(&srv, second), second_new.to_string_lossy());

    let list = srv
        .get_auth("/api/tracks/smart-transform/manifests")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], manifest_id);
    assert_eq!(list[0]["total"], 2);
    assert_eq!(list[0]["applied"], 2);
    let detail = srv
        .get_auth(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}"
        ))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(detail["entries"].as_array().unwrap().len(), 2);

    let response = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(response.status(), 200);
    let rolled_back: Value = response.json().await.unwrap();
    assert_eq!(rolled_back["status"], "rolled-back");
    assert!(rolled_back["entries"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry["status"] == "rolled-back"));
    assert_eq!(std::fs::read(&first_old).unwrap(), b"first");
    assert_eq!(std::fs::read(&second_old).unwrap(), b"second");
    assert!(!first_new.exists());
    assert!(!second_new.exists());
    assert_eq!(catalog_path(&srv, first), first_old.to_string_lossy());
    assert_eq!(catalog_path(&srv, second), second_old.to_string_lossy());

    let repeat = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(repeat.status(), 400);
    let persisted = srv
        .get_auth(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}"
        ))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(persisted["status"], "rolled-back");
}

#[tokio::test]
async fn rollback_processes_ready_entries_and_retries_only_the_failed_entry() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let first_old = dir.path().join("first-old.mp3");
    let first_new = dir.path().join("first-new.mp3");
    let second_old = dir.path().join("second-old.mp3");
    let second_new = dir.path().join("second-new.mp3");
    std::fs::write(&first_old, b"first").unwrap();
    std::fs::write(&second_old, b"second").unwrap();
    let first = seed_track(&srv, first_old.to_str().unwrap());
    let second = seed_track(&srv, second_old.to_str().unwrap());

    let applied = srv
        .post_auth(
            "/api/tracks/smart-transform/apply",
            request(vec![
                (first, first_new.to_string_lossy().into_owned()),
                (second, second_new.to_string_lossy().into_owned()),
            ]),
        )
        .await
        .json::<Value>()
        .await
        .unwrap();
    let manifest_id = applied["id"].as_i64().unwrap();
    std::fs::write(&first_old, b"occupant").unwrap();

    let response = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(response.status(), 200);
    let detail = response.json::<Value>().await.unwrap();
    assert_eq!(detail["status"], "rollback-failed");
    assert_eq!(detail["entries"][0]["track_id"], first);
    assert_eq!(detail["entries"][0]["status"], "rollback-failed");
    assert!(detail["entries"][0]["error"]
        .as_str()
        .unwrap()
        .contains("Rollback preflight exists"));
    assert_eq!(detail["entries"][1]["track_id"], second);
    assert_eq!(detail["entries"][1]["status"], "rolled-back");

    // The dead entry did not block the healthy one, and neither destination
    // was overwritten.
    assert_eq!(std::fs::read(&first_old).unwrap(), b"occupant");
    assert_eq!(std::fs::read(&first_new).unwrap(), b"first");
    assert_eq!(std::fs::read(&second_old).unwrap(), b"second");
    assert!(!second_new.exists());
    assert_eq!(catalog_path(&srv, first), first_new.to_string_lossy());
    assert_eq!(catalog_path(&srv, second), second_old.to_string_lossy());

    std::fs::remove_file(&first_old).unwrap();
    let retried = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(retried.status(), 200);
    let retried = retried.json::<Value>().await.unwrap();
    assert_eq!(retried["status"], "rolled-back");
    assert!(retried["entries"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry["status"] == "rolled-back"));
    assert_eq!(std::fs::read(&first_old).unwrap(), b"first");
    assert!(!first_new.exists());

    let repeat = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(repeat.status(), 400);
}

#[tokio::test]
async fn interrupted_manifest_is_reconciled_on_list_and_becomes_rollbackable() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let first_old = dir.path().join("first-old.mp3");
    let first_new = dir.path().join("first-new.mp3");
    let second_old = dir.path().join("second-old.mp3");
    let second_new = dir.path().join("second-new.mp3");
    std::fs::write(&first_old, b"first").unwrap();
    std::fs::write(&second_old, b"second").unwrap();
    let first = seed_track(&srv, first_old.to_str().unwrap());
    let second = seed_track(&srv, second_old.to_str().unwrap());

    let manifest_id = {
        let mut conn = srv.catalog.db.lock().unwrap();
        cat::create_smart_transform_manifest(
            &mut conn,
            &[
                cat::NewSmartTransformManifestEntry {
                    track_id: first,
                    old_path: first_old.to_string_lossy().into_owned(),
                    new_path: first_new.to_string_lossy().into_owned(),
                },
                cat::NewSmartTransformManifestEntry {
                    track_id: second,
                    old_path: second_old.to_string_lossy().into_owned(),
                    new_path: second_new.to_string_lossy().into_owned(),
                },
            ],
        )
        .unwrap()
    };
    // Simulate a crash after one move/catalog update, while both entries are
    // still pending and the parent is still `applying`.
    std::fs::rename(&first_old, &first_new).unwrap();
    {
        let conn = srv.catalog.db.lock().unwrap();
        cat::update_track_path_checked(
            &conn,
            first,
            first_old.to_str().unwrap(),
            first_new.to_str().unwrap(),
        )
        .unwrap();
    }

    let list = srv
        .get_auth("/api/tracks/smart-transform/manifests")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list[0]["status"], "partial");
    let detail = srv
        .get_auth(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}"
        ))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(detail["entries"][0]["status"], "applied");
    assert_eq!(detail["entries"][1]["status"], "failed");

    let rollback = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(rollback.status(), 200);
    assert_eq!(
        rollback.json::<Value>().await.unwrap()["status"],
        "rolled-back"
    );
    assert_eq!(std::fs::read(&first_old).unwrap(), b"first");
    assert!(!first_new.exists());
    assert_eq!(std::fs::read(&second_old).unwrap(), b"second");
}

#[tokio::test]
async fn unconfirmed_moved_without_catalog_never_returns_a_clean_rollback() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.mp3");
    let new_path = dir.path().join("new.mp3");
    std::fs::write(&old_path, b"content").unwrap();
    let track_id = seed_track(&srv, old_path.to_str().unwrap());
    let manifest_id = {
        let mut conn = srv.catalog.db.lock().unwrap();
        let id = cat::create_smart_transform_manifest(
            &mut conn,
            &[cat::NewSmartTransformManifestEntry {
                track_id,
                old_path: old_path.to_string_lossy().into_owned(),
                new_path: new_path.to_string_lossy().into_owned(),
            }],
        )
        .unwrap();
        // Legacy shape from the review: the file move may have happened, the
        // catalog update did not, and the entry nevertheless said `applied`.
        cat::set_smart_transform_entry_status(
            &conn,
            id,
            track_id,
            cat::SmartTransformEntryStatus::Applied,
            Some("moved_without_catalog: catalog update unconfirmed"),
        )
        .unwrap();
        cat::finish_smart_transform_apply(&conn, id).unwrap();
        id
    };
    std::fs::rename(&old_path, &new_path).unwrap();
    assert_eq!(catalog_path(&srv, track_id), old_path.to_string_lossy());

    let response = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(response.status(), 200);
    let detail = response.json::<Value>().await.unwrap();
    assert_eq!(detail["status"], "unconfirmed");
    assert_eq!(detail["rolled_back_at"], Value::Null);
    assert_eq!(detail["entries"][0]["status"], "unconfirmed");
    let error = detail["entries"][0]["error"].as_str().unwrap();
    assert!(
        error.contains("moved_without_catalog"),
        "error was erased: {error}"
    );
    assert!(
        error.contains("storage shows only new_path"),
        "missing storage evidence: {error}"
    );
    assert_eq!(std::fs::read(&new_path).unwrap(), b"content");
    assert!(!old_path.exists());
    assert_eq!(catalog_path(&srv, track_id), old_path.to_string_lossy());

    let list = srv
        .get_auth("/api/tracks/smart-transform/manifests")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list[0]["status"], "unconfirmed");
    assert_eq!(list[0]["applied"], 0);
    assert_eq!(list[0]["rolled_back"], 0);
    assert_eq!(list[0]["unconfirmed"], 1);

    // Retrying an unresolved rollback is safe, but still cannot manufacture a
    // clean rolled-back result from the divergent catalog path.
    let retry = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(retry["status"], "unconfirmed");
    assert_eq!(retry["entries"][0]["status"], "unconfirmed");
    assert!(retry["entries"][0]["error"]
        .as_str()
        .unwrap()
        .contains("moved_without_catalog"));
}

#[tokio::test]
async fn crash_before_move_is_not_applied_and_has_no_fictional_rollback_history() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.mp3");
    let new_path = dir.path().join("new.mp3");
    std::fs::write(&old_path, b"content").unwrap();
    let track_id = seed_track(&srv, old_path.to_str().unwrap());
    let manifest_id = {
        let mut conn = srv.catalog.db.lock().unwrap();
        let id = cat::create_smart_transform_manifest(
            &mut conn,
            &[cat::NewSmartTransformManifestEntry {
                track_id,
                old_path: old_path.to_string_lossy().into_owned(),
                new_path: new_path.to_string_lossy().into_owned(),
            }],
        )
        .unwrap();
        cat::set_smart_transform_entry_status(
            &conn,
            id,
            track_id,
            cat::SmartTransformEntryStatus::Unconfirmed,
            Some("Move outcome unconfirmed; simulated crash before rename"),
        )
        .unwrap();
        id
    };

    let list = srv
        .get_auth("/api/tracks/smart-transform/manifests")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list[0]["status"], "failed");
    assert_eq!(list[0]["applied"], 0);
    assert_eq!(list[0]["rolled_back"], 0);
    assert_eq!(list[0]["unconfirmed"], 0);

    let rollback = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(rollback.status(), 400);
    let detail = srv
        .get_auth(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}"
        ))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(detail["status"], "failed");
    assert_eq!(detail["rolled_back_at"], Value::Null);
    assert_eq!(detail["entries"][0]["status"], "failed");
    assert!(detail["entries"][0]["error"]
        .as_str()
        .unwrap()
        .contains("crash before rename"));
    assert_eq!(std::fs::read(&old_path).unwrap(), b"content");
    assert!(!new_path.exists());
    assert_eq!(catalog_path(&srv, track_id), old_path.to_string_lossy());
}

#[tokio::test]
async fn apply_attempts_finalization_when_the_first_status_write_fails() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.mp3");
    let new_path = dir.path().join("new.mp3");
    std::fs::write(&old_path, b"content").unwrap();
    let track_id = seed_track(&srv, old_path.to_str().unwrap());
    {
        let conn = srv.catalog.db.lock().unwrap();
        conn.execute_batch(
            "CREATE TABLE status_attempts (attempts INTEGER NOT NULL);
             INSERT INTO status_attempts VALUES (0);
             CREATE TRIGGER fail_first_applied_status
             BEFORE UPDATE OF status ON smart_transform_manifest_entries
             WHEN NEW.status = 'applied' AND OLD.status = 'unconfirmed'
               AND NEW.error IS NULL AND (SELECT attempts FROM status_attempts) = 0
             BEGIN
                 UPDATE status_attempts SET attempts = 1;
                 SELECT RAISE(FAIL, 'simulated first status failure');
             END;",
        )
        .unwrap();
    }

    let response = srv
        .post_auth(
            "/api/tracks/smart-transform/apply",
            request(vec![(track_id, new_path.to_string_lossy().into_owned())]),
        )
        .await;
    assert_eq!(response.status(), 500);
    let attempts: i64 = srv
        .catalog
        .db
        .lock()
        .unwrap()
        .query_row("SELECT attempts FROM status_attempts", [], |row| row.get(0))
        .unwrap();
    assert_eq!(attempts, 1, "the fault fired once");

    // The ordinary error path ran reconciliation/finalization before returning
    // the original error. The move is not auto-confirmed from catalog state:
    // it remains visible as unconfirmed with zero confirmed applied entries.
    let list = srv
        .get_auth("/api/tracks/smart-transform/manifests")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list[0]["status"], "unconfirmed");
    assert_eq!(list[0]["applied"], 0);
    assert_eq!(list[0]["unconfirmed"], 1);
    let manifest_id = list[0]["id"].as_i64().unwrap();
    let detail = srv
        .get_auth(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}"
        ))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(detail["entries"][0]["status"], "unconfirmed");
    assert!(detail["entries"][0]["error"]
        .as_str()
        .unwrap()
        .contains("Move outcome unconfirmed"));
    assert!(!old_path.exists());
    assert_eq!(std::fs::read(&new_path).unwrap(), b"content");
    assert_eq!(catalog_path(&srv, track_id), new_path.to_string_lossy());

    let rollback = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(rollback.status(), 200);
    assert_eq!(
        rollback.json::<Value>().await.unwrap()["status"],
        "rolled-back"
    );
}

#[tokio::test]
async fn post_move_catalog_failure_compensates_the_file_move() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.mp3");
    let new_path = dir.path().join("new.mp3");
    std::fs::write(&old_path, b"original").unwrap();
    let track_id = seed_track(&srv, old_path.to_str().unwrap());
    {
        let conn = srv.catalog.db.lock().unwrap();
        conn.execute_batch(
            "CREATE TRIGGER fail_track_path_update
             BEFORE UPDATE OF path ON tracks
             BEGIN
                 SELECT RAISE(ABORT, 'simulated catalog failure');
             END;",
        )
        .unwrap();
    }

    let response = srv
        .post_auth(
            "/api/tracks/smart-transform/apply",
            request(vec![(track_id, new_path.to_string_lossy().into_owned())]),
        )
        .await;
    assert_eq!(response.status(), 200);
    let detail = response.json::<Value>().await.unwrap();
    assert_eq!(detail["status"], "failed");
    assert_eq!(detail["entries"][0]["status"], "failed");
    assert!(detail["entries"][0]["error"]
        .as_str()
        .unwrap()
        .contains("compensated"));
    assert_eq!(std::fs::read(&old_path).unwrap(), b"original");
    assert!(!new_path.exists());
    assert_eq!(catalog_path(&srv, track_id), old_path.to_string_lossy());
}

#[tokio::test]
async fn dry_run_and_apply_reject_local_root_escape_including_dotdot() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let source = root.join("song.mp3");
    std::fs::write(&source, b"source").unwrap();
    let track_id = seed_track(&srv, source.to_str().unwrap());

    for destination in [
        outside.join("song.mp3"),
        root.join("../outside/song.mp3"),
        root.join("nested/../../outside/song.mp3"),
    ] {
        let destination = destination.to_string_lossy().into_owned();
        let dry_run = srv
            .post_auth(
                "/api/tracks/smart-transform/dry-run",
                request(vec![(track_id, destination.clone())]),
            )
            .await
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(status_for(&dry_run, track_id), "outside-root");

        let apply = srv
            .post_auth(
                "/api/tracks/smart-transform/apply",
                request(vec![(track_id, destination)]),
            )
            .await;
        assert_eq!(apply.status(), 400);
        assert_eq!(std::fs::read(&source).unwrap(), b"source");
        assert!(!outside.join("song.mp3").exists());
    }

    let normalized_child = root
        .join("nested/../new.mp3")
        .to_string_lossy()
        .into_owned();
    let dry_run = srv
        .post_auth(
            "/api/tracks/smart-transform/dry-run",
            request(vec![(track_id, normalized_child)]),
        )
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(status_for(&dry_run, track_id), "ready");
}

#[tokio::test]
async fn rollback_rechecks_containment_and_marks_the_entry_failed() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).unwrap();
    let old_path = root.join("old.mp3");
    let new_path = root.join("new.mp3");
    std::fs::write(&old_path, b"original").unwrap();
    let track_id = seed_track(&srv, old_path.to_str().unwrap());
    let applied = srv
        .post_auth(
            "/api/tracks/smart-transform/apply",
            request(vec![(track_id, new_path.to_string_lossy().into_owned())]),
        )
        .await
        .json::<Value>()
        .await
        .unwrap();
    let manifest_id = applied["id"].as_i64().unwrap();

    // Change the configured root after apply. The manifest's old destination
    // is now outside that root and must not be touched during rollback.
    let other_root = dir.path().join("other-root");
    std::fs::create_dir_all(&other_root).unwrap();
    {
        let conn = srv.catalog.db.lock().unwrap();
        conn.execute(
            "UPDATE roots SET path = ?1 WHERE id = (SELECT root_id FROM tracks WHERE id = ?2)",
            rusqlite::params![other_root.to_string_lossy(), track_id],
        )
        .unwrap();
    }
    let response = srv
        .post_auth_empty(&format!(
            "/api/tracks/smart-transform/manifests/{manifest_id}/rollback"
        ))
        .await;
    assert_eq!(response.status(), 200);
    let detail = response.json::<Value>().await.unwrap();
    assert_eq!(detail["status"], "rollback-failed");
    assert_eq!(detail["entries"][0]["status"], "rollback-failed");
    assert!(detail["entries"][0]["error"]
        .as_str()
        .unwrap()
        .contains("outside-root"));
    assert_eq!(std::fs::read(&new_path).unwrap(), b"original");
    assert!(!old_path.exists());
}

#[tokio::test]
async fn apply_waits_for_the_shared_rename_mutex() {
    let srv = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.mp3");
    let new_path = dir.path().join("new.mp3");
    std::fs::write(&old_path, b"content").unwrap();
    let track_id = seed_track(&srv, old_path.to_str().unwrap());

    let guard = srv.state.rename_lock.lock().await;
    let client = srv.client.clone();
    let url = srv.url("/api/tracks/smart-transform/apply");
    let api_key = srv.api_key.clone();
    let body = request(vec![(track_id, new_path.to_string_lossy().into_owned())]);
    let mut task = tokio::spawn(async move {
        client
            .post(url)
            .header("Authorization", format!("Bearer {api_key}"))
            .json(&body)
            .send()
            .await
            .unwrap()
    });
    let early = tokio::time::timeout(std::time::Duration::from_millis(100), &mut task).await;
    assert!(early.is_err(), "apply bypassed the shared rename mutex");
    drop(guard);

    let response = task.await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(std::fs::read(&new_path).unwrap(), b"content");
}
