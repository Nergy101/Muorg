import type { RootScanPref, ScanRun } from "../api/types";

/** UI-only sentinel; explicit intervals sent to the API are always >= 0. */
export const SCAN_INHERIT_VALUE = -1;

/** Choices shared by the web and desktop folder settings. */
export const SCAN_INTERVAL_OPTIONS = [
  { value: SCAN_INHERIT_VALUE, label: "Server default" },
  { value: 0, label: "Off" },
  { value: 15 * 60, label: "15m" },
  { value: 60 * 60, label: "1h" },
  { value: 6 * 60 * 60, label: "6h" },
  { value: 24 * 60 * 60, label: "24h" },
] as const;

/**
 * Per-root rows override the global value, including an explicit zero. No row
 * inherits the global default; global zero therefore leaves the root off.
 */
export function effectiveScanInterval(
  rootPath: string,
  prefs: readonly RootScanPref[],
  globalIntervalSecs: number,
): number {
  return prefs.find((pref) => pref.root_path === rootPath)?.interval_secs ?? globalIntervalSecs;
}

/** Index the newest run for each root, even if a server returns unsorted rows. */
export function latestScansByRoot(runs: readonly ScanRun[]): Map<string, ScanRun> {
  const latest = new Map<string, ScanRun>();
  for (const run of runs) {
    const previous = latest.get(run.root_path);
    if (!previous || run.id > previous.id) latest.set(run.root_path, run);
  }
  return latest;
}

export function hasScanFailures(run: ScanRun | undefined): boolean {
  return (run?.failed ?? 0) > 0 || (run?.failures.length ?? 0) > 0;
}

export function scanIntervalLabel(intervalSecs: number): string {
  return SCAN_INTERVAL_OPTIONS.find((option) => option.value === intervalSecs)?.label ??
    `${intervalSecs}s`;
}

/** Compact last-result text suitable for both dense desktop and mobile web. */
export function scanResultLabel(run: ScanRun | undefined): string {
  if (!run) return "No scans yet";
  if (run.status === "running") return "Scanning…";
  return `+${run.added} added · ${run.updated} updated · ${run.removed} removed · ${run.failed} failed`;
}
