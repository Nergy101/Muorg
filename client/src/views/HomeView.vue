<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { storeToRefs } from "pinia";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { useCatalogStore } from "../stores/catalog";
import { useAlbums } from "../composables/useAlbums";
import { navigate, activeMix } from "../state/navigation";
import { useSettingsStore } from "../stores/settings";
import { useProfilesStore } from "../stores/profiles";
import { useContinueListeningStore } from "../stores/continueListening";
import ContinueListeningCard from "../components/ContinueListeningCard.vue";

const settings = useSettingsStore();
const profilesStore = useProfilesStore();

// "Listening as …" chip opens the same profile switcher menu as the top-bar badge.
const settingsStore = useSettingsStore();
const profileMenuOpen = ref(false);
const profileMenuX = ref(0);
const profileMenuY = ref(0);
function onProfileChipClick(e: MouseEvent) {
  profileMenuX.value = Math.min(e.clientX, window.innerWidth - 200);
  profileMenuY.value = Math.min(e.clientY + 6, window.innerHeight - 220);
  profileMenuOpen.value = true;
}
function goToProfileSettings() {
  settingsStore.setPendingSettingsSection("profiles");
  navigate({ name: "settings" });
}
const cardStyle = computed(() => settings.cardStyle);
// Mix cards follow the card layout setting only when enabled; otherwise "below".
const mixCardStyle = computed(() => (settings.mixCardsFollowLayout ? cardStyle.value : "below"));
import { reportCount } from "@shared/reports";
import CardHoverActions from "../components/shared/CardHoverActions.vue";
import { vMarquee } from "../composables/useMarquee";
import type { AlbumGridItem } from "../components/library/AlbumGridView.vue";
import { api } from "../api/client";
import type { ListeningSummary, TopAlbumStat, TopArtistStat, TopTrackStat } from "@shared/api";
import type { Playlist } from "../types";
import { usePlaylistStore } from "../stores/playlists";
import { albumIdentityKey } from "@shared/utils/albumIdentity";

const store = useCatalogStore();
const continueListening = useContinueListeningStore();
const { tracks } = storeToRefs(store);
// Home is not affected by the topbar search filter — always the full catalog.
const albums = useAlbums(computed(() => store.tracks));

// ── Grid columns (handover §6: real client's useGridColumns logic) ──────────
const gridRef = ref<HTMLElement | null>(null);
const gridWidth = ref(0);
/** Columns the compact shelf grid actually renders (148px cards + 12px gap),
 *  measured on the grid element itself — the real island width available to
 *  the section — so the visible cap fills exactly 2 rows. */
const cols = computed(() => {
  const w = gridWidth.value;
  if (w <= 0) return 3;
  return Math.max(2, Math.floor((w + 12) / 160));
});
let ro: ResizeObserver | null = null;
onMounted(() => {
  const el = gridRef.value;
  if (!el) return;
  ro = new ResizeObserver(() => { gridWidth.value = el.clientWidth; });
  ro.observe(el);
  gridWidth.value = el.clientWidth;
});
onBeforeUnmount(() => ro?.disconnect());

// ── Hero ────────────────────────────────────────────────────────────────────
const greeting = computed(() => {
  const h = new Date().getHours();
  if (h < 5) return "Good night";
  if (h < 12) return "Good morning";
  if (h < 18) return "Good afternoon";
  return "Good evening";
});

function shuffleAll() {
  store.startShuffleAll(store.tracks);
}

function playRandomMix() {
  const pool = mixes.value;
  if (!pool.length) return;
  const mix = pool[Math.floor(Math.random() * pool.length)];
  playIds(mix.trackIds);
}

const missingTags = computed(() => reportCount("missing_metadata", tracks.value));
const missingArt = computed(() => reportCount("missing_album_cover", tracks.value));

// ── Recommended shelf: session-stable shuffled pool, exclude no-art albums ──
const recommendedPool = ref<AlbumGridItem[]>([]);
const recommendedRolled = ref(false);

function rollRecommended() {
  const pool = albums.value.filter((a) => a.hasCover);
  for (let i = pool.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [pool[i], pool[j]] = [pool[j], pool[i]];
  }
  recommendedPool.value = pool;
  recommendedRolled.value = true;
}

