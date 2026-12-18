//! Server-backed, reversible Smart Transform batches.
//!
//! Apply and rollback hold the same tokio mutex as legacy rename for their
//! complete check -> move -> catalog-update sections. Interrupted manifests
//! are reconciled from current catalog paths plus local/remote storage evidence
//! on list/detail and before new batch work. Storage I/O happens outside database
//! transactions, making recovery deterministic without hiding divergent outcomes.

use axum::{
    extract::{Path, State},
    Json,
};
use muorg_core::catalog::{
    self, NewSmartTransformManifestEntry, SmartTransformEntryStatus, SmartTransformManifestDetail,
    SmartTransformManifestEntry, SmartTransformManifestStatus, SmartTransformManifestSummary,
    SmartTransformStorageEvidence,
};
use object_store::{path::Path as ObjectPath, ObjectStoreExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::routes::dto::ErrorResponse;
use crate::routes::tracks::rename_track_locked;
use crate::routes::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SmartTransformItem {
    pub track_id: i64,
    pub new_path: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SmartTransformRequest {
    pub items: Vec<SmartTransformItem>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SmartTransformDiffItem {
    pub track_id: i64,
    pub old_path: String,
    pub new_path: String,
    pub status: SmartTransformEntryStatus,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SmartTransformDryRunResponse {
    pub items: Vec<SmartTransformDiffItem>,
}

#[derive(Clone)]
struct TrackLocation {
    id: i64,
    path: String,
    root_path: String,
}

struct EvaluatedMove {
    item: SmartTransformDiffItem,
    root_path: String,
}

struct RollbackCandidate {
    entry: SmartTransformManifestEntry,
    evaluated: EvaluatedMove,
}

enum StoreLocation {
    Local(PathBuf),
    Remote(Arc<crate::storage::RemoteStore>, ObjectPath),
}

fn locate(state: &AppState, value: &str) -> Result<StoreLocation, String> {
    if crate::storage::is_remote_uri(value) {
        let (remote, key) = state
            .remotes
            .resolve(value)
            .ok_or_else(|| format!("Remote storage is not configured for {value}"))?;
        Ok(StoreLocation::Remote(remote, key))
    } else {
        Ok(StoreLocation::Local(PathBuf::from(value)))
    }
}

fn same_backend(old: &StoreLocation, new: &StoreLocation) -> Result<(), String> {
    match (old, new) {
        (StoreLocation::Local(_), StoreLocation::Local(_)) => Ok(()),
        (StoreLocation::Remote(old_remote, _), StoreLocation::Remote(new_remote, _))
            if old_remote.name == new_remote.name =>
        {
            Ok(())
        }
        _ => Err("Cannot move a track between storage backends".to_string()),
    }
}

/// Storage errors are never interpreted as a missing destination.
async fn location_exists(location: &StoreLocation) -> Result<bool, String> {
    match location {
        StoreLocation::Local(path) => match std::fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.to_string()),
        },
        StoreLocation::Remote(remote, key) => match remote.store.head(key).await {
            Ok(_) => Ok(true),
            Err(object_store::Error::NotFound { .. }) => Ok(false),
            Err(e) => Err(e.to_string()),
        },
    }
}

async fn inspect_path(state: &AppState, value: &str) -> Result<bool, String> {
    let location = locate(state, value)?;
    location_exists(&location).await
}

/// Gather recovery evidence without holding the catalog mutex or a transaction.
/// Any inspection error makes the evidence unknown; it is never treated as a
/// missing path, which could otherwise authorize a destructive direction.
async fn storage_evidence(
    state: &AppState,
    old_path: &str,
    new_path: &str,
) -> SmartTransformStorageEvidence {
    let old = inspect_path(state, old_path).await;
    let new = inspect_path(state, new_path).await;
    match (old, new) {
        (Ok(true), Ok(false)) => SmartTransformStorageEvidence::OldPathOnly,
        (Ok(false), Ok(true)) => SmartTransformStorageEvidence::NewPathOnly,
        (Ok(true), Ok(true)) => SmartTransformStorageEvidence::BothPaths,
        (Ok(false), Ok(false)) => SmartTransformStorageEvidence::NoPaths,
        (Err(old_error), Err(new_error)) => SmartTransformStorageEvidence::Unknown(format!(
            "old_path inspection failed: {old_error}; new_path inspection failed: {new_error}"
        )),
        (Err(error), Ok(_)) => {
            SmartTransformStorageEvidence::Unknown(format!("old_path inspection failed: {error}"))
        }
        (Ok(_), Err(error)) => {
            SmartTransformStorageEvidence::Unknown(format!("new_path inspection failed: {error}"))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn diff_item(
    track_id: i64,
    old_path: &str,
    root_path: &str,
    new_path: &str,
    status: SmartTransformEntryStatus,
    detail: Option<String>,
) -> EvaluatedMove {
    EvaluatedMove {
        item: SmartTransformDiffItem {
            track_id,
            old_path: old_path.to_string(),
            new_path: new_path.to_string(),
            status,
            detail,
        },
        root_path: root_path.to_string(),
    }
}

async fn evaluate_move(
    state: &AppState,
    track: &TrackLocation,
    expected_current_path: Option<&str>,
    new_path: &str,
    duplicate: bool,
    storage: Option<&SmartTransformStorageEvidence>,
    unconfirmed_source: bool,
) -> Result<EvaluatedMove, ApiError> {
    let track_id = track.id;
    let current_path = track.path.as_str();
    if let Some(expected) = expected_current_path {
        if current_path != expected {
            let (status, detail) = if let Some(evidence) = storage {
                (
                    SmartTransformEntryStatus::Unconfirmed,
                    format!(
                        "Catalog/storage direction unconfirmed: catalog is at {current_path}, manifest expected {expected}; {}",
                        evidence.description()
                    ),
                )
            } else {
                (
                    SmartTransformEntryStatus::SourceMissing,
                    format!("Track {track_id} is no longer at the manifest path {expected}"),
                )
            };
            return Ok(diff_item(
                track_id,
                current_path,
                &track.root_path,
                new_path,
                status,
                Some(detail),
            ));
        }
    }

    // Containment precedes filesystem/network probes and is repeated inside
    // rename_track_locked immediately before the move.
    if let Err(error) =
        crate::storage::path_safety::ensure_within_root(&track.root_path, current_path, new_path)
    {
        return Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::OutsideRoot,
            Some(error),
        ));
    }

    if unconfirmed_source {
        match storage {
            Some(SmartTransformStorageEvidence::NewPathOnly) => {}
            Some(evidence) => {
                return Ok(diff_item(
                    track_id,
                    current_path,
                    &track.root_path,
                    new_path,
                    SmartTransformEntryStatus::Unconfirmed,
                    Some(format!(
                        "Rollback source is not confirmed at new_path; {}",
                        evidence.description()
                    )),
                ));
            }
            None => {
                return Ok(diff_item(
                    track_id,
                    current_path,
                    &track.root_path,
                    new_path,
                    SmartTransformEntryStatus::Unconfirmed,
                    Some("Rollback source has no storage evidence".to_string()),
                ));
            }
        }
    }

    if current_path == new_path {
        return Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::Noop,
            Some("Source and destination are identical".to_string()),
        ));
    }
    if duplicate {
        return Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::Duplicate,
            Some("Another item targets this track or destination".to_string()),
        ));
    }

    let old_location = match locate(state, current_path) {
        Ok(location) => location,
        Err(error) => {
            return Ok(diff_item(
                track_id,
                current_path,
                &track.root_path,
                new_path,
                SmartTransformEntryStatus::Error,
                Some(error),
            ));
        }
    };
    let new_location = match locate(state, new_path) {
        Ok(location) => location,
        Err(error) => {
            return Ok(diff_item(
                track_id,
                current_path,
                &track.root_path,
                new_path,
                SmartTransformEntryStatus::Error,
                Some(error),
            ));
        }
    };
    if let Err(error) = same_backend(&old_location, &new_location) {
        return Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::Error,
            Some(error),
        ));
    }

    match location_exists(&old_location).await {
        Ok(true) => {}
        Ok(false) => {
            return Ok(diff_item(
                track_id,
                current_path,
                &track.root_path,
                new_path,
                SmartTransformEntryStatus::SourceMissing,
                Some(format!("Source does not exist: {current_path}")),
            ));
        }
        Err(error) => {
            return Ok(diff_item(
                track_id,
                current_path,
                &track.root_path,
                new_path,
                SmartTransformEntryStatus::Error,
                Some(format!("Could not inspect source: {error}")),
            ));
        }
    }

    let owner = {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        catalog::get_track_id_by_path(&conn, new_path)?
    };
    if let Some(owner) = owner {
        return Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::CatalogOwned,
            Some(format!("Destination belongs to track {owner}")),
        ));
    }

    match location_exists(&new_location).await {
        Ok(false) => Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::Ready,
            None,
        )),
        Ok(true) => Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::Exists,
            Some("Destination already exists".to_string()),
        )),
        Err(error) => Ok(diff_item(
            track_id,
            current_path,
            &track.root_path,
            new_path,
            SmartTransformEntryStatus::Error,
            Some(format!("Could not inspect destination: {error}")),
        )),
    }
}

