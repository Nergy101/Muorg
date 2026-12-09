<template>
  <!-- The caption mode setting (shared with album cards) decides where the
       playlist name goes: "overlay" on the frosted scrim (default), "hover"
       reveals it on hover/focus, "below" under the art, "none" not at all. -->
  <div
    class="group flex select-none flex-col [-webkit-touch-callout:none]"
    role="button"
    tabindex="0"
    @click="emit('open')"
    @keydown.enter="emit('open')"
    @contextmenu.prevent="actionsOpen = true"
    @touchstart.passive="lp.onTouchstart"
    @touchmove.passive="lp.onTouchmove"
    @touchend="lp.onTouchend"
    @dragover="onDragOver"
    @dragleave="onDragLeave"
    @drop="onDrop"
  >
    <!-- Cover collage card: up to 4 distinct covers squared together -->
    <div
      ref="cardEl"
      class="relative aspect-square w-full overflow-hidden rounded-xl bg-surface-variant shadow-[0_2px_6px_rgba(0,0,0,0.35)]"
      :class="dragOver ? 'ring-2 ring-primary' : ''"
      :style="overlayLike ? scrimStyle : undefined"
    >
      <div v-if="coverCount === 0" class="absolute inset-0 flex items-center justify-center">
        <MageIcon name="music" class="h-10 w-10 text-on-surface-variant/50" />
      </div>
      <img
        v-else-if="coverCount === 1"
        :src="coverUrls[0] ?? undefined"
        :alt="playlist.name"
        class="absolute inset-0 h-full w-full object-cover [-webkit-touch-callout:none]"
        draggable="false"
        decoding="async"
      />
      <!-- 2 or 3 covers: vertical split, each cover centered in its own
           panel instead of a 2x2 grid with empty cells. -->
      <div v-else-if="coverCount < 4" class="flex h-full w-full">
        <div
          v-for="(url, i) in coverUrls"
          :key="i"
          class="relative h-full flex-1 bg-surface-variant/50"
        >
          <img
            v-if="url"
            :src="url"
            :alt="playlist.name"
            class="absolute inset-0 h-full w-full object-cover [-webkit-touch-callout:none]"
            draggable="false"
            decoding="async"
          />
        </div>
      </div>
      <div v-else class="grid h-full w-full grid-cols-2 grid-rows-2">
        <template v-for="(url, i) in coverUrls" :key="i">
          <img
            v-if="url"
            :src="url"
            :alt="playlist.name"
            class="h-full w-full object-cover [-webkit-touch-callout:none]"
            draggable="false"
            decoding="async"
          />
          <div v-else class="h-full w-full bg-surface-variant/50" />
        </template>
      </div>

      <!-- Bottom frosted scrim so the title stays legible over artwork
           (overlay modes only; "hover" reveals it on hover/focus) -->
      <template v-if="overlayLike">
        <div
          class="glass-scrim pointer-events-none absolute inset-x-0 bottom-0 h-[72px]"
          :class="hoverRevealClass"
          aria-hidden="true"
        />

        <!-- Title at the bottom of the glass; music icon + count on the right.
             A download icon appears when the playlist is cached for offline; while
             it downloads, a ring around the icon acts as the progress bar. -->
        <div
          class="scrim-label absolute inset-x-0 bottom-0 flex h-[72px] items-end pb-2 gap-1.5 px-2.5"
          :class="hoverRevealClass"
        >
          <PlaylistIcon :icon="playlist.icon" class="h-4 w-4 shrink-0" :class="scrimMutedClass" />
          <p class="min-w-0 flex-1 truncate" :class="scrimTitleClass">{{ playlist.name }}</p>
          <span class="flex shrink-0 items-center gap-1 text-label-sm" :class="scrimMutedClass">
            <MageIcon v-if="playlist.smart_rules" name="zap" class="h-3 w-3 text-primary" />
            <span v-if="downloadState !== 'none'" class="relative flex h-4 w-4 items-center justify-center" :title="downloadTitle">
              <svg v-if="downloadState === 'downloading'" viewBox="0 0 16 16" class="absolute inset-0 h-4 w-4 -rotate-90">
                <circle cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" stroke-opacity="0.25" stroke-width="2" />
                <circle
                  cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
                  :stroke-dasharray="RING_CIRC" :stroke-dashoffset="ringOffset"
                />
              </svg>
              <MageIcon name="download" class="h-3 w-3" :class="downloadState === 'downloaded' ? 'text-primary' : ''" />
            </span>
            <MageIcon name="music" class="h-3.5 w-3.5" />
            <span class="tabular-nums">{{ playlist.track_count }}</span>
          </span>
        </div>
      </template>
    </div>

    <!-- Caption underneath the art (below mode): plain theme text on the page
         background, no scrim. -->
    <div v-if="captionMode === 'below'" class="flex items-center gap-2 px-1 pt-1.5">
      <PlaylistIcon :icon="playlist.icon" class="h-4 w-4 shrink-0 text-on-surface-variant" />
      <p class="min-w-0 flex-1 truncate text-body-md font-semibold text-on-surface">{{ playlist.name }}</p>
      <span class="flex shrink-0 items-center gap-1 text-label-sm text-on-surface-variant">
        <MageIcon v-if="playlist.smart_rules" name="zap" class="h-3 w-3 text-primary" />
        <MageIcon v-if="downloadState !== 'none'" name="download" class="h-3 w-3" :class="downloadState === 'downloaded' ? 'text-primary' : ''" />
        <MageIcon name="music" class="h-3 w-3" />
        <span class="tabular-nums">{{ playlist.track_count }}</span>
      </span>
    </div>

    <!-- Actions live in a context menu (long-press / right-click), not as
         overlayed buttons on the cover. -->
    <PlaylistActionsSheet
      :open="actionsOpen"
      :playlist="playlist"
      @close="actionsOpen = false"
      @play="playPlaylist"
      @shuffle="shufflePlaylist"
      @pin="playlistStore.togglePin(playlist.id)"
      @edit="emit('edit')"
      @export="exportOpen = true"
      @download="offline.downloadPlaylist(playlist.id)"
      @undownload="offline.removePlaylistDownload(playlist.id)"
      @delete="emit('delete')"
    />

    <PlaylistExportDialog
      :playlist="playlist"
      :open="exportOpen"
      @close="exportOpen = false"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import MageIcon from "./MageIcon.vue";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import PlaylistExportDialog from "./PlaylistExportDialog.vue";
