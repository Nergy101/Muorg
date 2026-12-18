//! Durable scan preferences, run history, and per-file scan failures.
//!
//! The scanner itself lives in `db.rs` (and in the server's remote scanner),
//! while this module owns the small persistence surface shared by manual,
//! scheduled, startup, and retry scans. A root preference is deliberately
//! independent of the `roots` table: removing a root must not silently discard
//! the operator's interval choice if that root is added again later.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScanFailure {
    /// The local path or remote URI that could not be read.
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScanSummary {
    /// New catalog rows inserted by this scan.
    pub added: u64,
    /// Existing catalog rows refreshed or moved by this scan.
    pub updated: u64,
    /// Live rows removed by the normal missing-file sweep.
    pub removed: u64,
    /// Number of entries in `failures` (including a root-level failure).
    pub failed: u64,
    pub failures: Vec<ScanFailure>,
}

impl ScanSummary {
    pub fn record_failure(&mut self, path: impl Into<String>, error: impl Into<String>) {
        self.failures.push(ScanFailure {
            path: path.into(),
            error: error.into(),
        });
        self.failed = self.failures.len() as u64;
    }

    pub fn merge(&mut self, other: ScanSummary) {
        self.added += other.added;
        self.updated += other.updated;
        self.removed += other.removed;
        self.failures.extend(other.failures);
        self.failed = self.failures.len() as u64;
    }
}

/// Internal scanner result with the safety metadata that must not become part
/// of the public JSON contract. In particular, `removal_safe` is false when a
/// walk/list was incomplete, and `root_error` preserves a fatal root failure
/// alongside any counts collected before it happened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub summary: ScanSummary,
    pub removal_safe: bool,
    pub root_error: Option<String>,
}

impl ScanReport {
    pub fn new(summary: ScanSummary) -> Self {
        Self {
            summary,
            removal_safe: true,
            root_error: None,
        }
    }

    pub fn root_failure(root_path: &str, error: impl Into<String>) -> Self {
        let error = error.into();
        let mut summary = ScanSummary::default();
        summary.record_failure(root_path, error.clone());
        Self {
            summary,
            removal_safe: false,
            root_error: Some(error),
        }
    }

    /// Compatibility boundary for the original detailed functions. Per-file
    /// failures still return a summary; a fatal root error remains an `Err`.
    pub fn into_detailed_result(self) -> Result<ScanSummary, String> {
        match self.root_error {
            Some(error) => Err(error),
            None => Ok(self.summary),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RootScanPref {
    pub root_path: String,
    /// Zero is an explicit per-root opt-out. No row means inherit the global.
    pub interval_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScanRun {
    pub id: i64,
    pub root_path: String,
    /// `manual`, `startup`, `schedule`, or `retry`.
    pub trigger: String,
    /// `running`, `completed`, or `failed`.
    pub status: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub added: u64,
    pub updated: u64,
    pub removed: u64,
    pub failed: u64,
    /// A root-level error, if the scan could not complete. Per-file errors are
    /// in `failures` instead.
    pub error: Option<String>,
    pub failures: Vec<ScanFailure>,
}

fn now_secs() -> Result<i64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .map_err(|e| e.to_string())
}

pub(crate) fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS root_scan_prefs (
            root_path TEXT PRIMARY KEY,
            interval_secs INTEGER NOT NULL DEFAULT 0 CHECK(interval_secs >= 0)
        );
        CREATE TABLE IF NOT EXISTS scan_runs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            root_path TEXT NOT NULL,
            scan_trigger TEXT NOT NULL,
            status TEXT NOT NULL,
            started_at INTEGER NOT NULL,
            finished_at INTEGER,
            added INTEGER NOT NULL DEFAULT 0,
            updated INTEGER NOT NULL DEFAULT 0,
            removed INTEGER NOT NULL DEFAULT 0,
            failed INTEGER NOT NULL DEFAULT 0,
            error TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_scan_runs_root_id
            ON scan_runs(root_path, id DESC);
        CREATE INDEX IF NOT EXISTS idx_scan_runs_started
            ON scan_runs(started_at);
        CREATE TABLE IF NOT EXISTS scan_failures (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            run_id INTEGER NOT NULL REFERENCES scan_runs(id) ON DELETE CASCADE,
            path TEXT NOT NULL,
            error TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_scan_failures_run
            ON scan_failures(run_id, id);",
    )
    .map_err(|e| e.to_string())
}

fn interval_to_i64(interval_secs: u64) -> Result<i64, String> {
    i64::try_from(interval_secs).map_err(|_| "scan interval is too large".to_string())
}

fn interval_from_row(value: i64) -> Result<u64, String> {
    u64::try_from(value).map_err(|_| "negative scan interval in database".to_string())
}

/// Insert or replace a root's explicit preference. In particular, zero is
/// stored rather than deleted: it overrides a non-zero global default.
pub fn set_root_scan_pref(
    conn: &Connection,
    root_path: &str,
    interval_secs: u64,
) -> Result<RootScanPref, String> {
    if root_path.trim().is_empty() {
        return Err("root_path must not be empty".to_string());
    }
    conn.execute(
        "INSERT INTO root_scan_prefs (root_path, interval_secs) VALUES (?1, ?2)
         ON CONFLICT(root_path) DO UPDATE SET interval_secs = excluded.interval_secs",
        rusqlite::params![root_path, interval_to_i64(interval_secs)?],
    )
    .map_err(|e| e.to_string())?;
    Ok(RootScanPref {
        root_path: root_path.to_string(),
        interval_secs,
    })
}

/// Remove an explicit preference so the root inherits the global default.
pub fn clear_root_scan_pref(conn: &Connection, root_path: &str) -> Result<bool, String> {
    let changed = conn
        .execute(
            "DELETE FROM root_scan_prefs WHERE root_path = ?1",
            [root_path],
        )
        .map_err(|e| e.to_string())?;
    Ok(changed > 0)
}

pub fn get_root_scan_pref(
    conn: &Connection,
    root_path: &str,
) -> Result<Option<RootScanPref>, String> {
    conn.query_row(
        "SELECT root_path, interval_secs FROM root_scan_prefs WHERE root_path = ?1",
        [root_path],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
    )
    .optional()
    .map_err(|e| e.to_string())?
    .map(|(root_path, interval)| {
        Ok(RootScanPref {
            root_path,
            interval_secs: interval_from_row(interval)?,
        })
    })
    .transpose()
}

pub fn list_root_scan_prefs(conn: &Connection) -> Result<Vec<RootScanPref>, String> {
    let mut stmt = conn
        .prepare("SELECT root_path, interval_secs FROM root_scan_prefs ORDER BY root_path")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (root_path, interval) = row.map_err(|e| e.to_string())?;
        out.push(RootScanPref {
            root_path,
            interval_secs: interval_from_row(interval)?,
        });
    }
    Ok(out)
}

pub fn start_scan_run(conn: &Connection, root_path: &str, trigger: &str) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO scan_runs
             (root_path, scan_trigger, status, started_at)
         VALUES (?1, ?2, 'running', ?3)",
        rusqlite::params![root_path, trigger, now_secs()?],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

fn in_transaction(
    conn: &Connection,
    action: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| e.to_string())?;
    match action() {
        Ok(()) => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error.to_string());
            }
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

