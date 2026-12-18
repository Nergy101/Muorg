//! Shared scan execution and the opt-in periodic rescan scheduler.
//!
//! All server-driven scans enter through this module. Besides keeping the
//! rename_lock -> DB ordering in one place, the coordinator gives every run the
//! same durable history and prevents two callers from scanning one root at the
//! same time. There is intentionally no filesystem watcher here.

use crate::state::AppState;
use muorg_core::catalog::{self, ScanSummary};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard as StdMutexGuard};
use std::time::Duration;
use tokio::sync::watch;

/// Default scheduler tick. Due dates, not this tick, determine scan intervals;
/// the short tick also lets a preference added through the UI take effect
/// without restarting the server.
pub const DEFAULT_SCHEDULER_TICK: Duration = Duration::from_secs(5);

type ScanResult = Result<ScanSummary, String>;

struct ActiveScan {
    /// A watch channel, rather than a one-shot notification, means a follower
    /// cannot miss the result between checking the active map and awaiting it.
    result: watch::Sender<Option<ScanResult>>,
}

/// Per-process active-root registry. Persistent `running` rows provide the
/// durable history; this map provides the actual coalescing for live callers.
/// The std mutex is held only for synchronous map/watch operations, never across
/// an await, which also lets the leader's Drop guard clean up during cancellation.
pub struct ScanCoordinator {
    active: StdMutex<HashMap<String, Arc<ActiveScan>>>,
    activity: AtomicUsize,
}

impl ScanCoordinator {
    pub fn new() -> Self {
        Self {
            active: StdMutex::new(HashMap::new()),
            activity: AtomicUsize::new(0),
        }
    }

    fn lock_active(&self) -> StdMutexGuard<'_, HashMap<String, Arc<ActiveScan>>> {
        self.active
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub async fn active_scan_count(&self) -> usize {
        self.lock_active().len()
    }

    pub async fn is_scan_active(&self, root_path: &str) -> bool {
        self.lock_active().contains_key(root_path)
    }

    #[doc(hidden)]
    pub async fn active_scan_receiver_count(&self, root_path: &str) -> usize {
        self.lock_active()
            .get(root_path)
            .map(|active| active.result.receiver_count())
            .unwrap_or(0)
    }

    fn active_roots(&self) -> Vec<String> {
        self.lock_active().keys().cloned().collect()
    }

    /// Count all active work, not just a bool per root. Concurrent roots and an
    /// outer startup guard therefore cannot clear the health flag prematurely.
    pub fn activity_guard(self: &Arc<Self>, scanning: Arc<AtomicBool>) -> ScanActivityGuard {
        self.activity.fetch_add(1, Ordering::SeqCst);
        scanning.store(true, Ordering::SeqCst);
        ScanActivityGuard {
            coordinator: self.clone(),
            scanning,
        }
    }
}

impl Default for ScanCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

pub struct ScanActivityGuard {
    coordinator: Arc<ScanCoordinator>,
    scanning: Arc<AtomicBool>,
}

impl Drop for ScanActivityGuard {
    fn drop(&mut self) {
        if self.coordinator.activity.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.scanning.store(false, Ordering::SeqCst);
        }
    }
}

/// Owns one leader's map entry and health activity until every exit path,
/// including panic and task cancellation, has published a terminal result.
struct ActiveScanGuard {
    coordinator: Arc<ScanCoordinator>,
    root_path: String,
    active: Arc<ActiveScan>,
    _activity: ScanActivityGuard,
    completed: bool,
}

impl ActiveScanGuard {
    fn new(
        coordinator: Arc<ScanCoordinator>,
        scanning: Arc<AtomicBool>,
        root_path: &str,
        active: Arc<ActiveScan>,
    ) -> Self {
        let activity = coordinator.activity_guard(scanning);
        Self {
            coordinator,
            root_path: root_path.to_string(),
            active,
            _activity: activity,
            completed: false,
        }
    }

    fn finish(mut self, result: ScanResult) -> ScanResult {
        self.publish(result.clone());
        self.completed = true;
        result
    }

    /// Map removal and result publication are atomic with respect to new
    /// callers. Followers holding the old Arc still receive the watch value;
    /// new callers can only create a fresh leader after both steps complete.
    fn publish(&mut self, result: ScanResult) {
        let mut active_map = self.coordinator.lock_active();
        if active_map
            .get(&self.root_path)
            .is_some_and(|current| Arc::ptr_eq(current, &self.active))
        {
            active_map.remove(&self.root_path);
        }
        self.active.result.send_replace(Some(result));
    }
}

