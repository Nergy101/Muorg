use muorg_core::catalog::{
    Catalog, CatalogTrack, LibraryStats, Playlist, PlaylistTrackEntry, TrackBackupRecord,
};
use muorg_core::metadata::{read_metadata, write_metadata, MetadataUpdate, TrackMetadata};
use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;
use tauri::Manager;
use tauri::State;

#[derive(Serialize)]
pub struct AddFolderResult {
    pub roots: Vec<String>,
    pub tracks_added: u64,
}

/// If path is a file, return its parent directory; otherwise return the path (must be a directory).
fn normalize_to_folder(path: &str) -> Result<String, String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("Path does not exist".to_string());
    }
    let folder = if p.is_file() {
        p.parent().ok_or("Invalid file path")?.to_path_buf()
    } else {
        p.to_path_buf()
    };
    folder
        .to_str()
        .map(String::from)
        .ok_or_else(|| "Invalid path encoding".to_string())
}

#[tauri::command]
pub async fn add_folder(
    catalog: State<'_, Arc<Catalog>>,
    path: String,
) -> Result<AddFolderResult, String> {
    let folder = normalize_to_folder(&path)?;
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::save_roots(&conn, std::slice::from_ref(&folder))?;
    let tracks_added = muorg_core::catalog::scan_and_insert(&conn, &folder)?;
    let roots = muorg_core::catalog::load_roots(&conn)?;
    Ok(AddFolderResult {
        roots,
        tracks_added,
    })
}

#[tauri::command]
pub async fn path_to_folder(path: String) -> Result<String, String> {
    normalize_to_folder(&path)
}

#[tauri::command]
pub async fn write_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_roots(catalog: State<'_, Arc<Catalog>>) -> Result<Vec<String>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::load_roots(&conn)
}

#[tauri::command]
pub async fn get_tracks(catalog: State<'_, Arc<Catalog>>) -> Result<Vec<CatalogTrack>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::load_tracks(&conn)
}

#[tauri::command]
pub async fn rescan(catalog: State<'_, Arc<Catalog>>, root_path: String) -> Result<u64, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::rescan_root(&conn, &root_path)
}

#[tauri::command]
pub async fn remove_folder(
    catalog: State<'_, Arc<Catalog>>,
    root_path: String,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::remove_root(&conn, &root_path)
}

