import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api } from "../api/client";
import { showToast } from "../composables/useToast";
import { useLibraryStore } from "./library";
import type {
  BrowseResponse,
  CatalogTrack,
  RescanResult,
  ScanHistoryResponse,
  ScanRun,
} from "@shared/api";
import {
  effectiveScanInterval,
  hasScanFailures,
  latestScansByRoot,
} from "@shared/utils/scanPresentation";

/** How often to poll `/api/health` while a rescan is in flight. */
const SCAN_POLL_MS = 1000;
/** Safety cap so a stuck server never leaves the UI polling forever. */
const SCAN_POLL_TIMEOUT_MS = 5 * 60 * 1000;

/**
 * Counts tracks per configured root by path prefix — the server does not
 * report per-root counts. Roots are matched longest-first, so a root nested
 * inside another root is not double-counted. Exported for unit testing.
 */
export function countTracksByRoot(
  tracks: Pick<CatalogTrack, "path">[],
  roots: string[],
): Map<string, number> {
  const sortedRoots = [...roots].sort((a, b) => b.length - a.length);
  const counts = new Map(roots.map((r) => [r, 0]));
  for (const t of tracks) {
    const match = sortedRoots.find(
      (r) => t.path === r || t.path.startsWith(r.endsWith("/") ? r : `${r}/`),
    );
    if (match !== undefined) counts.set(match, (counts.get(match) ?? 0) + 1);
  }
  return counts;
}

function resultToast(prefix: string, result: RescanResult): string {
  return `${prefix}: +${result.added} added, ${result.updated} updated, ${result.removed} removed, ${result.failed} failed`;
}

/**
 * Library root folders: listing, rescanning, adding (via the server-side
 * folder picker, `FolderPickerSheet`) and removing — plus scan scheduling,
 * persistent last-result history, failure details, and Retry.
 */