impl Drop for ActiveScanGuard {
    fn drop(&mut self) {
        let mut active_map = self.coordinator.lock_active();
        if active_map
            .get(&self.root_path)
            .is_some_and(|current| Arc::ptr_eq(current, &self.active))
        {
            active_map.remove(&self.root_path);
        }
        if !self.completed {
            self.active.result.send_replace(Some(Err(format!(
                "scan leader for {} ended without a result",
                self.root_path
            ))));
        }
    }
}

/// Scan an existing DB root. The trigger is stored in the run row and is
/// normally `manual`, `startup`, `schedule`, or `retry`.
pub async fn scan_root(
    state: &Arc<AppState>,
    root_path: &str,
    trigger: &str,
) -> Result<ScanSummary, String> {
    scan_root_inner(state, root_path, trigger, false).await
}

/// Upsert a root before scanning it. This is the explicit add-folder path; the
/// scheduler, startup, and retry use [`scan_root`] so they never resurrect a
/// removed root.
pub async fn scan_root_and_save(
    state: &Arc<AppState>,
    root_path: &str,
    trigger: &str,
) -> Result<ScanSummary, String> {
    scan_root_inner(state, root_path, trigger, true).await
}

async fn scan_root_inner(
    state: &Arc<AppState>,
    root_path: &str,
    trigger: &str,
    save_root: bool,
) -> Result<ScanSummary, String> {
    let (active, leader) = {
        let mut active_map = state.scan_coordinator.lock_active();
        if let Some(existing) = active_map.get(root_path) {
            (existing.clone(), false)
        } else {
            let (sender, _) = watch::channel(None);
            let active = Arc::new(ActiveScan { result: sender });
            active_map.insert(root_path.to_string(), active.clone());
            (active, true)
        }
    };

    if !leader {
        // Coalesce onto the leader's result instead of queueing another scan.
        let mut receiver = active.result.subscribe();
        loop {
            let current = { receiver.borrow().clone() };
            if let Some(result) = current {
                return result;
            }
            receiver
                .changed()
                .await
                .map_err(|_| "active scan ended without a result".to_string())?;
        }
    }

    // No await occurs between inserting the map entry and constructing its
    // guard, so cancellation cannot leave a leader registered without cleanup.
    let guard = ActiveScanGuard::new(
        state.scan_coordinator.clone(),
        state.scanning.clone(),
        root_path,
        active,
    );
    let result = execute_root(state, root_path, trigger, save_root).await;
    guard.finish(result)
}

/// Reconcile persistent rows left by a crash or an abandoned leader. Startup
/// with no live leaders interrupts every old running row; scheduler ticks only
/// interrupt stale rows and always exclude active roots.
pub async fn reconcile_scan_runs(state: &Arc<AppState>, startup: bool) -> Result<u64, String> {
    let active = state.scan_coordinator.active_roots();
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    let reconciled = if startup && active.is_empty() {
        catalog::reconcile_interrupted_scan_runs(&conn)?
    } else {
        catalog::reconcile_stale_scan_runs(&conn, &active)?
    };
    catalog::prune_scan_history(&conn)?;
    Ok(reconciled)
}

/// Register configured roots without resurrecting existing tombstones, then
/// return every active DB root (including roots added through either UI).
/// Scanning uses `scan_root`/`save_root=false` after this read/registration step.
pub async fn prepare_startup_roots(
    state: &Arc<AppState>,
    configured_roots: &[String],
) -> Result<Vec<String>, String> {
    let _move_guard = state.rename_lock.lock().await;
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    catalog::register_roots_if_new(&conn, configured_roots)?;
    catalog::load_roots(&conn)
}