import PlaylistActionsSheet from "./PlaylistActionsSheet.vue";
import { useLibraryStore, albumKeyFor } from "../stores/library";
import { useSettingsStore } from "../stores/settings";
import { usePlaylistStore } from "../stores/playlists";
import { useOfflineStore } from "../stores/offline";
import { usePlayerStore } from "../stores/player";
import { isTrackDrag, readTrackDrag } from "../composables/useTrackDrag";
import { useLongPress } from "../composables/useLongPress";
import { useCardScrim } from "../composables/useDominantColor";
import type { Playlist, CatalogTrack } from "../types";

const props = defineProps<{ playlist: Playlist }>();
const emit = defineEmits<{ open: []; edit: []; delete: [] }>();

const lib = useLibraryStore();
const settings = useSettingsStore();
const playlistStore = usePlaylistStore();

/** Where the card shows its caption: overlay scrim, below the art, none —
 *  the same setting that drives album grid cards. */
const captionMode = computed(() => settings.albumCardCaption);
/** Overlay-like modes render the scrim caption on the art box. */
const overlayLike = computed(() => captionMode.value === "overlay" || captionMode.value === "hover");
/** In "hover" mode the scrim caption is hidden until the card is hovered or
 *  keyboard-focused; in plain "overlay" mode it is always visible. */
const hoverRevealClass = computed(() =>
  captionMode.value === "hover"
    ? "opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-visible:opacity-100"
    : "",
);
const offline = useOfflineStore();
const player = usePlayerStore();

const cardEl = ref<HTMLElement | null>(null);
const orderedIds = ref<number[]>([]);
const exportOpen = ref(false);
const actionsOpen = ref(false);
const dragOver = ref(false);

const lp = useLongPress(() => {
  actionsOpen.value = true;
});

// ── Offline download badge ──────────────────────────────────────────────────
// The ring around the download icon doubles as the progress bar while this
// playlist is the one being downloaded.
const RING_CIRC = 2 * Math.PI * 6.5;

const downloadState = computed<"none" | "downloading" | "downloaded">(() => {
  if (offline.activePlaylistId === props.playlist.id) return "downloading";
  if (offline.isPlaylistDownloaded(props.playlist.id)) return "downloaded";
  return "none";
});