export const useFoldersStore = defineStore("folders", () => {
  const roots = ref<string[]>([]);
  const loading = ref(false);
  const error = ref<string | null>(null);
  /** Root path currently rescanning/adding, `"*"` for "rescan all", or null. */
  const scanningRoot = ref<string | null>(null);
  const removingRoot = ref<string | null>(null);
  const purging = ref(false);

  const history = ref<ScanHistoryResponse | null>(null);
  const scansLoading = ref(false);
  const scanError = ref<string | null>(null);
  const savingPrefRoot = ref<string | null>(null);
  const retryingRun = ref<number | null>(null);

  async function loadRoots(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      roots.value = await api.getRoots();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      loading.value = false;
    }
  }

  async function loadScanHistory(): Promise<void> {
    scansLoading.value = true;
    scanError.value = null;
    try {
      history.value = await api.getScans();
    } catch (e) {
      scanError.value = e instanceof Error ? e.message : String(e);
    } finally {
      scansLoading.value = false;
    }
  }

  /** Track count per configured root, from the already-loaded catalog. */
  const rootTrackCounts = computed<Map<string, number>>(() =>
    countTracksByRoot(useLibraryStore().tracks, roots.value),
  );
  const latestScans = computed<Map<string, ScanRun>>(() =>
    latestScansByRoot(history.value?.runs ?? []),
  );
  const globalIntervalSecs = computed(() => history.value?.global_interval_secs ?? 0);

  function intervalFor(rootPath: string): number {
    return effectiveScanInterval(
      rootPath,
      history.value?.root_prefs ?? [],
      globalIntervalSecs.value,
    );
  }

  function hasExplicitPref(rootPath: string): boolean {
    return (history.value?.root_prefs ?? []).some((pref) => pref.root_path === rootPath);
  }

  function latestRun(rootPath: string): ScanRun | undefined {
    return latestScans.value.get(rootPath);
  }

  function canRetry(rootPath: string): boolean {
    return hasScanFailures(latestRun(rootPath));
  }

  /**
   * Poll `/api/health` until the triggered scan finishes (or the cap trips).
   * The server flag now covers manual, startup, scheduled, and retry leaders,
   * with refcounting for concurrent roots.
   */
  async function waitForScanToFinish(): Promise<void> {
    const deadline = Date.now() + SCAN_POLL_TIMEOUT_MS;
    while (Date.now() < deadline) {
      let status: string;
      try {
        status = await api.health();
      } catch {
        return;
      }
      if (status !== "Scanning") return;
      // ES2020 target predates Promise.withResolvers (ES2024) — see playlists.ts.
      await new Promise((resolve) => setTimeout(resolve, SCAN_POLL_MS));
    }
  }

  async function rescanAll(): Promise<void> {
    scanningRoot.value = "*";
    error.value = null;
    try {
      const result = await api.rescanDetailed(undefined, false);
      await waitForScanToFinish();
      await useLibraryStore().loadLibrary();
      await loadScanHistory();
      showToast(resultToast("Library rescan", result));
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      showToast(`Rescan failed: ${error.value}`);
    } finally {
      scanningRoot.value = null;
    }
  }

  async function rescanOne(rootPath: string): Promise<void> {
    scanningRoot.value = rootPath;
    error.value = null;
    try {
      const result = await api.rescanDetailed(rootPath, false);
      await waitForScanToFinish();
      await useLibraryStore().loadLibrary();
      await loadScanHistory();
      showToast(resultToast("Folder rescan", result));
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      showToast(`Rescan failed: ${error.value}`);
    } finally {
      scanningRoot.value = null;
    }
  }

  /**
   * Add a folder on the server's disk. `POST /api/admin/rescan` upserts the
   * root (adds it if new, resurrects it if soft-deleted) and scans it in the
   * same call, so this is the one request needed.
   */
  async function addFolder(path: string): Promise<void> {
    scanningRoot.value = path;
    error.value = null;
    try {
      const result = await api.rescanDetailed(path);
      await waitForScanToFinish();
      await loadRoots();
      await loadScanHistory();
      await useLibraryStore().loadLibrary();
      showToast(resultToast("Folder added", result));
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      showToast(`Could not add folder: ${error.value}`);
      throw e;
    } finally {
      scanningRoot.value = null;
    }
  }

  /** Set an explicit interval. Zero is an opt-out, not an inherit request. */
  async function setInterval(rootPath: string, intervalSecs: number): Promise<void> {
    savingPrefRoot.value = rootPath;
    scanError.value = null;
    try {
      await api.setScanPrefs(rootPath, intervalSecs);
      await loadScanHistory();
      showToast(intervalSecs === 0 ? "Automatic rescan off" : "Automatic rescan interval saved");
    } catch (e) {
      scanError.value = e instanceof Error ? e.message : String(e);
      showToast(`Could not save scan interval: ${scanError.value}`);
      throw e;
    } finally {
      savingPrefRoot.value = null;
    }
  }

  /** Clear the explicit row so this root inherits the server default. */
  async function clearInterval(rootPath: string): Promise<void> {
    savingPrefRoot.value = rootPath;
    scanError.value = null;
    try {
      await api.clearScanPrefs(rootPath);
      await loadScanHistory();
      showToast("Using the server default rescan interval");
    } catch (e) {
      scanError.value = e instanceof Error ? e.message : String(e);
      showToast(`Could not clear scan interval: ${scanError.value}`);
      throw e;
    } finally {
      savingPrefRoot.value = null;
    }
  }

  /** Retry the latest failed run for a root as a new persistent run. */
  async function retry(rootPath: string): Promise<void> {
    const run = latestRun(rootPath);
    if (!run || !hasScanFailures(run)) return;
    retryingRun.value = run.id;
    scanError.value = null;
    try {
      const result = await api.retryScan(run.id);
      await loadScanHistory();
      await useLibraryStore().loadLibrary();
      showToast(resultToast("Retry finished", result));
    } catch (e) {
      scanError.value = e instanceof Error ? e.message : String(e);
      showToast(`Retry failed: ${scanError.value}`);
      throw e;
    } finally {
      retryingRun.value = null;
    }
  }

  /** Drops the root and soft-deletes its tracks (grace period before purge). */
  async function removeFolder(rootPath: string): Promise<void> {
    removingRoot.value = rootPath;
    error.value = null;
    try {
      await api.removeFolder(rootPath);
      await loadRoots();
      await loadScanHistory();
      await useLibraryStore().loadLibrary();
      showToast("Folder removed");
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      showToast(`Could not remove folder: ${error.value}`);
      throw e;
    } finally {
      removingRoot.value = null;
    }
  }

  /** Permanently drops soft-deleted catalog rows, bypassing the grace period. */
  async function purgeDeleted(): Promise<void> {
    purging.value = true;
    error.value = null;
    try {
      await api.purgeDeleted();
      showToast("Soft-deleted tracks purged");
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      showToast(`Purge failed: ${error.value}`);
      throw e;
    } finally {
      purging.value = false;
    }
  }

  /** Server-side directory listing for the "Add folder" picker. */
  function browse(path?: string): Promise<BrowseResponse> {
    return api.browse(path);
  }

  function reset(): void {
    roots.value = [];
    loading.value = false;
    error.value = null;
    scanningRoot.value = null;
    removingRoot.value = null;
    purging.value = false;
    history.value = null;
    scansLoading.value = false;
    scanError.value = null;
    savingPrefRoot.value = null;
    retryingRun.value = null;
  }

  return {
    roots,
    loading,
    error,
    scanningRoot,
    removingRoot,
    purging,
    history,
    scansLoading,
    scanError,
    savingPrefRoot,
    retryingRun,
    globalIntervalSecs,
    latestScans,
    loadRoots,
    loadScanHistory,
    rootTrackCounts,
    intervalFor,
    hasExplicitPref,
    latestRun,
    canRetry,
    rescanAll,
    rescanOne,
    addFolder,
    setInterval,
    clearInterval,
    retry,
    removeFolder,
    purgeDeleted,
    browse,
    reset,
  };
});
