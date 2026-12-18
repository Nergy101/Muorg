import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import type { RescanResult } from "@shared/api";

vi.mock("../api/catalog", () => ({
  rescan: vi.fn(),
  rescanDetailed: vi.fn(),
}));

import * as api from "../api/catalog";
import { useCatalogStore } from "./catalog";

const summary: RescanResult = {
  tracks_added: 0,
  added: 0,
  updated: 0,
  removed: 0,
  failed: 0,
  failures: [],
};

describe("catalog existing-root rescans", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
    vi.mocked(api.rescanDetailed).mockResolvedValue(summary);
  });

  it("uses the detailed endpoint with saveRoot=false for one and all roots", async () => {
    const store = useCatalogStore();
    vi.spyOn(store, "loadTracks").mockResolvedValue(undefined);
    store.roots = ["/a", "/b"];

    await store.rescan("/a");
    await store.refreshAll();

    expect(api.rescanDetailed).toHaveBeenNthCalledWith(1, "/a", false);
    expect(api.rescanDetailed).toHaveBeenNthCalledWith(2, "/a", false);
    expect(api.rescanDetailed).toHaveBeenNthCalledWith(3, "/b", false);
    expect(api.rescan).not.toHaveBeenCalled();
  });
});
