use axum::{
    extract::{Path, State},
    Json,
};
use muorg_core::catalog::{
    plan_duplicate_resolution, resolve_duplicate as merge_duplicate, unarchive_track, CatalogTrack,
    DuplicateFieldChoice, DuplicateFileWrite, DuplicateRatingChoice, DuplicateResolveError,
    DuplicateResolveResponse,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::routes::dto::ErrorResponse;
use crate::routes::{tracks, ApiError};
use crate::state::AppState;

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct DuplicateResolveBody {
    /// Live track that remains in the library.
    pub keeper_id: i64,
    /// Live duplicate that will be archived, never file-deleted.
    pub duplicate_id: i64,
    /// Metadata field name -> `keeper` or `duplicate`. Missing fields stay with
    /// the keeper; unknown fields are rejected.
    #[serde(default)]
    pub field_choices: BTreeMap<String, DuplicateFieldChoice>,
    /// `max` (the default), `keeper`, `duplicate`, or `clear`.
    pub rating_choice: Option<DuplicateRatingChoice>,
    /// Passed through to the existing local/remote metadata writer.
    pub backup_before_write: Option<bool>,
}

fn map_resolve_error(error: DuplicateResolveError) -> ApiError {
    match error {
        DuplicateResolveError::NotFound(_) => ApiError::not_found(error),
        DuplicateResolveError::NotDuplicate | DuplicateResolveError::InvalidChoice(_) => {
            ApiError::bad_request(error)
        }
        DuplicateResolveError::Conflict(_) => ApiError::conflict(error),
        DuplicateResolveError::Database(message) => ApiError::from(message),
    }
}

/// Resolve one genuine normalized artist+album+title duplicate pair.
///
/// Chosen tags are written to the keeper first, reusing the existing local and
/// remote metadata writer. The complete catalog merge then runs in one DB
/// transaction and archives the loser by setting both `archived_at` and
/// `deleted_at`; the file stays at its current path and is hidden from normal
/// library reads. GC and purge-deleted explicitly exclude archived rows.
///
/// Partial-failure contract: a file-write error aborts before the merge; apart
/// from an optional backup record created by the existing writer, no track,
/// history or playlist changes are made. If post-write hashing or the subsequent
/// transaction fails or detects a concurrent edit, the merge rolls back
/// completely—no archive, delete, counter/history/playlist move—but the keeper's
/// file may already contain the chosen tags. A later scan can reconcile those
/// tags. No file is moved or deleted in either case.
#[utoipa::path(
    post,
    path = "/api/tracks/duplicates/resolve",
    tag = "Tracks",
    operation_id = "resolveDuplicate",
    request_body = DuplicateResolveBody,
    responses(
        (status = 200, description = "Updated keeper and archived loser", body = DuplicateResolveResponse),
        (status = 400, description = "Not a genuine duplicate pair or invalid field choice", body = ErrorResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "Either track is missing or no longer live", body = ErrorResponse),
        (status = 409, description = "A track changed during the resolve", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn resolve_duplicate(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DuplicateResolveBody>,
) -> Result<Json<DuplicateResolveResponse>, ApiError> {
    // Serialize with file moves. The DB revalidation in the transaction also
    // protects against metadata edits and scans that do not take this lock.
    let _move_guard = state.rename_lock.lock().await;
    let plan = {
        let conn = state.catalog.db.lock().map_err(|error| error.to_string())?;
        plan_duplicate_resolution(
            &conn,
            body.keeper_id,
            body.duplicate_id,
            &body.field_choices,
            body.rating_choice.unwrap_or_default(),
        )
        .map_err(map_resolve_error)?
    };

    let has_metadata_changes = plan.has_metadata_changes();
    let remote_write = if has_metadata_changes {
        tracks::write_track_metadata(
            &state,
            &plan.keeper.path,
            &plan.metadata,
            body.backup_before_write.unwrap_or(false),
        )
        .await?
    } else {
        None
    };
    let file_write = match remote_write {
        Some(write) => DuplicateFileWrite {
            mtime_secs: Some(write.new_mtime),
            content_hash: write.new_hash,
        },
        None if has_metadata_changes => {
            let path = plan.keeper.path.clone();
            tokio::task::spawn_blocking(move || {
                let hash = muorg_core::catalog::compute_content_hash(std::path::Path::new(&path))?;
                let mtime_secs = std::fs::metadata(&path)
                    .ok()
                    .and_then(|metadata| metadata.modified().ok())
                    .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs() as i64);
                Ok::<DuplicateFileWrite, String>(DuplicateFileWrite {
                    mtime_secs,
                    content_hash: Some(hash),
                })
            })
            .await
            .map_err(|error| error.to_string())?
            .map_err(ApiError::from)?
        }
        None => DuplicateFileWrite::default(),
    };

    let response = {
        let conn = state.catalog.db.lock().map_err(|error| error.to_string())?;
        merge_duplicate(&conn, &plan, &file_write).map_err(map_resolve_error)?
    };
    state.cover_cache.invalidate(body.keeper_id);
    state.cover_cache.invalidate(body.duplicate_id);
    Ok(Json(response))
}

/// Make an archived duplicate visible again without moving its file. History
/// merged into the keeper stays there; play counters are rebuilt from any raw
/// rows still pointing at this row.
#[utoipa::path(
    post,
    path = "/api/tracks/{id}/unarchive",
    tag = "Tracks",
    operation_id = "unarchiveTrack",
    params(("id" = i64, Path, description = "Archived track id")),
    responses(
        (status = 200, description = "Restored live track", body = CatalogTrack),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such archived track", body = ErrorResponse),
        (status = 409, description = "Track is not archived or its library root is not active", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn unarchive(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<CatalogTrack>, ApiError> {
    let conn = state.catalog.db.lock().map_err(|error| error.to_string())?;
    let track = unarchive_track(&conn, id).map_err(map_resolve_error)?;
    state.cover_cache.invalidate(id);
    Ok(Json(track))
}
