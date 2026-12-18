//! Opt-in cross-device Continue Listening (latest writer per profile).

use axum::{
    extract::{Query, State},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::routes::dto::{ErrorResponse, OkResponse};
use crate::routes::ApiError;
use crate::state::AppState;
use muorg_core::catalog::{PlaybackState, PlaybackStateError, PlaybackStateInput};

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct DeletePlaybackStateBody {
    /// Listening profile; omitted means the default profile (1).
    pub profile_id: Option<i64>,
    /// Only the device that owns the current row may delete it.
    pub device_id: String,
}

#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct PlaybackStateQuery {
    /// Listening profile; omitted means the default profile (1).
    pub profile_id: Option<i64>,
}

fn playback_error(error: PlaybackStateError) -> ApiError {
    match error {
        PlaybackStateError::ProfileNotFound(_) | PlaybackStateError::TrackNotFound(_) => {
            ApiError::not_found(error.to_string())
        }
        PlaybackStateError::Invalid(_) => ApiError::bad_request(error.to_string()),
        PlaybackStateError::Storage(message) => ApiError::from(message),
    }
}

/// Publish the latest playback state for a profile. The server stamps and
/// monotonically orders writes; device clocks are never trusted.
#[utoipa::path(
    put,
    path = "/api/playback/state",
    tag = "Playback",
    operation_id = "put_playback_state",
    request_body = PlaybackStateInput,
    responses(
        (status = 200, description = "Published state with unknown queue ids filtered", body = PlaybackState),
        (status = 400, description = "Invalid device, position, queue or index", body = ErrorResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "Unknown profile or non-live current track", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn put_state(
    State(state): State<Arc<AppState>>,
    Json(input): Json<PlaybackStateInput>,
) -> Result<Json<PlaybackState>, ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::put_playback_state(&conn, &input).map_err(playback_error)?;
    // Use the read path for the response too, so PUT and GET have exactly the
    // same live-queue filtering and index remapping semantics.
    muorg_core::catalog::get_playback_state(&conn, input.profile_id)
        .map_err(playback_error)?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("Current track is no longer live"))
}

/// Fetch the latest state for a profile, or `null` when none is resumable.
#[utoipa::path(
    get,
    path = "/api/playback/state",
    tag = "Playback",
    operation_id = "get_playback_state",
    params(PlaybackStateQuery),
    responses(
        (status = 200, description = "Latest state, or null when none exists", body = Option<PlaybackState>),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "Unknown profile", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn get_state(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PlaybackStateQuery>,
) -> Result<Json<Option<PlaybackState>>, ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    Ok(Json(
        muorg_core::catalog::get_playback_state(&conn, query.profile_id.unwrap_or(1))
            .map_err(playback_error)?,
    ))
}

/// Clear state only if the current row is owned by the calling device. A late
/// opt-out from device A therefore cannot erase device B's newer state.
#[utoipa::path(
    delete,
    path = "/api/playback/state",
    tag = "Playback",
    operation_id = "delete_playback_state",
    request_body = DeletePlaybackStateBody,
    responses(
        (status = 200, description = "Device-owned state cleared, or already absent", body = OkResponse),
        (status = 400, description = "Invalid device id", body = ErrorResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "Unknown profile", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn delete_state(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DeletePlaybackStateBody>,
) -> Result<Json<OkResponse>, ApiError> {
    let device_id = body.device_id.trim();
    if device_id.is_empty() || device_id.chars().count() > 128 {
        return Err(ApiError::bad_request(
            "device_id must be 1 to 128 characters",
        ));
    }
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    muorg_core::catalog::delete_playback_state(&conn, body.profile_id.unwrap_or(1), device_id)
        .map_err(playback_error)?;
    Ok(Json(OkResponse::new()))
}
