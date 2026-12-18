export interface LibraryLoadingState {
  loading: boolean;
  loadingMore: boolean;
  loadedCount: number;
  totalCount: number;
}

/**
 * Smart Transform operates on the whole selected catalog plan. A partial
 * catalog can hide collisions or tracks, so even a failed/ended page stream
 * remains blocked when the loaded count is below the server-reported total.
 */
export function isLibraryStillLoading(state: LibraryLoadingState): boolean {
  return state.loading || state.loadingMore || state.loadedCount < state.totalCount;
}

export function libraryLoadingBlockMessage(loadedCount: number, totalCount: number): string {
  return `Library loading is incomplete or failed (${loadedCount}/${totalCount} tracks); Preview and Apply are disabled. Reload the library to retry.`;
}