// Recommended fills 2 rows at the current column count (screen looks full),
// independent of the topbar search.
const recommended = computed(() => recommendedPool.value.slice(0, cols.value * 2));

/** Mixes shelf shows exactly 2 rows at the current column count. */
const displayedMixes = computed(() => mixes.value.slice(0, cols.value * 2));

// ── Mixes shelf: genre-cohort mixes with random colored lucide icons, shared
//    with the web/android clients via @shared/composables/useMixes ──────────
import { useMixes, type Mix } from "@shared/composables/useMixes";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import { resolvePlaylistIcon } from "@shared/playlistIcons";
import ProfileSwitcherMenu from "../components/shared/ProfileSwitcherMenu.vue";

const { mixes, refresh: refreshMixes } = useMixes({
  tracks: () => store.tracks,
  ready: () => !store.loading && !store.loadingMore,
  // Exactly 2 full rows at the current column count (clamped to the 16
  // cohorts in MIX_DEFS inside useMixes; re-rolls when the window resizes).
  count: () => cols.value * 2,
});

/** Cover paths of a mix's first tracks (for the hover play accent + detail page). */
function mixCoverPaths(mix: Mix): string[] {
  const byId = new Map(tracks.value.map((t) => [t.id, t]));
  return mix.trackIds.slice(0, 4).map((id) => byId.get(id)?.path).filter((p): p is string => Boolean(p));
}
function mixArtists(mix: Mix): string {
  const byId = new Map(tracks.value.map((t) => [t.id, t]));
  const artists = [...new Set(mix.trackIds.map((id) => byId.get(id)).filter((t): t is NonNullable<typeof t> => Boolean(t)).map((t) => (t.artist ?? t.album_artist ?? "").trim()).filter(Boolean))];
  return artists.slice(0, 3).join(", ");
}

function coverUrl(path: string): string | null {
  return store.getCoverDataUrl(path);
}

// Covers are fetched lazily — make sure every visible card's art is requested.
watch([recommended, mixes], () => {
  for (const a of recommended.value) store.fetchCover(a.coverPath);
  for (const m of mixes.value) for (const p of mixCoverPaths(m)) store.fetchCover(p);
}, { immediate: true });

function openAlbum(key: string) {
  navigate({ name: "album", key });
}

/** Queue the tracks and start playback — the player bar watches the selection,
 *  so the first track must be selected for playRequestTrackId to take effect. */
function playIds(ids: number[]) {
  if (!ids.length) return;
  store.setQueueFromContext(ids);
  store.setSelection([ids[0]]);
  store.setPlayRequestTrackId(ids[0]);
}

function playAlbum(album: AlbumGridItem) {
  playIds(album.trackIds);
}

function shuffleIds(ids: number[]) {
  const shuffled = [...ids];
  for (let i = shuffled.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
  }
  playIds(shuffled);
}

function shuffleAlbum(album: AlbumGridItem) {
  shuffleIds(album.trackIds);
}

function playMix(mix: Mix) {
  playIds(mix.trackIds);
}

/** Clicking a mix card opens its playlist-style page (not direct play). */
function openMix(mix: Mix) {
  activeMix.value = { name: mix.name, trackIds: mix.trackIds, coverPaths: mixCoverPaths(mix), artists: mixArtists(mix) };
  navigate({ name: "mix" });
}

function shuffleMix(mix: Mix) {
  shuffleIds(mix.trackIds);
}

/** The mix's lucide icon color, used to tint the hover Play button. */
function mixIconColor(mix: Mix): string {
  return resolvePlaylistIcon(mix.icon).color;
}

const refreshSpin = ref(false);
function reroll() {
  refreshSpin.value = true;
  rollRecommended();
  refreshMixes();
  setTimeout(() => { refreshSpin.value = false; }, 720);
}

// ── Catalog load: retry until it succeeds ──────────────────────────────────
// Home is often the first view in local mode (the ServerStartupModal may not
// have run yet, or the sidecar was still starting), and Recommended + Mixes
// both derive from `tracks`. loadTracks() reports failure via store.error
// instead of throwing, so poll: keep retrying with backoff until the catalog
// actually lands, for as long as this view is alive.
let homeAlive = true;
onBeforeUnmount(() => { homeAlive = false; });

