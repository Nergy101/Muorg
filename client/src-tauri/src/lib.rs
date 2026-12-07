use muorg_core::catalog::{self, Catalog};
use std::sync::Arc;
use tauri::Manager;

#[cfg(target_os = "linux")]
use tauri::webview::{PermissionKind, PermissionResponse};

mod cast;
mod commands;
mod sidecar;

struct ServerChild(std::sync::Mutex<Option<tauri_plugin_shell::process::CommandChild>>);

/// Install a panic hook so when run from terminal (e.g. `pnpm tauri dev`) the error is visible.
fn init_panic_log() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("Muorg panic: {}", info);
        default_hook(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_panic_log();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init());

    // Linux (WebKitGTK) only: microphone, camera and screen-share are not
    // available — deny them at the webview level so getUserMedia and friends
    // fail immediately instead of prompting or reaching the media pipeline.
    // Windows/macOS keep the default behavior (native prompt via getUserMedia /
    // AVFoundation TCC), so their builds are unchanged.
    #[cfg(target_os = "linux")]
    let builder = builder.on_permission_request(|_, kind| match kind {
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::DisplayCapture => {
            PermissionResponse::Deny
        }
        _ => PermissionResponse::Default,
    });

    builder
        .setup(|app| {
            let app_data = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Could not determine app data directory: {}", e))?;
            std::fs::create_dir_all(&app_data).ok();
            // Ensure app config dir exists for settings.yml and path display in Settings.
            if let Ok(app_config) = app.path().app_config_dir() {
                std::fs::create_dir_all(&app_config).ok();
            }
            let db_path = app_data.join("muorg.db");

            // Write sidecar config into app data dir on first launch.
            let server_config_path = app_data.join("muorg-server.toml");
            // In dev the webview is served by Vite (http://localhost:5173), so
            // its origin must be in the sidecar's CORS allowlist or every API
            // call — including the startup health poll — is blocked.
            let cors_origins = if cfg!(debug_assertions) {
                // Dev webview is served by Vite on :5173 — without this origin
                // in the allowlist, every API call (incl. the startup health
                // poll) is CORS-blocked and the app sticks on "Starting…".
                "[\"http://localhost:5173\", \"http://127.0.0.1:5173\", \"*\"]"
            } else {
                "[\"*\"]"
            };
            if !server_config_path.exists() {
                let db_str = db_path.to_string_lossy().replace('\\', "/");
                let backup_str = app_data.join("backups").to_string_lossy().replace('\\', "/");
                let _ = std::fs::write(&server_config_path, format!(
                    "[server]\nhost = \"127.0.0.1\"\nport = 7700\napi_key = \"dev-key\"\n\n\
                    [library]\ncontent_paths = []\nscan_on_startup = false\n\n\
                    [storage]\ndb_path = \"{db_str}\"\nbackup_dir = \"{backup_str}\"\n\n\
                    [cors]\nallowed_origins = {cors_origins}\n"
                ));
            } else if cfg!(debug_assertions) {
                // Older templates predate the Vite dev origin — add it to the
                // app-generated config so `tauri dev` can reach the sidecar.
                if let Ok(content) = std::fs::read_to_string(&server_config_path) {
                    if content.contains("allowed_origins = [") && !content.contains("localhost:5173") {
                        let patched = content.replacen(
                            "allowed_origins = [",
                            "allowed_origins = [\"http://localhost:5173\", \"http://127.0.0.1:5173\", ",
                            1,
                        );
                        let _ = std::fs::write(&server_config_path, patched);
                    }
                }
            }

            // Reuse a sidecar of this version, replace an outdated one left over
            // from a previous release, or start one. Blocking: the replace path
            // must finish before the webview's first health poll can mistake
            // the old server for the new one.
            let config_str = server_config_path.to_string_lossy().into_owned();
            app.manage(ServerChild(std::sync::Mutex::new(None)));
            tauri::async_runtime::block_on(sidecar::ensure_running(
                app.app_handle().clone(),
                config_str,
            ));

            let catalog = Catalog::new(&db_path).map_err(|e| e.to_string())?;
            // Purge soft-deleted tracks and roots older than 30 days.
            {
                let conn = catalog.db.lock().map_err(|e| e.to_string())?;
                let thirty_days = 30 * 24 * 60 * 60;
                let _ = catalog::gc_deleted_tracks(&conn, thirty_days);
            }
            app.manage(Arc::new(catalog));
            let discovery = cast::DiscoveryState::new();
            discovery.start(cast::TauriObserver::new(app.app_handle().clone()));
            app.manage(discovery);
            app.manage(cast::AudioServerState::new());
            app.manage(cast::CastState::new());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::add_folder,
            commands::get_roots,
            commands::get_tracks,
            commands::rescan,
            commands::remove_folder,
            commands::clear_cache,
            commands::purge_deleted_tracks,
            commands::cover_cache_info,
            commands::deleted_tracks_info,
            commands::open_in_file_manager,
            commands::microphone_access_status,
            commands::request_microphone_access,
            commands::write_track_metadata,
            commands::get_track_metadata,
            commands::get_latest_track_backup,
            commands::restore_track_from_latest_backup,
            commands::set_track_rating,
            commands::path_to_folder,
            commands::write_text_file,
            commands::get_track_cover,
            commands::read_audio_file,
            commands::fetch_image_url,
            commands::get_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::set_playlist_icon,
            commands::delete_playlist,
            commands::get_playlist_tracks,
            commands::get_playlists_for_track,
            commands::get_playlist_entries,
            commands::add_tracks_to_playlist,
            commands::remove_tracks_from_playlist,
            commands::remove_playlist_entry,
            commands::cast_start_discovery,
            commands::cast_stop_discovery,
            commands::cast_get_devices,
            commands::cast_play,
            commands::cast_pause,
            commands::cast_resume,
            commands::cast_stop,
            commands::cast_seek,
            commands::cast_set_volume,
            commands::rename_track_file,
            commands::record_play,
            commands::search_tracks,
            commands::get_library_stats,
            commands::create_smart_playlist,
            commands::update_smart_playlist_rules,
            commands::get_smart_playlist_track_ids,
            commands::reorder_playlists,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("Muorg failed to start: {}", e);
            std::process::exit(1);
        });
}
