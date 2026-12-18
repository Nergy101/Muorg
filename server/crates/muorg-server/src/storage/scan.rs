//! Indexes an object-storage bucket into the catalog.
//!
//! The listing is the cheap part: one paginated LIST gives every key plus its
//! `last_modified` and size, which are diffed against the persisted track
//! identity. Only changed or new objects cost ranged GETs for their tags, so a
//! recurring scan of an unchanged bucket issues no per-object requests at all.

use super::reader::RemoteReader;
use super::RemoteStore;
use muorg_core::catalog::{
    mtime_nanos_from_parts, RootUpsert, ScanFailure, ScanReport, ScanSummary, ScanUpsertOutcome,
    ScannedTrack,
};
use muorg_core::metadata::{AudioFormat, TrackMetadata};
use object_store::path::Path as ObjPath;
use object_store::{ObjectMeta, ObjectStore};
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use tokio_stream::StreamExt;

/// Rows per DB transaction. Pictures are stripped before batching, so a batch
/// holds a few hundred KB rather than hundreds of MB.
const BATCH_SIZE: usize = 200;

/// Upserts logged between progress lines.
const PROGRESS_EVERY: u64 = 500;

struct Scanned {
    uri: String,
    format: &'static str,
    mtime_secs: i64,
    mtime_nanos: Option<i64>,
    content_hash: Option<String>,
    file_size: Option<i64>,
    has_cover: bool,
    meta: TrackMetadata,
}

struct Candidate {
    uri: String,
    meta: ObjectMeta,
    format: AudioFormat,
    mtime_nanos: Option<i64>,
    file_size: i64,
}

enum ScanItem {
    Track(Box<Scanned>),
    Failure(ScanFailure),
}

/// Compatibility wrapper retaining the original `(rows_written, removed)`
/// result. The caller must hold `state.rename_lock`; this function never
/// acquires it recursively. As with local wrappers, rows written = added +
/// updated. This legacy numeric/add entry point alone retains historical
/// save-root behavior; detailed and coordinator-driven scans default to safe
/// active-root-only behavior.
pub async fn scan_remote_root(
    state: &Arc<crate::state::AppState>,
    remote: &Arc<RemoteStore>,
    concurrency: usize,
) -> Result<(u64, u64), String> {
    let summary = scan_remote_root_report(state, remote, concurrency, true)
        .await?
        .into_detailed_result()?;
    Ok((summary.added + summary.updated, summary.removed))
}

/// Safe detailed wrapper: the root must already exist and be active. Use
/// [`scan_remote_root_report`] with `save_root=true` only for an intentional
/// add-folder operation.
pub async fn scan_remote_root_detailed(
    state: &Arc<crate::state::AppState>,
    remote: &Arc<RemoteStore>,
    concurrency: usize,
) -> Result<ScanSummary, String> {
    scan_remote_root_report(state, remote, concurrency, false)
        .await?
        .into_detailed_result()
}

