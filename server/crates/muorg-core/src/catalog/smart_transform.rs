//! Persistent rename manifests for reversible Smart Transform batches.
//!
//! File moves are performed by the server through the same local/remote rename
//! path as the legacy single-track endpoint. This module owns only the durable
//! catalog state: one manifest per batch and one entry per `track_id`, including
//! the old/new paths and the entry's current status.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "kebab-case")]
pub enum SmartTransformEntryStatus {
    Pending,
    Ready,
    Noop,
    SourceMissing,
    Exists,
    Duplicate,
    CatalogOwned,
    OutsideRoot,
    Error,
    Applied,
    Unconfirmed,
    Failed,
    RolledBack,
    RollbackFailed,
}

impl SmartTransformEntryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Noop => "noop",
            Self::SourceMissing => "source-missing",
            Self::Exists => "exists",
            Self::Duplicate => "duplicate",
            Self::CatalogOwned => "catalog-owned",
            Self::OutsideRoot => "outside-root",
            Self::Error => "error",
            Self::Applied => "applied",
            Self::Unconfirmed => "unconfirmed",
            Self::Failed => "failed",
            Self::RolledBack => "rolled-back",
            Self::RollbackFailed => "rollback-failed",
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "pending" => Ok(Self::Pending),
            "ready" => Ok(Self::Ready),
            "noop" => Ok(Self::Noop),
            "source-missing" => Ok(Self::SourceMissing),
            "exists" => Ok(Self::Exists),
            "duplicate" => Ok(Self::Duplicate),
            "catalog-owned" => Ok(Self::CatalogOwned),
            "outside-root" => Ok(Self::OutsideRoot),
            "error" => Ok(Self::Error),
            "applied" => Ok(Self::Applied),
            "unconfirmed" => Ok(Self::Unconfirmed),
            "failed" => Ok(Self::Failed),
            "rolled-back" => Ok(Self::RolledBack),
            "rollback-failed" => Ok(Self::RollbackFailed),
            other => Err(format!("Unknown Smart Transform entry status: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "kebab-case")]
pub enum SmartTransformManifestStatus {
    Applying,
    Applied,
    Partial,
    Unconfirmed,
    Failed,
    RollingBack,
    RolledBack,
    RollbackFailed,
}

impl SmartTransformManifestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Applying => "applying",
            Self::Applied => "applied",
            Self::Partial => "partial",
            Self::Unconfirmed => "unconfirmed",
            Self::Failed => "failed",
            Self::RollingBack => "rolling-back",
            Self::RolledBack => "rolled-back",
            Self::RollbackFailed => "rollback-failed",
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "applying" => Ok(Self::Applying),
            "applied" => Ok(Self::Applied),
            "partial" => Ok(Self::Partial),
            "unconfirmed" => Ok(Self::Unconfirmed),
            "failed" => Ok(Self::Failed),
            "rolling-back" => Ok(Self::RollingBack),
            "rolled-back" => Ok(Self::RolledBack),
            "rollback-failed" => Ok(Self::RollbackFailed),
            other => Err(format!("Unknown Smart Transform manifest status: {other}")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewSmartTransformManifestEntry {
    pub track_id: i64,
    pub old_path: String,
    pub new_path: String,
}

/// Filesystem/object-store observations gathered by the server outside any
/// database transaction. Paths are always relative to the manifest entry:
/// `old_path` is the original location and `new_path` is the transformed one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartTransformStorageEvidence {
    OldPathOnly,
    NewPathOnly,
    BothPaths,
    NoPaths,
    Unknown(String),
}

impl SmartTransformStorageEvidence {
    pub fn description(&self) -> String {
        match self {
            Self::OldPathOnly => "storage shows only old_path".to_string(),
            Self::NewPathOnly => "storage shows only new_path".to_string(),
            Self::BothPaths => "storage shows both old_path and new_path".to_string(),
            Self::NoPaths => "storage shows neither old_path nor new_path".to_string(),
            Self::Unknown(error) => format!("storage evidence is unavailable: {error}"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SmartTransformManifestEntry {
    pub id: i64,
    pub track_id: i64,
    pub old_path: String,
    pub new_path: String,
    pub status: SmartTransformEntryStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SmartTransformManifestSummary {
    pub id: i64,
    pub created_at: i64,
    pub rolled_back_at: Option<i64>,
    pub status: SmartTransformManifestStatus,
    pub total: i64,
    pub applied: i64,
    pub rolled_back: i64,
    pub failed: i64,
    pub unconfirmed: i64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SmartTransformManifestDetail {
    pub id: i64,
    pub created_at: i64,
    pub rolled_back_at: Option<i64>,
    pub status: SmartTransformManifestStatus,
    pub entries: Vec<SmartTransformManifestEntry>,
}

pub(crate) fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS smart_transform_manifests (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at INTEGER NOT NULL,
            rolled_back_at INTEGER,
            status TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS smart_transform_manifest_entries (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            manifest_id INTEGER NOT NULL REFERENCES smart_transform_manifests(id) ON DELETE CASCADE,
            track_id INTEGER NOT NULL,
            old_path TEXT NOT NULL,
            new_path TEXT NOT NULL,
            status TEXT NOT NULL,
            error TEXT,
            UNIQUE(manifest_id, track_id)
        );
        CREATE INDEX IF NOT EXISTS idx_smart_transform_entries_track
            ON smart_transform_manifest_entries(track_id);
        CREATE INDEX IF NOT EXISTS idx_smart_transform_entries_manifest
            ON smart_transform_manifest_entries(manifest_id, id);",
    )
    .map_err(|e| e.to_string())
}

fn now_secs() -> Result<i64, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs() as i64)
}

/// Create a batch and all of its entries atomically, before the first file moves.
pub fn create_smart_transform_manifest(
    conn: &mut Connection,
    entries: &[NewSmartTransformManifestEntry],
) -> Result<i64, String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO smart_transform_manifests (created_at, status) VALUES (?1, 'applying')",
        [now_secs()?],
    )
    .map_err(|e| e.to_string())?;
    let manifest_id = tx.last_insert_rowid();
    for entry in entries {
        tx.execute(
            "INSERT INTO smart_transform_manifest_entries
                (manifest_id, track_id, old_path, new_path, status)
             VALUES (?1, ?2, ?3, ?4, 'pending')",
            rusqlite::params![manifest_id, entry.track_id, entry.old_path, entry.new_path],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(manifest_id)
}

/// Record the outcome of one file move. The catalog track path itself is
/// updated by the server's existing rename logic in the same way as a legacy
/// single-track rename.
pub fn set_smart_transform_entry_status(
    conn: &Connection,
    manifest_id: i64,
    track_id: i64,
    status: SmartTransformEntryStatus,
    error: Option<&str>,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE smart_transform_manifest_entries
             SET status = ?1, error = ?2
             WHERE manifest_id = ?3 AND track_id = ?4",
            rusqlite::params![status.as_str(), error, manifest_id, track_id],
        )
        .map_err(|e| e.to_string())?;
    if changed != 1 {
        return Err(format!(
            "Smart Transform manifest {manifest_id} has no entry for track {track_id}"
        ));
    }
    Ok(())
}

/// Finalize an apply from durable entries. Only clean `applied` entries count
/// as successes. An unresolved move keeps the whole manifest `unconfirmed`,
/// including legacy `applied + error` rows left by older server versions.
pub fn finish_smart_transform_apply(conn: &Connection, manifest_id: i64) -> Result<(), String> {
    let (total, applied, unconfirmed) = conn
        .query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN status = 'applied' AND error IS NULL THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN status = 'unconfirmed'
                                       OR (error IS NOT NULL AND status NOT IN ('failed', 'rollback-failed'))
                                      THEN 1 ELSE 0 END), 0)
             FROM smart_transform_manifest_entries WHERE manifest_id = ?1",
            [manifest_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?;
    let status = if unconfirmed > 0 {
        SmartTransformManifestStatus::Unconfirmed
    } else if applied == 0 {
        SmartTransformManifestStatus::Failed
    } else if applied == total {
        SmartTransformManifestStatus::Applied
    } else {
        SmartTransformManifestStatus::Partial
    };
    conn.execute(
        "UPDATE smart_transform_manifests SET status = ?1, rolled_back_at = NULL WHERE id = ?2",
        rusqlite::params![status.as_str(), manifest_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Atomically claim a rollback. A concurrent or repeated claim changes no rows.
pub fn begin_smart_transform_rollback(
    conn: &Connection,
    manifest_id: i64,
    expected: SmartTransformManifestStatus,
) -> Result<bool, String> {
    let changed = conn
        .execute(
            "UPDATE smart_transform_manifests SET status = 'rolling-back'
             WHERE id = ?1 AND status = ?2",
            rusqlite::params![manifest_id, expected.as_str()],
        )
        .map_err(|e| e.to_string())?;
    Ok(changed == 1)
}

/// Finalize a rollback. Failed entries from the original apply do not block
/// rollback. Unconfirmed entries never become fictional successes; clean
/// outstanding entries and confirmed rollback failures keep the batch unresolved.
pub fn finish_smart_transform_rollback(
    conn: &Connection,
    manifest_id: i64,
) -> Result<SmartTransformManifestStatus, String> {
    let (outstanding, unconfirmed): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN (status = 'applied' AND error IS NULL)
                                       OR status = 'rollback-failed'
                                      THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN status = 'unconfirmed'
                                       OR (error IS NOT NULL AND status NOT IN ('failed', 'rollback-failed'))
                                      THEN 1 ELSE 0 END), 0)
             FROM smart_transform_manifest_entries WHERE manifest_id = ?1",
            [manifest_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let status = if unconfirmed > 0 {
        SmartTransformManifestStatus::Unconfirmed
    } else if outstanding == 0 {
        SmartTransformManifestStatus::RolledBack
    } else {
        SmartTransformManifestStatus::RollbackFailed
    };
    let rolled_back_at = if status == SmartTransformManifestStatus::RolledBack {
        Some(now_secs()?)
    } else {
        None
    };
    conn.execute(
        "UPDATE smart_transform_manifests SET status = ?1, rolled_back_at = ?2 WHERE id = ?3",
        rusqlite::params![status.as_str(), rolled_back_at, manifest_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(status)
}

pub fn list_smart_transform_manifests(
    conn: &Connection,
) -> Result<Vec<SmartTransformManifestSummary>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT m.id, m.created_at, m.rolled_back_at, m.status,
                    COUNT(e.id),
                    COALESCE(SUM(CASE WHEN e.status = 'applied' AND e.error IS NULL THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN e.status = 'rolled-back' AND e.error IS NULL THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN e.status IN ('failed', 'rollback-failed') THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN e.status = 'unconfirmed'
                                       OR (e.error IS NOT NULL AND e.status NOT IN ('failed', 'rollback-failed'))
                                      THEN 1 ELSE 0 END), 0)
             FROM smart_transform_manifests m
             LEFT JOIN smart_transform_manifest_entries e ON e.manifest_id = m.id
             GROUP BY m.id
             ORDER BY m.id DESC
             LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut manifests = Vec::new();
    for row in rows {
        let (
            id,
            created_at,
            rolled_back_at,
            status,
            total,
            applied,
            rolled_back,
            failed,
            unconfirmed,
        ) = row.map_err(|e| e.to_string())?;
        manifests.push(SmartTransformManifestSummary {
            id,
            created_at,
            rolled_back_at,
            status: SmartTransformManifestStatus::parse(&status)?,
            total,
            applied,
            rolled_back,
            failed,
            unconfirmed,
        });
    }
    Ok(manifests)
}

pub fn get_smart_transform_manifest(
    conn: &Connection,
    manifest_id: i64,
) -> Result<Option<SmartTransformManifestDetail>, String> {
    let manifest = conn
        .query_row(
            "SELECT id, created_at, rolled_back_at, status
             FROM smart_transform_manifests WHERE id = ?1",
            [manifest_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((id, created_at, rolled_back_at, status)) = manifest else {
        return Ok(None);
    };

    let mut stmt = conn
        .prepare(
            "SELECT id, track_id, old_path, new_path, status, error
             FROM smart_transform_manifest_entries
             WHERE manifest_id = ?1 ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([manifest_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for row in rows {
        let (id, track_id, old_path, new_path, status, error) = row.map_err(|e| e.to_string())?;
        entries.push(SmartTransformManifestEntry {
            id,
            track_id,
            old_path,
            new_path,
            status: SmartTransformEntryStatus::parse(&status)?,
            error,
        });
    }

    Ok(Some(SmartTransformManifestDetail {
        id,
        created_at,
        rolled_back_at,
        status: SmartTransformManifestStatus::parse(&status)?,
        entries,
    }))
}

/// Reconcile one interrupted manifest from catalog paths plus storage evidence
/// gathered by the server outside this database transaction.
///
/// Existing errors are never cleared. Error-bearing entries cannot become clean
/// `applied` or `rolled-back` rows, and an explicit `unconfirmed` entry is never
/// auto-confirmed as a success. Only clean entries whose catalog and storage
/// agree on a direction can be confirmed. Original apply failures remain failed
/// and do not block healthy rollbacks.
fn reconcile_manifest(
    conn: &Connection,
    manifest_id: i64,
    evidence: &HashMap<i64, SmartTransformStorageEvidence>,
) -> Result<bool, String> {
    let Some(manifest) = get_smart_transform_manifest(conn, manifest_id)? else {
        return Ok(false);
    };
    let operation = manifest.status;
    if !matches!(
        operation,
        SmartTransformManifestStatus::Applying | SmartTransformManifestStatus::RollingBack
    ) {
        return Ok(false);
    }

    for entry in manifest.entries {
        let current = super::db::get_track_path_by_id(conn, entry.track_id)?;
        let storage = evidence.get(&entry.id).cloned().unwrap_or_else(|| {
            SmartTransformStorageEvidence::Unknown("no observation was supplied".to_string())
        });
        let old_confirmed = current.as_deref() == Some(entry.old_path.as_str())
            && storage == SmartTransformStorageEvidence::OldPathOnly;
        let new_confirmed = current.as_deref() == Some(entry.new_path.as_str())
            && storage == SmartTransformStorageEvidence::NewPathOnly;
        let mismatch = format!(
            "{} outcome unconfirmed: catalog path is {}; {}",
            if operation == SmartTransformManifestStatus::Applying {
                "Apply"
            } else {
                "Rollback"
            },
            current.as_deref().unwrap_or("<missing>"),
            storage.description()
        );

        match operation {
            SmartTransformManifestStatus::Applying => {
                if entry.error.is_some() {
                    // A write-ahead `unconfirmed` row with only the old object
                    // is safe to classify as failed, but its original error is
                    // retained. Every other error-bearing outcome stays
                    // unresolved rather than becoming a confirmed success.
                    let next = if old_confirmed
                        && matches!(
                            entry.status,
                            SmartTransformEntryStatus::Failed
                                | SmartTransformEntryStatus::Unconfirmed
                        ) {
                        SmartTransformEntryStatus::Failed
                    } else {
                        SmartTransformEntryStatus::Unconfirmed
                    };
                    if next != entry.status {
                        set_smart_transform_entry_status(
                            conn,
                            manifest_id,
                            entry.track_id,
                            next,
                            entry.error.as_deref(),
                        )?;
                    }
                    continue;
                }
                if entry.status == SmartTransformEntryStatus::Unconfirmed {
                    continue;
                }

                let (next, error) = match entry.status {
                    SmartTransformEntryStatus::Pending if new_confirmed => {
                        (SmartTransformEntryStatus::Applied, None)
                    }
                    SmartTransformEntryStatus::Pending if old_confirmed => (
                        SmartTransformEntryStatus::Failed,
                        Some(
                            "Apply interrupted before a confirmed move; catalog and storage still show old_path"
                                .to_string(),
                        ),
                    ),
                    SmartTransformEntryStatus::Applied if new_confirmed => continue,
                    SmartTransformEntryStatus::Failed if old_confirmed => continue,
                    _ => (SmartTransformEntryStatus::Unconfirmed, Some(mismatch)),
                };
                set_smart_transform_entry_status(
                    conn,
                    manifest_id,
                    entry.track_id,
                    next,
                    error.as_deref(),
                )?;
            }
            SmartTransformManifestStatus::RollingBack => {
                // In particular, never turn RollbackFailed/SourceMissing or an
                // error-bearing unconfirmed move into RolledBack merely because
                // the catalog still points at old_path.
                if matches!(
                    entry.status,
                    SmartTransformEntryStatus::Failed
                        | SmartTransformEntryStatus::Unconfirmed
                        | SmartTransformEntryStatus::RollbackFailed
                ) {
                    continue;
                }
                if entry.error.is_some() {
                    set_smart_transform_entry_status(
                        conn,
                        manifest_id,
                        entry.track_id,
                        SmartTransformEntryStatus::Unconfirmed,
                        entry.error.as_deref(),
                    )?;
                    continue;
                }

                let (next, error) = match entry.status {
                    SmartTransformEntryStatus::Applied if old_confirmed => {
                        (SmartTransformEntryStatus::RolledBack, None)
                    }
                    SmartTransformEntryStatus::Applied if new_confirmed => (
                        SmartTransformEntryStatus::RollbackFailed,
                        Some(
                            "Rollback interrupted before a confirmed reverse move; catalog and storage still show new_path"
                                .to_string(),
                        ),
                    ),
                    SmartTransformEntryStatus::RolledBack if old_confirmed => continue,
                    _ => (SmartTransformEntryStatus::Unconfirmed, Some(mismatch)),
                };
                set_smart_transform_entry_status(
                    conn,
                    manifest_id,
                    entry.track_id,
                    next,
                    error.as_deref(),
                )?;
            }
            _ => unreachable!("operation was filtered above"),
        }
    }

    match operation {
        SmartTransformManifestStatus::Applying => {
            finish_smart_transform_apply(conn, manifest_id)?;
        }
        SmartTransformManifestStatus::RollingBack => {
            finish_smart_transform_rollback(conn, manifest_id)?;
        }
        _ => unreachable!("operation was filtered above"),
    }
    Ok(true)
}

/// Transactionally reconcile one stale manifest. Returns false when it does
/// not exist or is not in an interrupted `applying`/`rolling-back` state.
/// Evidence is keyed by manifest entry id and must be collected before taking
/// this transaction; this function performs no filesystem or network I/O.
pub fn reconcile_smart_transform_manifest(
    conn: &mut Connection,
    manifest_id: i64,
    evidence: &HashMap<i64, SmartTransformStorageEvidence>,
) -> Result<bool, String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let changed = reconcile_manifest(&tx, manifest_id, evidence)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(changed)
}

/// Lazy startup/list/detail recovery for every interrupted manifest. The
/// server calls this while holding the same rename mutex used by apply and
/// rollback, so an active operation is never mistaken for a stale one.
pub fn reconcile_smart_transform_manifests(
    conn: &mut Connection,
    evidence: &HashMap<i64, SmartTransformStorageEvidence>,
) -> Result<usize, String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let ids = {
        let mut stmt = tx
            .prepare(
                "SELECT id FROM smart_transform_manifests
                 WHERE status IN ('applying', 'rolling-back') ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };
    let mut reconciled = 0;
    for id in ids {
        if reconcile_manifest(&tx, id, evidence)? {
            reconciled += 1;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(reconciled)
}
