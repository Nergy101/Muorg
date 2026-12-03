use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use crate::config::TranscodingConfig;
use crate::routes::dto::ErrorResponse;
use crate::routes::ApiError;
use crate::state::AppState;
use crate::transcode;

#[derive(Serialize, utoipa::ToSchema)]
pub struct TokenResponse {
    pub token: String,
    /// Whether `GET /stream/flac/{token}/{id}` will serve this track's original
    /// FLAC — false when `[transcoding] downgrade_flac_to_mp3 = true`.
    pub flac: bool,
    /// Whether `GET /stream/wav/{token}/{id}` will serve this track's original
    /// WAV — false when `[transcoding] downgrade_wav_to_mp3 = true`.
    pub wav: bool,
}

/// Mint a short-lived (8h) token for the public `/stream/{token}/{id}` URL, so
/// an `<audio src>` can play without carrying the API key.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/stream-token",
    tag = "Stream",
    params(("id" = i64, Path, description = "Track id")),
    responses(
        (status = 200, description = "Stream token", body = TokenResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn issue_token(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<TokenResponse>, ApiError> {
    // Verify track exists
    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::get_track_path_by_id(&conn, id)?
            .ok_or_else(|| ApiError::not_found(format!("Track {id} not found")))?;
    }
    let token = state.tokens.issue(id, 28800);
    Ok(Json(TokenResponse {
        token,
        flac: !state.transcoding_config.downgrade_flac_to_mp3,
        wav: !state.transcoding_config.downgrade_wav_to_mp3,
    }))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct StreamQuery {
    /// Seek offset in seconds; the server transcodes from this point.
    pub start: Option<f32>,
}

struct ByteRange {
    start: u64,
    end: u64, // inclusive
}

fn parse_range(range: &str, total: u64) -> Option<ByteRange> {
    let s = range.strip_prefix("bytes=")?;
    let mut parts = s.splitn(2, '-');
    let start: u64 = parts.next()?.parse().ok()?;
    let end: u64 = match parts.next() {
        Some(e) if !e.is_empty() => e.parse().ok()?,
        _ => total.saturating_sub(1),
    };
    if start >= total || end < start { return None; }
    Some(ByteRange { start, end: end.min(total - 1) })
}

/// True for user agents whose `<audio>` element cannot decode FLAC: Safari on
/// macOS, and every browser on iOS (all WebKit, so Chrome/Firefox on iOS are
/// covered by the iPhone/iPad/iPod tokens). Desktop Chrome/Edge also carry a
/// "Safari" token in their UA, so they are excluded explicitly.
fn ua_cannot_decode_flac(ua: &str) -> bool {
    if ua.contains("iPhone") || ua.contains("iPad") || ua.contains("iPod") {
        return true;
    }
    ua.contains("Safari/")
        && !ua.contains("Chrome/")
        && !ua.contains("Chromium/")
        && !ua.contains("Edg/")
        && !ua.contains("Android")
}

/// Distinguishes a deleted object from a broken bucket or credential, so a
/// misconfigured remote does not masquerade as a missing track.
fn remote_err(id: i64, e: object_store::Error) -> Response {
    match e {
        object_store::Error::NotFound { .. } => {
            tracing::warn!(track_id = id, "stream: object not found in bucket");
            StatusCode::NOT_FOUND.into_response()
        }
        other => {
            tracing::error!(track_id = id, "stream: object store error: {other}");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}

// GET /stream/{token}/{id}  (no Bearer auth — uses short-lived token instead)
/// Audio bytes, range-capable. Public: authorised by the `token` path segment
/// rather than the Bearer header, so browsers and cast receivers can fetch it
/// directly. The token lives in the path — not the query string — so it stays
/// out of reverse-proxy access logs, browser history and `Referer` headers.
#[utoipa::path(
    get,
    path = "/stream/{token}/{id}",
    tag = "Stream",
    params(
        ("token" = String, Path, description = "Short-lived token from `/api/tracks/{id}/stream-token`"),
        ("id" = i64, Path, description = "Track id"),
        StreamQuery,
    ),
    responses(
        (status = 200, description = "Audio bytes", content_type = "audio/mpeg"),
        (status = 206, description = "Partial content for a ranged request"),
        (status = 401, description = "Missing, expired or wrong token"),
        (status = 404, description = "No such track"),
    ),
)]
pub async fn stream_audio(
    Path((token, id)): Path<(String, i64)>,
    Query(params): Query<StreamQuery>,
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
) -> Response {
    if !state.tokens.validate(&token, id) {
        tracing::warn!(track_id = id, "stream: invalid token");
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let track_path = match (|| -> Result<String, ApiError> {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::get_track_path_by_id(&conn, id)?
            .ok_or_else(|| ApiError::not_found(format!("Track {id} not found")))
    })() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(track_id = id, "stream: track not found");
            return e.into_response();
        }
    };

    let needs_transcode = muorg_core::metadata::needs_transcode(&track_path);
    let start_secs = params.start.unwrap_or(0.0).max(0.0);

    if let Some((remote, key)) = state.remotes.resolve(&track_path) {
        return stream_remote(&state, id, remote, key, needs_transcode, start_secs, &req_headers).await;
    }

    // Shared validators: file mtime is the natural cache key
    let mtime = crate::routes::util::file_mtime(std::path::Path::new(&track_path));
    let etag = format!(
        "\"stream-{id}-{}\"",
        mtime.map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).unwrap_or(0)
    );
    if let Some(resp) = crate::routes::util::check_not_modified(&etag, mtime, &req_headers) {
        return resp;
    }

    if needs_transcode {
        // Serve the FLAC/WAV track as a seekable MP3: transcode once (cache by
        // track id + mtime), then reply with Content-Length + ranges exactly
        // like the MP3 branch. A length-less live chunked stream would make the
        // browser treat the track as a live stream and desync on buffer stalls.
        let mtime = crate::routes::util::file_mtime(std::path::Path::new(&track_path));
        let mtime_secs = mtime
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let etag = format!("\"stream-{id}-{mtime_secs}\"");
        if let Some(resp) = crate::routes::util::check_not_modified(&etag, mtime, &req_headers) {
            return resp;
        }

        let cfg = state.transcoding_config.clone();
        let cached = state.transcode_cache.get(id, mtime_secs);
        let bytes = match cached {
            Some(b) => b,
            None => match transcode_local(&cfg, &track_path).await {
                Ok(b) => {
                    state.transcode_cache.insert(id, mtime_secs, b.clone());
                    b
                }
                Err(e) => {
                    tracing::error!(track_id = id, "transcode failed: {e}");
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
            },
        };

        serve_transcoded_audio(&bytes, start_secs, &etag, mtime, &cfg, &req_headers)
    } else {
        let range_header = req_headers.get("range").and_then(|v| v.to_str().ok()).map(str::to_owned);
        tracing::info!(track_id = id, path = %track_path, range = ?range_header, "stream mp3");
        match tokio::fs::read(&track_path).await {
            Ok(data) => {
                let total = data.len() as u64;
                let range = range_header
                    .as_deref()
                    .and_then(|r| parse_range(r, total));

                let mut headers = HeaderMap::new();
                headers.insert("Content-Type", "audio/mpeg".parse().unwrap());
                headers.insert("Accept-Ranges", "bytes".parse().unwrap());
                headers.insert("Cache-Control", "no-cache".parse().unwrap());
                headers.insert("Vary", "Accept-Encoding".parse().unwrap());
                headers.insert("ETag", etag.parse().unwrap());
                if let Some(m) = mtime {
                    headers.insert("Last-Modified", crate::routes::util::http_date(m).parse().unwrap());
                }

                if let Some(r) = range {
                    let body = data[r.start as usize..=r.end as usize].to_vec();
                    headers.insert("Content-Range", format!("bytes {}-{}/{}", r.start, r.end, total).parse().unwrap());
                    headers.insert("Content-Length", body.len().to_string().parse().unwrap());
                    (StatusCode::PARTIAL_CONTENT, headers, body).into_response()
                } else {
                    headers.insert("Content-Length", total.to_string().parse().unwrap());
                    (StatusCode::OK, headers, data).into_response()
                }
            }
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        }
    }
}

// GET /castproxy/{token}  (no Bearer auth — token in path, like /stream)
/// Proxies audio bytes from an upstream URL — the online server's tokenized
/// `/stream/{token}/{id}` — so a cast device on the LAN can play a track that
/// only exists on the remote server. Range requests are forwarded upstream;
/// the upstream status (200/206) and range headers pass through unchanged.
#[utoipa::path(
    get,
    path = "/castproxy/{token}",
    tag = "Stream",
    params(("token" = String, Path, description = "Token minted by `/api/cast/play` for an upstream `source_url`")),
    responses(
        (status = 200, description = "Proxied audio bytes", content_type = "audio/mpeg"),
        (status = 206, description = "Partial content for a ranged request"),
        (status = 401, description = "Missing, expired or wrong token"),
        (status = 502, description = "Upstream fetch failed"),
    ),
)]
pub async fn proxy_audio(
    Path(token): Path<String>,
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
) -> Response {
    let source_url = match state.proxy_sources.get(&token) {
        Some(u) => u,
        None => {
            tracing::warn!("castproxy: invalid token");
            return StatusCode::UNAUTHORIZED.into_response();
        }
    };
    // The token is bearer-style, so this route must never become a reader for
    // non-HTTP schemes (file://, gopher://, …).
    match reqwest::Url::parse(&source_url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") => {}
        _ => {
            tracing::warn!("castproxy: refusing non-http(s) source_url");
            return StatusCode::BAD_REQUEST.into_response();
        }
    }
    let client = reqwest::Client::new();
    let mut req = client.get(&source_url);
    if let Some(range) = req_headers.get("range").and_then(|v| v.to_str().ok()) {
        req = req.header(reqwest::header::RANGE, range);
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "castproxy: upstream fetch failed");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    let upstream_status = resp.status();
    let mut headers = HeaderMap::new();
    for name in [
        reqwest::header::CONTENT_TYPE,
        reqwest::header::CONTENT_LENGTH,
        reqwest::header::CONTENT_RANGE,
        reqwest::header::ACCEPT_RANGES,
    ] {
        if let Some(v) = resp.headers().get(&name) {
            headers.insert(name, v.clone());
        }
    }
    if headers.get(reqwest::header::CONTENT_TYPE).is_none() {
        headers.insert(reqwest::header::CONTENT_TYPE, "audio/mpeg".parse().unwrap());
    }
    headers.insert(reqwest::header::ACCEPT_RANGES, "bytes".parse().unwrap());
    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(error = %e, "castproxy: upstream body read failed");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    tracing::info!(bytes = bytes.len(), upstream = %upstream_status, "castproxy: served");
    let status = if upstream_status == reqwest::StatusCode::PARTIAL_CONTENT {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    (status, headers, bytes).into_response()
}

// GET /stream/flac/{token}/{id}  (no Bearer auth — same short-lived token as /stream)
/// The track's original FLAC bytes, served 1:1 with `audio/flac` and byte
/// ranges, so clients get the lossless file and can seek natively. Only
/// available when the track is a FLAC and `[transcoding] downgrade_flac_to_mp3`
/// is not set — otherwise 404, and clients fall back to the transcoded
/// `/stream/{token}/{id}`. Requestors whose user agent cannot decode FLAC
/// (Safari, and every iOS browser since they are all WebKit) are transparently
/// served the MP3 transcode instead.
#[utoipa::path(
    get,
    path = "/stream/flac/{token}/{id}",
    tag = "Stream",
    params(
        ("token" = String, Path, description = "Short-lived token from `/api/tracks/{id}/stream-token`"),
        ("id" = i64, Path, description = "Track id"),
    ),
    responses(
        (status = 200, description = "Original FLAC bytes", content_type = "audio/flac"),
        (status = 206, description = "Partial content for a ranged request"),
        (status = 401, description = "Missing, expired or wrong token"),
        (status = 404, description = "Downgrade enabled or track is not a FLAC"),
    ),
)]
pub async fn stream_audio_flac(
    path: Path<(String, i64)>,
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
) -> Response {
    let downgrade = state.transcoding_config.downgrade_flac_to_mp3;
    stream_lossless_passthrough(path, State(state), req_headers, "flac", "audio/flac", downgrade, true).await
}