/// Scan `remote` into the catalog and return inserted/updated/removed counts,
/// structured failures, and whether a removal sweep was safe.
///
/// The caller must hold `state.rename_lock` before calling. Every DB section
/// below is scoped so the std DB mutex is never held across an `.await`, and
/// follows the same rename_lock -> DB order as rename and duplicate resolution.
/// With `save_root=false`, the root must already exist and be active; this path
/// never calls `save_roots` and every write/sweep revalidates that constraint.
///
/// Object metadata supplies size and sub-second mtime precision. As with any
/// mtime+size cache, content that is changed while both values are deliberately
/// restored exactly cannot be distinguished without reading the object; that
/// residual is intentional and documented rather than claimed as detected.
pub async fn scan_remote_root_report(
    state: &Arc<crate::state::AppState>,
    remote: &Arc<RemoteStore>,
    concurrency: usize,
    save_root: bool,
) -> Result<ScanReport, String> {
    let root_uri = remote.root_uri();

    {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        if save_root {
            muorg_core::catalog::save_roots(&conn, std::slice::from_ref(&root_uri))?;
        } else {
            muorg_core::catalog::require_active_root(&conn, &root_uri)?;
        }
    }

    let mut report = ScanReport::new(ScanSummary::default());
    let prefix = (!remote.prefix.is_empty()).then(|| ObjPath::from(remote.prefix.as_str()));
    let mut listing = remote.store.list(prefix.as_ref());
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut seen_uris: HashSet<String> = HashSet::new();
    while let Some(item) = listing.next().await {
        let meta = match item {
            Ok(meta) => meta,
            Err(error) => {
                let message = format!("remote listing incomplete for {root_uri}: {error}");
                report
                    .summary
                    .record_failure(root_uri.clone(), message.clone());
                report.root_error = Some(message);
                report.removal_safe = false;
                break;
            }
        };
        let key = meta.location.as_ref().to_string();
        let format = match std::path::Path::new(&key)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(muorg_core::metadata::format_from_ext)
        {
            Some(f) => f,
            None => continue,
        };
        let uri = remote.uri_for(&key);
        let file_size = i64::try_from(meta.size)
            .map_err(|_| format!("remote object is too large for the catalog: {uri}"))?;
        let mtime_nanos = mtime_nanos_from_parts(
            meta.last_modified.timestamp(),
            meta.last_modified.timestamp_subsec_nanos(),
        );
        seen_uris.insert(uri.clone());
        candidates.push(Candidate {
            uri,
            meta,
            format,
            mtime_nanos,
            file_size,
        });
    }

    // Diff against the catalog in one locked pass. Unchanged objects are dropped
    // here and never touched over the network. Legacy NULL nanos never match.
    let changed: Vec<Candidate> = {
        let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
        let identities = muorg_core::catalog::load_scan_identities(&conn, &root_uri)?;
        let mut changed = Vec::new();
        for candidate in candidates {
            let remote_mtime = candidate.meta.last_modified.timestamp();
            if identities.get(&candidate.uri).is_some_and(|old| {
                old.matches(remote_mtime, candidate.mtime_nanos, candidate.file_size)
            }) {
                continue;
            }
            changed.push(candidate);
        }
        changed
    };

    let total = changed.len() as u64;
    tracing::info!(root = %root_uri, total, "remote scan: objects needing a tag read");

    let sem = Arc::new(tokio::sync::Semaphore::new(concurrency.max(1)));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<ScanItem>(256);

    for candidate in changed {
        let sem = sem.clone();
        let tx = tx.clone();
        let store = remote.store.clone();
        tokio::spawn(async move {
            let permit = sem.acquire().await;
            if permit.is_err() {
                let _ = tx
                    .send(ScanItem::Failure(ScanFailure {
                        path: candidate.uri,
                        error: "scan semaphore closed".to_string(),
                    }))
                    .await;
                return;
            }
            let _permit = permit.expect("checked above");
            let handle = tokio::runtime::Handle::current();
            let key = candidate.meta.location.clone();
            let size = candidate.meta.size;
            let mtime_secs = candidate.meta.last_modified.timestamp();
            let mtime_nanos = candidate.mtime_nanos;
            let file_size = Some(candidate.file_size);
            let uri = candidate.uri;
            let format = candidate.format;
            let read = tokio::task::spawn_blocking(move || {
                read_tags_and_hash(store, key, size, format, handle)
            })
            .await;
            match read {
                Ok(Ok((meta_read, hash, has_cover))) => {
                    let _ = tx
                        .send(ScanItem::Track(Box::new(Scanned {
                            uri,
                            format: format.as_str(),
                            mtime_secs,
                            mtime_nanos,
                            content_hash: hash,
                            file_size,
                            has_cover,
                            meta: meta_read,
                        })))
                        .await;
                }
                Ok(Err(error)) => {
                    let _ = tx
                        .send(ScanItem::Failure(ScanFailure { path: uri, error }))
                        .await;
                }
                Err(error) => {
                    let _ = tx
                        .send(ScanItem::Failure(ScanFailure {
                            path: uri,
                            error: format!("tag read task failed: {error}"),
                        }))
                        .await;
                }
            }
        });
    }
    drop(tx);

    let mut batch: Vec<Scanned> = Vec::with_capacity(BATCH_SIZE);
    let mut last_logged = 0u64;
    loop {
        let item = rx.recv().await;
        let closed = item.is_none();
        match item {
            Some(ScanItem::Track(item)) => batch.push(*item),
            Some(ScanItem::Failure(failure)) => {
                report.summary.record_failure(failure.path, failure.error);
            }
            None => {}
        }
        if batch.len() >= BATCH_SIZE || (closed && !batch.is_empty()) {
            let (added, updated) = flush_batch(state, &root_uri, &batch)?;
            report.summary.added += added;
            report.summary.updated += updated;
            batch.clear();
            let done = report.summary.added + report.summary.updated;
            if done - last_logged >= PROGRESS_EVERY {
                last_logged = done;
                tracing::info!(root = %root_uri, done, total, "remote scan progress");
            }
        }
        if closed {
            break;
        }
    }

    // An incomplete listing must never be interpreted as evidence that every
    // unlisted object was deleted. Partial added/updated counts are retained.
    if report.removal_safe && report.root_error.is_none() {
        report.summary.removed = {
            let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
            muorg_core::catalog::require_active_root(&conn, &root_uri)?;
            muorg_core::catalog::sweep_missing_tracks(&conn, &root_uri, &seen_uris)?
        };
    } else {
        report.summary.removed = 0;
    }

    Ok(report)
}