/// Clear the on-disk cover art cache (regenerated on demand). This is the
/// cache-only clear — it does NOT touch soft-deleted tracks; use
/// `purge_deleted_tracks` for that.
#[tauri::command]
pub async fn clear_cache(app: tauri::AppHandle) -> Result<(), String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not determine app data directory: {}", e))?;
    let cover_cache_dir = app_data.join("covers");
    // Remove cached cover files but keep the directory itself: the sidecar's
    // CoverCache writes into it directly and does not recreate it on demand.
    if cover_cache_dir.is_dir() {
        for entry in std::fs::read_dir(&cover_cache_dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_file() {
                let _ = std::fs::remove_file(&path);
            }
        }
    } else {
        std::fs::create_dir_all(&cover_cache_dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Hard-delete all soft-deleted tracks and their now-orphaned roots immediately,
/// bypassing the 30-day grace period used at startup.
#[tauri::command]
pub async fn purge_deleted_tracks(catalog: State<'_, Arc<Catalog>>) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::gc_deleted_tracks(&conn, 0)
}

/// Open a path in the OS file manager (Finder on macOS, Explorer on Windows,
/// xdg-open on Linux). `file://` URLs through the shell plugin are unreliable,
/// so this shells out directly.
#[tauri::command]
pub async fn open_in_file_manager(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    // Reveal the file itself where supported; otherwise open its parent dir.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let target: &Path = if p.is_file() { p } else { p.parent().unwrap_or(p) };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg("-R").arg(target).spawn().map(|_| ());
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg("/select,").arg(target).spawn().map(|_| ());
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let result = std::process::Command::new("xdg-open")
        .arg(if p.is_file() { p.parent().unwrap_or(p) } else { p })
        .spawn()
        .map(|_| ());
    result.map_err(|e| format!("Could not open file manager: {}", e))
}

/// macOS microphone authorization (TCC) status: "notDetermined" | "restricted" |
/// "denied" | "authorized". Windows reports "authorized"; Linux reports "denied"
/// (mic access is disabled there — see lib.rs).
#[cfg(target_os = "macos")]
#[tauri::command]
pub fn microphone_access_status() -> Result<String, String> {
    use objc2_av_foundation::{AVAuthorizationStatus, AVMediaTypeAudio, AVCaptureDevice};

    // SAFETY: AVMediaTypeAudio is the AVMediaTypeAudio constant from AVFoundation.
    let media_type = unsafe { AVMediaTypeAudio }.ok_or("AVMediaTypeAudio unavailable")?;
    // SAFETY: media_type is a valid AVMediaType.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media_type) };
    Ok(match status {
        AVAuthorizationStatus::Authorized => "authorized",
        AVAuthorizationStatus::Denied => "denied",
        AVAuthorizationStatus::Restricted => "restricted",
        _ => "notDetermined",
    }
    .to_string())
}

/// Linux (WebKitGTK): the webview permission handler denies microphone access
/// (see lib.rs), so report it as permanently denied.
#[cfg(target_os = "linux")]
#[tauri::command]
pub fn microphone_access_status() -> Result<String, String> {
    Ok("denied".to_string())
}

#[cfg(all(not(target_os = "macos"), not(target_os = "linux")))]
#[tauri::command]
pub fn microphone_access_status() -> Result<String, String> {
    Ok("authorized".to_string())
}

/// Ask for microphone access through AVFoundation. This is what shows the real
/// macOS permission dialog and registers the app in System Settings → Privacy &
/// Security → Microphone; WKWebView's getUserMedia does not reliably trigger it.
/// Resolves to whether access was granted.
#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn request_microphone_access(app: tauri::AppHandle) -> Result<bool, String> {
    use objc2_av_foundation::{AVAuthorizationStatus, AVMediaTypeAudio, AVCaptureDevice};
    use std::sync::{Arc, Mutex};

    // Short-circuit when TCC already has a decision — no prompt is shown then.
    // SAFETY: AVMediaTypeAudio is the AVMediaTypeAudio constant from AVFoundation.
    let media_type = unsafe { AVMediaTypeAudio }.ok_or("AVMediaTypeAudio unavailable")?;
    // SAFETY: media_type is a valid AVMediaType.
    let current = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media_type) };
    if current == AVAuthorizationStatus::Authorized {
        return Ok(true);
    }
    if current == AVAuthorizationStatus::Denied || current == AVAuthorizationStatus::Restricted {
        return Ok(false);
    }

    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    // AVCaptureDevice.requestAccess must run on the main thread; the completion
    // block is not Send, so build it there and hand the result back via the channel.
    app.run_on_main_thread(move || {
        use block2::RcBlock;
        use objc2::runtime::Bool;

        let tx = Arc::new(Mutex::new(Some(tx)));
        let block = RcBlock::new(move |granted: Bool| {
            if let Some(tx) = tx.lock().unwrap().take() {
                let _ = tx.send(granted.as_bool());
            }
        });
        // SAFETY: AVMediaTypeAudio is the AVMediaTypeAudio constant from AVFoundation;
        // the completion block is copied by the Objective-C runtime, so it stays valid
        // after this closure returns.
        let media_type = unsafe { AVMediaTypeAudio }.expect("AVMediaTypeAudio unavailable");
        unsafe {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(media_type, &block);
        }
    })
    .map_err(|e| format!("Could not dispatch to main thread: {}", e))?;
    rx.await
        .map_err(|_| "Microphone permission request was dropped".to_string())
}

/// Linux (WebKitGTK): microphone access is denied at the webview level (see
/// lib.rs), so refuse the request instead of letting getUserMedia prompt.
#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn request_microphone_access() -> Result<bool, String> {
    Ok(false)
}