/// Execute one root while holding rename_lock for the complete operation. The
/// low-level remote scanner deliberately does not acquire that lock itself.
async fn execute_root(
    state: &Arc<AppState>,
    root_path: &str,
    trigger: &str,
    save_root: bool,
) -> Result<ScanSummary, String> {
    let _move_guard = state.rename_lock.lock().await;
    let run_id = {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        if save_root {
            // Only the explicit add-folder operation may resurrect a root.
            catalog::save_roots(&conn, std::slice::from_ref(&root_path.to_string()))?;
        } else {
            // Retry/schedule/startup must fail before creating a run or writing
            // anything when Remove Folder won the race.
            catalog::require_active_root(&conn, root_path)?;
        }
        catalog::start_scan_run(&conn, root_path, trigger)?
    };

    let result: Result<catalog::ScanReport, String> =
        if let Some(remote) = state.remotes.resolve_root(root_path) {
            crate::storage::scan::scan_remote_root_report(
                state,
                &remote,
                state.remote_scan_concurrency,
                save_root,
            )
            .await
        } else {
            let scan_state = state.clone();
            let root = root_path.to_string();
            match tokio::task::spawn_blocking(move || {
                let conn = scan_state.catalog.scan_connection()?;
                catalog::rescan_root_report(&conn, &root)
            })
            .await
            {
                Ok(result) => result,
                Err(error) => Err(format!("local scan task failed: {error}")),
            }
        };

    match result {
        Ok(report) => {
            let root_error = report.root_error.clone();
            let summary = report.summary;
            let finish_result = {
                let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
                catalog::finish_scan_run(&conn, run_id, &summary, root_error.as_deref())
            };
            if let Err(finish_error) = finish_result {
                return Err(match root_error {
                    Some(error) => format!("{error}; could not persist scan run: {finish_error}"),
                    None => format!("could not persist scan run: {finish_error}"),
                });
            }
            match root_error {
                Some(error) => Err(error),
                None => Ok(summary),
            }
        }
        Err(error) => {
            // DB/task failures still get a finished historical run with a
            // useful error path for the UI and retry action.
            let mut summary = ScanSummary::default();
            summary.record_failure(root_path.to_string(), error.clone());
            let finish_result = {
                let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
                catalog::finish_scan_run(&conn, run_id, &summary, Some(&error))
            };
            if let Err(finish_error) = finish_result {
                return Err(format!(
                    "{error}; could not persist scan run: {finish_error}"
                ));
            }
            Err(error)
        }
    }
}

/// Scan several roots sequentially and aggregate the same detailed summary
/// returned by the manual endpoint. Concurrent callers still coalesce per root.
pub async fn scan_roots(
    state: &Arc<AppState>,
    roots: &[String],
    trigger: &str,
    save_roots: bool,
) -> Result<ScanSummary, String> {
    // The legacy admin route took rename_lock even for an empty rescan-all.
    // Retain that observable serialization without recursively taking it in
    // each per-root execution below.
    if roots.is_empty() {
        let _move_guard = state.rename_lock.lock().await;
        return Ok(ScanSummary::default());
    }
    let mut total = ScanSummary::default();
    for root in roots {
        let summary = if save_roots {
            scan_root_and_save(state, root, trigger).await?
        } else {
            scan_root(state, root, trigger).await?
        };
        total.merge(summary);
    }
    Ok(total)
}

/// Find and scan all currently due DB roots. This intentionally starts from
/// `load_roots()` through `due_scan_roots`, not TOML `content_paths`, so roots
/// added through either UI are included.
pub async fn scan_due_roots(state: &Arc<AppState>) -> Result<usize, String> {
    reconcile_scan_runs(state, false).await?;
    let global_interval = state.config.library.rescan_interval_secs;
    let roots = {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        catalog::due_scan_roots(&conn, global_interval)?
    };
    let mut attempted = 0usize;
    for root in roots {
        // Do not even queue a follower for the periodic path. Manual callers
        // still coalesce onto the leader's result in scan_root_inner.
        if state.scan_coordinator.is_scan_active(&root).await {
            continue;
        }
        attempted += 1;
        match scan_root(state, &root, "schedule").await {
            Ok(summary) => tracing::info!(
                root = %root,
                added = summary.added,
                updated = summary.updated,
                removed = summary.removed,
                failed = summary.failed,
                "scheduled scan complete"
            ),
            Err(error) => tracing::error!(root = %root, "scheduled scan failed: {error}"),
        }
    }
    Ok(attempted)
}

/// Start the production scheduler. It is safe to start with the default-off
/// configuration: the loop only reads prefs/roots and performs no scans until
/// an effective interval is non-zero.
pub fn start_scan_scheduler(state: Arc<AppState>) -> tokio::task::JoinHandle<()> {
    start_scan_scheduler_with_tick(state, DEFAULT_SCHEDULER_TICK)
}

/// Variant with an injectable tick for short-interval integration tests.
pub fn start_scan_scheduler_with_tick(
    state: Arc<AppState>,
    tick: Duration,
) -> tokio::task::JoinHandle<()> {
    let tick = tick.max(Duration::from_millis(10));
    tokio::spawn(async move {
        loop {
            if let Err(error) = scan_due_roots(&state).await {
                tracing::error!("scheduled scan discovery failed: {error}");
            }
            tokio::time::sleep(tick).await;
        }
    })
}