pub const SCAN_HISTORY_PER_ROOT: i64 = 100;
pub const SCAN_HISTORY_MAX_AGE_SECS: i64 = 30 * 24 * 60 * 60;

/// Caller must already be inside a write transaction. Running rows are always
/// retained; finished rows beyond the newest 100/root or older than 30 days are
/// removed together with their failure details.
fn prune_scan_history_in_tx(conn: &Connection, now: i64) -> Result<u64, String> {
    let cutoff = now.saturating_sub(SCAN_HISTORY_MAX_AGE_SECS);
    let condition = "s.status <> 'running' AND (
        s.started_at < ?1 OR
        (SELECT COUNT(*) FROM scan_runs AS newer
         WHERE newer.root_path = s.root_path AND newer.id > s.id) >= ?2
    )";
    let ids = format!("SELECT s.id FROM scan_runs AS s WHERE {condition}");
    conn.execute(
        &format!("DELETE FROM scan_failures WHERE run_id IN ({ids})"),
        rusqlite::params![cutoff, SCAN_HISTORY_PER_ROOT],
    )
    .map_err(|e| e.to_string())?;
    let deleted = conn
        .execute(
            &format!("DELETE FROM scan_runs WHERE id IN ({ids})"),
            rusqlite::params![cutoff, SCAN_HISTORY_PER_ROOT],
        )
        .map_err(|e| e.to_string())?;
    Ok(deleted as u64)
}

pub fn prune_scan_history_at(conn: &Connection, now: i64) -> Result<u64, String> {
    let mut deleted = 0;
    in_transaction(conn, || {
        deleted = prune_scan_history_in_tx(conn, now)?;
        Ok(())
    })?;
    Ok(deleted)
}

pub fn prune_scan_history(conn: &Connection) -> Result<u64, String> {
    prune_scan_history_at(conn, now_secs()?)
}