#[cfg(all(not(target_os = "macos"), not(target_os = "linux")))]
#[tauri::command]
pub async fn request_microphone_access() -> Result<bool, String> {
    // Browsers show their own prompt via getUserMedia; nothing native to request.
    Ok(true)
}

#[derive(Serialize)]
pub struct CoverCacheInfo {
    pub dir: String,
    pub size_bytes: u64,
    pub file_count: u64,
}

/// Size and location of the on-disk cover art cache (app data dir / covers).
#[tauri::command]
pub async fn cover_cache_info(app: tauri::AppHandle) -> Result<CoverCacheInfo, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not determine app data directory: {}", e))?;
    let dir = app_data.join("covers");
    let mut size_bytes = 0u64;
    let mut file_count = 0u64;
    if dir.is_dir() {
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_file() {
                size_bytes += path.metadata().map(|m| m.len()).unwrap_or(0);
                file_count += 1;
            }
        }
    }
    Ok(CoverCacheInfo {
        dir: dir.display().to_string(),
        size_bytes,
        file_count,
    })
}

#[derive(Serialize)]
pub struct DeletedTracksInfo {
    /// Number of soft-deleted track rows still in the catalog (pending purge).
    pub count: i64,
    /// Path of the SQLite database holding those rows.
    pub db_path: String,
}

/// How many soft-deleted tracks are pending purge, and where the catalog DB lives.
#[tauri::command]
pub async fn deleted_tracks_info(
    app: tauri::AppHandle,
    catalog: State<'_, Arc<Catalog>>,
) -> Result<DeletedTracksInfo, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracks WHERE deleted_at IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not determine app data directory: {}", e))?;
    Ok(DeletedTracksInfo {
        count,
        db_path: app_data.join("muorg.db").display().to_string(),
    })
}

/// Cover art data returned to the frontend so it can use the correct MIME type in data URLs
/// (e.g. image/png) and show dimensions/size. Using the wrong MIME type (e.g. image/jpeg for PNG)
/// can prevent dimensions from loading and cause inconsistent display in table vs group headers.
#[derive(Serialize)]
pub struct CoverInfo {
    pub base64: String,
    pub mime: String,
    pub size_bytes: u32,
}

#[tauri::command]
pub async fn get_track_cover(path: String) -> Result<Option<CoverInfo>, String> {
    let meta = read_metadata(Path::new(&path))?;
    let base64 = match meta.picture_base64 {
        Some(b) => b,
        None => return Ok(None),
    };
    let mime = meta
        .picture_mime
        .unwrap_or_else(|| "image/jpeg".to_string());
    let size_bytes = meta.picture_size_bytes.unwrap_or(0);
    Ok(Some(CoverInfo {
        base64,
        mime,
        size_bytes,
    }))
}

/// Read an audio file and return its contents as base64 so the frontend can create a blob URL for playback.
#[tauri::command]
pub async fn read_audio_file(path: String) -> Result<String, String> {
    let path = Path::new(&path);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase());
    if ext.as_deref().and_then(muorg_core::metadata::format_from_ext).is_none() {
        return Err("Unsupported format".to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(b64)
}

#[tauri::command]
pub async fn write_track_metadata(
    app: tauri::AppHandle,
    catalog: State<'_, Arc<Catalog>>,
    path: String,
    update: MetadataUpdate,
    backup_before_write: Option<bool>,
) -> Result<(), String> {
    if backup_before_write.unwrap_or(false) {
        create_backup(&app, &path)?;
        let conn = catalog.db.lock().map_err(|e| e.to_string())?;
        if let Some(backup_path) = latest_backup_path(&app, &path)? {
            muorg_core::catalog::record_track_backup(&conn, &path, &backup_path)?;
        }
    }
    let file_path = std::path::Path::new(&path);
    write_metadata(file_path, &update)?;
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::update_track_metadata(&conn, &path, &update)?;
    // Recompute the content hash after the file has been modified so that a future
    // remove-and-re-add of the folder still matches this track's updated hash.
    if let Ok(new_hash) = muorg_core::catalog::compute_content_hash(file_path) {
        let _ = muorg_core::catalog::update_track_hash(&conn, &path, &new_hash);
    }
    Ok(())
}

fn backup_file_name(path: &str) -> Result<String, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "time error".to_string())?
        .as_secs();
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    let hash = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect::<String>();
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    Ok(format!("{}-{}.{}", now, &hash[..12], ext))
}

