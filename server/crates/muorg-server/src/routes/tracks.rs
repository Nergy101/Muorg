use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::path;
use std::sync::Arc;
use crate::backup;
use crate::musicbrainz::SearchQuery;
use crate::routes::dto::{
    AutoTagSuggestionsResponse, BatchUpdateResponse, ErrorResponse, OkResponse,
};
use crate::routes::ApiError;
use crate::state::AppState;
use muorg_core::catalog::{TrackBackupRecord, TrackLyrics};
use muorg_core::metadata::{MetadataUpdate, TrackMetadata};

fn resolve_track(state: &AppState, id: i64) -> Result<String, ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_track_path_by_id(&conn, id)?
        .ok_or_else(|| ApiError::not_found(format!("Track {id} not found")))
}

fn resolve_track_with_mtime(state: &AppState, id: i64) -> Result<(String, i64), ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_track_path_and_mtime_by_id(&conn, id)?
        .ok_or_else(|| ApiError::not_found(format!("Track {id} not found")))
}

/// Reads tags from a track wherever it lives. Remote tracks are read through a
/// ranged reader, so only the bytes the tag parser touches leave the bucket.
pub async fn read_track_metadata(
    state: &AppState,
    track_path: &str,
) -> Result<TrackMetadata, ApiError> {
    if let Some((remote, key)) = state.remotes.resolve(track_path) {
        let format = path::Path::new(track_path)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(muorg_core::metadata::format_from_ext)
            .ok_or_else(|| ApiError::bad_request("Unsupported format"))?;
        use object_store::ObjectStoreExt;
        let head = remote
            .store
            .head(&key)
            .await
            .map_err(|e| format!("Object store error: {e}"))?;
        let store = remote.store.clone();
        let handle = tokio::runtime::Handle::current();
        let size = head.size;
        return tokio::task::spawn_blocking(move || {
            let mut r = crate::storage::reader::RemoteReader::new(store, key, size, handle);
            muorg_core::metadata::read_metadata_from_reader(&mut r, format)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(ApiError::from);
    }
    let p = track_path.to_string();
    tokio::task::spawn_blocking(move || muorg_core::metadata::read_metadata(path::Path::new(&p)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(ApiError::from)
}

// GET /api/tracks/:id/cover — returns binary image with correct Content-Type
// Optionally `?size=N` (max edge in px) returns a downscaled JPEG thumbnail to
// cut mobile bandwidth for grids/list rows.
#[derive(Deserialize, utoipa::IntoParams)]
pub struct CoverQuery {
    /// Requested max edge length in px; when provided the cover is downscaled.
    pub size: Option<u32>,
}

/// Downscales a cover to at most `max_edge` px on its longest side and returns
/// it as a quality-80 JPEG. Returns `None` when the source isn't decodable or
/// is already small enough to serve as-is.
fn downscale_cover(data: &[u8], max_edge: u32) -> Option<Vec<u8>> {
    use image::GenericImageView;
    let img = image::load_from_memory(data).ok()?;
    let (w, h) = img.dimensions();
    let largest = w.max(h);
    if largest <= max_edge {
        return None;
    }
    let scale = max_edge as f32 / largest as f32;
    let nw = ((w as f32 * scale).round().max(1.0)) as u32;
    let nh = ((h as f32 * scale).round().max(1.0)) as u32;
    let thumb = img.resize(nw, nh, image::imageops::FilterType::Triangle);
    let mut out = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut out);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 80)
        .encode_image(&thumb.to_rgb8())
        .ok()?;
    Some(out)
}

/// Embedded album art, optionally downscaled.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/cover",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id"), CoverQuery),
    responses(
        (status = 200, description = "Image bytes (JPEG or PNG)", content_type = "image/jpeg"),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "Track has no embedded cover", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn get_cover(
    Path(id): Path<i64>,
    Query(params): Query<CoverQuery>,
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (track_path, track_mtime_secs) = resolve_track_with_mtime(&state, id)?;
    let is_remote = crate::storage::is_remote_uri(&track_path);
    // Sizes under 16 px are ignored (serve full); anything above 4096 is
    // clamped so the cache key and ETag stay normalized — art larger than
    // that is rare and a 4096 px request is already served the original.
    let size = params.size.filter(|s| *s >= 16).map(|s| s.min(4096));

    // Remote covers key off the catalog's mtime so a cache hit costs no request
    // at all; local ones stay on the file's own mtime, as before.
    let mtime = if is_remote {
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(track_mtime_secs.max(0) as u64))
    } else {
        crate::routes::util::file_mtime(path::Path::new(&track_path))
    };
    let mtime_secs = mtime
        .map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
        .unwrap_or(0);
    let etag = format!("\"cover-{id}-{}-{}\"", size.unwrap_or(0), mtime_secs);
    if let Some(resp) = crate::routes::util::check_not_modified(&etag, mtime, &req_headers) {
        return Ok(resp);
    }

    let (data, mime) = match state.cover_cache.get(id, track_mtime_secs).filter(|_| is_remote) {
        Some(hit) => hit,
        None => {
            let meta = read_track_metadata(&state, &track_path).await?;
            let b64 = match meta.picture_base64 {
                Some(b) if !b.is_empty() => b,
                _ => return Err(ApiError::not_found("No cover art")),
            };
            let mime = meta.picture_mime.unwrap_or_else(|| "image/jpeg".to_string());
            // A corrupt embedded picture (invalid base64, e.g. written by
            // another tool) is "no usable cover", not a server error — 404 so
            // clients fall back to the placeholder instead of seeing a 500.
            let data = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &b64)
                .map_err(|_| ApiError::not_found("No cover art"))?;
            if is_remote {
                state.cover_cache.put(id, &mime, &data);
            }
            (data, mime)
        }
    };

    // Downscale on demand, caching each (track, size) variant in memory so a
    // grid of rows re-requesting the same thumbnail doesn't re-decode and
    // re-encode the art every time. Thumbnails are always JPEG (covers are
    // photo art, and JPEG shrinks bytes far better than PNG for them). Album
    // art is square, so max-edge scaling keeps it square; art already at or
    // below the requested size (most covers are ≤ 500 px) is served as-is —
    // never upscaled.
    let (data, mime): (bytes::Bytes, String) = match size {
        Some(s) => match state.thumbnail_cache.get(id, s, mtime_secs) {
            Some(hit) => (hit, "image/jpeg".to_string()),
            None => match downscale_cover(&data, s) {
                Some(thumb) => {
                    let b = bytes::Bytes::from(thumb);
                    state.thumbnail_cache.insert(id, s, mtime_secs, b.clone());
                    (b, "image/jpeg".to_string())
                }
                None => (bytes::Bytes::from(data), mime),
            },
        },
        None => (bytes::Bytes::from(data), mime),
    };

    let mut headers = HeaderMap::new();
    // A non-standard stored mime must not panic the handler — fall back to
    // the generic image type.
    let content_type: HeaderValue = mime
        .parse()
        .unwrap_or_else(|_| HeaderValue::from_static("image/jpeg"));
    headers.insert("Content-Type", content_type);
    headers.insert("Content-Length", data.len().to_string().parse().unwrap());
    // Covers are mutable (the metadata editor rewrites them), so they must
    // revalidate instead of being served from the browser cache for a day:
    // after a cover write, max-age would show the OLD art. `no-cache` plus
    // the ETag below makes an unchanged cover a cheap 304.
    headers.insert("Cache-Control", "no-cache".parse().unwrap());
    headers.insert("Vary", "Accept-Encoding".parse().unwrap());
    headers.insert("ETag", etag.parse().unwrap());
    if let Some(m) = mtime {
        headers.insert("Last-Modified", crate::routes::util::http_date(m).parse().unwrap());
    }
    Ok((StatusCode::OK, headers, Body::from(data)).into_response())
}

// GET /api/tracks/:id/lyrics — stored embedded lyrics, or 404 when the track
// has none. Sync format is `"lrc"` when the text carries `[mm:ss]` lines.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/lyrics",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    responses(
        (status = 200, description = "Stored lyrics; `sync_format` is `lrc` for timestamped text, else `plain`", body = TrackLyrics),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "Track has no embedded lyrics", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn get_lyrics(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<TrackLyrics>, ApiError> {
    resolve_track(&state, id)?;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::get_track_lyrics(&conn, id)
        .map_err(ApiError::from)?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("No lyrics for this track"))
}

/// Tags read straight off the file, including album art and ReplayGain.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/metadata",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    responses(
        (status = 200, description = "Track tags", body = TrackMetadata),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn get_metadata(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<TrackMetadata>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let meta = read_track_metadata(&state, &track_path).await?;
    Ok(Json(meta))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PatchMetadataBody {
    #[serde(flatten)]
    pub update: MetadataUpdate,
    pub backup_before_write: Option<bool>,
}

/// What a remote write changed, and what the caller must therefore persist.
pub(crate) struct RemoteWrite {
    /// The object's new last-modified time. `tracks.mtime_secs` must follow it:
    /// it is both the cover cache's validity key and the scanner's change key.
    pub(crate) new_mtime: i64,
    /// Hash of the bytes actually uploaded, computed locally from the temp file.
    pub(crate) new_hash: Option<String>,
}

/// Writes `update` into the track's file or object.
///
/// Local tracks are edited in place. Remote ones are fetched to a temp file,
/// rewritten and re-uploaded, because both taggers need a seekable read-write
/// file. Returns `Some(_)` only for remote tracks.
pub(crate) async fn write_track_metadata(
    state: &AppState,
    track_path: &str,
    update: &MetadataUpdate,
    backup: bool,
) -> Result<Option<RemoteWrite>, ApiError> {
    let record_backup = |state: &AppState, src: &path::Path| -> Result<(), ApiError> {
        let backup_path_str = backup::create_backup(&state.backup_dir, src, track_path)?;
        {
            let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
            muorg_core::catalog::record_track_backup(&conn, track_path, &backup_path_str)?;
        }
        // Prune old backups for this source file
        let _ = backup::gc_old_backups(&state.backup_dir, state.backup_retention_count);
        Ok(())
    };

    let Some((remote, key)) = state.remotes.resolve(track_path) else {
        if backup {
            record_backup(state, path::Path::new(track_path))?;
        }
        let (p, upd) = (track_path.to_string(), update.clone());
        tokio::task::spawn_blocking(move || {
            muorg_core::metadata::write_metadata(path::Path::new(&p), &upd)
        })
        .await
        .map_err(|e| e.to_string())??;
        return Ok(None);
    };

    let ext = path::Path::new(track_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    let tmp = crate::storage::fetch_to_temp(&remote, &key, ext).await?;

    if backup {
        record_backup(state, tmp.path())?;
    }

    let (tmp_path, upd) = (tmp.path().to_path_buf(), update.clone());
    tokio::task::spawn_blocking(move || muorg_core::metadata::write_metadata(&tmp_path, &upd))
        .await
        .map_err(|e| e.to_string())??;

    let new_meta = crate::storage::put_from_file(&remote, &key, tmp.path()).await?;
    // Identical to the hash the scanner would compute from the bucket, because
    // both go through `content_hash_from_parts`.
    let new_hash = muorg_core::catalog::compute_content_hash(tmp.path()).ok();
    Ok(Some(RemoteWrite {
        new_mtime: new_meta.last_modified.timestamp(),
        new_hash,
    }))
}

// PATCH /api/tracks/:id/metadata
/// Write tags back to the file. Absent fields are left alone, `null` clears the tag.
#[utoipa::path(
    patch,
    path = "/api/tracks/{id}/metadata",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    request_body = PatchMetadataBody,
    responses(
        (status = 200, description = "Updated", body = OkResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn patch_metadata(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
    Json(body): Json<PatchMetadataBody>,
) -> Result<Json<OkResponse>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let remote_write = write_track_metadata(
        &state,
        &track_path,
        &body.update,
        body.backup_before_write.unwrap_or(false),
    )
    .await?;

    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::update_track_metadata(&conn, &track_path, &body.update)?;
        match &remote_write {
            Some(w) => {
                if let Some(h) = &w.new_hash {
                    let _ = muorg_core::catalog::update_track_hash(&conn, &track_path, h);
                }
                muorg_core::catalog::update_track_mtime(&conn, &track_path, w.new_mtime)?;
            }
            None => {
                if let Ok(new_hash) = muorg_core::catalog::compute_content_hash(path::Path::new(&track_path)) {
                    let _ = muorg_core::catalog::update_track_hash(&conn, &track_path, &new_hash);
                }
            }
        }
    }

    if remote_write.is_some() {
        state.cover_cache.invalidate(id);
    }

    Ok(Json(OkResponse::new()))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RatingBody {
    pub rating: Option<i64>,
    /// Id of the event on the client that sent the rating (Wrapped sync).
    /// Re-sending an already-recorded id does not add a second history row.
    pub client_event_id: Option<String>,
}

// POST /api/tracks/:id/rating
/// Set or clear the 1–5 star rating.
#[utoipa::path(
    post,
    path = "/api/tracks/{id}/rating",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    request_body = RatingBody,
    responses(
        (status = 200, description = "Updated", body = OkResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn set_rating(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
    Json(body): Json<RatingBody>,
) -> Result<Json<OkResponse>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::set_track_rating_event(&conn, &track_path, body.rating, body.client_event_id.as_deref())?;
    Ok(Json(OkResponse::new()))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RecordPlayBody {
    /// Optional per-device name the play is attributed to in play history.
    pub device_name: Option<String>,
    /// Optional seconds actually listened (NER-325). When omitted the row
    /// keeps no measured time and statistics estimate it from the track's
    /// catalog duration.
    pub duration_secs: Option<i64>,
    /// Profile the play is attributed to (NER-326). Omitted or unknown ids
    /// fall back to the default profile.
    pub profile_id: Option<i64>,
    /// Id of the event on the client that reported the play (Wrapped sync).
    /// Re-sending an already-recorded id is a no-op, so sync retries are safe.
    pub client_event_id: Option<String>,
}

// POST /api/tracks/:id/play
/// Record a play. Bumps `play_count`/`last_played_at` and appends to play
/// history. The optional body carries the device name the play is attributed
/// to and how long was actually listened; requests with no body keep working.
#[utoipa::path(
    post,
    path = "/api/tracks/{id}/play",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    request_body = Option<RecordPlayBody>,
    responses(
        (status = 200, description = "Updated", body = OkResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn record_play(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
    body: Option<Json<RecordPlayBody>>,
) -> Result<Json<OkResponse>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let record = body.map(|Json(body)| body);
    let device_name = record.as_ref().and_then(|b| b.device_name.clone());
    let duration_secs = record.as_ref().and_then(|b| b.duration_secs);
    let profile_id = record.as_ref().and_then(|b| b.profile_id).unwrap_or(1);
    let client_event_id = record.as_ref().and_then(|b| b.client_event_id.clone());
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::record_play_event(
        &conn,
        &track_path,
        device_name.as_deref(),
        duration_secs,
        profile_id,
        client_event_id.as_deref(),
    )?;
    Ok(Json(OkResponse::new()))
}

// DELETE /api/tracks/:id
/// Delete a track's file from storage (local disk or its remote bucket) and
/// remove its catalog row. Playlist entries, play history and lyrics cascade
/// away with the row. Destructive and not undone by a rescan — the file is
/// gone, so clients should confirm first.
#[utoipa::path(
    delete,
    path = "/api/tracks/{id}",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    responses(
        (status = 200, description = "Deleted", body = OkResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn delete_track(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<OkResponse>, ApiError> {
    let track_path = resolve_track(&state, id)?;

    // The file goes first: if the row were removed and the delete then failed,
    // the track would linger as a phantom until the next scan swept it.
    if let Some((remote, key)) = state.remotes.resolve(&track_path) {
        use object_store::ObjectStoreExt;
        remote
            .store
            .delete(&key)
            .await
            .map_err(|e| format!("Delete failed: {e}"))?;
    } else {
        std::fs::remove_file(&track_path).map_err(|e| format!("Delete failed: {e}"))?;
    }

    state.cover_cache.invalidate(id);
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    if !muorg_core::catalog::delete_track(&conn, id)? {
        return Err(ApiError::not_found(format!("Track {id} not found")));
    }
    Ok(Json(OkResponse::new()))
}

// GET /api/tracks/:id/backup
/// The most recent pre-write backup of this file, if one exists.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/backup",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    responses(
        (status = 200, description = "Backup record, or null when none exists", body = Option<TrackBackupRecord>),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn get_backup(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Option<TrackBackupRecord>>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    let backup = muorg_core::catalog::get_latest_track_backup(&conn, &track_path)?;
    Ok(Json(backup))
}

// POST /api/tracks/:id/restore
/// Restore the file from its most recent backup.
#[utoipa::path(
    post,
    path = "/api/tracks/{id}/restore",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    responses(
        (status = 200, description = "Restored", body = OkResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
        (status = 400, description = "No backup to restore", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn restore_backup(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<OkResponse>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let backup_record = {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::get_latest_track_backup(&conn, &track_path)?
            .ok_or_else(|| ApiError::not_found("No backup available"))?
    };
    // The backup itself is always a local file; only the destination differs.
    let restored_mtime = match state.remotes.resolve(&track_path) {
        Some((remote, key)) => Some(
            crate::storage::put_from_file(
                &remote,
                &key,
                path::Path::new(&backup_record.backup_path),
            )
            .await?
            .last_modified
            .timestamp(),
        ),
        None => {
            std::fs::copy(&backup_record.backup_path, &track_path)
                .map_err(|e| format!("Restore failed: {e}"))?;
            None
        }
    };
    let fresh = muorg_core::metadata::read_metadata(path::Path::new(&backup_record.backup_path))?;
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
    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::update_track_metadata(&conn, &track_path, &update)?;
        let hash_src = match restored_mtime {
            Some(m) => {
                muorg_core::catalog::update_track_mtime(&conn, &track_path, m)?;
                path::Path::new(&backup_record.backup_path)
            }
            None => path::Path::new(&track_path),
        };
        if let Ok(new_hash) = muorg_core::catalog::compute_content_hash(hash_src) {
            let _ = muorg_core::catalog::update_track_hash(&conn, &track_path, &new_hash);
        }
    }
    if restored_mtime.is_some() {
        state.cover_cache.invalidate(id);
    }
    Ok(Json(OkResponse::new()))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RenameBody {
    pub new_path: String,
    /// Replace a file that already sits at the destination. Default false: a
    /// rename onto an existing path is refused instead of clobbering it.
    #[serde(default)]
    pub overwrite: bool,
}

// POST /api/tracks/:id/rename
/// Move the file on disk and repoint the catalog row. Refuses to overwrite an
/// existing destination unless `overwrite` is set.
#[utoipa::path(
    post,
    path = "/api/tracks/{id}/rename",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    request_body = RenameBody,
    responses(
        (status = 200, description = "Renamed", body = OkResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
        (status = 400, description = "Destination invalid or already taken", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn rename_file(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
    Json(body): Json<RenameBody>,
) -> Result<Json<OkResponse>, ApiError> {
    rename_track(&state, id, None, None, &body.new_path, body.overwrite).await?;
    Ok(Json(OkResponse::new()))
}

/// Error from the serialized rename section. `moved_without_catalog` is set
/// when the storage outcome is unconfirmed after a move/copy was attempted;
/// batch callers must keep such an entry visible to rollback rather than
/// recording it as a simple pre-move failure.
#[derive(Debug)]
pub(crate) struct RenameError {
    pub api: ApiError,
    pub moved_without_catalog: bool,
}

impl RenameError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            api: ApiError::bad_request(message.into()),
            moved_without_catalog: false,
        }
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self {
            api: ApiError::not_found(message.into()),
            moved_without_catalog: false,
        }
    }

    fn internal(message: impl Into<String>) -> Self {
        Self {
            api: ApiError::from(message.into()),
            moved_without_catalog: false,
        }
    }

    fn unconfirmed(message: impl Into<String>) -> Self {
        Self {
            api: ApiError::from(message.into()),
            moved_without_catalog: true,
        }
    }
}

impl From<String> for RenameError {
    fn from(message: String) -> Self {
        Self::internal(message)
    }
}

/// Legacy single-track entry point. Smart Transform holds this same mutex for
/// its whole batch and calls [`rename_track_locked`] directly.
pub(crate) async fn rename_track(
    state: &AppState,
    id: i64,
    expected_old_path: Option<&str>,
    containment_root: Option<&str>,
    new_path: &str,
    overwrite: bool,
) -> Result<(), ApiError> {
    let _guard = state.rename_lock.lock().await;
    rename_track_locked(
        state,
        id,
        expected_old_path,
        containment_root,
        new_path,
        overwrite,
    )
    .await
    .map_err(|error| error.api)
}

fn local_path_exists(path: &path::Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn update_catalog_path(
    state: &AppState,
    id: i64,
    old_path: &str,
    new_path: &str,
) -> Result<(), String> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::update_track_path_checked(&conn, id, old_path, new_path)
}

fn local_catalog_failure(
    old_path: &str,
    new_path: &str,
    db_error: &str,
) -> RenameError {
    let compensation = (|| -> Result<(), String> {
        if local_path_exists(path::Path::new(old_path))? {
            return Err(format!(
                "compensation destination already exists: {old_path}"
            ));
        }
        std::fs::rename(new_path, old_path).map_err(|e| e.to_string())
    })();
    match compensation {
        Ok(()) => RenameError::internal(format!(
            "Catalog update failed: {db_error}; the file move was compensated"
        )),
        Err(compensation_error) => RenameError::unconfirmed(format!(
            "Catalog update failed: {db_error}; the file may remain at {new_path}. \
             Compensation also failed: {compensation_error}"
        )),
    }
}

async fn remote_catalog_failure(
    remote: &crate::storage::RemoteStore,
    old_key: &object_store::path::Path,
    new_key: &object_store::path::Path,
    old_path: &str,
    new_path: &str,
    db_error: &str,
) -> RenameError {
    use object_store::ObjectStoreExt;
    let compensation = async {
        match remote.store.head(old_key).await {
            Ok(_) => Err(format!(
                "compensation destination already exists: {old_path}"
            )),
            Err(object_store::Error::NotFound { .. }) => remote
                .store
                .rename(new_key, old_key)
                .await
                .map_err(|e| e.to_string()),
            Err(error) => Err(format!("compensation HEAD failed: {error}")),
        }
    }
    .await;
    match compensation {
        Ok(()) => RenameError::internal(format!(
            "Catalog update failed: {db_error}; the object move was compensated"
        )),
        Err(compensation_error) => RenameError::unconfirmed(format!(
            "Catalog update failed: {db_error}; the object may remain at {new_path}. \
             Compensation also failed: {compensation_error}"
        )),
    }
}

/// Full check -> move -> catalog-update critical section. The caller must hold
/// `state.rename_lock`; expected source/root values are verified again here,
/// never resolved from a changed source outside the lock.
pub(crate) async fn rename_track_locked(
    state: &AppState,
    id: i64,
    expected_old_path: Option<&str>,
    containment_root: Option<&str>,
    new_path: &str,
    overwrite: bool,
) -> Result<(), RenameError> {
    let (old_path, root_path) = {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::get_track_path_and_root_by_id(&conn, id)?
            .ok_or_else(|| RenameError::not_found(format!("Track {id} not found")))?
    };
    if let Some(expected) = expected_old_path {
        if old_path != expected {
            return Err(RenameError::bad_request(format!(
                "Track {id} changed from expected source {expected} before rename"
            )));
        }
    }
    if let Some(expected_root) = containment_root {
        if root_path != expected_root {
            return Err(RenameError::bad_request(format!(
                "Track {id} changed roots before rename"
            )));
        }
        crate::storage::path_safety::ensure_within_root(&root_path, &old_path, new_path)
            .map_err(RenameError::bad_request)?;
    }

    // A destination another track's row already holds cannot be renamed onto,
    // whatever `overwrite` says. This check is inside the same lock as the move.
    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        if let Some(other_id) = muorg_core::catalog::get_track_id_by_path(&conn, new_path)? {
            if other_id != id {
                return Err(RenameError::bad_request(format!(
                    "Destination path is already used by track {other_id}"
                )));
            }
        }
    }

    if let Some((remote, old_key)) = state.remotes.resolve(&old_path) {
        let new_key = match state.remotes.resolve(new_path) {
            Some((new_remote, key)) if new_remote.name == remote.name => key,
            _ => {
                return Err(RenameError::bad_request(
                    "Cannot move a track between storage backends",
                ))
            }
        };
        use object_store::ObjectStoreExt;
        let destination_exists = match remote.store.head(&new_key).await {
            Ok(_) => true,
            Err(object_store::Error::NotFound { .. }) => false,
            Err(error) => {
                return Err(RenameError::internal(format!(
                    "Rename failed: could not inspect destination {new_path}: {error}"
                )))
            }
        };
        if destination_exists {
            if !overwrite {
                return Err(RenameError::bad_request(format!(
                    "Destination already exists: {new_path}"
                )));
            }
            remote
                .store
                .delete(&new_key)
                .await
                .map_err(|e| RenameError::internal(format!("Rename failed: {e}")))?;
        }
        if let Err(error) = remote.store.rename(&old_key, &new_key).await {
            // Object-store rename is copy+delete on backends without an atomic
            // move, so an error can happen after the destination was created.
            return Err(RenameError::unconfirmed(format!(
                "Rename failed with an unconfirmed storage outcome for {new_path}: {error}"
            )));
        }
        if let Err(db_error) = update_catalog_path(state, id, &old_path, new_path) {
            return Err(
                remote_catalog_failure(&remote, &old_key, &new_key, &old_path, new_path, &db_error)
                    .await,
            );
        }
        return Ok(());
    }

    if crate::storage::is_remote_uri(&old_path) {
        return Err(RenameError::internal(format!(
            "Remote storage is not configured for {old_path}"
        )));
    }
    if crate::storage::is_remote_uri(new_path) {
        return Err(RenameError::bad_request(
            "Cannot move a track between storage backends",
        ));
    }

    let new = path::Path::new(new_path);
    if local_path_exists(new).map_err(RenameError::internal)? {
        if !overwrite {
            return Err(RenameError::bad_request(format!(
                "Destination already exists: {new_path}"
            )));
        }
        // Preserve the legacy endpoint's explicit overwrite behavior.
        std::fs::remove_file(new)
            .map_err(|e| RenameError::internal(format!("Rename failed: {e}")))?;
    }
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| RenameError::internal(format!("Rename failed: {e}")))?;
    }
    std::fs::rename(&old_path, new_path)
        .map_err(|e| RenameError::internal(format!("Rename failed: {e}")))?;
    if let Err(db_error) = update_catalog_path(state, id, &old_path, new_path) {
        return Err(local_catalog_failure(&old_path, new_path, &db_error));
    }
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RenameCheckItem {
    pub id: i64,
    pub new_path: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RenameCheckBody {
    pub items: Vec<RenameCheckItem>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RenameCollision {
    pub id: i64,
    pub new_path: String,
    /// Why the destination collides: "exists" — a file already sits there;
    /// "duplicate" — another item in the same batch targets it too.
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RenameCheckResponse {
    pub collisions: Vec<RenameCollision>,
}

// POST /api/tracks/rename/check
/// Pre-flight for a batch rename: report the destinations that are already
/// taken on disk, or that more than one item in the batch targets. Lets a
/// client offer cancel/override before any file moves.
#[utoipa::path(
    post,
    path = "/api/tracks/rename/check",
    tag = "Tracks",
    request_body = RenameCheckBody,
    responses(
        (status = 200, description = "Destinations that would collide", body = RenameCheckResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn check_rename(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RenameCheckBody>,
) -> Result<Json<RenameCheckResponse>, ApiError> {
    let mut collisions = Vec::new();
    let mut first_seen: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for item in &body.items {
        if let Some(first_id) = first_seen.get(&item.new_path) {
            // Two tracks landing on one path: the second rename would clobber
            // the first (or fail, without overwrite).
            collisions.push(RenameCollision {
                id: *first_id,
                new_path: item.new_path.clone(),
                reason: "duplicate".to_string(),
            });
            collisions.push(RenameCollision {
                id: item.id,
                new_path: item.new_path.clone(),
                reason: "duplicate".to_string(),
            });
        } else {
            first_seen.insert(item.new_path.clone(), item.id);
        }
        let taken = match state.remotes.resolve(&item.new_path) {
            Some((remote, key)) => {
                use object_store::ObjectStoreExt;
                match remote.store.head(&key).await {
                    Ok(_) => true,
                    Err(object_store::Error::NotFound { .. }) => false,
                    Err(error) => {
                        return Err(ApiError::from(format!(
                            "Could not inspect rename destination {}: {error}",
                            item.new_path
                        )))
                    }
                }
            }
            None => match std::fs::symlink_metadata(&item.new_path) {
                Ok(_) => true,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                Err(error) => {
                    return Err(ApiError::from(format!(
                        "Could not inspect rename destination {}: {error}",
                        item.new_path
                    )))
                }
            },
        };
        if taken {
            collisions.push(RenameCollision {
                id: item.id,
                new_path: item.new_path.clone(),
                reason: "exists".to_string(),
            });
        }
    }
    Ok(Json(RenameCheckResponse { collisions }))
}

// POST /api/tracks/:id/auto-tag-suggestions
/// MusicBrainz candidates for this track. With no body, the query is built from the file\u2019s own tags.
#[utoipa::path(
    post,
    path = "/api/tracks/{id}/auto-tag-suggestions",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Track id")),
    request_body = SearchQuery,
    responses(
        (status = 200, description = "Ranked candidates, best first", body = AutoTagSuggestionsResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn auto_tag_suggestions(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
    body: Option<Json<SearchQuery>>,
) -> Result<Json<AutoTagSuggestionsResponse>, ApiError> {
    let track_path = resolve_track(&state, id)?;
    let meta = read_track_metadata(&state, &track_path).await?;

    // Build query from request body or fall back to file metadata
    let query = match body {
        Some(Json(q)) => q,
        None => SearchQuery {
            artist: meta.artist.clone(),
            title: meta.title.clone(),
            album: meta.album.clone(),
            duration_secs: meta.duration_secs.map(|s| s as u32),
        },
    };

    let candidates = state.auto_tag.search(&query).await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(AutoTagSuggestionsResponse { candidates }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BatchMetadataItem {
    pub id: i64,
    #[serde(flatten)]
    pub update: MetadataUpdate,
}

// POST /api/tracks/metadata/batch
/// Apply a metadata patch to many tracks in one call.
#[utoipa::path(
    post,
    path = "/api/tracks/metadata/batch",
    tag = "Tracks",
    request_body = Vec<BatchMetadataItem>,
    responses(
        (status = 200, description = "Number of tracks written", body = BatchUpdateResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn batch_patch_metadata(
    State(state): State<Arc<AppState>>,
    Json(items): Json<Vec<BatchMetadataItem>>,
) -> Result<Json<BatchUpdateResponse>, ApiError> {
    if items.is_empty() {
        return Ok(Json(BatchUpdateResponse { ok: true, updated: 0 }));
    }

    // Resolve all paths first
    let mut updates: Vec<(i64, String, MetadataUpdate)> = Vec::with_capacity(items.len());
    for item in &items {
        let track_path = resolve_track(&state, item.id)?;
        updates.push((item.id, track_path, item.update.clone()));
    }

    // Write metadata to each track's file or object. A per-track failure —
    // e.g. a remote object missing from its bucket — must not abort the whole
    // batch: the track is skipped (and logged), the rest are still written,
    // and `updated` reports how many actually landed.
    let mut written: Vec<(i64, String, MetadataUpdate, Option<RemoteWrite>)> = Vec::new();
    for (id, track_path, update) in &updates {
        match write_track_metadata(&state, track_path, update, false).await {
            Ok(w) => written.push((*id, track_path.clone(), update.clone(), w)),
            Err(e) => {
                tracing::warn!(track_id = id, path = %track_path, error = ?e, "batch metadata write skipped for track");
            }
        }
    }

    // Batch update the DB in a single transaction — only for the tracks whose
    // file/object write actually succeeded.
    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        let batch: Vec<(&str, &MetadataUpdate)> =
            written.iter().map(|(_, p, u, _)| (p.as_str(), u)).collect();
        muorg_core::catalog::batch_update_track_metadata(&conn, &batch)?;
        // Remote objects changed identity: mtime drives the cover cache and the
        // scanner, the hash drives move detection.
        for (_, track_path, _, w) in &written {
            if let Some(w) = w {
                muorg_core::catalog::update_track_mtime(&conn, track_path, w.new_mtime)?;
                if let Some(h) = &w.new_hash {
                    let _ = muorg_core::catalog::update_track_hash(&conn, track_path, h);
                }
            }
        }
    }
    for (id, _, _, w) in &written {
        if w.is_some() {
            state.cover_cache.invalidate(*id);
        }
    }

    Ok(Json(BatchUpdateResponse { ok: true, updated: written.len() }))
}