/// Flush one batch and distinguish new rows from refreshed/moved rows. Archived
/// matches return `Skipped` from the same guarded upsert used by local scans.
fn flush_batch(
    state: &Arc<crate::state::AppState>,
    root_uri: &str,
    batch: &[Scanned],
) -> Result<(u64, u64), String> {
    let conn = state.catalog.db.lock().map_err(|e| e.to_string())?;
    let up = RootUpsert::new(&conn, root_uri)?;
    let mut added = 0u64;
    let mut updated = 0u64;
    for item in batch {
        match up.upsert_detailed_with_mtime_nanos(
            &ScannedTrack {
                path: &item.uri,
                format: item.format,
                mtime_secs: item.mtime_secs,
                content_hash: item.content_hash.as_deref(),
                file_size: item.file_size,
                has_cover: item.has_cover,
                meta: &item.meta,
            },
            item.mtime_nanos,
        )? {
            ScanUpsertOutcome::Inserted => added += 1,
            ScanUpsertOutcome::Updated => updated += 1,
            ScanUpsertOutcome::Skipped => {}
        }
    }
    Ok((added, updated))
}

/// Reads tags and the content hash off one object with a single reader, so both
/// come out of the same ranged GETs. Runs on a blocking thread.
fn read_tags_and_hash(
    store: Arc<dyn ObjectStore>,
    key: ObjPath,
    size: u64,
    format: AudioFormat,
    handle: tokio::runtime::Handle,
) -> Result<(TrackMetadata, Option<String>, bool), String> {
    let mut r = RemoteReader::new(store, key, size, handle);
    let mut meta = muorg_core::metadata::read_metadata_from_reader(&mut r, format)?;
    let has_cover = meta.picture_base64.as_ref().is_some_and(|s| !s.is_empty());
    // Only `has_cover` is persisted; drop the blob before this crosses a channel.
    meta.picture_base64 = None;
    meta.picture_mime = None;

    let hash = if size == 0 {
        Some(muorg_core::catalog::content_hash_from_parts(0, &[]))
    } else {
        let start = size.saturating_sub(muorg_core::catalog::CONTENT_HASH_TAIL_BYTES);
        r.seek(SeekFrom::Start(start))
            .ok()
            .and_then(|_| {
                let mut buf = Vec::new();
                r.read_to_end(&mut buf).ok().map(|_| buf)
            })
            .map(|buf| muorg_core::catalog::content_hash_from_parts(size, &buf))
    };

    Ok((meta, hash, has_cover))
}