fn duplicate_flags(items: &[SmartTransformItem]) -> Vec<bool> {
    let mut paths: HashMap<&str, usize> = HashMap::new();
    let mut tracks: HashMap<i64, usize> = HashMap::new();
    for item in items {
        *paths.entry(&item.new_path).or_default() += 1;
        *tracks.entry(item.track_id).or_default() += 1;
    }
    items
        .iter()
        .map(|item| {
            paths.get(item.new_path.as_str()).copied().unwrap_or(0) > 1
                || tracks.get(&item.track_id).copied().unwrap_or(0) > 1
        })
        .collect()
}

fn current_tracks(
    state: &AppState,
    items: &[SmartTransformItem],
) -> Result<Vec<Option<TrackLocation>>, ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    items
        .iter()
        .map(|item| {
            Ok(
                catalog::get_track_path_and_root_by_id(&conn, item.track_id)?.map(
                    |(path, root_path)| TrackLocation {
                        id: item.track_id,
                        path,
                        root_path,
                    },
                ),
            )
        })
        .collect()
}

async fn evaluate_items(
    state: &AppState,
    items: &[SmartTransformItem],
) -> Result<Vec<EvaluatedMove>, ApiError> {
    let tracks = current_tracks(state, items)?;
    let duplicates = duplicate_flags(items);
    let mut evaluated = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(track) = tracks[index].as_ref() else {
            evaluated.push(diff_item(
                item.track_id,
                "",
                "",
                &item.new_path,
                SmartTransformEntryStatus::SourceMissing,
                Some(format!("Track {} is not in the catalog", item.track_id)),
            ));
            continue;
        };
        evaluated.push(
            evaluate_move(
                state,
                track,
                None,
                &item.new_path,
                duplicates[index],
                None,
                false,
            )
            .await?,
        );
    }
    Ok(evaluated)
}

