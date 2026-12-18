pub mod auth;
pub mod backup;
pub mod cast;
pub mod config;
pub mod musicbrainz;
pub mod ratelimit;
pub mod routes;
pub mod scans;
pub mod state;
pub mod storage;
pub mod transcode;
pub mod urlguard;

use axum::{
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, patch, post, put},
    Router,
};
use state::AppState;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

pub fn build_cors(allowed_origins: &[String]) -> CorsLayer {
    if allowed_origins.is_empty() || allowed_origins.iter().any(|o| o == "*") {
        return CorsLayer::permissive();
    }
    let origins: Vec<axum::http::HeaderValue> = allowed_origins
        .iter()
        .filter_map(|o| o.parse().ok())
        .collect();
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods(Any)
        .allow_headers(Any)
}

/// The router for the stream-only listener: just the token-protected
/// `/stream/{token}/{id}` route, nothing else. Used when the main listener is
/// loopback-only — a Chromecast on the LAN must still be able to fetch the
/// audio a cast session points it at, while `/api/*` stays loopback-only
/// behind the API key.
pub fn build_stream_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/stream/{token}/{id}", get(routes::stream::stream_audio))
        .route("/stream/flac/{token}/{id}", get(routes::stream::stream_audio_flac))
        .route("/stream/wav/{token}/{id}", get(routes::stream::stream_audio_wav))
        // LAN-facing proxy for online-mode casts (see routes::stream::proxy_audio).
        .route("/castproxy/{token}", get(routes::stream::proxy_audio))
        .with_state(state)
}

/// Bind the stream-only listener on all interfaces, but only when the main
/// listener is loopback-only (the desktop app's sidecar binds `127.0.0.1`).
/// A server already bound to a LAN address serves `/stream` itself, so it
/// gets no second listener. Returns the bound listener; the caller reads the
/// port and serves [`build_stream_router`] on it.
pub async fn bind_stream_listener_if_loopback(
    addr: SocketAddr,
) -> Option<tokio::net::TcpListener> {
    if !addr.ip().is_loopback() {
        return None;
    }
    match tokio::net::TcpListener::bind("0.0.0.0:0").await {
        Ok(listener) => Some(listener),
        Err(e) => {
            tracing::error!("Failed to bind stream listener on 0.0.0.0: {e}");
            None
        }
    }
}