onMounted(async () => {
  for (let attempt = 0; homeAlive && store.tracks.length === 0; attempt++) {
    if (!store.loading && !store.loadingMore) await store.loadTracks();
    if (store.tracks.length > 0 || !homeAlive) break;
    await new Promise((r) => setTimeout(r, Math.min(1000 * 2 ** attempt, 10000)));
  }
  if (recommendedPool.value.length === 0) rollRecommended();
});

// If the catalog arrives after mount (sidebar/ServerStartupModal loading it),
// roll Recommended once tracks actually exist instead of showing an empty shelf.
watch(
  () => store.tracks.length,
  (n) => {
    if (n > 0 && recommendedPool.value.length === 0) rollRecommended();
  },
);

// ── Below the shelves: pinned playlists + snapshot cards (fills portrait) ──

const playlistStore = usePlaylistStore();
const { playlists, pinnedIds } = storeToRefs(playlistStore);

/** Pinned playlists in pin order; the shelf fills exactly 1 row at the current
 *  column count (width-dependent, re-flows on resize like the other shelves). */
const pinnedPlaylists = computed(() =>
  pinnedIds.value
    .map((id) => playlists.value.find((p) => p.id === id))
    .filter((p): p is Playlist => p != null),
);
const displayedPinned = computed(() => pinnedPlaylists.value.slice(0, cols.value));
/** The shelf stays visible (with an empty-state hint) once playlists are loaded,
 *  so the section doesn't pop in only after the first pin. */
const showPinnedSection = computed(() => pinnedPlaylists.value.length > 0 || playlists.value.length > 0);

onMounted(() => {
  // The sidebar usually loads these already; this covers Home-first mounts.
  if (!playlists.value.length && !playlistStore.loading) void playlistStore.loadPlaylists();
});

function playlistColor(pl: Playlist): string {
  return resolvePlaylistIcon(pl.icon).color;
}

function openPlaylist(pl: Playlist) {
  navigate({ name: "playlist", id: pl.id });
}

/** Track ids of a playlist — smart playlists resolve through their rules. */
async function playlistTrackIds(pl: Playlist): Promise<number[]> {
  if (pl.smart_rules) return playlistStore.getSmartPlaylistTrackIds(pl.id);
  return playlistStore.getPlaylistTracks(pl.id);
}

async function playPlaylist(pl: Playlist) {
  playIds(await playlistTrackIds(pl));
}

async function shufflePlaylist(pl: Playlist) {
  shuffleIds(await playlistTrackIds(pl));
}

// ── Listening snapshot: last 7 days (same endpoints as the Stats page) ──────
const weekSummary = ref<ListeningSummary | null>(null);
const weekTopTrack = ref<TopTrackStat | null>(null);
const weekTopArtist = ref<TopArtistStat | null>(null);
const weekTopAlbum = ref<TopAlbumStat | null>(null);

onMounted(async () => {
  try {
    const [s, t, ar, al] = await Promise.all([
      api.getListeningSummary(7),
      api.getTopTracksByTime(1, 7),
      api.getTopArtistsByTime(1, 7),
      api.getTopAlbumsByTime(1, 7),
    ]);
    weekSummary.value = s;
    weekTopTrack.value = t[0] ?? null;
    weekTopArtist.value = ar[0] ?? null;
    weekTopAlbum.value = al[0] ?? null;
  } catch {
    // Server without play history — the card just stays hidden.
  }
});

const hasWeekListening = computed(() => (weekSummary.value?.plays ?? 0) > 0);

function fmtDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : `${m}m`;
}

function playWeekTopTrack() {
  if (weekTopTrack.value) playIds([weekTopTrack.value.track_id]);
}

function openWeekTopArtist() {
  if (weekTopArtist.value) navigate({ name: "artist", key: weekTopArtist.value.artist });
}

function openWeekTopAlbum() {
  if (weekTopAlbum.value) {
    navigate({ name: "album", key: albumIdentityKey(weekTopAlbum.value.album, weekTopAlbum.value.album_artist) });
  }
}