// GET /stream/wav/{token}/{id}  (no Bearer auth — same short-lived token as /stream)
/// The track's original WAV bytes, served 1:1 with `audio/wav` and byte ranges.
/// Only available when the track is a WAV and `[transcoding]
/// downgrade_wav_to_mp3` is not set — otherwise 404, and clients fall back to
/// the transcoded `/stream/{token}/{id}`. Every browser decodes WAV natively,
/// so no user-agent fallback is needed.
#[utoipa::path(
    get,
    path = "/stream/wav/{token}/{id}",
    tag = "Stream",
    params(
        ("token" = String, Path, description = "Short-lived token from `/api/tracks/{id}/stream-token`"),
        ("id" = i64, Path, description = "Track id"),
    ),
    responses(
        (status = 200, description = "Original WAV bytes", content_type = "audio/wav"),
        (status = 206, description = "Partial content for a ranged request"),
        (status = 401, description = "Missing, expired or wrong token"),
        (status = 404, description = "Downgrade enabled or track is not a WAV"),
    ),
)]
pub async fn stream_audio_wav(
    path: Path<(String, i64)>,
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
) -> Response {
    let downgrade = state.transcoding_config.downgrade_wav_to_mp3;
    stream_lossless_passthrough(path, State(state), req_headers, "wav", "audio/wav", downgrade, false).await
}

