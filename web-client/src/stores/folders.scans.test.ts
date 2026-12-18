import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import type { RescanResult, ScanHistoryResponse, ScanRun } from "@shared/api";

vi.mock("../api/client", () => ({
  api: {
    getScans: vi.fn(),
    setScanPrefs: vi.fn(),
    clearScanPrefs: vi.fn(),
    retryScan: vi.fn(),
    rescanDetailed: vi.fn(),
    health: vi.fn(),
  },
}));
vi.mock("../composables/useToast", () => ({ showToast: vi.fn() }));
vi.mock("./library", () => ({
  useLibraryStore: () => ({ tracks: [], loadLibrary: vi.fn(async () => {}) }),
}));

import { api } from "../api/client";
import { useFoldersStore } from "./folders";

const failedRun: ScanRun = {
  id: 7,
  root_path: "/music",
  trigger: "manual",
  status: "failed",
  started_at: 10,
  finished_at: 11,
  added: 0,
  updated: 0,
  removed: 0,
  failed: 1,
  error: null,
  failures: [{ path: "/music/bad.mp3", error: "invalid audio" }],
};

const successfulRun: ScanRun = {
  ...failedRun,
  id: 8,
  trigger: "retry",
  status: "completed",
  added: 1,
  failed: 0,
  failures: [],
};

function history(
  runs: ScanRun[],
  rootPrefs: ScanHistoryResponse["root_prefs"] = [],
): ScanHistoryResponse {
  return { global_interval_secs: 3600, runs, root_prefs: rootPrefs };
}

const retryResult: RescanResult = {
  tracks_added: 1,
  added: 1,
  updated: 0,
  removed: 0,
  failed: 0,
  failures: [],
};

describe("folders store scan scheduling and history", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
  });

  it("uses the global default only when no explicit root pref exists", async () => {
    vi.mocked(api.getScans).mockResolvedValue(history([failedRun]));
    const store = useFoldersStore();
    await store.loadScanHistory();
    expect(store.intervalFor("/music")).toBe(3600);
    expect(store.latestRun("/music")?.failures[0].path).toBe("/music/bad.mp3");
    expect(store.canRetry("/music")).toBe(true);

    vi.mocked(api.getScans).mockResolvedValue(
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
    const store = useFoldersStore();
    await store.loadScanHistory();
    expect(store.intervalFor("/music")).toBe(0);
    expect(store.hasExplicitPref("/music")).toBe(true);

    vi.mocked(api.getScans).mockResolvedValueOnce(history([failedRun]));
    await store.clearInterval("/music");
    expect(api.clearScanPrefs).toHaveBeenCalledWith("/music");
    expect(store.intervalFor("/music")).toBe(3600);
    expect(store.hasExplicitPref("/music")).toBe(false);
  });

  it("uses detailed no-save requests for manual rescan one and all", async () => {
    vi.mocked(api.rescanDetailed).mockResolvedValue(retryResult);
    vi.mocked(api.health).mockResolvedValue("Healthy");
    vi.mocked(api.getScans).mockResolvedValue(history([successfulRun]));
    const store = useFoldersStore();

    await store.rescanOne("/music");
    await store.rescanAll();

    expect(api.rescanDetailed).toHaveBeenNthCalledWith(1, "/music", false);
    expect(api.rescanDetailed).toHaveBeenNthCalledWith(2, undefined, false);
  });

  it("retries the latest failed run and refreshes history", async () => {
    vi.mocked(api.getScans).mockResolvedValueOnce(history([failedRun]));
    vi.mocked(api.retryScan).mockResolvedValue(retryResult);
    const store = useFoldersStore();
    await store.loadScanHistory();

    vi.mocked(api.getScans).mockResolvedValueOnce(history([successfulRun, failedRun]));
    await store.retry("/music");

    expect(api.retryScan).toHaveBeenCalledWith(7);
    expect(store.latestRun("/music")?.id).toBe(8);
    expect(store.canRetry("/music")).toBe(false);
    expect(store.retryingRun).toBeNull();
  });
});