fn backup_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {e}"))?
        .join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn create_backup(app: &tauri::AppHandle, path: &str) -> Result<String, String> {
    let src = Path::new(path);
    if !src.exists() {
        return Err("Track file does not exist".to_string());
    }
    let backup_path = backup_dir(app)?.join(backup_file_name(path)?);
    std::fs::copy(src, &backup_path).map_err(|e| format!("Backup failed: {e}"))?;
    backup_path
        .to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Invalid backup path".to_string())
}

fn latest_backup_path(app: &tauri::AppHandle, path: &str) -> Result<Option<String>, String> {
    let dir = backup_dir(app)?;
    let mut entries = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .collect::<Vec<_>>();
    entries.sort_by_key(|e| e.file_name());
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    let hash = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect::<String>();
    let needle = &hash[..12];
    for entry in entries.into_iter().rev() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.contains(needle) {
            let p = entry.path();
            if let Some(s) = p.to_str() {
                return Ok(Some(s.to_string()));
            }
        }
    }
    Ok(None)
}

#[tauri::command]
pub async fn get_track_metadata(path: String) -> Result<TrackMetadata, String> {
    read_metadata(Path::new(&path))
}

#[tauri::command]
pub async fn get_latest_track_backup(
    catalog: State<'_, Arc<Catalog>>,
    path: String,
) -> Result<Option<TrackBackupRecord>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_latest_track_backup(&conn, &path)
}

#[tauri::command]
pub async fn restore_track_from_latest_backup(
    catalog: State<'_, Arc<Catalog>>,
    path: String,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    let backup = muorg_core::catalog::get_latest_track_backup(&conn, &path)?
        .ok_or_else(|| "No backup found for this track".to_string())?;
    std::fs::copy(&backup.backup_path, &path).map_err(|e| format!("Restore failed: {e}"))?;
    let fresh = read_metadata(Path::new(&path))?;
    let update = MetadataUpdate {
        title: Some(fresh.title.map(Some).unwrap_or(None)),
        artist: Some(fresh.artist.map(Some).unwrap_or(None)),
        album: Some(fresh.album.map(Some).unwrap_or(None)),
        album_artist: Some(fresh.album_artist.map(Some).unwrap_or(None)),
        featuring: Some(fresh.featuring.map(Some).unwrap_or(None)),
        year: Some(fresh.year.map(Some).unwrap_or(None)),
        genre: Some(fresh.genre.map(Some).unwrap_or(None)),
        track_number: Some(fresh.track_number.map(Some).unwrap_or(None)),
        disc_number: Some(fresh.disc_number.map(Some).unwrap_or(None)),
        picture_base64: Some(fresh.picture_base64.map(Some).unwrap_or(None)),
    };
    muorg_core::catalog::update_track_metadata(&conn, &path, &update)?;
    if let Ok(new_hash) = muorg_core::catalog::compute_content_hash(Path::new(&path)) {
        let _ = muorg_core::catalog::update_track_hash(&conn, &path, &new_hash);
    }
    Ok(())
}

#[tauri::command]
pub async fn set_track_rating(
    catalog: State<'_, Arc<Catalog>>,
    path: String,
    rating: Option<i64>,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::set_track_rating(&conn, &path, rating)
}

// ── Playlist commands ──────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_playlists(catalog: State<'_, Arc<Catalog>>) -> Result<Vec<Playlist>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::load_playlists(&conn)
}

