import { defineStore } from "pinia";
import { computed, ref } from "vue";
import * as api from "../api/catalog";
import type { RescanResult, ScanHistoryResponse, ScanRun } from "@shared/api";
import {
  effectiveScanInterval,
  hasScanFailures,
  latestScansByRoot,
} from "@shared/utils/scanPresentation";

/** Desktop counterpart of the web folder scan-history store. */
export const useScansStore = defineStore("scans", () => {
  const history = ref<ScanHistoryResponse | null>(null);
  const loading = ref(false);
  const error = ref<string | null>(null);
  const savingPrefRoot = ref<string | null>(null);
  const retryingRun = ref<number | null>(null);

  async function load(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      history.value = await api.getScans();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      loading.value = false;
    }
  }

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

  async function setInterval(rootPath: string, intervalSecs: number): Promise<void> {
    savingPrefRoot.value = rootPath;
    error.value = null;
    try {
      await api.setScanPrefs(rootPath, intervalSecs);
      await load();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      throw e;
    } finally {
      savingPrefRoot.value = null;
    }
  }

  /** Remove the explicit row so this root inherits the server default. */
  async function clearInterval(rootPath: string): Promise<void> {
    savingPrefRoot.value = rootPath;
    error.value = null;
    try {
      await api.clearScanPrefs(rootPath);
      await load();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      throw e;
    } finally {
      savingPrefRoot.value = null;
    }
  }

  /** Retry the latest failed root run and return its detailed summary. */
  async function retry(rootPath: string): Promise<RescanResult | null> {
    const run = latestRun(rootPath);
    if (!run || !hasScanFailures(run)) return null;
    retryingRun.value = run.id;
    error.value = null;
    try {
      const result = await api.retryScan(run.id);
      await load();
      return result;
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      throw e;
    } finally {
      retryingRun.value = null;
    }
  }

  function reset(): void {
    history.value = null;
    loading.value = false;
    error.value = null;
    savingPrefRoot.value = null;
    retryingRun.value = null;
  }

  return {
    history,
    loading,
    error,
    savingPrefRoot,
    retryingRun,
    globalIntervalSecs,
    latestScans,
    load,
    intervalFor,
    hasExplicitPref,
    latestRun,
    canRetry,
    setInterval,
    clearInterval,
    retry,
    reset,
  };
});