const ringOffset = computed(() => {
  const { done, total } = offline.downloadProgress;
  const frac = total > 0 ? done / total : 0;
  return RING_CIRC * (1 - frac);
});

const downloadTitle = computed(() =>
  downloadState.value === "downloading"
    ? `Downloading… ${offline.downloadProgress.done}/${offline.downloadProgress.total}`
    : "Downloaded for offline",
);

const trackById = computed(() => new Map(lib.tracks.map((t) => [t.id, t])));

/**
 * How many distinct album covers we scan from the playlist's track order
 * before giving up. Scanning beyond the first 4 gives a pool of fallbacks: if
 * one of the first four albums has no artwork (or its fetch fails), we
 * substitute the next distinct cover instead of leaving an empty tile.
 */
const MAX_DISTINCT_COVERS = 16;

/** Distinct album covers in playlist order, capped at MAX_DISTINCT_COVERS. */
const coverCandidates = computed<number[]>(() => {
  const seen = new Set<string>();
  const out: number[] = [];
  for (const id of orderedIds.value) {
    const t = trackById.value.get(id);
    if (!t) continue;
    const key = albumKeyFor(t);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(t.id);
    if (out.length === MAX_DISTINCT_COVERS) break;
  }
  return out;
});

/** The first 4 candidate covers that actually loaded, in track order. */
const coverUrls = computed<(string | null)[]>(() => {
  const urls: (string | null)[] = [];
  for (const id of coverCandidates.value) {
    const url = lib.coverCache.get(id);
    if (!url) continue;
    urls.push(url);
    if (urls.length === 4) break;
  }
  return urls;
});
const coverCount = computed(() => coverUrls.value.length);

// Art-dependent scrim tone, sampled from the cover sitting under the bottom
// fade: the bottom-left tile of the 2x2 collage when all 4 covers loaded,
// otherwise the first cover.
const scrimSourceUrl = computed<string | null>(
  () => (coverUrls.value.length >= 4 ? coverUrls.value[2] : coverUrls.value[0]) ?? null,
);
const { scrimStyle, scrimTitleClass, scrimMutedClass } = useCardScrim(scrimSourceUrl);

// Lazy-load the playlist's track order + request covers only when visible.
let observer: IntersectionObserver | null = null;
onMounted(() => {
  observer = new IntersectionObserver(
    (entries) => {
      if (entries[0]?.isIntersecting) {
        observer?.disconnect();
        void init();
      }
    },
    { rootMargin: "200px" },
  );
  if (cardEl.value) observer.observe(cardEl.value);
});
onUnmounted(() => observer?.disconnect());

async function init(): Promise<void> {
  orderedIds.value = await playlistStore.loadTrackOrderForPlaylist(props.playlist.id);
  for (const id of coverCandidates.value) {
    if (!lib.coverCache.has(id)) lib.requestCover(id);
  }
}

/** Ordered tracks for the play/shuffle quick actions — loads the order on
 *  demand if the card hasn't scrolled into view yet (`init` is IO-gated). */
async function resolveOrderedTracks(): Promise<CatalogTrack[]> {
  const ids = orderedIds.value.length
    ? orderedIds.value
    : await playlistStore.loadTrackOrderForPlaylist(props.playlist.id);
  return ids.map((id) => trackById.value.get(id)).filter((t): t is CatalogTrack => t != null);
}

async function playPlaylist(): Promise<void> {
  const list = await resolveOrderedTracks();
  if (list.length) void player.playPlaylistById(props.playlist.id, list);
}

async function shufflePlaylist(): Promise<void> {
  const list = await resolveOrderedTracks();
  if (list.length) void player.shufflePlaylistById(props.playlist.id, list);
}

// ── Drag-and-drop: tracks dropped on the card are added to this playlist,
//    through the same duplicate check as the picker sheet. ────────────────
function onDragOver(e: DragEvent): void {
  if (!isTrackDrag(e)) return;
  e.preventDefault();
  if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
  dragOver.value = true;
}

function onDragLeave(): void {
  dragOver.value = false;
}

async function onDrop(e: DragEvent): Promise<void> {
  dragOver.value = false;
  const ids = readTrackDrag(e);
  if (!ids?.length) return;
  e.preventDefault();
  await playlistStore.addTracksChecked(props.playlist.id, ids);
}
</script>