#[tauri::command]
pub async fn create_playlist(
    catalog: State<'_, Arc<Catalog>>,
    name: String,
) -> Result<Playlist, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::create_playlist(&conn, &name)
}

#[tauri::command]
pub async fn rename_playlist(
    catalog: State<'_, Arc<Catalog>>,
    id: i64,
    name: String,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::rename_playlist(&conn, id, &name)
}

#[tauri::command]
pub async fn set_playlist_icon(
    catalog: State<'_, Arc<Catalog>>,
    id: i64,
    icon: Option<String>,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::set_playlist_icon(&conn, id, icon.as_deref())
}

#[tauri::command]
pub async fn delete_playlist(
    catalog: State<'_, Arc<Catalog>>,
    id: i64,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::delete_playlist(&conn, id)
}

#[tauri::command]
pub async fn get_playlist_tracks(
    catalog: State<'_, Arc<Catalog>>,
    playlist_id: i64,
) -> Result<Vec<i64>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_playlist_tracks(&conn, playlist_id)
}

#[tauri::command]
pub async fn get_playlists_for_track(
    catalog: State<'_, Arc<Catalog>>,
    track_id: i64,
) -> Result<Vec<i64>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_playlists_for_track(&conn, track_id)
}

#[tauri::command]
pub async fn get_playlist_entries(
    catalog: State<'_, Arc<Catalog>>,
    playlist_id: i64,
) -> Result<Vec<PlaylistTrackEntry>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_playlist_entries(&conn, playlist_id)
}

#[tauri::command]
pub async fn remove_playlist_entry(
    catalog: State<'_, Arc<Catalog>>,
    entry_id: i64,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::remove_playlist_entry_by_id(&conn, entry_id)
}

#[tauri::command]
pub async fn add_tracks_to_playlist(
    catalog: State<'_, Arc<Catalog>>,
    playlist_id: i64,
    track_ids: Vec<i64>,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::add_tracks_to_playlist(&conn, playlist_id, &track_ids)
}

#[tauri::command]
pub async fn remove_tracks_from_playlist(
    catalog: State<'_, Arc<Catalog>>,
    playlist_id: i64,
    track_ids: Vec<i64>,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::remove_tracks_from_playlist(&conn, playlist_id, &track_ids)
}

// ── Play count ─────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn record_play(
    catalog: State<'_, Arc<Catalog>>,
    path: String,
    device_name: Option<String>,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::record_play(&conn, &path, device_name.as_deref())
}

// ── Full-text search ────────────────────────────────────────────────────────

#[tauri::command]
pub async fn search_tracks(
    catalog: State<'_, Arc<Catalog>>,
    query: String,
) -> Result<Vec<CatalogTrack>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::search_tracks(&conn, &query)
}

// ── Library stats ───────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_library_stats(
    catalog: State<'_, Arc<Catalog>>,
) -> Result<LibraryStats, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_library_stats(&conn)
}

// ── Smart playlists ─────────────────────────────────────────────────────────

#[tauri::command]
pub async fn create_smart_playlist(
    catalog: State<'_, Arc<Catalog>>,
    name: String,
    rules_json: String,
) -> Result<Playlist, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::create_smart_playlist(&conn, &name, &rules_json)
}

#[tauri::command]
pub async fn update_smart_playlist_rules(
    catalog: State<'_, Arc<Catalog>>,
    id: i64,
    rules_json: String,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::set_smart_playlist_rules(&conn, id, Some(&rules_json))
}