fn refusal(items: &[EvaluatedMove]) -> ApiError {
    let reasons = items
        .iter()
        .filter(|evaluated| evaluated.item.status != SmartTransformEntryStatus::Ready)
        .map(|evaluated| {
            format!(
                "track {} ({})",
                evaluated.item.track_id,
                evaluated.item.status.as_str()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    ApiError::bad_request(format!(
        "Smart Transform apply refused; no files changed: {reasons}"
    ))
}

fn interrupted_manifest_ids_locked(state: &AppState) -> Result<Vec<i64>, ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id FROM smart_transform_manifests
             WHERE status IN ('applying', 'rolling-back') ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?)
}

async fn gather_manifest_evidence(
    state: &AppState,
    manifest: &SmartTransformManifestDetail,
) -> HashMap<i64, SmartTransformStorageEvidence> {
    let mut evidence = HashMap::new();
    for entry in &manifest.entries {
        evidence.insert(
            entry.id,
            storage_evidence(state, &entry.old_path, &entry.new_path).await,
        );
    }
    evidence
}

/// Caller must hold `rename_lock` so active work is never reconciled as stale.
/// Each catalog read/write lock is short; no lock is held during storage I/O.
async fn reconcile_all_locked(state: &AppState) -> Result<(), ApiError> {
    let ids = interrupted_manifest_ids_locked(state)?;
    let mut evidence = HashMap::new();
    for id in ids {
        let manifest = load_manifest_locked(state, id)?;
        evidence.extend(gather_manifest_evidence(state, &manifest).await);
    }
    let mut conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    catalog::reconcile_smart_transform_manifests(&mut conn, &evidence)?;
    Ok(())
}

async fn reconcile_one_locked(state: &AppState, id: i64) -> Result<(), ApiError> {
    let manifest = load_manifest_locked(state, id)?;
    let evidence = if matches!(
        manifest.status,
        SmartTransformManifestStatus::Applying | SmartTransformManifestStatus::RollingBack
    ) {
        gather_manifest_evidence(state, &manifest).await
    } else {
        HashMap::new()
    };
    let mut conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    catalog::reconcile_smart_transform_manifest(&mut conn, id, &evidence)?;
    Ok(())
}

/// Read without reconciliation; the caller holds `rename_lock` and has already
/// reconciled or finalized the relevant manifest.
fn load_manifest_locked(
    state: &AppState,
    id: i64,
) -> Result<SmartTransformManifestDetail, ApiError> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    catalog::get_smart_transform_manifest(&conn, id)?
        .ok_or_else(|| ApiError::not_found(format!("Smart Transform manifest {id} not found")))
}

