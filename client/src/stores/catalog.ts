import { defineStore } from "pinia";
import type { CatalogTrack } from "../types";
import { useSettingsStore } from "./settings";
import type { MissingMetadataField, SortableColumn } from "./settings";
import { MOCK_ROOTS, MOCK_TRACKS } from "../mockTracks";
import {
  peekPlayFuture,
  playFuture,
  playHistory,
  replacePlayHistory,
  stepBackPlayHistory,
} from "../state/playback";
import {
  nextContextCycleStart,
  remainingContextTrackIds,
  shuffleTrackIds,
} from "../state/shuffleOrder";
import * as api from "../api/catalog";
import { logPlay, logRating, syncPendingEvents } from "./wrappedLog";

export type { CoverInfo } from "../api/catalog";
import type { CoverInfo } from "../api/catalog";
import type { UndoEntry, UndoSnapshot } from "../types";

const isMock = () => import.meta.env.VITE_MOCK === "1" || import.meta.env.VITE_MOCK === "true";

// ── Cover fetch concurrency control (module-level, not reactive) ──────────────
const _coverInFlight = new Set<string>();
const _coverQueue: string[] = [];
let _coverActive = 0;
const COVER_CONCURRENCY = 8;
/**
 * Paths whose cover was requested while the track's catalog page hadn't
 * streamed in yet (`_trackIdByPath` had no id). A miss must NOT be cached for
 * these — they're retried by `_retryPendingCovers` as pages arrive.
 */
const _coverPending = new Set<string>();
/**
 * Bumped whenever the cache is cleared. A fetch that started before the bump
 * belongs to the old library — dropping its result stops covers from a previous
 * server reappearing in a freshly cleared cache.
 */
let _coverGeneration = 0;
/**
 * Most-recently-used order of `coverCache` keys, oldest first.
 *
 * Deliberately NOT part of the store state. Reads have to touch this to make
 * the cache an LRU rather than a FIFO, and a read happens inside computeds and
 * render functions — mutating reactive state there re-invalidates the computed
 * that is currently evaluating, which reads and touches again: the infinite
 * loop that pegged the main thread in 5318938. A plain Set triggers nothing,
 * so `getCover` can touch it safely.
 *
 * A Set gives O(1) delete/insert and iterates in insertion order, so a touch is
 * delete-then-add and eviction takes from the front. The old array needed an
 * indexOf + splice per touch, which is too slow to do on every read.
 */
const _coverOrder = new Set<string>();
/**
 * How many covers to keep. Sized for the on-screen working set plus a healthy
 * scrollback, not for the whole library: covers are base64 payloads, and a
 * 3000-track library holds far more of them than is worth keeping resident.
 */
export const MAX_COVERS = 500;

// ── FTS search debounce (module-level, not reactive) ─────────────────────────
let _searchDebounceTimer: ReturnType<typeof setTimeout> | null = null;

/** How many tracks "Shuffle all" queues up front and tops up with. */
const SHUFFLE_ALL_BATCH = 20;

const DEFAULT_GROUP_BY_KEY = "muorg-default-group-by";
const HIDDEN_ROOTS_KEY = "muorg-hidden-roots";
const FILTER_STATE_KEY = "muorg-filter-state";

function loadStoredDefaultGroupBy(): "none" | "artist" | "album" {
  if (typeof window === "undefined") return "album";
  const stored = window.localStorage.getItem(DEFAULT_GROUP_BY_KEY);
  if (stored === "none" || stored === "artist" || stored === "album") return stored;
  return "album";
}

function loadStoredHiddenRoots(): string[] {
  if (typeof window === "undefined") return [];
  try {
    const stored = window.localStorage.getItem(HIDDEN_ROOTS_KEY);
    if (!stored) return [];
    const parsed = JSON.parse(stored) as unknown;
    return Array.isArray(parsed) && parsed.every((x) => typeof x === "string") ? parsed : [];
  } catch {
    return [];
  }
}

function loadStoredFilterState(): { searchQuery: string; filterMinRating: number | null; filterGenre: string | null } {
  if (typeof window === "undefined") return { searchQuery: "", filterMinRating: null, filterGenre: null };
  try {
    const stored = window.sessionStorage.getItem(FILTER_STATE_KEY);
    if (!stored) return { searchQuery: "", filterMinRating: null, filterGenre: null };
    const parsed = JSON.parse(stored) as unknown;
    if (parsed && typeof parsed === "object") {
      const obj = parsed as Record<string, unknown>;
      return {
        searchQuery: typeof obj.searchQuery === "string" ? obj.searchQuery : "",
        filterMinRating: typeof obj.filterMinRating === "number" ? obj.filterMinRating : null,
        filterGenre: typeof obj.filterGenre === "string" ? obj.filterGenre : null,
      };
    }
    return { searchQuery: "", filterMinRating: null, filterGenre: null };
  } catch {
    return { searchQuery: "", filterMinRating: null, filterGenre: null };
  }
}

function persistFilterState(searchQuery: string, filterMinRating: number | null, filterGenre: string | null) {
  if (typeof window === "undefined") return;
  try {
    window.sessionStorage.setItem(FILTER_STATE_KEY, JSON.stringify({ searchQuery, filterMinRating, filterGenre }));
  } catch {
    // ignore
  }
}