/// `routes::admin::clear_cache` is a deliberately-kept deprecated alias of
/// `routes::admin::purge_deleted`; registering it here is the intended use.
#[allow(deprecated)]
pub fn build_router(state: Arc<AppState>, allowed_origins: &[String]) -> Router {
    let cors = build_cors(allowed_origins);

    let protected = Router::new()
        .route("/api/roots", get(routes::library::get_roots))
        .route("/api/tracks", get(routes::library::get_tracks))
        .route("/api/tracks/count", get(routes::library::get_tracks_count))
        .route("/api/tracks/recently-added", get(routes::library::get_recently_added))
        .route("/api/play-history/recent", get(routes::library::get_recent_play_history))
        .route("/api/play-history/top", get(routes::library::get_top_play_history))
        .route("/api/playback/state",
            put(routes::playback::put_state)
                .get(routes::playback::get_state)
                .delete(routes::playback::delete_state))
        .route("/api/search", get(routes::library::search_tracks))
        .route("/api/stats", get(routes::library::get_stats))
        .route("/api/profiles",
            get(routes::profiles::list).post(routes::profiles::create))
        .route("/api/profiles/{id}",
            patch(routes::profiles::rename).delete(routes::profiles::remove))
        .route("/api/stats/summary", get(routes::stats::get_listening_summary))
        .route("/api/stats/top/tracks", get(routes::stats::get_top_tracks_time))
        .route("/api/stats/top/artists", get(routes::stats::get_top_artists_time))
        .route("/api/stats/top/albums", get(routes::stats::get_top_albums_time))
        .route("/api/stats/listening-time", get(routes::stats::get_listening_time))
        .route("/api/stats/clock", get(routes::stats::get_play_clock))
        .route("/api/stats/timeline", get(routes::stats::get_play_timeline))
        .route("/api/stats/wrapped", get(routes::stats::get_wrapped))
        .route("/api/tracks/duplicates/resolve", post(routes::duplicates::resolve_duplicate))
        .route("/api/tracks/{id}/unarchive", post(routes::duplicates::unarchive))
        .route("/api/tracks/{id}/cover", get(routes::tracks::get_cover))
        .route("/api/tracks/{id}/lyrics", get(routes::tracks::get_lyrics))
        .route("/api/tracks/{id}/metadata",
            get(routes::tracks::get_metadata).patch(routes::tracks::patch_metadata))
        .route("/api/tracks/{id}/rating", post(routes::tracks::set_rating))
        .route("/api/tracks/{id}/play", post(routes::tracks::record_play))
        .route("/api/tracks/{id}/backup", get(routes::tracks::get_backup))
        .route("/api/tracks/{id}/restore", post(routes::tracks::restore_backup))
        .route("/api/tracks/{id}", delete(routes::tracks::delete_track))
        .route("/api/tracks/{id}/rename", post(routes::tracks::rename_file))
        .route("/api/tracks/rename/check", post(routes::tracks::check_rename))
        .route("/api/tracks/smart-transform/dry-run", post(routes::smart_transform::dry_run))
        .route("/api/tracks/smart-transform/apply", post(routes::smart_transform::apply_batch))
        .route("/api/tracks/smart-transform/manifests", get(routes::smart_transform::list_manifests))
        .route("/api/tracks/smart-transform/manifests/{id}", get(routes::smart_transform::get_manifest))
        .route("/api/tracks/smart-transform/manifests/{id}/rollback", post(routes::smart_transform::rollback_manifest))
        .route("/api/tracks/{id}/auto-tag-suggestions", post(routes::tracks::auto_tag_suggestions))
        .route("/api/tracks/{id}/stream-token", get(routes::stream::issue_token))
        .route("/api/tracks/metadata/batch", post(routes::tracks::batch_patch_metadata))
        .route("/api/playlists", get(routes::playlists::list).post(routes::playlists::create))
        .route("/api/playlists/order", put(routes::playlists::reorder))
        .route("/api/playlists/pins",
            get(routes::playlists::get_pins).put(routes::playlists::set_pins))
        .route("/api/playlists/smart", post(routes::playlists::create_smart))
        .route("/api/playlists/smart/{id}/rules", patch(routes::playlists::update_smart_rules))
        .route("/api/playlists/smart/{id}/tracks", get(routes::playlists::get_smart_tracks))
        .route("/api/playlists/{id}",
            patch(routes::playlists::update).delete(routes::playlists::delete))
        .route("/api/playlists/{id}/tracks",
            get(routes::playlists::get_tracks)
            .post(routes::playlists::add_tracks)
            .delete(routes::playlists::remove_tracks))
        .route("/api/playlists/{id}/tracks/order", put(routes::playlists::reorder_tracks))
        .route("/api/playlists/{id}/entries", get(routes::playlists::get_entries))
        .route("/api/playlists/{id}/entries/{entry_id}",
            delete(routes::playlists::remove_entry))
        .route("/api/admin/rescan", post(routes::admin::rescan))
        .route("/api/admin/scans", get(routes::admin::list_scans))
        .route("/api/admin/scans/{id}/retry", post(routes::admin::retry_scan))
        .route(
            "/api/admin/scan-prefs",
            put(routes::admin::set_scan_prefs).delete(routes::admin::delete_scan_prefs),
        )
        .route("/api/admin/remove-folder", post(routes::admin::remove_folder))
        .route("/api/admin/clear-cache", post(routes::admin::clear_cache))
        .route("/api/admin/purge-deleted", post(routes::admin::purge_deleted))
        .route("/api/admin/browse", get(routes::admin::browse))
        .route("/api/admin/backup-directory", get(routes::admin::get_backup_directory))
        .route("/api/admin/config", get(routes::admin::get_config))
        .route("/api/admin/health", get(routes::admin::health))
        .route("/api/admin/metrics", get(routes::admin::metrics))
        .route("/api/admin/update", post(routes::admin::update))
        .route("/api/cast/devices", get(routes::cast::get_devices))
        .route("/api/cast/discovery/start", post(routes::cast::start_discovery))
        .route("/api/cast/discovery/stop", post(routes::cast::stop_discovery))
        .route("/api/cast/status", get(routes::cast::get_status))
        .route("/api/cast/play", post(routes::cast::play))
        .route("/api/cast/pause", post(routes::cast::pause))
        .route("/api/cast/resume", post(routes::cast::resume))
        .route("/api/cast/stop", post(routes::cast::stop))
        .route("/api/cast/seek", post(routes::cast::seek))
        .route("/api/cast/volume", post(routes::cast::set_volume))
        .route("/api/fetch-image", post(routes::util::fetch_image))
        // route_layer (not layer): middleware only runs when a route matches,
        // so unknown paths fall through to the 404 fallback instead of 401.
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::auth_middleware))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::rate_limit_middleware))
        // Axum's Json extractor caps bodies at 2 MB by default, which rejects
        // cover-art writes: /api/fetch-image accepts images up to 10 MB, whose
        // base64 (~13.4 MB) then 413s on the metadata PATCH and batch routes.
        // 32 MB fits one full-size cover plus headroom for small batches.
        // (layer applies to the routes above, so it must come last.)
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024));

    let public = Router::new()
        .route("/", get(routes::util::home))
        .route("/api/health", get(routes::util::health))
        .route("/api/scalar", get(routes::openapi::scalar))
        .route("/stream/{token}/{id}", get(routes::stream::stream_audio))
        .route("/stream/flac/{token}/{id}", get(routes::stream::stream_audio_flac))
        .route("/stream/wav/{token}/{id}", get(routes::stream::stream_audio_wav))
        .route("/castproxy/{token}", get(routes::stream::proxy_audio));

    Router::new()
        .merge(public)
        .merge(protected)
        // Swagger UI (public; the spec is served at /api/openapi.json). The
        // document is derived from the handlers, so it is whatever this binary
        // actually serves — see routes::openapi.
        .merge(
            SwaggerUi::new("/api/docs")
                .url("/api/openapi.json", routes::openapi::ApiDoc::openapi()),
        )
        .with_state(state)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|req: &axum::http::Request<_>| {
                    tracing::info_span!("http", method = %req.method(), path = req.uri().path())
                })
                .on_response(
                    tower_http::trace::DefaultOnResponse::new()
                        .level(tracing::Level::INFO),
                ),
        )
        .layer(cors)
}
