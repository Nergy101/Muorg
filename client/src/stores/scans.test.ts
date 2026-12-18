import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import type { RescanResult, ScanHistoryResponse, ScanRun } from "@shared/api";

vi.mock("../api/catalog", () => ({
  getScans: vi.fn(),
  setScanPrefs: vi.fn(),
  clearScanPrefs: vi.fn(),
  retryScan: vi.fn(),
}));

import * as api from "../api/catalog";
import { useScansStore } from "./scans";

const failedRun: ScanRun = {
  id: 3,
  root_path: "/music",
  trigger: "schedule",
  status: "failed",
  started_at: 1,
  finished_at: 2,
  added: 0,
  updated: 2,
  removed: 1,
  failed: 1,
  error: null,
  failures: [{ path: "/music/bad.flac", error: "read failed" }],
};

function history(runs: ScanRun[], rootPrefs: ScanHistoryResponse["root_prefs"] = []): ScanHistoryResponse {
  return { global_interval_secs: 900, runs, root_prefs: rootPrefs };
}

const retryResult: RescanResult = {
  tracks_added: 0,
  added: 0,
  updated: 1,
  removed: 0,
  failed: 0,
  failures: [],
};

describe("desktop scans store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
  });

  it("loads latest results and saves an explicit Off pref over the global default", async () => {
    vi.mocked(api.getScans).mockResolvedValueOnce(history([failedRun]));
    const store = useScansStore();
    await store.load();
    expect(store.intervalFor("/music")).toBe(900);
    expect(store.latestRun("/music")?.updated).toBe(2);
    expect(store.canRetry("/music")).toBe(true);

    vi.mocked(api.getScans).mockResolvedValueOnce(
      history([failedRun], [{ root_path: "/music", interval_secs: 0 }]),
    );
    await store.setInterval("/music", 0);
    expect(api.setScanPrefs).toHaveBeenCalledWith("/music", 0);
    expect(store.intervalFor("/music")).toBe(0);
  });

  it("clears an explicit pref to inherit the server default", async () => {
    vi.mocked(api.getScans).mockResolvedValueOnce(
      history([failedRun], [{ root_path: "/music", interval_secs: 0 }]),
    );
    const store = useScansStore();
    await store.load();
    expect(store.intervalFor("/music")).toBe(0);
    expect(store.hasExplicitPref("/music")).toBe(true);

    vi.mocked(api.getScans).mockResolvedValueOnce(history([failedRun]));
    await store.clearInterval("/music");
    expect(api.clearScanPrefs).toHaveBeenCalledWith("/music");
    expect(store.intervalFor("/music")).toBe(900);
    expect(store.hasExplicitPref("/music")).toBe(false);
  });

  it("retries by run id and exposes the new latest result", async () => {
    const successful = { ...failedRun, id: 4, status: "completed", failed: 0, failures: [] };
    vi.mocked(api.getScans).mockResolvedValueOnce(history([failedRun]));
    vi.mocked(api.retryScan).mockResolvedValue(retryResult);
    const store = useScansStore();
    await store.load();
    vi.mocked(api.getScans).mockResolvedValueOnce(history([successful, failedRun]));

    await expect(store.retry("/music")).resolves.toEqual(retryResult);
    expect(api.retryScan).toHaveBeenCalledWith(3);
    expect(store.latestRun("/music")?.id).toBe(4);
    expect(store.canRetry("/music")).toBe(false);
  });
});