/// Shared body of the `/stream/flac/...` and `/stream/wav/...` passthrough
/// endpoints: serve the track's original bytes 1:1 when it has extension
/// `ext`, unless `downgrade` is set. `ua_fallback` (FLAC only) reroutes user
/// agents that cannot decode the format to the MP3 transcode.
async fn stream_lossless_passthrough(
    Path((token, id)): Path<(String, i64)>,
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
    ext: &str,
    content_type: &str,
    downgrade: bool,
    ua_fallback: bool,
) -> Response {
    if !state.tokens.validate(&token, id) {
        tracing::warn!(track_id = id, "stream/{ext}: invalid token");
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if downgrade {
        return StatusCode::NOT_FOUND.into_response();
    }

    let track_path = match (|| -> Result<String, ApiError> {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        muorg_core::catalog::get_track_path_by_id(&conn, id)?
            .ok_or_else(|| ApiError::not_found(format!("Track {id} not found")))
    })() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(track_id = id, "stream/{ext}: track not found");
            return e.into_response();
        }
    };

    let matches_ext = std::path::Path::new(&track_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case(ext))
        .unwrap_or(false);
    if !matches_ext {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Safari and all iOS browsers cannot decode FLAC in an <audio> element —
    // serve them the MP3 transcode instead of bytes they cannot play.
    if ua_fallback {
        let ua = req_headers
            .get("user-agent")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if ua_cannot_decode_flac(ua) {
            tracing::info!(track_id = id, ua, "stream/{ext}: user agent cannot decode {ext}, serving MP3 transcode");
            return stream_audio(
                Path((token, id)),
                Query(StreamQuery { start: None }),
                State(state),
                req_headers,
            )
            .await;
        }
    }

    if let Some((remote, key)) = state.remotes.resolve(&track_path) {
        return stream_lossless_remote(id, remote, key, &req_headers, ext, content_type).await;
    }

    let mtime = crate::routes::util::file_mtime(std::path::Path::new(&track_path));
    let etag = format!(
        "\"{ext}-{id}-{}\"",
        mtime.map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).unwrap_or(0)
    );
    if let Some(resp) = crate::routes::util::check_not_modified(&etag, mtime, &req_headers) {
        return resp;
    }

    let range_header = req_headers.get("range").and_then(|v| v.to_str().ok()).map(str::to_owned);
    tracing::info!(track_id = id, path = %track_path, range = ?range_header, "stream-{ext}-passthrough");
    match tokio::fs::read(&track_path).await {
        Ok(data) => {
            let total = data.len() as u64;
            let range = range_header
                .as_deref()
                .and_then(|r| parse_range(r, total));

            let mut headers = HeaderMap::new();
            headers.insert("Content-Type", content_type.parse().unwrap());
            headers.insert("Accept-Ranges", "bytes".parse().unwrap());
            headers.insert("Cache-Control", "no-cache".parse().unwrap());
            headers.insert("Vary", "Accept-Encoding, User-Agent".parse().unwrap());
            headers.insert("ETag", etag.parse().unwrap());
            if let Some(m) = mtime {
                headers.insert("Last-Modified", crate::routes::util::http_date(m).parse().unwrap());
            }

            if let Some(r) = range {
                let body = data[r.start as usize..=r.end as usize].to_vec();
                headers.insert("Content-Range", format!("bytes {}-{}/{}", r.start, r.end, total).parse().unwrap());
                headers.insert("Content-Length", body.len().to_string().parse().unwrap());
                (StatusCode::PARTIAL_CONTENT, headers, body).into_response()
            } else {
                headers.insert("Content-Length", total.to_string().parse().unwrap());
                (StatusCode::OK, headers, data).into_response()
            }
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Streams a lossless (FLAC/WAV) object from object storage 1:1: a client
/// `Range` becomes a ranged GET and the byte stream is piped straight through.
async fn stream_lossless_remote(
    id: i64,
    remote: Arc<crate::storage::RemoteStore>,
    key: object_store::path::Path,
    req_headers: &HeaderMap,
    ext: &str,
    content_type: &str,
) -> Response {
    use object_store::{GetOptions, GetRange, ObjectStore, ObjectStoreExt};

    let head = match remote.store.head(&key).await {
        Ok(m) => m,
        Err(e) => return remote_err(id, e),
    };

    let secs = head.last_modified.timestamp().max(0) as u64;
    let mtime = Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs));
    let etag = format!("\"{ext}-{id}-{secs}\"");
    if let Some(resp) = crate::routes::util::check_not_modified(&etag, mtime, req_headers) {
        return resp;
    }

    let mut headers = HeaderMap::new();
    headers.insert("Content-Type", content_type.parse().unwrap());
    headers.insert("Cache-Control", "no-cache".parse().unwrap());
    headers.insert("Vary", "Accept-Encoding, User-Agent".parse().unwrap());
    headers.insert("ETag", etag.parse().unwrap());
    headers.insert("Accept-Ranges", "bytes".parse().unwrap());
    if let Some(m) = mtime {
        headers.insert("Last-Modified", crate::routes::util::http_date(m).parse().unwrap());
    }

    let total = head.size;
    let range = req_headers
        .get("range")
        .and_then(|v| v.to_str().ok())
        .and_then(|r| parse_range(r, total));
    tracing::info!(track_id = id, key = %key, total, range = ?range.as_ref().map(|r| (r.start, r.end)), "stream-remote-{ext}-passthrough");

    let opts = GetOptions {
        range: range.as_ref().map(|r| GetRange::Bounded(r.start..r.end + 1)),
        ..Default::default()
    };
    let res = match remote.store.get_opts(&key, opts).await {
        Ok(r) => r,
        Err(e) => return remote_err(id, e),
    };

    match range {
        Some(r) => {
            headers.insert(
                "Content-Range",
                format!("bytes {}-{}/{}", r.start, r.end, total).parse().unwrap(),
            );
            headers.insert("Content-Length", (r.end - r.start + 1).to_string().parse().unwrap());
            (StatusCode::PARTIAL_CONTENT, headers, Body::from_stream(res.into_stream())).into_response()
        }
        None => {
            headers.insert("Content-Length", total.to_string().parse().unwrap());
            (StatusCode::OK, headers, Body::from_stream(res.into_stream())).into_response()
        }
    }
}