export const useCatalogStore = defineStore("catalog", {
  state: () => {
    const initialFilter = loadStoredFilterState();
    return {
    roots: [] as string[],
    tracks: [] as CatalogTrack[],
    selectedTrackIds: [] as number[],
    currentPlayingTrackId: null as number | null,
    reportFilter: null as null | "missing_metadata" | "duplicates" | "missing_album_cover" | "recently_played" | "most_played",
    reportSingleField: null as MissingMetadataField | null,
    searchResults: null as CatalogTrack[] | null,
    loading: false,
    /** True while later pages of the catalog are still streaming in. */
    loadingMore: false,
    /** Catalog size reported by the server, so the UI can show progress. */
    totalTracks: 0,
    error: null as string | null,
    searchQuery: initialFilter.searchQuery,
    filterMinRating: initialFilter.filterMinRating,
    filterGenre: initialFilter.filterGenre,
    groupBy: loadStoredDefaultGroupBy(),
    coverCache: {} as Record<string, CoverInfo | null>,
    albumCoverCache: {} as Record<string, CoverInfo | null>,
    openWikipediaModal: false,
    multiSelectMode: false,
    hiddenRoots: loadStoredHiddenRoots(),
    queueTrackIds: [] as number[],
    /**
     * Split between "Your queue" and "System queue": entries [0, split) are
     * user-added, [split, n) came from a played context (mix/album/playlist/
     * shuffle-all). The queue stays a single ordered list — the split is just
     * a boundary index. User additions are inserted at the boundary so they
     * take precedence over the system queue; dragging across the boundary
     * moves the entry to the other side (reorderQueue adjusts the split).
     */
    queueSplitIndex: 0,
    /** Original order of the current album/playlist/mix/table context. */
    playbackContextTrackIds: [] as number[],
    /** Tracks played in the current context cycle, including the current track. */
    playbackContextPlayedTrackIds: [] as number[],
    /** Upcoming context entries explicitly removed from the queue. */
    playbackContextSkippedTrackIds: [] as number[],
    /** Whether the current queue has already been arranged for the shuffle setting. */
    playbackContextShuffleInitialized: false,
    /** Whether the current track came from the explicit user-queue prefix. */
    currentPlaybackFromUserQueue: false,
    /** Set by next/previous actions so the selection watcher updates context once. */
    pendingPlaybackNavigation: null as "next" | "previous" | null,
    /** Incremented when a new context invalidates play history. */
    playbackContextVersion: 0,
    /** Context version whose queue was last consumed for the current track. */
    currentPlaybackContextVersion: 0,
    /**
     * Set by clearQueueAndSelection (mode switch): _onFirstTracksPage then
     * skips seeding the selection with the new catalog's first track, so the
     * player bar's singleTrack watcher never fires and nothing auto-plays.
     * Reset after the next load.
     */
    skipSelectionSeed: false,
    /**
     * True after the first successful catalog load. The first-track selection
     * seed in _onFirstTracksPage runs only before this — later reloads
     * (rescan, refresh, mode switch) must not seed, or the player bar's
     * singleTrack watcher fires and auto-plays the first track.
     */
    hasLoadedTracksOnce: false,
    /**
     * Q23: backing pool for "Shuffle all". Holds the track ids not yet queued;
     * the queue is topped up from here as it drains. Empties once every track
     * has been queued.
     */
    shuffleAllPoolIds: [] as number[],
    /** True while a "Shuffle all" queue is what is playing. */
    shuffleAllActive: false,
    playRequestTrackId: null as number | null,
    isInternalQueueDrag: false,
    pendingDragTrackIds: null as number[] | null,
    activePlaylistId: null as number | null,
    /**
     * Label for the active filter chip. Server playlists are looked up by id,
     * but a Mix has no server-side row, so it carries its own name here.
     */
    activePlaylistName: null as string | null,
    playingFromPlaylistId: null as number | null,
    activePlaylistTrackIds: null as number[] | null,
    activePlaylistEntryIds: null as number[] | null,
    pendingCoverImagePath: null as string | null,
    revealTrackId: null as number | null,
    bulkProgress: null as { current: number; total: number } | null,
    bulkCancelled: false,
    sessionBackupCount: 0,
    undoStack: [] as UndoEntry[],
    redoStack: [] as UndoEntry[],
    };
  },
  getters: {
    selectedTracks(state): CatalogTrack[] {
      const set = new Set(state.selectedTrackIds);
      return state.tracks.filter((t) => set.has(t.id));
    },
    filteredTracks(state): CatalogTrack[] {
      if (state.activePlaylistTrackIds !== null) {
        const idToTrack = new Map(state.tracks.map((t) => [t.id, t]));
        let list = state.activePlaylistTrackIds
          .map((id) => idToTrack.get(id))
          .filter((t): t is CatalogTrack => t != null);
        const q = state.searchQuery.trim().toLowerCase();
        if (q) {
          list = list.filter((t) => {
            const title = (t.title ?? "").toLowerCase();
            const artist = (t.artist ?? "").toLowerCase();
            const album = (t.album ?? "").toLowerCase();
            return title.includes(q) || artist.includes(q) || album.includes(q);
          });
        }
        if (state.filterMinRating !== null) {
          list = list.filter((t) => (t.rating ?? 0) >= state.filterMinRating!);
        }
        if (state.filterGenre !== null) {
          list = list.filter((t) => t.genre === state.filterGenre);
        }
        return list;
      }
      if (state.searchResults !== null) {
        let list = state.searchResults;
        if (state.filterMinRating !== null) {
          list = list.filter((t) => (t.rating ?? 0) >= state.filterMinRating!);
        }
        if (state.filterGenre !== null) {
          list = list.filter((t) => t.genre === state.filterGenre);
        }
        return list;
      }
      const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "") || "/";
      const hiddenSet = new Set(state.hiddenRoots.map(norm));
      let list = state.tracks;
      if (hiddenSet.size > 0) {
        list = list.filter((t) => {
          const tNorm = norm(t.path);
          for (const r of state.roots) {
            const rNorm = norm(r);
            if (tNorm === rNorm || tNorm.startsWith(rNorm + "/")) {
              return !hiddenSet.has(rNorm);
            }
          }
          return true;
        });
      }
      const q = state.searchQuery.trim().toLowerCase();
      if (q) {
        list = list.filter((t) => {
          const title = (t.title ?? "").toLowerCase();
          const artist = (t.artist ?? "").toLowerCase();
          const album = (t.album ?? "").toLowerCase();
          return title.includes(q) || artist.includes(q) || album.includes(q);
        });
      }
      if (state.filterMinRating !== null) {
        list = list.filter((t) => (t.rating ?? 0) >= state.filterMinRating!);
      }
      if (state.filterGenre !== null) {
        list = list.filter((t) => t.genre === state.filterGenre);
      }
      return list;
    },
    tableOrderedTracks(): CatalogTrack[] {
      const base = this.filteredTracks;
      const by = this.groupBy;
      if (by === "none" || !base.length) return base;
      type Group = { key: string; label: string; artist?: string; tracks: CatalogTrack[] };
      const map = new Map<string, Group>();
      for (const t of base) {
        if (by === "artist") {
          const artist = t.artist ?? "—";
          let group = map.get(artist);
          if (!group) {
            group = { key: artist, label: artist, tracks: [] };
            map.set(artist, group);
          }
          group.tracks.push(t);
        } else if (by === "album") {
          const album = t.album ?? "—";
          const artist = t.artist ?? "—";
          const key = `${album}|||${artist}`;
          let group = map.get(key);
          if (!group) {
            group = { key, label: album, artist, tracks: [] };
            map.set(key, group);
          }
          group.tracks.push(t);
        }
      }
      const groups = [...map.values()];
      const settingsStore = useSettingsStore();
      const col: SortableColumn | null = settingsStore.tableSortColumn;
      const dir = settingsStore.tableSortDirection === "desc" ? -1 : 1;
      groups.sort((a, b) => {
        if (col === "year") {
          const aYear = a.tracks.find((t) => t.year != null)?.year ?? 0;
          const bYear = b.tracks.find((t) => t.year != null)?.year ?? 0;
          const diff = aYear - bYear;
          if (diff !== 0) return dir * diff;
        } else if (col === "duration") {
          const aDur = a.tracks.reduce((s, t) => s + (t.duration_secs ?? 0), 0);
          const bDur = b.tracks.reduce((s, t) => s + (t.duration_secs ?? 0), 0);
          const diff = aDur - bDur;
          if (diff !== 0) return dir * diff;
        } else if (col === "artist") {
          const cmp = (a.artist ?? a.label).localeCompare(b.artist ?? b.label, undefined, { sensitivity: "base" });
          if (cmp !== 0) return dir * cmp;
        } else if (col === "album") {
          const cmp = a.label.localeCompare(b.label, undefined, { sensitivity: "base" });
          if (cmp !== 0) return dir * cmp;
        }
        const byLabel = a.label.localeCompare(b.label, undefined, { sensitivity: "base" });
        if (byLabel !== 0) return byLabel;
        return (a.artist ?? "").localeCompare(b.artist ?? "", undefined, { sensitivity: "base" });
      });
      return groups.flatMap((g) => g.tracks);
    },
    queueTracks(state): CatalogTrack[] {
      const idToTrack = new Map(state.tracks.map((t) => [t.id, t]));
      return state.queueTrackIds
        .map((id) => idToTrack.get(id))
        .filter((t): t is CatalogTrack => t != null);
    },
    canUndo(): boolean {
      return this.undoStack.length > 0;
    },
    canRedo(): boolean {
      return this.redoStack.length > 0;
    },
  },
  actions: {
    /** Look up a track ID from its file path. Returns undefined if not found. */
    _trackIdByPath(path: string): number | undefined {
      return this.tracks.find((t) => t.path === path)?.id;
    },
    _currentPlaybackTrack(): CatalogTrack | null {
      if (this.selectedTrackIds.length === 1) {
        const selected = this.tracks.find((track) => track.id === this.selectedTrackIds[0]);
        if (selected) return selected;
      }
      if (this.currentPlayingTrackId == null) return null;
      return this.tracks.find((track) => track.id === this.currentPlayingTrackId) ?? null;
    },
    _ensurePlaybackContext(currentTrackId: number) {
      if (this.playbackContextTrackIds.length > 0) return;
      const tableIds = this.tableOrderedTracks.map((track) => track.id);
      const ids = tableIds.length > 0 ? [...tableIds] : [currentTrackId];
      if (!ids.includes(currentTrackId)) ids.unshift(currentTrackId);
      this.playbackContextTrackIds = ids;
      const currentIndex = ids.indexOf(currentTrackId);
      this.playbackContextPlayedTrackIds = currentIndex >= 0 ? ids.slice(0, currentIndex + 1) : [];
      this.playbackContextSkippedTrackIds = [];
      this.playbackContextShuffleInitialized = false;
    },
    _rebuildPlaybackQueue() {
      if (this.shuffleAllActive || this.playbackContextTrackIds.length === 0) return;
      const split = Math.max(0, Math.min(this.queueSplitIndex, this.queueTrackIds.length));
      const userQueue = this.queueTrackIds.slice(0, split);
      let remaining = remainingContextTrackIds(
        this.playbackContextTrackIds,
        this.playbackContextPlayedTrackIds,
        this.playbackContextSkippedTrackIds,
      );
      if (useSettingsStore().shuffle) remaining = shuffleTrackIds(remaining);
      this.queueTrackIds = [...userQueue, ...remaining];
      this.queueSplitIndex = userQueue.length;
    },
    _startNextPlaybackContextCycle(firstTrackId: number) {
      const context = this.playbackContextTrackIds;
      if (context.length === 0) return;
      const firstIndex = context.indexOf(firstTrackId);
      const first = firstIndex >= 0 ? firstTrackId : context[0];
      const firstContextIndex = firstIndex >= 0 ? firstIndex : 0;
      let remaining = context.filter((_, index) => index !== firstContextIndex);
      if (useSettingsStore().shuffle) remaining = shuffleTrackIds(remaining);
      const split = Math.max(0, Math.min(this.queueSplitIndex, this.queueTrackIds.length));
      const userQueue = this.queueTrackIds.slice(0, split);
      // The first track is about to become current, so it is already in the
      // played set and is not left in the visible up-next queue.
      this.playbackContextPlayedTrackIds = [first];
      this.playbackContextSkippedTrackIds = [];
      this.playbackContextShuffleInitialized = true;
      this.queueTrackIds = [...userQueue, ...remaining];
      this.queueSplitIndex = userQueue.length;
    },
    setCurrentPlaying(id: number | null) {
      const navigation = this.pendingPlaybackNavigation;
      this.pendingPlaybackNavigation = null;
      const changed = id !== this.currentPlayingTrackId;

      // A null id can mean that the track page has not streamed in yet. Keep
      // the playlist/context markers until a real context change replaces them.
      if (id == null) {
        this.currentPlayingTrackId = null;
        this.currentPlaybackFromUserQueue = false;
        return;
      }
      // Metadata refreshes can re-run the selection watcher for the same track.
      // They must not consume a track that the user just re-added to the queue.
      // A new context with the same track ID must still initialize its queue.
      const contextChanged = this.currentPlaybackContextVersion !== this.playbackContextVersion;
      if (!changed && navigation == null && !contextChanged) return;
      this.currentPlaybackContextVersion = this.playbackContextVersion;
      this.currentPlayingTrackId = id;

      if (this.shuffleAllActive) {
        const queueIndex = this.queueTrackIds.indexOf(id);
        if (queueIndex >= 0) {
          this.queueTrackIds = this.queueTrackIds.filter((_, index) => index !== queueIndex);
          if (queueIndex < this.queueSplitIndex) {
            this.queueSplitIndex = Math.max(0, this.queueSplitIndex - 1);
          }
        }
        if (changed) this._topUpShuffleAllQueue();
        return;
      }

      // A paused selection alone must not manufacture an up-next queue.
      // Explicit play, shuffle, and Next actions initialize the context lazily.
      const queueIndex = this.queueTrackIds.indexOf(id);
      let fromUserQueue = queueIndex >= 0 && queueIndex < this.queueSplitIndex;
      if (navigation === "previous") {
        fromUserQueue = !this.playbackContextTrackIds.includes(id);
      }
      if (queueIndex >= 0) {
        this.queueTrackIds = this.queueTrackIds.filter((_, index) => index !== queueIndex);
        if (queueIndex < this.queueSplitIndex) {
          this.queueSplitIndex = Math.max(0, this.queueSplitIndex - 1);
        }
      }

      const skippedIndex = this.playbackContextSkippedTrackIds.indexOf(id);
      if (skippedIndex >= 0) this.playbackContextSkippedTrackIds.splice(skippedIndex, 1);
      const contextWasEmpty = this.playbackContextPlayedTrackIds.length === 0;
      if (!fromUserQueue && this.playbackContextTrackIds.length > 0) {
        if (navigation === "previous") {
          const playedIndex = this.playbackContextPlayedTrackIds.lastIndexOf(id);
          if (playedIndex >= 0) {
            this.playbackContextPlayedTrackIds = this.playbackContextPlayedTrackIds.slice(0, playedIndex + 1);
          } else {
            const contextIndex = this.playbackContextTrackIds.indexOf(id);
            if (contextIndex >= 0) {
              this.playbackContextPlayedTrackIds = this.playbackContextTrackIds.slice(0, contextIndex + 1);
            }
          }
        } else {
          const playedIndex = this.playbackContextPlayedTrackIds.lastIndexOf(id);
          if (playedIndex >= 0) {
            this.playbackContextPlayedTrackIds = this.playbackContextPlayedTrackIds.slice(0, playedIndex + 1);
          } else {
            this.playbackContextPlayedTrackIds = [...this.playbackContextPlayedTrackIds, id];
          }
        }
      }
      this.currentPlaybackFromUserQueue = fromUserQueue;

      const shouldRebuild =
        navigation === "previous" ||
        navigation == null ||
        contextWasEmpty ||
        (useSettingsStore().shuffle && !this.playbackContextShuffleInitialized);
      if (shouldRebuild) this._rebuildPlaybackQueue();
      this.playbackContextShuffleInitialized = true;
      if (changed) this._topUpShuffleAllQueue();
    },
    setPlayingFromPlaylistId(id: number | null) {
      this.playingFromPlaylistId = id;
    },
    setOpenWikipediaModal(value: boolean) {
      this.openWikipediaModal = value;
    },
    setPendingCoverImagePath(path: string | null) {
      this.pendingCoverImagePath = path;
    },
    setReportFilter(kind: null | "missing_metadata" | "duplicates" | "missing_album_cover" | "recently_played" | "most_played") {
      this.reportFilter = kind;
      if (kind === null) this.reportSingleField = null;
    },
    setReportSingleField(field: MissingMetadataField) {
      this.reportSingleField = field;
      this.reportFilter = "missing_metadata";
    },
    toggleRootVisibility(rootPath: string) {
      const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "") || "/";
      const key = norm(rootPath);
      const current = this.hiddenRoots.map(norm);
      const idx = current.indexOf(key);
      if (idx >= 0) {
        this.hiddenRoots = this.hiddenRoots.filter((_, i) => i !== idx);
      } else {
        this.hiddenRoots = [...this.hiddenRoots, rootPath];
      }
      this.persistHiddenRoots();
    },
    isRootHidden(rootPath: string): boolean {
      const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "") || "/";
      const key = norm(rootPath);
      return this.hiddenRoots.some((r) => norm(r) === key);
    },
    hideAllRoots() {
      const rootsList = this.roots;
      if (!rootsList.length) return;
      this.hiddenRoots = rootsList.slice();
      this.persistHiddenRoots();
    },
    showAllRoots() {
      if (this.hiddenRoots.length === 0) return;
      this.hiddenRoots = [];
      this.persistHiddenRoots();
    },
    persistHiddenRoots() {
      if (typeof window === "undefined") return;
      try {
        window.localStorage.setItem(HIDDEN_ROOTS_KEY, JSON.stringify(this.hiddenRoots));
      } catch {
        // ignore
      }
    },
    async loadRoots() {
      if (isMock()) {
        this.roots = MOCK_ROOTS;
        return;
      }
      this.loading = true;
      this.error = null;
      try {
        this.roots = await api.getRoots();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
      } finally {
        this.loading = false;
      }
    },
    /**
     * Load the catalog, showing each page as it arrives.
     *
     * `/api/tracks` is paginated at 500 rows, so a 3k-track library is seven
     * round-trips. This used to await all of them before assigning `tracks`,
     * which meant a spinner for the whole load and no way to interact with the
     * library that had already come down. Now the first page lands in `tracks`
     * immediately and `loading` clears; the rest append under `loadingMore`.
     */
    async loadTracks() {
      if (isMock()) {
        this.tracks = MOCK_TRACKS;
        this.totalTracks = MOCK_TRACKS.length;
        return;
      }
      this.loading = true;
      this.loadingMore = false;
      this.error = null;
      try {
        let first = true;
        for await (const page of api.streamTracks()) {
          this.totalTracks = page.total;
          if (first) {
            const pageIds = new Set(page.tracks.map((t) => t.id));
            // Keep the selected tracks that aren't on the first page yet, so
            // singleTrack doesn't flicker to null mid-reload — the player bar
            // watcher would stop playback and then auto-replay the track when
            // its page arrives.
            const kept = this.tracks.filter(
              (t) => this.selectedTrackIds.includes(t.id) && !pageIds.has(t.id),
            );
            this.tracks = [...page.tracks, ...kept];
            this._onFirstTracksPage();
            // The table is usable from here on; later pages just extend it.
            this.loading = false;
            this.loadingMore = this.tracks.length < page.total;
            first = false;
            this._retryPendingCovers();
          } else {
            const known = new Set(this.tracks.map((t) => t.id));
            this.tracks.push(...page.tracks.filter((t) => !known.has(t.id)));
            this._retryPendingCovers();
          }
        }
        if (first) {
          // An empty catalog still needs the post-load bookkeeping to run.
          this.tracks = [];
          this._onFirstTracksPage();
        }
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
      } finally {
        this.loading = false;
        this.loadingMore = false;
        this.skipSelectionSeed = false;
      }
    },

    /**
     * Bookkeeping that only needs the first page: reconcile the album cover
     * cache, kick off cover prefetching, and seed the selection.
     */
    _onFirstTracksPage() {
      const next: Record<string, CoverInfo | null> = {};
      for (const t of this.tracks) {
        const cover = this.coverCache[t.path];
        if (cover) {
          const key = t.album ?? "—";
          if (!(key in next)) next[key] = cover;
        }
      }
      for (const [albumKey, cover] of Object.entries(this.albumCoverCache)) {
        if (!(albumKey in next)) {
          next[albumKey] = cover;
        }
      }
      this.albumCoverCache = next;
      this._prefetchAllCovers();
      // Seed the selection with the first track so the player bar has a
      // current track — but only on the very first load. On any later reload
      // (rescan, refresh, mode switch) the seed would flip singleTrack and
      // auto-play the first track out of nowhere.
      if (
        this.tracks.length > 0 &&
        this.selectedTrackIds.length === 0 &&
        !this.skipSelectionSeed &&
        !this.hasLoadedTracksOnce
      ) {
        const first = this.tableOrderedTracks[0];
        if (first) this.selectedTrackIds = [first.id];
      }
      this.skipSelectionSeed = false;
      this.hasLoadedTracksOnce = true;
    },
    async addFolder(path: string) {
      this.loading = true;
      this.error = null;
      try {
        const result = await api.addFolder(path);
        this.roots = result.roots;
        await this.loadTracks();
        return result.tracks_added;
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
      }
    },
    async addFolders(paths: string[]) {
      if (!paths.length) return;
      this.loading = true;
      this.error = null;
      try {
        for (const path of paths) {
          await api.rescan(path);
        }
        this.roots = await api.getRoots();
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
      }
    },
    async rescan(rootPath: string) {
      this.loading = true;
      this.error = null;
      try {
        // Local and online modes share the sidecar/server coordinator, detailed
        // history, rename locking, and failure summary.
        await api.rescanDetailed(rootPath, false);
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
      }
    },
    async refreshAll() {
      const roots = [...this.roots];
      if (!roots.length) return;
      this.loading = true;
      this.error = null;
      try {
        for (const rootPath of roots) {
          await api.rescanDetailed(rootPath, false);
        }
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
      }
    },
    async removeFolder(rootPath: string) {
      this.loading = true;
      this.error = null;
      try {
        await api.removeFolder(rootPath);
        await this.loadRoots();
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
      }
    },
    async removeAllFolders() {
      const list = [...this.roots];
      if (!list.length) return;
      this.loading = true;
      this.error = null;
      try {
        for (const rootPath of list) {
          await api.removeFolder(rootPath);
        }
        this.roots = [];
        this.hiddenRoots = [];
        this.persistHiddenRoots();
        await this.loadRoots();
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
      }
    },
    /** Build undo snapshots for the given paths using current store track state. */
    _buildSnapshots(paths: string[]): UndoSnapshot[] {
      return paths
        .map((path): UndoSnapshot | null => {
          const track = this.tracks.find((t) => t.path === path);
          if (!track) return null;
          const cover = this.coverCache[path];
          return {
            trackId: track.id,
            path,
            metadata: {
              title: track.title ?? null,
              artist: track.artist ?? null,
              album: track.album ?? null,
              album_artist: track.album_artist ?? null,
              featuring: track.featuring ?? null,
              year: track.year ?? null,
              genre: track.genre ?? null,
              track_number: track.track_number ?? null,
              disc_number: track.disc_number ?? null,
              picture_base64: cover?.base64 ?? undefined,
            },
            rating: track.rating ?? null,
          };
        })
        .filter((s): s is UndoSnapshot => s != null);
    },

    /** Push an undo entry and clear the redo stack. */
    _pushUndo(paths: string[], description: string, kind: "metadata" | "rating" = "metadata") {
      const snapshots = this._buildSnapshots(paths);
      if (snapshots.length === 0) return;
      const MAX_UNDO = 50;
      this.undoStack = [...this.undoStack.slice(-(MAX_UNDO - 1)), { description, kind, snapshots }];
      this.redoStack = [];
    },

    /** Restore an undo/redo entry's snapshots back to disk + DB. */
    async _applySnapshots(entry: UndoEntry) {
      if (entry.kind === "rating") {
        // Rating-only entries restore the DB rating; no file tags are touched.
        for (const snap of entry.snapshots) {
          const eventId = logRating(snap.trackId, snap.rating);
          await api.setRating(snap.trackId, snap.rating, eventId);
        }
        await this.loadTracks();
        return;
      }
      let hadBackupTrack = false;
      for (const snap of entry.snapshots) {
        await api.patchMetadata(snap.trackId, snap.metadata, false);
        if (!hadBackupTrack) {
          const backup = await api.getLatestBackup(snap.trackId).catch(() => null);
          if (backup) hadBackupTrack = true;
        }
        if ("picture_base64" in snap.metadata && snap.metadata.picture_base64 !== undefined) {
          this.invalidateCover(snap.path);
        }
      }
      if (hadBackupTrack) this.sessionBackupCount += 1;
      await this.loadTracks();
    },

    /**
     * Q1: warn before writing tags in place (no backup by default). Shows a
     * one-time warning on the first tag write (persisted) and a warning on
     * every bulk edit. Returns false when the user cancels, so the caller
     * aborts the write without pushing undo or touching disk.
     */
    async _confirmTagWrite(trackCount: number): Promise<boolean> {
      const settingsStore = useSettingsStore();
      if (trackCount > 1) {
        const ok = confirm(
          `Write tags to ${trackCount} tracks? This changes the files on disk in place.`,
        );
        if (ok) settingsStore.setTagWriteWarned(true);
        return ok;
      }
      if (!settingsStore.tagWriteWarned) {
        const ok = confirm("Writing tags changes the files on disk in place. Continue?");
        if (ok) settingsStore.setTagWriteWarned(true);
        return ok;
      }
      return true;
    },

    async writeMetadata(path: string, update: import("../types").MetadataUpdate, description?: string): Promise<boolean> {
      const settingsStore = useSettingsStore();
      if (!(await this._confirmTagWrite(1))) return false;
      // Snapshot current state for undo before applying the change
      const trackTitle = this.tracks.find((t) => t.path === path)?.title ?? path;
      this._pushUndo([path], description ?? `Edit "${trackTitle}"`);
      const id = this._trackIdByPath(path);
      if (id == null) throw new Error(`Track not found: ${path}`);
      await api.patchMetadata(id, update, settingsStore.backupBeforeWrite);
      this.invalidateCover(path);
      await this.loadTracks();
      return true;
    },
    async writeMetadataBulk(paths: string[], update: import("../types").MetadataUpdate): Promise<boolean> {
      if (paths.length === 0) return false;
      if (!(await this._confirmTagWrite(paths.length))) return false;
      // Snapshot current state for undo before applying the change
      this._pushUndo(paths, `Edit ${paths.length} tracks`);
      this.loading = true;
      this.error = null;
      this.bulkCancelled = false;
      this.bulkProgress = { current: 0, total: paths.length };
      try {
        // Use batch endpoint when possible, fall back to per-track otherwise
        const items = paths
          .map((path) => {
            const id = this._trackIdByPath(path);
            return id != null ? { id, update } as const : null;
          })
          .filter((item): item is { id: number; update: import("../types").MetadataUpdate } => item != null);
        if (items.length > 0) {
          await api.patchMetadataBatch(items);
        }
        for (const path of paths) {
          if (this.bulkCancelled) break;
          this.invalidateCover(path);
        }
        this.bulkProgress = { current: paths.length, total: paths.length };
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
        this.bulkProgress = null;
      }
      return true;
    },
    async undo() {
      const entry = this.undoStack.pop();
      if (!entry) return;
      // Capture current state of affected tracks so redo can restore it
      const currentPaths = entry.snapshots.map((s) => s.path);
      const redoSnapshots = this._buildSnapshots(currentPaths);
      if (redoSnapshots.length > 0) {
        this.redoStack = [
          ...this.redoStack.slice(-(50 - 1)),
          { description: entry.description, kind: entry.kind, snapshots: redoSnapshots },
        ];
      }
      await this._applySnapshots(entry);
    },
    async redo() {
      const entry = this.redoStack.pop();
      if (!entry) return;
      // Capture current state of affected tracks so undo can restore it
      const currentPaths = entry.snapshots.map((s) => s.path);
      const undoSnapshots = this._buildSnapshots(currentPaths);
      if (undoSnapshots.length > 0) {
        this.undoStack = [
          ...this.undoStack.slice(-(50 - 1)),
          { description: entry.description, kind: entry.kind, snapshots: undoSnapshots },
        ];
      }
      await this._applySnapshots(entry);
    },
    /** Bulk write with per-track custom updates. Pushes a single undo entry. */
    async writeMetadataCustomBulk(
      updates: { path: string; update: import("../types").MetadataUpdate }[],
    ): Promise<boolean> {
      if (updates.length === 0) return false;
      if (!(await this._confirmTagWrite(updates.length))) return false;
      const paths = updates.map((u) => u.path);
      this._pushUndo(paths, `Edit ${paths.length} tracks`);
      this.loading = true;
      this.error = null;
      this.bulkCancelled = false;
      this.bulkProgress = { current: 0, total: updates.length };
      const settingsStore = useSettingsStore();
      try {
        for (let i = 0; i < updates.length; i++) {
          if (this.bulkCancelled) break;
          const { path, update } = updates[i];
          const id = this._trackIdByPath(path);
          if (id == null) continue;
          await api.patchMetadata(id, update, settingsStore.backupBeforeWrite);
          this.invalidateCover(path);
          this.bulkProgress = { current: i + 1, total: updates.length };
        }
        await this.loadTracks();
      } catch (e) {
        this.error = e instanceof Error ? e.message : String(e);
        throw e;
      } finally {
        this.loading = false;
        this.bulkProgress = null;
      }
      return true;
    },
    async setRatingForSelection(rating: number | null) {
      const paths = this.selectedTracks.map((t) => t.path);
      if (paths.length) await this.setRating(paths, rating);
    },
    getTracksForAlbum(album: string, albumArtist: string): CatalogTrack[] {
      const normAlbum = album.trim().toLowerCase();
      const normArtist = albumArtist.trim().toLowerCase();
      return this.tracks.filter((t) => {
        const tAlbum = (t.album ?? "").trim().toLowerCase();
        const tArtist = (t.album_artist ?? "").trim().toLowerCase();
        return tAlbum === normAlbum && tArtist === normArtist;
      });
    },
    restoreSession(queueTrackIds: number[], queueSplitIndex = 0) {
      const existingIds = new Set(this.tracks.map((t) => t.id));
      const valid = queueTrackIds.filter((id) => existingIds.has(id));
      if (valid.length === 0) return;
      const settingsStore = useSettingsStore();
      const currentId = settingsStore.sessionCurrentTrackId;
      const history = playHistory.value.filter((id) => existingIds.has(id));
      const context = [...history];
      if (currentId != null && existingIds.has(currentId)) context.push(currentId);
      context.push(...valid);
      this.queueTrackIds = valid;
      this.queueSplitIndex = Math.max(0, Math.min(queueSplitIndex, valid.length));
      this.playbackContextTrackIds = context;
      this.playbackContextPlayedTrackIds = currentId == null ? [] : [...history, currentId];
      this.playbackContextSkippedTrackIds = [];
      this.playbackContextShuffleInitialized = true;
      this.currentPlaybackFromUserQueue = false;
      this.pendingPlaybackNavigation = null;
      this.playbackContextVersion += 1;
      this.shuffleAllActive = false;
      this.shuffleAllPoolIds = [];
    },
    async recordPlay(path: string) {
      if (isMock()) return;
      const id = this._trackIdByPath(path);
      if (id == null) return;
      const now = Math.floor(Date.now() / 1000);
      this.tracks = this.tracks.map((t) =>
        t.path === path
          ? { ...t, play_count: (t.play_count ?? 0) + 1, last_played_at: now }
          : t,
      );
      try {
        // Q19: attribute the play to this device's name in the server's play
        // history. Wrapped: logged locally first; the event id makes the
        // server dedup replays.
        const eventId = logPlay(id, { deviceName: useSettingsStore().deviceName });
        await api.recordPlay(id, useSettingsStore().deviceName, eventId);
        void syncPendingEvents();
      } catch {
        // Non-critical; ignore errors silently.
      }
    },
    async setRating(paths: string[], rating: number | null) {
      if (paths.length === 0) return;
      // Snapshot current ratings for undo before applying the change
      const label = rating == null ? "no rating" : `${rating} star${rating === 1 ? "" : "s"}`;
      this._pushUndo(paths, paths.length > 1 ? `Rate ${paths.length} tracks: ${label}` : `Rate: ${label}`, "rating");
      this.tracks = this.tracks.map((t) =>
        paths.includes(t.path) ? { ...t, rating } : t,
      );
      for (const path of paths) {
        const id = this._trackIdByPath(path);
        if (id == null) continue;
        // Wrapped: log locally with an event id; the server dedups replays.
        const eventId = logRating(id, rating);
        await api.setRating(id, rating, eventId);
      }
      void syncPendingEvents();
    },
    toggleSelection(id: number) {
      const i = this.selectedTrackIds.indexOf(id);
      if (i >= 0) {
        this.selectedTrackIds = this.selectedTrackIds.filter((x) => x !== id);
      } else {
        this.selectedTrackIds = [...this.selectedTrackIds, id];
      }
    },
    clearSelection() {
      this.selectedTrackIds = [];
    },
    setSelection(ids: number[]) {
      this.selectedTrackIds = [...ids];
    },
    setMultiSelectMode(value: boolean) {
      this.multiSelectMode = value;
    },
    setSearchQuery(q: string) {
      this.searchQuery = q;
      this.searchResults = null;
      persistFilterState(q, this.filterMinRating, this.filterGenre);
      if (_searchDebounceTimer) {
        clearTimeout(_searchDebounceTimer);
        _searchDebounceTimer = null;
      }
      if (q.trim().length < 2) return;
      _searchDebounceTimer = setTimeout(async () => {
        _searchDebounceTimer = null;
        if (isMock()) return;
        try {
          const results = await api.searchTracks(q);
          if (this.searchQuery === q && results.length > 0) {
            this.searchResults = results;
          }
        } catch {
          // Leave searchResults null → JS filter continues showing results
        }
      }, 300);
    },
    setFilterMinRating(rating: number | null) {
      this.filterMinRating = rating;
      persistFilterState(this.searchQuery, rating, this.filterGenre);
    },
    setFilterGenre(genre: string | null) {
      this.filterGenre = genre;
      persistFilterState(this.searchQuery, this.filterMinRating, genre);
    },
    setRevealTrackId(id: number | null) {
      this.revealTrackId = id;
    },
    setBulkProgress(progress: { current: number; total: number } | null) {
      this.bulkProgress = progress;
      if (progress === null) this.bulkCancelled = false;
    },
    setBulkCancelled(value: boolean) {
      this.bulkCancelled = value;
    },
    setGroupBy(mode: "none" | "artist" | "album") {
      this.groupBy = mode;
    },
    /**
     * Replace the queue with a played context (mix, album, playlist, shuffle
     * all, …). The whole queue becomes the "System queue" (split = 0).
     */
    setQueueFromContext(trackIds: number[]) {
      this.queueTrackIds = [...trackIds];
      this.queueSplitIndex = 0;
      this.playbackContextTrackIds = [...trackIds];
      this.playbackContextPlayedTrackIds = [];
      this.playbackContextSkippedTrackIds = [];
      this.playbackContextShuffleInitialized = false;
      this.currentPlaybackFromUserQueue = false;
      this.pendingPlaybackNavigation = null;
      this.playbackContextVersion += 1;
      replacePlayHistory([]);
      // A new context must not inherit an old library-wide shuffle pool.
      this.shuffleAllActive = false;
      this.shuffleAllPoolIds = [];
      // A new playback context is not a playlist unless the caller says so
      // right after this call (playlist play paths set it explicitly).
      this.playingFromPlaylistId = null;
    },
    /** Start a complete playback context through one consistent code path. */
    playContext(
      trackIds: number[],
      options: {
        shuffle?: boolean;
        startTrackId?: number;
        playlistId?: number;
        entries?: { entryId: number; trackId: number }[];
        playlistName?: string;
      } = {},
    ): number | null {
      if (trackIds.length === 0) return null;
      this.setQueueFromContext(trackIds);
      if (options.playlistId != null) {
        const entries = options.entries ?? trackIds.map((trackId) => ({ entryId: -1, trackId }));
        this.setActivePlaylist(options.playlistId, entries, options.playlistName);
        this.setPlayingFromPlaylistId(options.playlistId);
      } else {
        this.clearActivePlaylist();
        this.setPlayingFromPlaylistId(null);
      }
      const settingsStore = useSettingsStore();
      if (options.shuffle != null) settingsStore.setShuffle(options.shuffle);
      this.playbackContextShuffleInitialized = false;
      const startTrackId = options.startTrackId ??
        (options.shuffle ? trackIds[Math.floor(Math.random() * trackIds.length)] : trackIds[0]);
      this.setSelection([startTrackId]);
      this.setPlayRequestTrackId(startTrackId);
      if (this.currentPlayingTrackId === startTrackId) this.setCurrentPlaying(startTrackId);
      return startTrackId;
    },
    _firstKnownTrack(trackIds: readonly number[]): CatalogTrack | null {
      for (const id of trackIds) {
        const track = this.tracks.find((candidate) => candidate.id === id);
        if (track) return track;
      }
      return null;
    },
    getNextPlaybackTrack(forAutoAdvance = false): CatalogTrack | null {
      const current = this._currentPlaybackTrack();
      if (!current) return null;
      const settingsStore = useSettingsStore();
      const known = (id: number) => this.tracks.some((track) => track.id === id);
      const futureId = peekPlayFuture(known);
      if (futureId != null) {
        const futureTrack = this.tracks.find((track) => track.id === futureId);
        if (futureTrack) return futureTrack;
      }
      if (forAutoAdvance && settingsStore.repeat === "one") return current;

      if (this.shuffleAllActive) return this._firstKnownTrack(this.queueTrackIds);

      const userQueue = this.queueTrackIds.slice(0, this.queueSplitIndex);
      const userNext = this._firstKnownTrack(userQueue);
      if (userNext) return userNext;
      const systemNext = this._firstKnownTrack(this.queueTrackIds.slice(this.queueSplitIndex));
      if (systemNext) return systemNext;
      if (this.queueTrackIds.length > 0) return null;

      if (this.playbackContextTrackIds.length > 0) {
        const remaining = remainingContextTrackIds(
          this.playbackContextTrackIds,
          this.playbackContextPlayedTrackIds,
          this.playbackContextSkippedTrackIds,
        );
        const remainingNext = this._firstKnownTrack(remaining);
        if (remainingNext) return remainingNext;
        if (settingsStore.repeat === "all") {
          const first = nextContextCycleStart(this.playbackContextTrackIds, current.id);
          return first == null ? null : this._firstKnownTrack([first]);
        }
        if (settingsStore.continuousPlayback) {
          const table = this.tableOrderedTracks;
          const index = table.findIndex((track) => track.id === current.id);
          return table[index + 1] ?? table[0] ?? null;
        }
        return null;
      }

      const table = this.tableOrderedTracks;
      if (table.length === 0) return null;
      if (settingsStore.shuffle) {
        const others = table.filter((track) => track.id !== current.id);
        return others.length > 0 ? others[Math.floor(Math.random() * others.length)] : null;
      }
      const index = table.findIndex((track) => track.id === current.id);
      if (index >= 0 && index + 1 < table.length) return table[index + 1];
      if (index < 0) return table[0];
      if (settingsStore.repeat === "all" || settingsStore.continuousPlayback) return table[0];
      return null;
    },
    getPreviousPlaybackTrack(): CatalogTrack | null {
      const current = this._currentPlaybackTrack();
      if (!current) return null;
      const known = (id: number) => this.tracks.some((track) => track.id === id);
      for (let index = playHistory.value.length - 1; index >= 0; index--) {
        const id = playHistory.value[index];
        if (!known(id)) continue;
        return this.tracks.find((track) => track.id === id) ?? null;
      }
      if (this.currentPlaybackFromUserQueue) return null;
      const playedIndex = this.playbackContextPlayedTrackIds.lastIndexOf(current.id);
      if (playedIndex > 0) {
        return this._firstKnownTrack([this.playbackContextPlayedTrackIds[playedIndex - 1]]);
      }
      if (playedIndex === 0) return null;
      const contextIndex = this.playbackContextTrackIds.indexOf(current.id);
      if (contextIndex > 0) return this._firstKnownTrack([this.playbackContextTrackIds[contextIndex - 1]]);
      const table = this.tableOrderedTracks;
      const tableIndex = table.findIndex((track) => track.id === current.id);
      return tableIndex > 0 ? table[tableIndex - 1] : null;
    },
    playNextPlaybackTrack(forAutoAdvance = false): CatalogTrack | null {
      const current = this._currentPlaybackTrack();
      if (current && !this.shuffleAllActive && this.playbackContextTrackIds.length === 0) {
        this._ensurePlaybackContext(current.id);
        this._rebuildPlaybackQueue();
        this.playbackContextShuffleInitialized = true;
      }
      const next = this.getNextPlaybackTrack(forAutoAdvance);
      if (!next) return null;
      if (next.id === current?.id) return next;
      const settingsStore = useSettingsStore();
      if (!this.shuffleAllActive && this.playbackContextTrackIds.length > 0) {
        const known = (id: number) => this.tracks.some((track) => track.id === id);
        const fromHistory = peekPlayFuture(known) === next.id;
        const remaining = remainingContextTrackIds(
          this.playbackContextTrackIds,
          this.playbackContextPlayedTrackIds,
          this.playbackContextSkippedTrackIds,
        );
        const contextExhausted = this.queueTrackIds.length === 0 && remaining.length === 0;
        if (contextExhausted && !fromHistory && settingsStore.repeat === "all") {
          this._startNextPlaybackContextCycle(next.id);
        } else if (this.queueTrackIds.length === 0 && remaining.length > 0 && !fromHistory) {
          this._rebuildPlaybackQueue();
        }
      }
      this.pendingPlaybackNavigation = "next";
      this.setPlayRequestTrackId(next.id);
      this.clearSelection();
      this.toggleSelection(next.id);
      return next;
    },
    playPreviousPlaybackTrack(): CatalogTrack | null {
      const current = this._currentPlaybackTrack();
      if (!current) return null;
      const known = (id: number) => this.tracks.some((track) => track.id === id);
      const backId = stepBackPlayHistory(current.id, known);
      const target = backId == null
        ? this.getPreviousPlaybackTrack()
        : this.tracks.find((track) => track.id === backId) ?? null;
      if (!target) return null;
      if (target.id === current.id) return target;
      this.pendingPlaybackNavigation = "previous";
      this.setPlayRequestTrackId(target.id);
      this.clearSelection();
      this.toggleSelection(target.id);
      return target;
    },
    setShuffleEnabled(value: boolean) {
      const settingsStore = useSettingsStore();
      if (settingsStore.shuffle === value) return;
      settingsStore.setShuffle(value);
      if (this.shuffleAllActive) return;
      const current = this._currentPlaybackTrack();
      if (current) this._ensurePlaybackContext(current.id);
      this.playbackContextShuffleInitialized = true;
      this._rebuildPlaybackQueue();
    },
    /**
     * User "Add to queue": insert at the split boundary (end of "Your queue")
     * so additions take precedence over the "System queue". With no system
     * entries (split == length) this is a plain append, as before.
     */
    addToQueue(trackIds: number[]) {
      if (!trackIds.length) return;
      const existing = new Set(this.queueTrackIds);
      const toAdd = trackIds.filter((id) => !existing.has(id));
      for (const id of toAdd) existing.add(id);
      const at = Math.max(0, Math.min(this.queueSplitIndex, this.queueTrackIds.length));
      this.queueTrackIds = [
        ...this.queueTrackIds.slice(0, at),
        ...toAdd,
        ...this.queueTrackIds.slice(at),
      ];
      this.queueSplitIndex = at + toAdd.length;
    },
    addTracksToQueue(tracks: CatalogTrack[]) {
      this.addToQueue(tracks.map((t) => t.id));
    },
    removeFromQueueAtIndex(index: number) {
      if (index < 0 || index >= this.queueTrackIds.length) return;
      const id = this.queueTrackIds[index];
      const isSystemContextEntry =
        index >= this.queueSplitIndex &&
        this.playbackContextTrackIds.length > 0 &&
        !this.shuffleAllActive;
      this.queueTrackIds = this.queueTrackIds.filter((_, i) => i !== index);
      if (index < this.queueSplitIndex) this.queueSplitIndex = Math.max(0, this.queueSplitIndex - 1);
      if (isSystemContextEntry) this.playbackContextSkippedTrackIds.push(id);
    },
    reorderQueue(fromIndex: number, toIndex: number) {
      if (fromIndex === toIndex) return;
      if (fromIndex < 0 || fromIndex >= this.queueTrackIds.length) return;
      if (toIndex < 0 || toIndex >= this.queueTrackIds.length) return;
      const id = this.queueTrackIds[fromIndex];
      const next = this.queueTrackIds.filter((_, i) => i !== fromIndex);
      next.splice(toIndex, 0, id);
      this.queueTrackIds = next;
      // toIndex is the insertion slot in the shortened array, i.e. the moved
      // entry's final index. Compare it against the ORIGINAL split: landing
      // inside the user region keeps the side, landing past it flips it.
      const split = this.queueSplitIndex;
      if (fromIndex < split && toIndex >= split) {
        this.queueSplitIndex = Math.max(0, split - 1);
      } else if (fromIndex >= split && toIndex < split) {
        this.queueSplitIndex = Math.min(next.length, split + 1);
      }
    },
    clearQueue() {
      this.queueTrackIds = [];
      this.queueSplitIndex = 0;
      this.playbackContextTrackIds = [];
      this.playbackContextPlayedTrackIds = [];
      this.playbackContextSkippedTrackIds = [];
      this.playbackContextShuffleInitialized = false;
      this.currentPlaybackFromUserQueue = false;
      this.pendingPlaybackNavigation = null;
      this.playbackContextVersion += 1;
      replacePlayHistory([]);
      // An explicit clear also ends a running "Shuffle all" so it does not refill.
      this.shuffleAllActive = false;
      this.shuffleAllPoolIds = [];
    },
    /**
     * Q32: switching local ↔ online — the queue, selection, roots and tracks
     * all belong to the other catalog, so they are cleared (loadRoots /
     * loadTracks only replace them on success; without this a failed load
     * would leave the other mode's folders/tracks showing under the new mode).
     */
    clearQueueAndSelection() {
      this.clearQueue();
      this.clearSelection();
      this.setCurrentPlaying(null);
      // A pending play request belongs to the old catalog — its id can
      // collide with a track id in the new one and auto-play on load.
      this.setPlayRequestTrackId(null);
      // Don't re-seed the selection from the new catalog's first track.
      this.skipSelectionSeed = true;
      this.roots = [];
      this.tracks = [];
      this.totalTracks = 0;
      this.error = null;
      playHistory.value = [];
      playFuture.value = [];
    },
    /**
     * Q23: "Shuffle all" — replace the queue with a shuffled batch of the
     * given tracks and start playing the first one. The rest of the library
     * stays in a pool that tops the queue up as it drains.
     */
    startShuffleAll(tracks: CatalogTrack[]) {
      if (tracks.length === 0) return;
      const settingsStore = useSettingsStore();
      // Shuffle-all is its own ordering; the random-next toggle would fight it.
      settingsStore.setShuffle(false);
      const shuffled = shuffleTrackIds(tracks.map((track) => track.id));
      const batch = shuffled.slice(0, SHUFFLE_ALL_BATCH);
      this.shuffleAllPoolIds = shuffled.slice(batch.length);
      this.shuffleAllActive = true;
      this.playbackContextTrackIds = [];
      this.playbackContextPlayedTrackIds = [];
      this.playbackContextSkippedTrackIds = [];
      this.playbackContextShuffleInitialized = true;
      this.currentPlaybackFromUserQueue = false;
      this.pendingPlaybackNavigation = null;
      this.playbackContextVersion += 1;
      replacePlayHistory([]);
      this.clearActivePlaylist();
      this.playingFromPlaylistId = null;
      // A new context replaces the queue — queued tracks belonged to the previous context.
      this.queueTrackIds = [...batch];
      this.queueSplitIndex = 0;
      const first = batch[0];
      this.setPlayRequestTrackId(first);
      this.clearSelection();
      this.toggleSelection(first);
      if (this.currentPlayingTrackId === first) this.setCurrentPlaying(first);
    },
    /** Top up the queue from the "Shuffle all" pool when it runs low. */
    _topUpShuffleAllQueue() {
      if (!this.shuffleAllActive || this.shuffleAllPoolIds.length === 0) return;
      if (this.queueTrackIds.length > 1) return;
      const inQueue = new Set(this.queueTrackIds);
      const remaining = this.shuffleAllPoolIds.filter((id) => !inQueue.has(id));
      if (remaining.length === 0) {
        this.shuffleAllPoolIds = [];
        return;
      }
      const batch = remaining.slice(0, SHUFFLE_ALL_BATCH);
      this.shuffleAllPoolIds = remaining.slice(batch.length);
      this.queueTrackIds = [...this.queueTrackIds, ...batch];
    },
    setPlayRequestTrackId(id: number | null) {
      this.playRequestTrackId = id;
    },
    setInternalQueueDrag(value: boolean, trackIds?: number[]) {
      this.isInternalQueueDrag = value;
      this.pendingDragTrackIds = value ? (trackIds ?? null) : null;
    },
    setActivePlaylist(
      id: number,
      entries: { entryId: number; trackId: number }[],
      name?: string,
    ) {
      this.activePlaylistId = id;
      this.activePlaylistName = name ?? null;
      this.activePlaylistTrackIds = entries.map((e) => e.trackId);
      this.activePlaylistEntryIds = entries.map((e) => e.entryId);
      if (this.currentPlayingTrackId === null) {
        this.clearSelection();
        if (entries.length > 0) {
          this.selectedTrackIds = [entries[0].trackId];
        }
      }
    },
    clearActivePlaylist() {
      this.activePlaylistId = null;
      this.activePlaylistName = null;
      this.activePlaylistTrackIds = null;
      this.activePlaylistEntryIds = null;
      if (this.currentPlayingTrackId === null) {
        this.clearSelection();
      }
    },
    getCover(path: string): CoverInfo | null | undefined {
      // Reading is what marks a cover as still in use: whatever is on screen is
      // re-read every render, so touching here keeps the visible set at the
      // young end and eviction claims only covers nothing is looking at.
      // Without this the cache evicts by insertion order, throws away art that
      // is currently displayed, and TrackAlbumArt immediately refetches it —
      // covers popping in and out with the view completely still.
      //
      // A cached miss is stored as null, never undefined, so undefined means
      // "not cached" and there is nothing to touch.
      const cover = this.coverCache[path];
      if (cover !== undefined) this._touchCover(path);
      return cover;
    },
    getCoverDataUrl(path: string): string | null {
      const c = this.getCover(path);
      if (!c) return null;
      return `data:${c.mime};base64,${c.base64}`;
    },
    /** Move a cached path to the most-recently-used end. */
    _touchCover(path: string) {
      _coverOrder.delete(path);
      _coverOrder.add(path);
    },
    /** Evict least-recently-used entries once the cache exceeds MAX_COVERS. */
    _pruneCoverCache() {
      if (_coverOrder.size <= MAX_COVERS) return;
      for (const path of _coverOrder) {
        if (_coverOrder.size <= MAX_COVERS) break;
        _coverOrder.delete(path);
        delete this.coverCache[path];
      }
    },
    /** Set a cover entry in the cache and update LRU order. */
    _setCover(path: string, cover: CoverInfo | null | undefined) {
      this._touchCover(path);
      // Mutated in place, never `{ ...this.coverCache, [path]: … }`. Replacing
      // the object invalidates every reader of every key, so one arriving cover
      // re-ran the watchEffect of every mounted TrackAlbumArt — thousands of
      // them while a library prefetches. An in-place write only wakes the
      // components looking at this one path.
      this.coverCache[path] = cover ?? null;
      this._pruneCoverCache();
    },
    /**
     * Forget one path's cover, e.g. after its artwork was rewritten.
     *
     * Goes through here rather than replacing `coverCache` wholesale: the LRU
     * order is separate bookkeeping that has to drop the path too, or it keeps
     * a phantom entry that later evicts a live cover in its place.
     */
    invalidateCover(path: string) {
      _coverOrder.delete(path);
      delete this.coverCache[path];
    },
    /** Drop every cached cover, e.g. when the server connection changes. */
    clearCoverCache() {
      _coverGeneration++;
      _coverOrder.clear();
      _coverInFlight.clear();
      _coverQueue.length = 0;
      _coverPending.clear();
      this.coverCache = {};
      this.albumCoverCache = {};
    },
    _drainCoverQueue() {
      while (_coverActive < COVER_CONCURRENCY && _coverQueue.length > 0) {
        const path = _coverQueue.shift()!;
        if (path in this.coverCache) {
          _coverInFlight.delete(path);
          continue;
        }
        _coverActive++;
        const generation = _coverGeneration;
        const run = async () => {
          try {
            let cover: CoverInfo | null;
            if (isMock()) {
              cover = null;
            } else {
              const id = this._trackIdByPath(path);
              if (id == null) {
                // Track not in the loaded pages yet — don't cache a null miss
                // (that would stick until reload); retry when pages arrive.
                if (generation === _coverGeneration) _coverPending.add(path);
                return;
              }
              cover = await api.getCover(id);
            }
            if (generation !== _coverGeneration) return;
            this._setCover(path, cover);
            const track = this.tracks.find((t) => t.path === path);
            if (track) {
              const albumKey = track.album ?? "—";
              if (!this.albumCoverCache[albumKey]) {
                this.albumCoverCache[albumKey] = cover;
              }
            }
          } catch {
            if (generation === _coverGeneration) this._setCover(path, null);
          } finally {
            _coverInFlight.delete(path);
            _coverActive--;
            this._drainCoverQueue();
          }
        };
        run();
      }
    },
    fetchCover(path: string) {
      if (path in this.coverCache) return;
      if (_coverInFlight.has(path) || _coverPending.has(path)) return;
      _coverInFlight.add(path);
      _coverQueue.push(path);
      this._drainCoverQueue();
    },
    /**
     * Re-queue cover fetches that were requested before their track's catalog
     * page arrived. Called after every streamed page in loadTracks().
     */
    _retryPendingCovers() {
      for (const p of [..._coverPending]) {
        if (p in this.coverCache) {
          _coverPending.delete(p);
          continue;
        }
        if (this._trackIdByPath(p) != null) {
          _coverPending.delete(p);
          this.fetchCover(p);
        }
      }
    },
    boostCoverPriority(path: string) {
      if (path in this.coverCache || !_coverInFlight.has(path)) return;
      const idx = _coverQueue.indexOf(path);
      if (idx > 0) {
        _coverQueue.splice(idx, 1);
        _coverQueue.unshift(path);
      }
    },
    /**
     * Warm the cache with one cover per album, up to what the cache holds.
     *
     * Unbounded, this queued a fetch for every album in the library; past
     * MAX_COVERS each completion evicted an earlier one, so a large library
     * spent the whole prefetch evicting itself — including covers on screen.
     */
    _prefetchAllCovers() {
      const seen = new Set<string>();
      for (const track of this.tracks) {
        if (seen.size >= MAX_COVERS) break;
        if (!track.has_cover) continue;
        const albumKey = track.album ?? "—";
        if (seen.has(albumKey)) continue;
        seen.add(albumKey);
        this.fetchCover(track.path);
      }
    },
  },
});
