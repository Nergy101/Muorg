import { describe, expect, it } from "vitest";
import type { ScanRun } from "../api/types";
import {
  SCAN_INTERVAL_OPTIONS,
  SCAN_INHERIT_VALUE,
  effectiveScanInterval,
  hasScanFailures,
  latestScansByRoot,
  scanIntervalLabel,
  scanResultLabel,
} from "./scanPresentation";

function run(id: number, rootPath = "/music"): ScanRun {
  return {
    id,
    root_path: rootPath,
    trigger: "schedule",
    status: "completed",
    started_at: id,
    finished_at: id + 1,
    added: id,
    updated: 2,
    removed: 1,
    failed: 0,
    error: null,
    failures: [],
  };
}

describe("scan presentation", () => {
  it("offers a distinct Server default choice alongside explicit Off", () => {
    expect(SCAN_INTERVAL_OPTIONS[0]).toEqual({
      value: SCAN_INHERIT_VALUE,
      label: "Server default",
    });
    expect(scanIntervalLabel(SCAN_INHERIT_VALUE)).toBe("Server default");
    expect(scanIntervalLabel(0)).toBe("Off");
  });

  it("treats explicit zero as off and a missing pref as global inherit", () => {
    const prefs = [{ root_path: "/off", interval_secs: 0 }];
    expect(effectiveScanInterval("/off", prefs, 3600)).toBe(0);
    expect(effectiveScanInterval("/inherits", prefs, 3600)).toBe(3600);
    expect(effectiveScanInterval("/inherits", prefs, 0)).toBe(0);
  });

  it("selects the newest run per root and exposes failure state", () => {
    const failed = { ...run(4), failed: 1, failures: [{ path: "/bad.mp3", error: "no" }] };
    const latest = latestScansByRoot([run(2), failed, run(9, "/other")]);
    expect(latest.get("/music")?.id).toBe(4);
    expect(latest.get("/other")?.id).toBe(9);
    expect(hasScanFailures(latest.get("/music"))).toBe(true);
    expect(scanResultLabel(latest.get("/music"))).toContain("1 failed");
  });
});