#[tauri::command]
pub async fn get_smart_playlist_track_ids(
    catalog: State<'_, Arc<Catalog>>,
    playlist_id: i64,
) -> Result<Vec<i64>, String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    // Get the playlist's smart_rules from DB
    let rules: Option<String> = conn
        .query_row(
            "SELECT smart_rules FROM playlists WHERE id = ?1",
            [playlist_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    match rules {
        Some(r) => muorg_core::catalog::resolve_smart_playlist_track_ids(&conn, &r),
        None => Err("Not a smart playlist".to_string()),
    }
}

#[tauri::command]
pub async fn reorder_playlists(
    catalog: State<'_, Arc<Catalog>>,
    ids: Vec<i64>,
) -> Result<(), String> {
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::reorder_playlists(&conn, &ids)
}

// ── Google Cast ─────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn cast_start_discovery(
    app: tauri::AppHandle,
    discovery: State<'_, crate::cast::DiscoveryState>,
) -> Result<(), String> {
    discovery.start(crate::cast::TauriObserver::new(app));
    Ok(())
}

#[tauri::command]
pub async fn cast_stop_discovery(
    discovery: State<'_, crate::cast::DiscoveryState>,
) -> Result<(), String> {
    discovery.stop();
    Ok(())
}

#[tauri::command]
pub async fn cast_get_devices(
    discovery: State<'_, crate::cast::DiscoveryState>,
) -> Result<Vec<crate::cast::CastDevice>, String> {
    Ok(discovery.devices.lock().unwrap().clone())
}

#[tauri::command]
pub async fn cast_play(
    app: tauri::AppHandle,
    device_id: String,
    track_path: String,
    discovery: State<'_, crate::cast::DiscoveryState>,
    server: State<'_, crate::cast::AudioServerState>,
    cast_state: State<'_, crate::cast::CastState>,
) -> Result<(), String> {
    let device = {
        let devs = discovery.devices.lock().unwrap();
        devs.iter()
            .find(|d| d.id == device_id)
            .cloned()
            .ok_or_else(|| format!("Cast device not found: {device_id}"))?
    };

    let port = server.start_if_needed().await?;
    server.add_to_allowlist(&track_path);

    let lan_ip = local_ip_address::local_ip().map_err(|e| e.to_string())?;
    let encoded = urlencoding::encode(&track_path);
    let stream_url = format!("http://{lan_ip}:{port}/track?path={encoded}");
    let needs_transcode = muorg_core::metadata::needs_transcode(&track_path);

    cast_state.start_session(
        device.address,
        device.port,
        stream_url,
        needs_transcode,
        crate::cast::TauriObserver::new(app),
    );
    Ok(())
}

#[tauri::command]
pub async fn cast_set_volume(
    cast_state: State<'_, crate::cast::CastState>,
    level: f32,
) -> Result<(), String> {
    let level = level.clamp(0.0, 1.0);
    cast_state.send_command(crate::cast::CastCommand::SetVolume(level))
}

#[tauri::command]
pub async fn cast_seek(
    cast_state: State<'_, crate::cast::CastState>,
    position_secs: f32,
    was_playing: bool,
) -> Result<(), String> {
    cast_state.send_command(crate::cast::CastCommand::Seek { secs: position_secs, was_playing })
}

#[tauri::command]
pub async fn cast_pause(
    cast_state: State<'_, crate::cast::CastState>,
) -> Result<(), String> {
    cast_state.send_command(crate::cast::CastCommand::Pause)
}

#[tauri::command]
pub async fn cast_resume(
    cast_state: State<'_, crate::cast::CastState>,
) -> Result<(), String> {
    cast_state.send_command(crate::cast::CastCommand::Resume)
}

#[tauri::command]
pub async fn cast_stop(
    server: State<'_, crate::cast::AudioServerState>,
    cast_state: State<'_, crate::cast::CastState>,
) -> Result<(), String> {
    cast_state.send_command(crate::cast::CastCommand::Stop)?;
    server.stop();
    Ok(())
}

// ── Image fetch ────────────────────────────────────────────────────────────

/// Move a track file to a new path, creating parent directories as needed, and update the catalog DB.
#[tauri::command]
pub async fn rename_track_file(
    catalog: State<'_, Arc<Catalog>>,
    old_path: String,
    new_path: String,
) -> Result<(), String> {
    let old = std::path::Path::new(&old_path);
    let new = std::path::Path::new(&new_path);
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(old, new).map_err(|e| e.to_string())?;
    let conn = catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::update_track_path(&conn, &old_path, &new_path)
}

