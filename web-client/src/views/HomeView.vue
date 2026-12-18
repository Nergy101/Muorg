<template>
  <div class="absolute inset-0 flex flex-col overflow-hidden bg-background">
    <div ref="scroller" class="min-h-0 flex-1 overflow-y-auto pb-[var(--bottom-inset)]">
      <!-- Search bar at the top: Enter (or the search icon) opens the search
           page with the query (/search?q=…). -->
      <div class="content-col px-4 pb-2 pt-3">
        <div
          class="glass-field flex h-11 items-center gap-2 rounded-full px-4 focus-within:outline focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-primary"
        >
          <MageIcon name="search" class="h-4 w-4 shrink-0 text-on-surface-variant" />
          <input
            v-model="homeQuery"
            type="text"
            placeholder="Search"
            aria-label="Search"
            class="search-input min-w-0 flex-1 bg-transparent text-body-lg text-on-surface outline-none placeholder:text-on-surface-variant"
            @keyup.enter="goSearch"
          />
          <button
            v-if="homeQuery"
            type="button"
            class="shrink-0 text-on-surface-variant"
            aria-label="Clear search"
            @click="homeQuery = ''"
          >
            <MageIcon name="multiply" class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="shrink-0 text-on-surface-variant"
            aria-label="Search"
            :disabled="!homeQuery.trim()"
            @click="goSearch"
          >
            <MageIcon name="arrow-right" class="h-4 w-4" />
          </button>
        </div>
      </div>

      <!-- Brand row: the Muorg mark and name on the left (as in the sidebar),
           "Shuffle all" + "Play random mix" on the right (mirrors the Android
           app's HomeHeader). On desktop the navbar already shows the logo, so
           the mark is hidden and the button pair is centred at the top. -->
      <div
        class="content-col flex items-center gap-2 px-4 pb-2 pt-4 lg:justify-center"
        :class="collapsed ? 'lg:hidden' : ''"
      >
        <img :src="logoUrl" alt="Muorg" class="h-8 w-8 shrink-0 lg:hidden" />
        <span class="text-title-md font-bold tracking-tight text-on-surface lg:hidden">Muorg</span>
        <div class="flex-1 lg:hidden" />
        <div class="flex items-center gap-2" :class="collapsed ? 'lg:hidden' : ''">
          <button
            type="button"
            class="glass flex h-9 items-center gap-1.5 rounded-full px-3 text-label-lg transition-colors"
            :class="player.shuffleAllActive ? 'text-primary' : 'text-on-surface'"
            aria-label="Shuffle all"
            :aria-pressed="player.shuffleAllActive"
            @click="shuffleAll"
          >
            <MageIcon name="exchange" class="h-4 w-4" />
            <span class="lg:hidden">Shuffle</span>
            <span class="hidden lg:inline">Shuffle all</span>
          </button>
          <button
            type="button"
            class="glass flex h-9 items-center gap-1.5 rounded-full px-3 text-label-lg text-on-surface transition-colors"
            aria-label="Play random mix"
            @click="playRandomMix"
          >
            <MageIcon name="play-circle" class="h-4 w-4" />
            <span class="lg:hidden">Random mix</span>
            <span class="hidden lg:inline">Play random mix</span>
          </button>
        </div>
      </div>

      <!-- Desktop with the rail collapsed: the top bar replaces this row, so
           the shuffle-all / play-random-mix actions move to its right end
           (icon-only, matching the rail's nav buttons). -->
      <Teleport v-if="collapsed && route.name === 'home' && collapsedNavTrailing" :to="collapsedNavTrailing">
        <div class="flex items-center gap-1">
          <button
            type="button"
            class="flex h-10 w-10 items-center justify-center rounded-lg transition-colors"
            :class="player.shuffleAllActive ? 'text-primary' : 'text-on-surface-variant hover:bg-surface-container hover:text-on-surface'"
            aria-label="Shuffle all"
            :aria-pressed="player.shuffleAllActive"
            title="Shuffle all"
            @click="shuffleAll"
          >
            <MageIcon name="exchange" class="h-5 w-5" />
          </button>
          <button
            type="button"
            class="flex h-10 w-10 items-center justify-center rounded-lg text-on-surface-variant transition-colors hover:bg-surface-container hover:text-on-surface"
            aria-label="Play random mix"
            title="Play random mix"
            @click="playRandomMix"
          >
            <MageIcon name="play-circle" class="h-5 w-5" />
          </button>
        </div>
      </Teleport>

      <!-- NER-326: the active listening profile is always visible on Home once
           the server has more than one profile. -->
      <div
        v-if="profilesStore.enabled && profilesStore.activeProfile"
        class="content-col flex items-center gap-2 px-4 pb-1 pt-1 text-body-sm text-on-surface-variant"
      >
        <MageIcon name="user" class="h-4 w-4 text-primary" />
        <span>
          Listening as <span class="font-medium text-primary">{{ profilesStore.activeProfile.name }}</span>
        </span>
      </div>

      <ContinueListeningCard
        v-if="continueListening.card"
        :state="continueListening.card.state"
        :track="continueListening.card.track"
        :busy="continueListening.resuming"
        @resume="continueListening.resume()"
        @dismiss="continueListening.dismiss()"
      />

      <EmptyState
        v-if="libraryEmpty"
        class="content-col"
        title="Your library is empty"
        body="Add music to your server and rescan to see it here."
      />
      <template v-else>
      <!-- Recommended: random albums from the catalog, two grid rows with a
           "Load more" (refresh re-rolls the pool). -->
      <section v-if="shelfViews[0]" class="px-4 pb-4 pt-6">
        <!-- Bottom spacing belongs to the row, not the heading: with `pb-2` on
             the <h2> the flex row centres the button against the padded box and
             it lands a few px below the heading's own centre line. -->
        <div class="flex items-center justify-between gap-3 pb-3">
          <h2 class="flex min-w-0 items-center gap-1.5 text-title-md font-semibold text-on-surface">
            <MageIcon :name="shelfViews[0].icon" class="h-5 w-5 shrink-0 text-primary" />
            {{ shelfViews[0].label }}
          </h2>
          <button
            type="button"
            class="glass flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors lg:hover:bg-surface-container lg:hover:text-on-surface"
            aria-label="New recommendations"
            @click="refreshRecommended"
          >
            <MageIcon
              name="refresh"
              class="h-4 w-4"
              :class="recommendedRefreshing ? 'animate-spin' : ''"
            />
          </button>
        </div>

        <!-- Recommended resolves synchronously from the catalog, so its own
             loading flag never paints — also show skeletons while the catalog
             itself is streaming in (same gate the mixes use). -->
        <ShelfSkeleton v-if="shelfViews[0].loading || lib.loading || lib.loadingMore" :count="shelfViews[0].skeletonCount" :cols="gridCols" />

        <div v-else-if="shelfViews[0].error" class="py-4 text-body-sm text-error">
          Couldn't load {{ shelfViews[0].label.toLowerCase() }}.
        </div>

        <EmptyState v-else-if="shelfViews[0].items.length === 0" compact />

        <template v-else>
          <!-- Same library-style grid, full-width cards, no horizontal scroll. -->
          <div
            class="grid gap-3"
            :style="{ gridTemplateColumns: `repeat(${gridCols}, minmax(0, 1fr))` }"
          >
            <AlbumCard
              v-for="item in shelfViews[0].items"
              :key="item.key"
              :item="item"
              mode="grid"
              class="w-full"
              :is-active="isAlbumActive(item)"
              @open="openAlbum(item)"
              @actions="albumActions = item"
            />
          </div>

          <div v-if="shelfViews[0].hasMore" class="flex justify-center pt-3">
            <button
              type="button"
              class="glass flex h-9 items-center gap-1.5 rounded-full px-4 text-label-lg text-on-surface transition-colors lg:hover:bg-surface-container"
              @click="shelfViews[0].loadMore()"
            >
              <MageIcon name="chevron-down" class="h-4 w-4" />
              Load more
            </button>
          </div>
        </template>
      </section>

      <!-- Mixes: session-stable random ~20-track playlists (two full grid rows on desktop, 8 on
           mobile), never written to the server. Opening one shows its tracks; saving goes
           through the New-playlist flow. -->
      <section class="border-t border-outline/20 px-4 pt-6">
        <div class="flex items-center justify-between gap-3 pb-3">
          <h2 class="flex min-w-0 items-center gap-1.5 text-title-md font-semibold text-on-surface">
            <MageIcon name="color-swatch" class="h-5 w-5 shrink-0 text-primary" />
            Mixes
          </h2>
          <button
            type="button"
            class="glass flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors lg:hover:bg-surface-container lg:hover:text-on-surface"
            aria-label="New mixes"
            @click="refreshMixes"
          >
            <MageIcon
              name="refresh"
              class="h-4 w-4"
              :class="mixesRefreshing ? 'animate-spin' : ''"
            />
          </button>
        </div>

        <ShelfSkeleton
          v-if="mixes.length === 0 && (lib.loading || lib.loadingMore)"
          :count="MIXES_COUNT"
          :cols="gridCols"
        />

        <!-- Preloading the cover collages for all mixes; show skeletons until
             every one is done so the grid appears as a complete set. Note the
             explicit `.value`: mixCoverReady is a plain object (not a store
             proxy), so its ComputedRefs do NOT auto-unwrap in templates. -->
        <ShelfSkeleton
          v-else-if="!mixCoverReady.allReady.value"
          :count="MIXES_COUNT"
          :cols="gridCols"
        />

        <EmptyState v-else-if="mixes.length === 0" compact />

        <!-- Matches the Library's album grid: same column count (2/3/auto-fill
             200px via useGridColumns) and full-width cards, no horizontal
             scroll. -->
        <div
          v-else
          class="grid gap-3 pb-4"
          :style="{ gridTemplateColumns: `repeat(${gridCols}, minmax(0, 1fr))` }"
        >
          <MixCard
            v-for="mix in mixes"
            :key="mix.id"
            :mix="mix"
            class="w-full"
            @open="openMix(mix.id)"
          />
        </div>
      </section>

      <!-- Remaining shelves: Most Played, Recently Played -->
      <section
        v-for="shelf in shelfViews.slice(1)"
        :key="shelf.key"
        class="border-t border-outline/20 px-4 pb-4 pt-6"
      >
        <h2 class="flex items-center gap-1.5 pb-3 text-title-md font-semibold text-on-surface">
          <MageIcon :name="shelf.icon" class="h-5 w-5 text-primary" />
          {{ shelf.label }}
        </h2>

        <ShelfSkeleton v-if="shelf.loading" :count="shelf.skeletonCount" :cols="gridCols" />

        <div v-else-if="shelf.error" class="py-4 text-body-sm text-error">
          Couldn't load {{ shelf.label.toLowerCase() }}.
        </div>

        <EmptyState v-else-if="shelf.items.length === 0" compact />

        <template v-else>
          <!-- Same library-style grid, full-width cards, no horizontal scroll. -->
          <div
            class="grid gap-3"
            :style="{ gridTemplateColumns: `repeat(${gridCols}, minmax(0, 1fr))` }"
          >
            <AlbumCard
              v-for="item in shelf.items"
              :key="item.key"
              :item="item"
              mode="grid"
              class="w-full"
              :is-active="isAlbumActive(item)"
              @open="openAlbum(item)"
              @actions="albumActions = item"
            />
          </div>

          <!-- Shelves start at two rows; this reveals one more row. -->
          <div v-if="shelf.hasMore" class="flex justify-center pt-3">
            <button
              type="button"
              class="glass flex h-9 items-center gap-1.5 rounded-full px-4 text-label-lg text-on-surface transition-colors lg:hover:bg-surface-container"
              @click="shelf.loadMore()"
            >
              <MageIcon name="chevron-down" class="h-4 w-4" />
              Load more
            </button>
          </div>
        </template>
      </section>
      </template>
    </div>

    <!-- Long-press / right-click on any album card on this screen: the same
         album context menu the Library shows (play, playlist, download…). -->
    <AlbumActionsHost :item="albumActions" @close="albumActions = null" />
  </div>
</template>

<script setup lang="ts">
import EmptyState from "../components/EmptyState.vue";
import ContinueListeningCard from "../components/ContinueListeningCard.vue";
import { computed, onActivated, onMounted, reactive, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import MageIcon from "../components/MageIcon.vue";
import AlbumCard from "../components/AlbumCard.vue";
import AlbumActionsHost from "../components/AlbumActionsHost.vue";
import MixCard from "../components/MixCard.vue";
import ShelfSkeleton from "../components/ShelfSkeleton.vue";
import logoUrl from "../assets/muorg-logo.svg";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";
import { useProfilesStore } from "../stores/profiles";
import { useContinueListeningStore } from "../stores/continueListening";
import { getRecentPlayHistory, getTopPlayHistory } from "../api/catalog";
import { useScrollMemory } from "../composables/useScrollMemory";
import { useGridColumns } from "../composables/useGridColumns";
import { sidebarCollapsed as collapsed, collapsedNavTrailing } from "../composables/sidebarCollapsed";
import { useIsDesktop } from "../composables/useIsDesktop";
import { useMixes } from "@shared/composables/useMixes";
import { useMixCoverReady } from "../composables/useMixCoverReady";
import type { AlbumGridItem, CatalogTrack } from "../types";

const route = useRoute();
const router = useRouter();
const lib = useLibraryStore();

/** Home search bar query — Enter/icon opens the search page with it. */
const homeQuery = ref("");
function goSearch(): void {
  const q = homeQuery.value.trim();
  if (!q) return;
  void router.push({ name: "search", query: { q } });
}
/** Nothing to browse yet: the catalog finished loading and holds no tracks. */
const libraryEmpty = computed(() => !lib.loading && !lib.loadingMore && !lib.error && lib.tracks.length === 0);
const player = usePlayerStore();
// NER-326: home's play-history shelves follow the active listening profile
// (undefined while the feature is off, so nothing changes by default).
const profilesStore = useProfilesStore();
const continueListening = useContinueListeningStore();

const scroller = ref<HTMLElement | null>(null);
useScrollMemory(scroller);
// Same column count as the Library album grid (2/3/auto-fill minmax(200px)).
const gridCols = useGridColumns(scroller);

interface Shelf {
  key: string;
  label: string;
  icon: string;
  load: () => Promise<CatalogTrack[]>;
  tracks: CatalogTrack[];
  loading: boolean;
  error: boolean;
  /** Visible grid rows; grows via "Load more" (starts at 2). */
  shownRows: number;
}

const isDesktop = useIsDesktop();

/** Mixes fill two full grid rows on desktop, 8 cards on mobile. */
const MIXES_COUNT = computed(() => (isDesktop.value ? gridCols.value * 2 : 8));

/** Home shelves (Recommended / Most Played / Recently Played) fetch or pick
 *  a larger pool but show only two grid rows at first (gridCols * 2 — 6 on a
 *  3-column desktop, 4 on mobile); "Load more" reveals one more row per press
 *  until the pool is exhausted. */
const SHELF_POOL = 30;
const SHELF_ROWS_INITIAL = 2;

// "Recommended" is just a few randomly chosen albums from the catalog, picked
// once per session so the row stays stable while you browse (a fresh load
// re-rolls).
let recommendedTracksCache: CatalogTrack[] | null = null;
function randomRecommendedTracks(): CatalogTrack[] {
  if (recommendedTracksCache) return recommendedTracksCache;
  // Group the FULL (unfiltered) catalog into albums and pick a pool that have
  // artwork, so the shelf renders regardless of the Library's search/genre
  // filters. Request their covers up front so the cards appear whole.
  const byKey = new Map<string, { coverId: number | null; trackIds: number[] }>();
  for (const t of lib.tracks) {
    const key = lib.keyForTrack(t);
    let g = byKey.get(key);
    if (!g) {
      g = { coverId: null, trackIds: [] };
      byKey.set(key, g);
    }
    g.trackIds.push(t.id);
    if (t.has_cover && g.coverId === null) g.coverId = t.id;
  }
  const withCover = [...byKey.entries()].filter(([, g]) => g.coverId !== null);
  if (withCover.length === 0) return [];
  const picked = [...withCover];
  const n = Math.min(SHELF_POOL, picked.length);
  for (let i = 0; i < n; i++) {
    const j = i + Math.floor(Math.random() * (picked.length - i));
    [picked[i], picked[j]] = [picked[j], picked[i]];
  }
  const chosen = picked.slice(0, n);
  const byId = new Map(lib.tracks.map((t) => [t.id, t]));
  const tracks: CatalogTrack[] = [];
  for (const [, g] of chosen) {
    if (g.coverId !== null && !lib.coverCache.has(g.coverId)) {
      lib.requestCover(g.coverId);
    }
    for (const id of g.trackIds) {
      const t = byId.get(id);
      if (t) tracks.push(t);
    }
  }
  recommendedTracksCache = tracks;
  return tracks;
}

const shelves = reactive<Shelf[]>([
  {
    key: "recommended",
    label: "Recommended",
    icon: "heart",
    load: () => Promise.resolve(randomRecommendedTracks()),
    tracks: [],
    loading: false,
    error: false,
    shownRows: SHELF_ROWS_INITIAL,
  },
  {
    key: "most-played",
    label: "Most Played",
    icon: "chart-up",
    load: () => getTopPlayHistory(SHELF_POOL, 30, profilesStore.activeFilter),
    tracks: [],
    loading: false,
    error: false,
    shownRows: SHELF_ROWS_INITIAL,
  },
  {
    key: "recently-played",
    label: "Recently Played",
    icon: "clock",
    load: () => getRecentPlayHistory(SHELF_POOL, profilesStore.activeFilter),
    tracks: [],
    loading: false,
    error: false,
    shownRows: SHELF_ROWS_INITIAL,
  },
]);

/** Groups a shelf's tracks into albums, in the endpoint's order (recency /
 *  play count), so the shelf reads like a feed rather than an A–Z list. Keys
 *  resolve through the full-catalog grouping so album detail opens the same
 *  album the library grid would show. */
function buildShelfItems(source: CatalogTrack[]): AlbumGridItem[] {
  const map = new Map<string, AlbumGridItem>();
  for (const t of source) {
    const key = lib.keyForTrack(t);
    let item = map.get(key);
    if (!item) {
      const seed = lib.albumByKey(key);
      item = seed
        ? { ...seed, trackCount: 0, totalDurationSecs: 0, coverTrackId: null, hasCover: false, trackIds: [] }
        : {
            key,
            album: t.album ?? "Unknown Album",
            albumArtist: t.album_artist ?? t.artist ?? "Unknown Artist",
            year: null,
            trackCount: 0,
            totalDurationSecs: 0,
            coverTrackId: null,
            hasCover: false,
            trackIds: [],
          };
      map.set(key, item);
    }
    item.trackCount++;
    item.totalDurationSecs += t.duration_secs ?? 0;
    item.trackIds.push(t.id);
    if (t.year && (item.year === null || t.year < item.year)) item.year = t.year;
    if (t.has_cover && !item.hasCover) {
      item.hasCover = true;
      item.coverTrackId = t.id;
    }
  }
  return [...map.values()];
}

/** What the template renders: the shelves plus their grouped items, recomputed
 *  whenever tracks arrive (or the library's grouping settles, so a shelf
 *  rendered before the catalog finished loading still resolves stable keys). */
const shelfViews = computed(() =>
  shelves.map((s) => {
    const grouped = buildShelfItems(s.tracks);
    const cap = s.shownRows * gridCols.value;
    return {
      key: s.key,
      label: s.label,
      icon: s.icon,
      loading: s.loading,
      error: s.error,
      skeletonCount: cap,
      items: grouped.slice(0, cap),
      hasMore: grouped.length > cap,
      loadMore: () => {
        s.shownRows += 1;
      },
    };
  }),
);

async function loadShelf(shelf: Shelf, background = false): Promise<void> {
  if (shelf.loading) return;
  // A background refresh (re-entering the tab) keeps the current rows visible.
  if (!background) shelf.loading = true;
  try {
    shelf.tracks = await shelf.load();
    shelf.error = false;
    // Shelves re-collapse to the initial two rows on every refresh.
    shelf.shownRows = SHELF_ROWS_INITIAL;
  } catch {
    shelf.error = true;
  } finally {
    shelf.loading = false;
  }
}

/**
 * Resolves once the Mixes section has fully settled: the catalog finished
 * streaming, the mixes are rolled, and every mix cover collage has loaded (or
 * definitively failed). An empty library resolves immediately — there are no
 * mixes to wait for.
 */
function waitForMixesReady(): Promise<void> {
  return new Promise((resolve) => {
    const done = () =>
      !lib.loading &&
      !lib.loadingMore &&
      (mixes.value.length === 0 || mixCoverReady.allReady.value);
    if (done()) return resolve();
    const stop = watch(
      () => [lib.loading, lib.loadingMore, mixes.value.length, mixCoverReady.allReady.value] as const,
      () => {
        if (done()) {
          stop();
          resolve();
        }
      },
    );
  });
}

onMounted(async () => {
  // Top of the page first: Recommended and the Mixes (including their cover
  // preloads) finish before the lower shelves' requests go out.
  await loadShelf(shelves[0]);
  await waitForMixesReady();
  for (const shelf of shelves.slice(1)) void loadShelf(shelf);
});

// KeepAlive keeps this view mounted: re-fetch silently when the tab is
// re-entered so "Recently Played" reflects what happened since.
onActivated(() => {
  for (const shelf of shelves) void loadShelf(shelf, true);
});

// Switching the active listening profile re-scopes the two play shelves.
watch(
  () => profilesStore.activeFilter,
  () => {
    for (const shelf of shelves) {
      if (shelf.key === "most-played" || shelf.key === "recently-played") {
        void loadShelf(shelf, true);
      }
    }
  },
);

function isAlbumActive(item: AlbumGridItem): boolean {
  const current = player.currentTrack;
  return current != null && item.trackIds.includes(current.id);
}

function openAlbum(item: AlbumGridItem): void {
  void router.push({ name: "album", params: { albumKey: item.key } });
}

// --- Album context menu ----------------------------------------------------
// Long-press / right-click ("more") on an album card. The menu itself lives
// in AlbumActionsHost, shared with every other screen that shows album cards.

const albumActions = ref<AlbumGridItem | null>(null);

const { mixes, refresh } = useMixes({
  tracks: () => lib.tracks,
  ready: () => !lib.loading && !lib.loadingMore,
  // Two full grid rows on desktop viewports, 8 on mobile.
  count: () => MIXES_COUNT.value,
});
const mixCoverReady = useMixCoverReady(() => mixes.value);
// Live cover-loading state, for probing from devtools while working on the
// mix grid. Dev-only: this is a handle on store internals and there is no
// reason to hand one to every visitor.
if (import.meta.env.DEV) {
  (window as unknown as { __muorg: Record<string, unknown> }).__muorg = {
    get allReady() { return mixCoverReady.allReady.value; },
    get mixCount() { return mixes.value.length; },
    get cacheSize() { return lib.coverCache.size; },
    get pendingSize() { return lib.coverPending.size; },
    get failedSize() { return lib.coverFailed.size; },
  };
}

const mixesRefreshing = ref(false);
function refreshMixes(): void {
  mixesRefreshing.value = true;
  refresh();
  window.setTimeout(() => {
    mixesRefreshing.value = false;
  }, 700);
}

const recommendedRefreshing = ref(false);
function refreshRecommended(): void {
  recommendedTracksCache = null;
  const rec = shelves.find((s) => s.key === "recommended");
  if (!rec) return;
  recommendedRefreshing.value = true;
  void loadShelf(rec).finally(() => {
    recommendedRefreshing.value = false;
  });
}

// The Recommended row samples the catalog on first mount, but the catalog
// streams in page-by-page. Reload it whenever the catalog grows while the row
// is still empty, so it populates as soon as albums are available.
watch(
  () => lib.tracks.length,
  () => {
    const rec = shelves.find((s) => s.key === "recommended");
    if (rec && rec.tracks.length === 0) {
      recommendedTracksCache = null;
      void loadShelf(rec);
    }
  },
);

function openMix(id: number): void {
  void router.push({ name: "mix", params: { id: String(id) } });
}

/** The header's "Shuffle all" (mirrors the Android app's HomeHeader): seeds
 *  the queue with random songs from the catalog. The Library's own shuffle
 *  button passes the filtered catalog; the home header always passes the
 *  whole thing. */
function shuffleAll(): void {
  player.startShuffleAll(lib.tracks);
}

/** Picks one of the session's mixes at random and starts it from a random
 *  track, with the mix's tracks as the queue (same play pattern as the
 *  playlist detail view's shuffle-play). */
function playRandomMix(): void {
  const playable = mixes.value.filter((m) => m.trackIds.length > 0);
  if (playable.length === 0) return;
  const mix = playable[Math.floor(Math.random() * playable.length)];
  const byId = new Map(lib.tracks.map((t) => [t.id, t]));
  const tracks = mix.trackIds
    .map((id) => byId.get(id))
    .filter((t): t is CatalogTrack => t !== undefined);
  if (tracks.length === 0) return;
  player.playTrack(tracks[Math.floor(Math.random() * tracks.length)], tracks);
}
</script>