/// Finish a run and atomically replace its failure details. The status is
/// `failed` for either a root-level error or one or more unreadable files, so
/// clients can find runs needing Retry without parsing error strings. Partial
/// counts are preserved even when `root_error` is set.
pub fn finish_scan_run(
    conn: &Connection,
    run_id: i64,
    summary: &ScanSummary,
    root_error: Option<&str>,
) -> Result<(), String> {
    let status = if root_error.is_some() || summary.failed > 0 {
        "failed"
    } else {
        "completed"
    };
    let finished_at = now_secs()?;
    let added = i64::try_from(summary.added).map_err(|_| "added count is too large")?;
    let updated = i64::try_from(summary.updated).map_err(|_| "updated count is too large")?;
    let removed = i64::try_from(summary.removed).map_err(|_| "removed count is too large")?;
    let failed = i64::try_from(summary.failed).map_err(|_| "failed count is too large")?;
    in_transaction(conn, || {
        conn.execute(
            "UPDATE scan_runs SET
                 status = ?2, finished_at = ?3, added = ?4, updated = ?5,
                 removed = ?6, failed = ?7, error = ?8
             WHERE id = ?1",
            rusqlite::params![
                run_id,
                status,
                finished_at,
                added,
                updated,
                removed,
                failed,
                root_error,
            ],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM scan_failures WHERE run_id = ?1", [run_id])
            .map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "INSERT INTO scan_failures (run_id, path, error, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )
            .map_err(|e| e.to_string())?;
        for failure in &summary.failures {
            stmt.execute(rusqlite::params![
                run_id,
                failure.path,
                failure.error,
                finished_at,
            ])
            .map_err(|e| e.to_string())?;
        }
        drop(stmt);
        prune_scan_history_in_tx(conn, finished_at)?;
        Ok(())
    })
}

fn load_failures_for_runs(
    conn: &Connection,
    run_ids: &[i64],
) -> Result<HashMap<i64, Vec<ScanFailure>>, String> {
    let mut grouped: HashMap<i64, Vec<ScanFailure>> = HashMap::new();
    if run_ids.is_empty() {
        return Ok(grouped);
    }
    let placeholders = std::iter::repeat_n("?", run_ids.len())
        .collect::<Vec<_>>()
        .join(",");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT run_id, path, error FROM scan_failures
             WHERE run_id IN ({placeholders}) ORDER BY run_id, id"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(run_ids.iter()), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                ScanFailure {
                    path: row.get(1)?,
                    error: row.get(2)?,
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (run_id, failure) = row.map_err(|e| e.to_string())?;
        grouped.entry(run_id).or_default().push(failure);
    }
    Ok(grouped)
}

fn load_failures(conn: &Connection, run_id: i64) -> Result<Vec<ScanFailure>, String> {
    Ok(load_failures_for_runs(conn, &[run_id])?
        .remove(&run_id)
        .unwrap_or_default())
}

type ScanRunRow = (
    i64,
    String,
    String,
    String,
    i64,
    Option<i64>,
    i64,
    i64,
    i64,
    i64,
    Option<String>,
);

fn run_from_row(row: ScanRunRow, failures: Vec<ScanFailure>) -> Result<ScanRun, String> {
    let (
        id,
        root_path,
        trigger,
        status,
        started_at,
        finished_at,
        added,
        updated,
        removed,
        failed,
        error,
    ) = row;
    Ok(ScanRun {
        id,
        root_path,
        trigger,
        status,
        started_at,
        finished_at,
        added: u64::try_from(added).map_err(|_| "negative added count in scan run")?,
        updated: u64::try_from(updated).map_err(|_| "negative updated count in scan run")?,
        removed: u64::try_from(removed).map_err(|_| "negative removed count in scan run")?,
        failed: u64::try_from(failed).map_err(|_| "negative failed count in scan run")?,
        error,
        failures,
    })
}

/// Read one run, including its ordered failure paths.
pub fn get_scan_run(conn: &Connection, id: i64) -> Result<Option<ScanRun>, String> {
    let row = conn
        .query_row(
            "SELECT id, root_path, scan_trigger, status, started_at, finished_at,
                    added, updated, removed, failed, error
             FROM scan_runs WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, Option<String>>(10)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match row {
        Some(row) => {
            let failures = load_failures(conn, id)?;
            Ok(Some(run_from_row(row, failures)?))
        }
        None => Ok(None),
    }
}

/// Recent runs, newest first. All failure details are fetched in one additional
/// query rather than an N+1 query per run.
pub fn list_scan_runs(conn: &Connection, limit: usize) -> Result<Vec<ScanRun>, String> {
    let limit = limit.clamp(1, 200) as i64;
    let rows: Vec<ScanRunRow> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, root_path, scan_trigger, status, started_at, finished_at,
                        added, updated, removed, failed, error
                 FROM scan_runs ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([limit], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, Option<String>>(10)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };
    let ids = rows.iter().map(|row| row.0).collect::<Vec<_>>();
    let mut failures = load_failures_for_runs(conn, &ids)?;
    rows.into_iter()
        .map(|row| {
            let id = row.0;
            run_from_row(row, failures.remove(&id).unwrap_or_default())
        })
        .collect()
}

pub fn latest_scan_run_for_root(
    conn: &Connection,
    root_path: &str,
) -> Result<Option<ScanRun>, String> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM scan_runs WHERE root_path = ?1 ORDER BY id DESC LIMIT 1",
            [root_path],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match id {
        Some(id) => get_scan_run(conn, id),
        None => Ok(None),
    }
}