async fn finalize_apply_locked(state: &AppState, id: i64) -> Result<(), ApiError> {
    reconcile_one_locked(state, id).await?;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    catalog::finish_smart_transform_apply(&conn, id)?;
    Ok(())
}

async fn finalize_rollback_locked(state: &AppState, id: i64) -> Result<(), ApiError> {
    reconcile_one_locked(state, id).await?;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    catalog::finish_smart_transform_rollback(&conn, id)?;
    Ok(())
}

/// Run finalization on both success and ordinary error exits. If both fail,
/// preserve both messages; lazy reconciliation remains as a second recovery.
fn after_finalization(
    outcome: Result<(), ApiError>,
    finalization: Result<(), ApiError>,
) -> Result<(), ApiError> {
    match outcome {
        Ok(()) => finalization,
        Err(error) => match finalization {
            Ok(()) => Err(error),
            Err(finalization_error) => Err(ApiError::from(format!(
                "{}; finalization also failed: {}",
                error.1, finalization_error.1
            ))),
        },
    }
}

async fn apply_entries_locked(
    state: &AppState,
    manifest_id: i64,
    evaluated: &[EvaluatedMove],
) -> Result<(), ApiError> {
    for evaluated in evaluated {
        let item = &evaluated.item;
        // Write-ahead conservative state: a crash at any point in the move
        // leaves this entry visible to reconciliation and rollback. Clean
        // pre-move errors replace it with `failed`; success confirms it below.
        {
            let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
            catalog::set_smart_transform_entry_status(
                &conn,
                manifest_id,
                item.track_id,
                SmartTransformEntryStatus::Unconfirmed,
                Some("Move outcome unconfirmed; reconciliation is required after an interruption"),
            )?;
        }
        let outcome = rename_track_locked(
            state,
            item.track_id,
            Some(&item.old_path),
            Some(&evaluated.root_path),
            &item.new_path,
            false,
        )
        .await;
        let (status, error) = match outcome {
            Ok(()) => (SmartTransformEntryStatus::Applied, None),
            Err(error) if error.moved_without_catalog => {
                // Conservative recovery: keep the possible move in the
                // rollback set even if its catalog update could not be confirmed.
                (SmartTransformEntryStatus::Unconfirmed, Some(error.api.1))
            }
            Err(error) => (SmartTransformEntryStatus::Failed, Some(error.api.1)),
        };
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        catalog::set_smart_transform_entry_status(
            &conn,
            manifest_id,
            item.track_id,
            status,
            error.as_deref(),
        )?;
    }
    Ok(())
}