// ── Library-by-genre mini chart (same grouping as the Stats page) ───────────
const genreRows = computed(() => {
  const map = new Map<string, number>();
  for (const t of tracks.value) {
    const g = (t.genre ?? "").trim() || "Unknown";
    map.set(g, (map.get(g) ?? 0) + 1);
  }
  return [...map.entries()].map(([genre, count]) => ({ genre, count })).sort((a, b) => b.count - a.count);
});
const genreTop = computed(() => genreRows.value.slice(0, 5));
const genreTotal = computed(() => genreRows.value.reduce((a, r) => a + r.count, 0));

/** Open the Library page with this genre pre-selected in its genre filter.
 *  The label is the trimmed tag, same value the LibraryControls genre dropdown
 *  offers, so the dropdown shows it as selected. */
function openGenre(genre: string) {
  store.setFilterGenre(genre);
  navigate({ name: "albums" });
}
</script>

<template>
  <div class="app-main-scroll view-pad">
    <!-- Hero -->
    <section class="mb-6 flex flex-wrap items-center gap-3">
      <h1 class="view-title mr-auto">{{ greeting }}</h1>
      <div class="flex items-center gap-2">
        <button type="button" class="btn-primary" @click="shuffleAll">
          <FeatherIcon name="shuffle" class="h-4 w-4" /> Shuffle all
        </button>
        <button type="button" class="btn-outline" @click="playRandomMix">
          <FeatherIcon name="play" class="h-4 w-4" /> Play random mix
        </button>
      </div>
      <div class="flex w-full flex-wrap items-center gap-2 pt-1 sm:w-auto">
        <!-- NER-326: the active listening profile is always visible on Home. -->
        <button
          v-if="profilesStore.enabled && profilesStore.activeProfile"
          type="button"
          class="stat-chip"
          :title="`Listening as ${profilesStore.activeProfile.name} — click to switch profile`"
          aria-haspopup="menu"
          @click="onProfileChipClick"
        >
          <FeatherIcon name="user" class="h-3.5 w-3.5 text-primary" />
          <b>Listening as {{ profilesStore.activeProfile.name }}</b>
        </button>
        <ProfileSwitcherMenu
          v-if="profileMenuOpen"
          :x="profileMenuX"
          :y="profileMenuY"
          @close="profileMenuOpen = false"
          @open-settings="goToProfileSettings"
        />
        <button type="button" class="stat-chip" @click="navigate({ name: 'list' })">
          <b>{{ tracks.length }}</b> tracks
        </button>
        <button type="button" class="stat-chip" @click="navigate({ name: 'albums' })">
          <b>{{ albums.length }}</b> albums
        </button>
        <button v-if="missingTags > 0" type="button" class="stat-chip" @click="navigate({ name: 'reports' })">
          <b>{{ missingTags }}</b> missing tags
        </button>
        <button v-if="missingArt > 0" type="button" class="stat-chip" @click="navigate({ name: 'reports' })">
          <b>{{ missingArt }}</b> missing art
        </button>
      </div>
    </section>

    <ContinueListeningCard
      v-if="continueListening.card"
      :state="continueListening.card.state"
      :track="continueListening.card.track"
      :busy="continueListening.resuming"
      @resume="continueListening.resume()"
      @dismiss="continueListening.dismiss()"
    />

    <!-- Recommended -->
    <section class="mb-6">
      <div class="mb-3 flex items-center gap-2">
        <FeatherIcon name="heart" class="h-5 w-5" :style="{ color: 'var(--primary)' }" />
        <h2 class="text-[15px] font-bold text-on-background">Recommended</h2>
        <button
          type="button"
          class="ml-auto flex h-7 w-7 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface-container"
          title="Refresh"
          @click="reroll"
        >
          <FeatherIcon
            name="refresh-cw"
            class="h-4 w-4"
            :style="refreshSpin ? { animation: 'marq-scroll 0s', transform: 'rotate(720deg)', transition: 'transform 720ms ease' } : {}"
          />
        </button>
      </div>
      <div ref="gridRef" class="shelf-grid-sm">
        <button
          v-for="album in recommended"
          :key="album.key"
          type="button"
          :class="cardStyle === 'overlay' ? 'group relative aspect-square w-full overflow-hidden rounded-xl bg-surface-variant ring-1 ring-white/10' : 'album-card'"
          @click="openAlbum(album.key)"
        >
          <div :class="cardStyle === 'overlay' ? 'absolute inset-0' : 'cover-wrap mb-2 aspect-square w-full overflow-hidden rounded-lg bg-surface-variant'">
            <img
              v-if="coverUrl(album.coverPath)"
              :src="coverUrl(album.coverPath)!"
              :alt="album.album"
              class="h-full w-full object-cover"
              draggable="false"
            />
            <div v-else class="flex h-full w-full items-center justify-center text-2xl font-extrabold text-on-surface-variant">
              {{ album.album.slice(0, 2).toUpperCase() }}
            </div>
            <template v-if="cardStyle === 'overlay'">
              <div class="pointer-events-none absolute inset-x-0 bottom-0 h-[64px] backdrop-blur-md bg-black/25 [mask-image:linear-gradient(to_top,black_55%,transparent)]" aria-hidden="true" />
              <div class="absolute inset-x-0 bottom-0 flex h-[64px] items-end pl-2.5 pr-1 pb-2">
                <div class="min-w-0 flex-1">
                  <div v-marquee class="marq text-[13px] font-semibold text-white"><span class="marq-in">{{ album.album }}</span></div>
                  <div v-marquee class="marq text-[11.5px] text-white/70"><span class="marq-in">{{ album.albumArtist }}<template v-if="album.year"> · {{ album.year }}</template></span></div>
                </div>
              </div>
            </template>
            <CardHoverActions :cover-path="album.coverPath" @play="playAlbum(album)" @shuffle="shuffleAlbum(album)" />
          </div>
          <template v-if="cardStyle === 'below'">
            <div class="mt-0.5 h-[18px] text-[13px] font-semibold leading-[18px] text-on-surface">
              <div v-marquee class="marq h-full">
                <span class="marq-in">{{ album.album }}</span>
              </div>
            </div>
            <div class="h-[15px] truncate text-[11.5px] leading-[15px] text-on-surface-variant">
              {{ album.albumArtist }}<template v-if="album.year"> · {{ album.year }}</template>
            </div>
          </template>
        </button>
      </div>
    </section>

    <!-- Mixes -->
    <section class="border-t border-outline/20 pt-5">
      <div class="mb-3 flex items-center gap-2">
        <FeatherIcon name="shuffle" class="h-5 w-5" :style="{ color: 'var(--primary)' }" />
        <h2 class="text-[15px] font-bold text-on-background">Mixes</h2>
      </div>
      <div class="shelf-grid-sm">
        <button
          v-for="mix in displayedMixes"
          :key="mix.name"
          type="button"
          :class="mixCardStyle === 'overlay' ? 'group relative aspect-square w-full overflow-hidden rounded-xl bg-surface-variant ring-1 ring-white/10' : 'album-card'"
          @click="openMix(mix)"
        >
          <div
            class="mosaic-stitched grid aspect-square w-full grid-cols-2 grid-rows-2 overflow-hidden bg-surface-variant"
            :class="mixCardStyle === 'overlay' ? 'absolute inset-0 rounded-none' : 'cover-wrap relative mb-2 rounded-lg'"
            style="gap: 0"
          >
            <template v-for="(p, i) in mixCoverPaths(mix)" :key="i">
              <img
                v-if="coverUrl(p)"
                :src="coverUrl(p)!"
                alt=""
                class="h-full w-full object-cover"
                draggable="false"
              />
              <div v-else class="h-full w-full bg-surface-container" />
            </template>
            <!-- Colored lucide icon centered over the 4-cover grid -->
            <span class="absolute inset-0 flex items-center justify-center">
              <span class="flex h-14 w-14 items-center justify-center rounded-xl shadow-lg ring-1 ring-white/15" style="background: rgb(0 0 0 / 0.35); -webkit-backdrop-filter: blur(10px); backdrop-filter: blur(10px)">
                <PlaylistIcon :icon="mix.icon" class="!h-7 !w-7" />
              </span>
            </span>
            <template v-if="mixCardStyle === 'overlay'">
              <div class="pointer-events-none absolute inset-x-0 bottom-0 h-[64px] backdrop-blur-md bg-black/25 [mask-image:linear-gradient(to_top,black_55%,transparent)]" aria-hidden="true" />
              <div class="absolute inset-x-0 bottom-0 flex h-[64px] items-end pl-2.5 pr-1 pb-2">
                <div class="min-w-0 flex-1">
                  <div v-marquee class="marq text-[13px] font-semibold text-white"><span class="marq-in">{{ mix.name }}</span></div>
                  <div v-marquee class="marq text-[11.5px] text-white/70"><span class="marq-in">{{ mixArtists(mix) }}</span></div>
                </div>
              </div>
            </template>
            <CardHoverActions :cover-path="mixCoverPaths(mix)[0] ?? ''" :accent-color="mixIconColor(mix)" @play="playMix(mix)" @shuffle="shuffleMix(mix)" />
          </div>
          <template v-if="mixCardStyle === 'below'">
            <div class="mt-0.5 h-[18px] text-[13px] font-semibold leading-[18px] text-on-surface">
              <div v-marquee class="marq h-full">
                <span class="marq-in">{{ mix.name }}</span>
              </div>
            </div>
            <div class="h-[15px] text-[11.5px] leading-[15px] text-on-surface-variant">
              <div v-marquee class="marq h-full truncate">
                <span class="marq-in">{{ mixArtists(mix) }}</span>
              </div>
            </div>
          </template>
        </button>
      </div>
    </section>

    <!-- Pinned Playlists -->
    <section v-if="showPinnedSection" class="mt-6 border-t border-outline/20 pt-5">
      <div class="mb-3 flex items-center gap-2">
        <FeatherIcon name="pin" class="h-5 w-5" :style="{ color: 'var(--primary)' }" />
        <h2 class="text-[15px] font-bold text-on-background">Pinned Playlists</h2>
        <button
          type="button"
          class="ml-auto flex h-7 w-7 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface-container"
          title="All playlists"
          @click="navigate({ name: 'playlists' })"
        >
          <FeatherIcon name="chevron-right" class="h-4 w-4" />
        </button>
      </div>
      <p v-if="!displayedPinned.length" class="rounded-2xl bg-surface p-4 text-[13px] text-on-surface-variant">
        No pinned playlists yet — right-click a playlist in the sidebar and choose “Pin playlist”.
      </p>
      <div v-else class="shelf-grid-sm">
        <button
          v-for="pl in displayedPinned"
          :key="pl.id"
          type="button"
          class="album-card"
          @click="openPlaylist(pl)"
        >
          <div
            class="cover-wrap relative mb-2 flex aspect-square w-full items-center justify-center overflow-hidden rounded-lg"
            :style="{ background: `linear-gradient(135deg, ${playlistColor(pl)}2e, ${playlistColor(pl)}0f)` }"
          >
            <span class="pl-icon-glass flex h-14 w-14 items-center justify-center rounded-xl shadow-lg ring-1 ring-white/15">
              <PlaylistIcon :icon="pl.icon" class="!h-7 !w-7" />
            </span>
            <CardHoverActions :accent-color="playlistColor(pl)" @play="playPlaylist(pl)" @shuffle="shufflePlaylist(pl)" />
          </div>
          <div class="mt-0.5 h-[18px] text-[13px] font-semibold leading-[18px] text-on-surface">
            <div v-marquee class="marq h-full">
              <span class="marq-in">{{ pl.name }}</span>
            </div>
          </div>
          <div class="h-[15px] truncate text-[11.5px] leading-[15px] text-on-surface-variant">
            {{ pl.track_count }} tracks
          </div>
        </button>
      </div>
    </section>

    <!-- Snapshot cards: this week's listening + library by genre -->
    <section v-if="hasWeekListening || genreRows.length" class="mt-6 border-t border-outline/20 pt-5">
      <div class="grid gap-3" style="grid-template-columns: repeat(auto-fit, minmax(240px, 1fr))">
        <!-- Listening this week -->
        <div v-if="hasWeekListening && weekSummary" class="rounded-2xl bg-surface p-4">
          <div class="mb-2 flex items-center gap-2">
            <FeatherIcon name="activity" class="h-4 w-4" :style="{ color: 'var(--primary)' }" />
            <h3 class="text-xs font-bold uppercase tracking-wider text-on-surface-variant">This week</h3>
            <button
              type="button"
              class="ml-auto flex h-6 w-6 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface-container"
              title="All stats"
              @click="navigate({ name: 'stats' })"
            >
              <FeatherIcon name="chevron-right" class="h-3.5 w-3.5" />
            </button>
          </div>
          <div class="mb-3 flex items-baseline gap-2">
            <span class="text-2xl font-bold text-on-surface">{{ fmtDuration(weekSummary.listening_secs) }}</span>
            <span class="text-xs text-on-surface-variant">listened · {{ weekSummary.plays }} plays</span>
          </div>
          <div class="flex flex-col">
            <button
              v-if="weekTopTrack"
              type="button"
              class="flex items-center gap-2 rounded px-1 py-1 text-left hover:bg-surface-variant"
              title="Play this track"
              @click="playWeekTopTrack"
            >
              <FeatherIcon name="play" class="h-3.5 w-3.5 shrink-0 text-primary" />
              <span class="min-w-0 flex-1 truncate text-[13px] text-on-surface">
                {{ weekTopTrack.title }}<template v-if="weekTopTrack.artist"> · {{ weekTopTrack.artist }}</template>
              </span>
              <span class="shrink-0 text-[11px] text-on-surface-variant">top track</span>
            </button>
            <button
              v-if="weekTopArtist"
              type="button"
              class="flex items-center gap-2 rounded px-1 py-1 text-left hover:bg-surface-variant"
              title="Open artist"
              @click="openWeekTopArtist"
            >
              <FeatherIcon name="user" class="h-3.5 w-3.5 shrink-0 text-primary" />
              <span class="min-w-0 flex-1 truncate text-[13px] text-on-surface">{{ weekTopArtist.artist }}</span>
              <span class="shrink-0 text-[11px] text-on-surface-variant">top artist</span>
            </button>
            <button
              v-if="weekTopAlbum"
              type="button"
              class="flex items-center gap-2 rounded px-1 py-1 text-left hover:bg-surface-variant"
              title="Open album"
              @click="openWeekTopAlbum"
            >
              <FeatherIcon name="disc" class="h-3.5 w-3.5 shrink-0 text-primary" />
              <span class="min-w-0 flex-1 truncate text-[13px] text-on-surface">
                {{ weekTopAlbum.album }}<template v-if="weekTopAlbum.album_artist"> · {{ weekTopAlbum.album_artist }}</template>
              </span>
              <span class="shrink-0 text-[11px] text-on-surface-variant">top album</span>
            </button>
          </div>
        </div>

        <!-- Library by genre -->
        <div v-if="genreRows.length" class="rounded-2xl bg-surface p-4">
          <div class="mb-2 flex items-center gap-2">
            <FeatherIcon name="pie-chart" class="h-4 w-4" :style="{ color: 'var(--primary)' }" />
            <h3 class="text-xs font-bold uppercase tracking-wider text-on-surface-variant">Library by genre</h3>
            <button
              type="button"
              class="ml-auto flex h-6 w-6 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface-container"
              title="All stats"
              @click="navigate({ name: 'stats' })"
            >
              <FeatherIcon name="chevron-right" class="h-3.5 w-3.5" />
            </button>
          </div>
          <div class="flex flex-col gap-2">
            <button
              v-for="row in genreTop"
              :key="row.genre"
              type="button"
              class="flex w-full items-center gap-3 rounded px-1 py-0.5 text-left hover:bg-surface-variant disabled:cursor-default disabled:hover:bg-transparent"
              :disabled="row.genre === 'Unknown'"
              :title="row.genre === 'Unknown' ? 'Tracks without a genre tag' : `Show ${row.genre} in Library`"
              @click="openGenre(row.genre)"
            >
              <span class="w-24 shrink-0 truncate text-xs text-on-surface-variant">{{ row.genre }}</span>
              <span class="h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-surface-variant">
                <span
                  class="block h-full rounded-full"
                  :style="{ width: `${(row.count / (genreTop[0]?.count ?? 1)) * 100}%`, background: 'var(--primary)' }"
                />
              </span>
              <span class="w-8 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ row.count }}</span>
            </button>
          </div>
          <p class="mt-3 text-[11px] text-on-surface-variant">
            {{ genreTotal }} tracks across {{ genreRows.length }} genres
          </p>
        </div>
      </div>
    </section>
  </div>
</template>