/// How long a persistent `running` row suppresses duplicate discovery before
/// it is considered stale (for example after a server crash).
pub const RUNNING_ROW_STALE_SECS: i64 = 5 * 60;

/// Mark abandoned running rows as failed/interrupted and attach a root-path
/// failure so the existing UI offers Retry. `exclude_roots` are live leaders in
/// this process and must never be reconciled by a scheduler tick.
pub fn reconcile_stale_scan_runs_at(
    conn: &Connection,
    stale_before: i64,
    now: i64,
    exclude_roots: &[String],
) -> Result<u64, String> {
    let candidates: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, root_path FROM scan_runs
                 WHERE status = 'running' AND started_at <= ?1 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([stale_before], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };
    let candidates = candidates
        .into_iter()
        .filter(|(_, root)| !exclude_roots.iter().any(|active| active == root))
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(0);
    }

    let mut reconciled = 0u64;
    in_transaction(conn, || {
        for (run_id, root_path) in candidates {
            let error = format!(
                "interrupted: scan run {run_id} did not finish and was reconciled as stale"
            );
            let changed = conn
                .execute(
                    "UPDATE scan_runs SET
                         status = 'failed', finished_at = ?2,
                         failed = MAX(failed, 1), error = ?3
                     WHERE id = ?1 AND status = 'running'",
                    rusqlite::params![run_id, now, error],
                )
                .map_err(|e| e.to_string())?;
            if changed == 0 {
                continue;
            }
            conn.execute(
                "INSERT INTO scan_failures (run_id, path, error, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![run_id, root_path, error, now],
            )
            .map_err(|e| e.to_string())?;
            reconciled += 1;
        }
        prune_scan_history_in_tx(conn, now)?;
        Ok(())
    })?;
    Ok(reconciled)
}

pub fn reconcile_stale_scan_runs(
    conn: &Connection,
    exclude_roots: &[String],
) -> Result<u64, String> {
    let now = now_secs()?;
    reconcile_stale_scan_runs_at(
        conn,
        now.saturating_sub(RUNNING_ROW_STALE_SECS),
        now,
        exclude_roots,
    )
}

/// Startup has no live leaders yet, so every persistent running row belongs to
/// a previous process and is interrupted regardless of its timestamp.
pub fn reconcile_interrupted_scan_runs(conn: &Connection) -> Result<u64, String> {
    reconcile_stale_scan_runs_at(conn, i64::MAX, now_secs()?, &[])
}

/// Roots whose effective interval has elapsed. The last *finished* run is the
/// due-date baseline. A fresh persistent running row is skipped as well as
/// being coalesced by the server coordinator; stale rows become due again.
/// `now` is injectable for tests.
pub fn due_scan_roots_at(
    conn: &Connection,
    global_interval_secs: u64,
    now: i64,
) -> Result<Vec<String>, String> {
    let roots = super::db::load_roots(conn)?;
    let prefs = list_root_scan_prefs(conn)?;
    let mut due = Vec::new();
    for root in roots {
        // Explicit per-root zero wins over the global default. No row inherits.
        let interval = prefs
            .iter()
            .find(|pref| pref.root_path == root)
            .map(|pref| pref.interval_secs)
            .unwrap_or(global_interval_secs);
        if interval == 0 {
            continue;
        }
        let running_started: Option<i64> = conn
            .query_row(
                "SELECT started_at FROM scan_runs
                 WHERE root_path = ?1 AND status = 'running'
                 ORDER BY id DESC LIMIT 1",
                [&root],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if running_started
            .is_some_and(|started| now.saturating_sub(started) < RUNNING_ROW_STALE_SECS)
        {
            continue;
        }
        let last_finished: Option<i64> = conn
            .query_row(
                "SELECT finished_at FROM scan_runs
                 WHERE root_path = ?1 AND finished_at IS NOT NULL
                 ORDER BY finished_at DESC, id DESC LIMIT 1",
                [&root],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let interval_i64 = interval_to_i64(interval)?;
        if last_finished.is_none_or(|finished| now.saturating_sub(finished) >= interval_i64) {
            due.push(root);
        }
    }
    Ok(due)
}

pub fn due_scan_roots(conn: &Connection, global_interval_secs: u64) -> Result<Vec<String>, String> {
    due_scan_roots_at(conn, global_interval_secs, now_secs()?)
}