// POST /api/tracks/smart-transform/dry-run
/// Inspect a batch without changing files or catalog state.
#[utoipa::path(
    post,
    operation_id = "smart_transform_dry_run",
    path = "/api/tracks/smart-transform/dry-run",
    tag = "Tracks",
    request_body = SmartTransformRequest,
    responses(
        (status = 200, description = "Per-track dry-run diff", body = SmartTransformDryRunResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn dry_run(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SmartTransformRequest>,
) -> Result<Json<SmartTransformDryRunResponse>, ApiError> {
    Ok(Json(SmartTransformDryRunResponse {
        items: evaluate_items(&state, &body.items)
            .await?
            .into_iter()
            .map(|evaluated| evaluated.item)
            .collect(),
    }))
}

// POST /api/tracks/smart-transform/apply
/// Apply a fully ready batch and persist its rename manifest. Any dry-run
/// problem refuses the whole request before the first file move. Finalization
/// is attempted on ordinary error exits; lazy reconciliation covers crashes.
#[utoipa::path(
    post,
    operation_id = "smart_transform_apply",
    path = "/api/tracks/smart-transform/apply",
    tag = "Tracks",
    request_body = SmartTransformRequest,
    responses(
        (status = 200, description = "Persistent manifest with per-entry outcomes", body = SmartTransformManifestDetail),
        (status = 400, description = "Batch is not ready; nothing was moved", body = ErrorResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn apply_batch(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SmartTransformRequest>,
) -> Result<Json<SmartTransformManifestDetail>, ApiError> {
    if body.items.is_empty() {
        return Err(ApiError::bad_request(
            "Smart Transform apply requires at least one item",
        ));
    }
    let _guard = state.rename_lock.lock().await;
    reconcile_all_locked(&state).await?;
    let evaluated = evaluate_items(&state, &body.items).await?;
    if evaluated
        .iter()
        .any(|item| item.item.status != SmartTransformEntryStatus::Ready)
    {
        return Err(refusal(&evaluated));
    }

    let entries: Vec<NewSmartTransformManifestEntry> = evaluated
        .iter()
        .map(|evaluated| NewSmartTransformManifestEntry {
            track_id: evaluated.item.track_id,
            old_path: evaluated.item.old_path.clone(),
            new_path: evaluated.item.new_path.clone(),
        })
        .collect();
    let manifest_id = {
        let mut conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        catalog::create_smart_transform_manifest(&mut conn, &entries)?
    };

    let outcome = apply_entries_locked(&state, manifest_id, &evaluated).await;
    let finalization = finalize_apply_locked(&state, manifest_id).await;
    after_finalization(outcome, finalization)?;
    Ok(Json(load_manifest_locked(&state, manifest_id)?))
}

// GET /api/tracks/smart-transform/manifests
/// Reconcile interrupted work, then list the 100 most recent manifests.
#[utoipa::path(
    get,
    operation_id = "smart_transform_list_manifests",
    path = "/api/tracks/smart-transform/manifests",
    tag = "Tracks",
    responses(
        (status = 200, description = "Recent rename manifests", body = Vec<SmartTransformManifestSummary>),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn list_manifests(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<SmartTransformManifestSummary>>, ApiError> {
    let _guard = state.rename_lock.lock().await;
    reconcile_all_locked(&state).await?;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    Ok(Json(catalog::list_smart_transform_manifests(&conn)?))
}

// GET /api/tracks/smart-transform/manifests/{id}
/// Reconcile interrupted work, then get one manifest and all of its entries.
#[utoipa::path(
    get,
    operation_id = "smart_transform_get_manifest",
    path = "/api/tracks/smart-transform/manifests/{id}",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Manifest id")),
    responses(
        (status = 200, description = "Manifest detail", body = SmartTransformManifestDetail),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such manifest", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn get_manifest(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<SmartTransformManifestDetail>, ApiError> {
    let _guard = state.rename_lock.lock().await;
    reconcile_one_locked(&state, id).await?;
    Ok(Json(load_manifest_locked(&state, id)?))
}

async fn rollback_entries_locked(
    state: &AppState,
    manifest_id: i64,
    candidates: Vec<RollbackCandidate>,
) -> Result<(), ApiError> {
    for candidate in candidates {
        let entry = candidate.entry;
        let evaluated = candidate.evaluated;
        let item = evaluated.item;
        if item.status != SmartTransformEntryStatus::Ready {
            let detail = item
                .detail
                .unwrap_or_else(|| item.status.as_str().to_string());
            let preflight = format!("Rollback preflight {}: {detail}", item.status.as_str());
            let error = match entry.error.as_deref() {
                Some(existing) if existing.contains(&preflight) => existing.to_string(),
                Some(existing) => format!("{existing}; {preflight}"),
                None => preflight,
            };
            let status = if item.status == SmartTransformEntryStatus::Unconfirmed {
                SmartTransformEntryStatus::Unconfirmed
            } else {
                SmartTransformEntryStatus::RollbackFailed
            };
            let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
            catalog::set_smart_transform_entry_status(
                &conn,
                manifest_id,
                entry.track_id,
                status,
                Some(&error),
            )?;
            continue;
        }

        let outcome = rename_track_locked(
            state,
            entry.track_id,
            Some(&entry.new_path),
            Some(&evaluated.root_path),
            &entry.old_path,
            false,
        )
        .await;
        let (status, error) = match outcome {
            Ok(()) => (SmartTransformEntryStatus::RolledBack, None),
            Err(error) => {
                let status = if error.moved_without_catalog {
                    SmartTransformEntryStatus::Unconfirmed
                } else {
                    SmartTransformEntryStatus::RollbackFailed
                };
                let detail = error.api.1;
                let message = match entry.error.as_deref() {
                    Some(existing) if existing.contains(&detail) => existing.to_string(),
                    Some(existing) => format!("{existing}; {detail}"),
                    None => detail,
                };
                (status, Some(message))
            }
        };
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        catalog::set_smart_transform_entry_status(
            &conn,
            manifest_id,
            entry.track_id,
            status,
            error.as_deref(),
        )?;
    }
    Ok(())
}

// POST /api/tracks/smart-transform/manifests/{id}/rollback
/// Reverse the Ready subset of applied entries and explicitly retry unresolved
/// ones when storage confirms the source. Ordinary refusals become
/// rollback-failed; divergent catalog/storage evidence stays unconfirmed with
/// its original error. Neither kind blocks healthy entries. Completed/concurrent
/// rollbacks are refused; interrupted work is reconciled before evaluation.
#[utoipa::path(
    post,
    operation_id = "smart_transform_rollback",
    path = "/api/tracks/smart-transform/manifests/{id}/rollback",
    tag = "Tracks",
    params(("id" = i64, Path, description = "Manifest id")),
    responses(
        (status = 200, description = "Updated manifest after rollback", body = SmartTransformManifestDetail),
        (status = 400, description = "Rollback is complete, active, or has no applied or unconfirmed entries", body = ErrorResponse),
        (status = 401, description = "Missing or invalid API key", body = ErrorResponse),
        (status = 404, description = "No such manifest", body = ErrorResponse),
    ),
    security(("BearerAuth" = [])),
)]
pub async fn rollback_manifest(
    Path(id): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<SmartTransformManifestDetail>, ApiError> {
    let _guard = state.rename_lock.lock().await;
    reconcile_all_locked(&state).await?;
    let manifest = load_manifest_locked(&state, id)?;
    match manifest.status {
        SmartTransformManifestStatus::RolledBack => {
            return Err(ApiError::bad_request(format!(
                "Smart Transform manifest {id} has already been rolled back"
            )));
        }
        SmartTransformManifestStatus::RollingBack => {
            return Err(ApiError::bad_request(format!(
                "Smart Transform manifest {id} is already being rolled back"
            )));
        }
        SmartTransformManifestStatus::Applying => {
            return Err(ApiError::bad_request(format!(
                "Smart Transform manifest {id} is still being applied"
            )));
        }
        _ => {}
    }

    let entries: Vec<_> = manifest
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.status,
                SmartTransformEntryStatus::Applied
                    | SmartTransformEntryStatus::Unconfirmed
                    | SmartTransformEntryStatus::RollbackFailed
            ) || (entry.error.is_some() && entry.status != SmartTransformEntryStatus::Failed)
        })
        .cloned()
        .collect();
    if entries.is_empty() {
        return Err(ApiError::bad_request(format!(
            "Smart Transform manifest {id} has no applied or unconfirmed entries to roll back"
        )));
    }

    let request_items: Vec<SmartTransformItem> = entries
        .iter()
        .map(|entry| SmartTransformItem {
            track_id: entry.track_id,
            new_path: entry.old_path.clone(),
        })
        .collect();
    let tracks = current_tracks(&state, &request_items)?;
    let duplicates = duplicate_flags(&request_items);
    let mut candidates = Vec::with_capacity(entries.len());
    for (index, entry) in entries.into_iter().enumerate() {
        let unconfirmed_source =
            entry.status == SmartTransformEntryStatus::Unconfirmed || entry.error.is_some();
        let evaluated = if let Some(track) = tracks[index].as_ref() {
            // Refuse an unsafe destination before even read-only recovery probes.
            if let Err(error) = crate::storage::path_safety::ensure_within_root(
                &track.root_path,
                &track.path,
                &entry.old_path,
            ) {
                diff_item(
                    entry.track_id,
                    &track.path,
                    &track.root_path,
                    &entry.old_path,
                    SmartTransformEntryStatus::OutsideRoot,
                    Some(error),
                )
            } else {
                let evidence = storage_evidence(&state, &entry.old_path, &entry.new_path).await;
                evaluate_move(
                    &state,
                    track,
                    Some(&entry.new_path),
                    &entry.old_path,
                    duplicates[index],
                    Some(&evidence),
                    unconfirmed_source,
                )
                .await?
            }
        } else {
            let status = if unconfirmed_source {
                SmartTransformEntryStatus::Unconfirmed
            } else {
                SmartTransformEntryStatus::SourceMissing
            };
            let detail = if unconfirmed_source {
                format!(
                    "Track {} is not in the catalog; rollback direction is unconfirmed",
                    entry.track_id
                )
            } else {
                format!("Track {} is not in the catalog", entry.track_id)
            };
            diff_item(
                entry.track_id,
                &entry.new_path,
                "",
                &entry.old_path,
                status,
                Some(detail),
            )
        };
        candidates.push(RollbackCandidate { entry, evaluated });
    }

    // Claim even when no entry is Ready so preflight failures are persisted and
    // finalized as rollback-failed/unconfirmed rather than leaving the manifest active.
    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        if !catalog::begin_smart_transform_rollback(&conn, id, manifest.status)? {
            return Err(ApiError::bad_request(format!(
                "Smart Transform manifest {id} changed before rollback could start"
            )));
        }
    }
    let outcome = rollback_entries_locked(&state, id, candidates).await;
    let finalization = finalize_rollback_locked(&state, id).await;
    after_finalization(outcome, finalization)?;
    Ok(Json(load_manifest_locked(&state, id)?))
}