/// Download an image from a URL and return base64-encoded data plus MIME type (e.g. for Wikipedia album art).
#[derive(serde::Serialize)]
pub struct FetchedImage {
    pub base64: String,
    pub mime: String,
}

static USER_AGENT: &str = "Muorg/1.0 (music organizer; album art from Wikipedia)";

#[tauri::command]
pub async fn fetch_image_url(url: String) -> Result<FetchedImage, String> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let response = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .split(';')
        .next()
        .unwrap_or("image/jpeg")
        .trim()
        .to_string();
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let base64 = base64::engine::general_purpose::STANDARD.encode(bytes.as_ref());
    Ok(FetchedImage {
        base64,
        mime: content_type,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── normalize_to_folder ───────────────────────────────────────────────
    //
    // Drag-and-drop hands over whatever the user dropped — a folder, or a file
    // inside one. Everything downstream (`save_roots`, `scan_and_insert`)
    // expects a directory, so this is where a dropped file becomes its parent.

    #[test]
    fn a_directory_is_returned_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap();
        assert_eq!(normalize_to_folder(path).unwrap(), path);
    }

    #[test]
    fn a_file_resolves_to_its_parent_directory() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("track.mp3");
        std::fs::write(&file, b"x").unwrap();

        assert_eq!(
            normalize_to_folder(file.to_str().unwrap()).unwrap(),
            dir.path().to_str().unwrap(),
        );
    }

    #[test]
    fn a_path_that_does_not_exist_is_rejected() {
        // Adding a root that isn't there would otherwise write a phantom row
        // that every later scan silently skips.
        let err = normalize_to_folder("/no/such/place/at/all").unwrap_err();
        assert_eq!(err, "Path does not exist");
    }

    // ── backup_file_name ──────────────────────────────────────────────────
    //
    // Backups from every track share one flat directory, so the name is what
    // keeps one track's backup from overwriting another's — and what lets
    // `latest_backup_path` find a given track's backups again.

    #[test]
    fn the_name_keeps_the_original_extension() {
        assert!(backup_file_name("/music/a.flac").unwrap().ends_with(".flac"));
        assert!(backup_file_name("/music/a.mp3").unwrap().ends_with(".mp3"));
    }

    #[test]
    fn an_extensionless_path_falls_back_to_bin() {
        assert!(backup_file_name("/music/nameless").unwrap().ends_with(".bin"));
    }

    #[test]
    fn the_same_path_always_hashes_to_the_same_marker() {
        // `latest_backup_path` finds a track's backups by searching for this
        // 12-character hash inside the file name; if it were not stable, a
        // restore would never find anything.
        let a = backup_file_name("/music/a.mp3").unwrap();
        let b = backup_file_name("/music/a.mp3").unwrap();
        assert_eq!(marker(&a), marker(&b));
    }

    #[test]
    fn different_paths_get_different_markers() {
        let a = backup_file_name("/music/a.mp3").unwrap();
        let b = backup_file_name("/music/b.mp3").unwrap();
        assert_ne!(marker(&a), marker(&b));
    }

    #[test]
    fn the_name_is_timestamp_then_marker_then_extension() {
        // `latest_backup_path` sorts by file name and takes the last match, so
        // the timestamp has to lead for "latest" to mean anything.
        let name = backup_file_name("/music/a.mp3").unwrap();
        let (stamp, rest) = name.split_once('-').expect("timestamp prefix");
        assert!(stamp.parse::<u64>().is_ok(), "leading field is a unix time");
        assert_eq!(rest.len(), "abcdef123456.mp3".len());
    }

    /// The 12-character path hash between the timestamp and the extension.
    fn marker(file_name: &str) -> String {
        file_name
            .split_once('-')
            .expect("timestamp prefix")
            .1
            .split_once('.')
            .expect("extension")
            .0
            .to_string()
    }
}