/// Transcodes a local FLAC file to MP3 bytes on a blocking thread.
async fn transcode_local(
    cfg: &TranscodingConfig,
    path: &str,
) -> Result<Arc<Vec<u8>>, Box<dyn std::error::Error + Send + Sync>> {
    let cfg = cfg.clone();
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        transcode::transcode_to_mp3_bytes(transcode::TranscodeSource::LocalPath(path), &cfg)
    })
    .await
    .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?
    .map(Arc::new)
}

/// Serves a cached FLAC transcode as a seekable MP3 file: full bytes with a
/// `Content-Length` (200) or a byte range (206), honouring `?start=` by slicing
/// the buffer to the requested second offset. The browser can then buffer and
/// seek natively, exactly like an MP3 file.
fn serve_transcoded_audio(
    bytes: &[u8],
    start_secs: f32,
    etag: &str,
    mtime: Option<std::time::SystemTime>,
    cfg: &TranscodingConfig,
    req_headers: &HeaderMap,
) -> Response {
    // CBR MP3: frame length (bytes) = 144 * bitrate_bps / sample_rate.
    let bitrate_bps = cfg.bitrate as u64 * 1000;
    let frame_bytes = (144u64 * bitrate_bps / cfg.sample_rate as u64).max(1);
    let bytes_per_sec = bitrate_bps / 8;
    let mut start_byte = if start_secs > 0.0 {
        (start_secs as u64 * bytes_per_sec).min(bytes.len().saturating_sub(1) as u64)
    } else {
        0
    };
    // Align to a frame boundary so the decoder syncs cleanly.
    if start_byte > 0 {
        start_byte = (start_byte / frame_bytes) * frame_bytes;
    }
    let data = &bytes[start_byte as usize..];
    let total = data.len() as u64;

    let range_header = req_headers.get("range").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let range = range_header.as_deref().and_then(|r| parse_range(r, total));

    let mut headers = HeaderMap::new();
    headers.insert("Content-Type", "audio/mpeg".parse().unwrap());
    headers.insert("Accept-Ranges", "bytes".parse().unwrap());
    headers.insert("Cache-Control", "no-cache".parse().unwrap());
    headers.insert("Vary", "Accept-Encoding".parse().unwrap());
    headers.insert("ETag", format!("{etag}-{}", start_byte).parse().unwrap());
    if let Some(m) = mtime {
        headers.insert("Last-Modified", crate::routes::util::http_date(m).parse().unwrap());
    }

    if let Some(r) = range {
        let body = data[r.start as usize..=r.end as usize].to_vec();
        headers.insert("Content-Range", format!("bytes {}-{}/{}", r.start, r.end, total).parse().unwrap());
        headers.insert("Content-Length", body.len().to_string().parse().unwrap());
        (StatusCode::PARTIAL_CONTENT, headers, body).into_response()
    } else {
        headers.insert("Content-Length", total.to_string().parse().unwrap());
        (StatusCode::OK, headers, data.to_vec()).into_response()
    }
}

