import { describe, expect, it } from "vitest";
import { isLibraryStillLoading, libraryLoadingBlockMessage } from "./libraryLoading";

describe("isLibraryStillLoading", () => {
  it("blocks initial and later-page loads", () => {
    expect(
      isLibraryStillLoading({ loading: true, loadingMore: false, loadedCount: 0, totalCount: 0 }),
    ).toBe(true);
    expect(
      isLibraryStillLoading({
        loading: false,
        loadingMore: true,
        loadedCount: 500,
        totalCount: 1200,
      }),
    ).toBe(true);
  });

  it("blocks a partial catalog even when loading flags have cleared", () => {
    expect(
      isLibraryStillLoading({
        loading: false,
        loadingMore: false,
        loadedCount: 500,
        totalCount: 1200,
      }),
    ).toBe(true);
  });

  it("allows a complete catalog, including an empty one", () => {
    expect(
      isLibraryStillLoading({ loading: false, loadingMore: false, loadedCount: 0, totalCount: 0 }),
    ).toBe(false);
    expect(
      isLibraryStillLoading({
        loading: false,
        loadingMore: false,
        loadedCount: 1200,
        totalCount: 1200,
      }),
    ).toBe(false);
  });

  it("describes a partial catalog as incomplete or failed, not necessarily active", () => {
    expect(libraryLoadingBlockMessage(500, 1200)).toBe(
      "Library loading is incomplete or failed (500/1200 tracks); Preview and Apply are disabled. Reload the library to retry.",
    );
  });
});
