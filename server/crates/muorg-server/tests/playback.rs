mod helpers;

use helpers::TestServer;
use muorg_core::catalog::{PlaybackState, PlaybackStateInput};
use serde_json::json;
use std::collections::HashSet;

fn add_track(server: &TestServer, id: i64, duration_secs: i64) {
    let conn = server.catalog.db.lock().unwrap();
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

async fn delete_as(server: &TestServer, device_id: &str) -> reqwest::Response {
    server
        .client
        .delete(server.url("/api/playback/state"))
        .header("Authorization", format!("Bearer {}", server.api_key))
        .json(&json!({ "profile_id": 1, "device_id": device_id }))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn put_get_round_trip_filters_queue_and_bounds_values() {
    let server = TestServer::start().await;
    add_track(&server, 1, 100);
    add_track(&server, 2, 200);
    let mut body = input("device-a", 2, vec![1, 999, 2], 99);
    body.position_secs = 500.0;

    let response = server.put_auth("/api/playback/state", json!(body)).await;
    assert_eq!(response.status(), 200);
    let published: PlaybackState = response.json().await.unwrap();
    assert_eq!(published.queue_ids, vec![1, 2]);
    assert_eq!(published.queue_index, 1);
    assert_eq!(published.position_secs, 200.0);

    let response = server.get_auth("/api/playback/state?profile_id=1").await;
    assert_eq!(response.status(), 200);
    let fetched: Option<PlaybackState> = response.json().await.unwrap();
    let fetched = fetched.unwrap();
    assert_eq!(fetched.device_id, "device-a");
    assert_eq!(fetched.track_id, 2);
    assert_eq!(fetched.queue_ids, vec![1, 2]);
    assert_eq!(fetched.queue_index, 1);
    assert_eq!(fetched.updated_at, published.updated_at);
}

#[tokio::test]
async fn latest_writer_wins_and_delete_cannot_remove_another_devices_row() {
    let server = TestServer::start().await;
    add_track(&server, 1, 100);
    add_track(&server, 2, 100);

    let first = server
        .put_auth(
            "/api/playback/state",
            json!(input("device-a", 1, vec![1], 0)),
        )
        .await;
    assert_eq!(first.status(), 200);
    let first: PlaybackState = first.json().await.unwrap();
    let second = server
        .put_auth(
            "/api/playback/state",
            json!(input("device-b", 2, vec![2], 0)),
        )
        .await;
    assert_eq!(second.status(), 200);
    let second: PlaybackState = second.json().await.unwrap();
    assert_eq!(second.device_id, "device-b");
    assert!(second.updated_at > first.updated_at);

    assert_eq!(delete_as(&server, "device-a").await.status(), 200);
    let response = server.get_auth("/api/playback/state").await;
    let state: Option<PlaybackState> = response.json().await.unwrap();
    assert_eq!(state.unwrap().device_id, "device-b");

    assert_eq!(delete_as(&server, "device-b").await.status(), 200);
    let response = server.get_auth("/api/playback/state").await;
    let state: Option<PlaybackState> = response.json().await.unwrap();
    assert!(state.is_none());
}

#[tokio::test]
async fn validates_profile_live_track_position_and_index() {
    let server = TestServer::start().await;
    add_track(&server, 1, 100);
    add_track(&server, 2, 100);

    let mut unknown_profile = input("device-a", 1, vec![1], 0);
    unknown_profile.profile_id = 999;
    assert_eq!(
        server
            .put_auth("/api/playback/state", json!(unknown_profile))
            .await
            .status(),
        404
    );
    assert_eq!(
        server
            .get_auth("/api/playback/state?profile_id=999")
            .await
            .status(),
        404
    );
    assert_eq!(
        server
            .put_auth(
                "/api/playback/state",
                json!(input("device-a", 999, vec![999], 0))
            )
            .await
            .status(),
        404
    );

    let mut negative = input("device-a", 1, vec![1], 0);
    negative.position_secs = -1.0;
    assert_eq!(
        server
            .put_auth("/api/playback/state", json!(negative))
            .await
            .status(),
        400
    );
    let normalized = server
        .put_auth(
            "/api/playback/state",
            json!(input("device-a", 1, vec![1, 2], 1)),
        )
        .await;
    assert_eq!(normalized.status(), 200);
    let normalized: PlaybackState = normalized.json().await.unwrap();
    assert_eq!(normalized.queue_index, 0);
    assert_eq!(normalized.queue_ids, vec![1, 2]);
}

#[tokio::test]
async fn put_recovers_the_shared_connection_after_an_abandoned_transaction() {
    let server = TestServer::start().await;
    add_track(&server, 1, 100);
    {
        let conn = server.catalog.db.lock().unwrap();
        conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(conn
            .execute(
                "INSERT INTO roots (id, path, added_at) VALUES (1, '/duplicate', 0)",
                [],
            )
            .is_err());
        assert!(!conn.is_autocommit());
    }

    let response = server
        .put_auth(
            "/api/playback/state",
            json!(input("device-after-error", 1, vec![1], 0)),
        )
        .await;
    assert_eq!(response.status(), 200);
    let published: PlaybackState = response.json().await.unwrap();
    assert_eq!(published.device_id, "device-after-error");
}

#[tokio::test]
async fn playback_routes_require_auth() {
    let server = TestServer::start().await;
    add_track(&server, 1, 100);
    let body = json!(input("device-a", 1, vec![1], 0));

    assert_eq!(server.get("/api/playback/state").await.status(), 401);
    assert_eq!(
        server
            .client
            .put(server.url("/api/playback/state"))
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        server
            .client
            .delete(server.url("/api/playback/state"))
            .json(&json!({ "profile_id": 1, "device_id": "device-a" }))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
}

#[test]
fn openapi_contains_unique_playback_operations_and_schemas() {
    let spec = muorg_server::routes::openapi::spec();
    let path = &spec["paths"]["/api/playback/state"];
    let operations = [
        path["put"].clone(),
        path["get"].clone(),
        path["delete"].clone(),
    ];
    let ids: HashSet<String> = operations
        .iter()
        .map(|operation| operation["operationId"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        ids,
        HashSet::from([
            "put_playback_state".to_string(),
            "get_playback_state".to_string(),
            "delete_playback_state".to_string(),
        ])
    );
    for operation in operations {
        assert!(operation["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|requirement| { requirement.get("BearerAuth").is_some() }));
    }
    for schema in [
        "PlaybackState",
        "PlaybackStateInput",
        "DeletePlaybackStateBody",
    ] {
        assert!(
            spec["components"]["schemas"].get(schema).is_some(),
            "missing {schema}"
        );
    }
}