/// Streams a track that lives in object storage.
///
/// A client `Range` becomes a ranged GET and the object-store byte stream is
/// piped straight through, so seeking never pulls more than the requested slice.
async fn stream_remote(
    state: &Arc<AppState>,
    id: i64,
    remote: Arc<crate::storage::RemoteStore>,
    key: object_store::path::Path,
    needs_transcode: bool,
    start_secs: f32,
    req_headers: &HeaderMap,
) -> Response {
    use object_store::{GetOptions, GetRange, ObjectStore, ObjectStoreExt};

    let head = match remote.store.head(&key).await {
        Ok(m) => m,
        Err(e) => return remote_err(id, e),
    };

    // Same validator shape as the local branch so client caches are unaffected.
    let secs = head.last_modified.timestamp().max(0) as u64;
    let mtime = Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs));
    let etag = format!("\"stream-{id}-{secs}\"");
    if let Some(resp) = crate::routes::util::check_not_modified(&etag, mtime, req_headers) {
        return resp;
    }

    let mut headers = HeaderMap::new();
    headers.insert("Content-Type", "audio/mpeg".parse().unwrap());
    headers.insert("Cache-Control", "no-cache".parse().unwrap());
    headers.insert("Vary", "Accept-Encoding".parse().unwrap());
    headers.insert("ETag", etag.parse().unwrap());
    if let Some(m) = mtime {
        headers.insert("Last-Modified", crate::routes::util::http_date(m).parse().unwrap());
    }

    if needs_transcode {
        // Same seekable-file treatment as the local transcode branch: transcode once
        // and serve the cached MP3 bytes with Content-Length + ranges.
        let cfg = state.transcoding_config.clone();
        let cached = state.transcode_cache.get(id, secs);
        let bytes = match cached {
            Some(b) => b,
            None => {
                let handle = tokio::runtime::Handle::current();
                let store = remote.store.clone();
                let size = head.size;
                let key = key.clone();
                let cfg_for_task = cfg.clone();
                match tokio::task::spawn_blocking(move || {
                    let src = crate::storage::reader::RemoteReader::new(store, key, size, handle);
                    transcode::transcode_to_mp3_bytes(
                        transcode::TranscodeSource::Remote(Box::new(src)),
                        &cfg_for_task,
                    )
                })
                .await
                {
                    Ok(Ok(b)) => {
                        let arc = Arc::new(b);
                        state.transcode_cache.insert(id, secs, arc.clone());
                        arc
                    }
                    Ok(Err(e)) => {
                        tracing::error!(track_id = id, "remote transcode failed: {e}");
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                    Err(e) => {
                        tracing::error!(track_id = id, "remote transcode task failed: {e}");
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                }
            }
        };
        return serve_transcoded_audio(&bytes, start_secs, &etag, mtime, &cfg, req_headers);
    }

    let total = head.size;
    let range = req_headers
        .get("range")
        .and_then(|v| v.to_str().ok())
        .and_then(|r| parse_range(r, total));
    tracing::info!(track_id = id, key = %key, total, range = ?range.as_ref().map(|r| (r.start, r.end)), "stream remote mp3");

    headers.insert("Accept-Ranges", "bytes".parse().unwrap());
    let opts = GetOptions {
        range: range.as_ref().map(|r| GetRange::Bounded(r.start..r.end + 1)),
        ..Default::default()
    };
    let res = match remote.store.get_opts(&key, opts).await {
        Ok(r) => r,
        Err(e) => return remote_err(id, e),
    };

    match range {
        Some(r) => {
            headers.insert(
                "Content-Range",
                format!("bytes {}-{}/{}", r.start, r.end, total).parse().unwrap(),
            );
            headers.insert("Content-Length", (r.end - r.start + 1).to_string().parse().unwrap());
            (StatusCode::PARTIAL_CONTENT, headers, Body::from_stream(res.into_stream())).into_response()
        }
        None => {
            headers.insert("Content-Length", total.to_string().parse().unwrap());
            (StatusCode::OK, headers, Body::from_stream(res.into_stream())).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ua_cannot_decode_flac;

    #[test]
    fn safari_and_ios_user_agents_cannot_decode_flac() {
        assert!(ua_cannot_decode_flac(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"
        ));
        assert!(ua_cannot_decode_flac(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"
        ));
        // Chrome on iOS is still WebKit — no FLAC decode.
        assert!(ua_cannot_decode_flac(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/131.0.6778.73 Mobile/15E148 Safari/604.1"
        ));
    }

    #[test]
    fn chrome_edge_firefox_and_android_can_decode_flac() {
        assert!(!ua_cannot_decode_flac(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
        ));
        assert!(!ua_cannot_decode_flac(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0"
        ));
        assert!(!ua_cannot_decode_flac(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0"
        ));
        assert!(!ua_cannot_decode_flac(
            "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
        ));
        assert!(!ua_cannot_decode_flac(""));
    }
}
