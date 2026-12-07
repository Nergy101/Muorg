<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { storeToRefs } from "pinia";
import logoUrl from "../../assets/muorg-logo.svg";
import { useCatalogStore } from "../../stores/catalog";
import { usePlaylistStore, FAVORITES_PLAYLIST_NAME } from "../../stores/playlists";
import { useSettingsStore } from "../../stores/settings";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import EqualizerBars from "@shared/components/EqualizerBars.vue";
import { isPlayingNow } from "../../state/playback";
import PlaylistContextMenu from "../shared/PlaylistContextMenu.vue";
import VolumeControl from "../playback/VolumeControl.vue";
import { currentView, navigate, sidebarCollapsed, type ViewName } from "../../state/navigation";
import type { Playlist } from "../../types";

const store = useCatalogStore();
const playlistStore = usePlaylistStore();
const settingsStore = useSettingsStore();
const { tracks, totalTracks, playingFromPlaylistId } = storeToRefs(store);

/** Playlist ids that should show the playing indicator: the explicitly
 *  tracked playingFromPlaylistId, plus a fallback — the active playlist
 *  whose track list matches the current queue and contains the current
 *  track (covers play paths that don't set the flag). */
const playingPlaylistIds = computed(() => {
  if (playingFromPlaylistId.value != null) return new Set([playingFromPlaylistId.value]);
  const ap = store.activePlaylistId;
  const ids = store.activePlaylistTrackIds;
  if (ap == null || !ids?.length) return new Set<number>();
  const queue = store.queueTrackIds;
  if (queue.length !== ids.length || !queue.every((id) => ids.includes(id))) return new Set<number>();
  if (store.currentPlayingTrackId == null || !ids.includes(store.currentPlayingTrackId)) return new Set<number>();
  return new Set([ap]);
});
const { sortedPlaylists } = storeToRefs(playlistStore);

/** Pinned section: pin order (top-down). */
const pinnedNav = computed(() => sortedPlaylists.value.filter((p) => playlistStore.isPinned(p.id)));
/** Unpinned section: Favorites first, then server order. */
const unpinnedNav = computed(() => {
  const rest = sortedPlaylists.value.filter((p) => !playlistStore.isPinned(p.id));
  const fav = rest.filter((p) => p.name === FAVORITES_PLAYLIST_NAME);
  const others = rest.filter((p) => p.name !== FAVORITES_PLAYLIST_NAME);
  return [...fav, ...others];
});

// ── Drag-reorder within a section (pinned and unpinned sort independently) ──
type Section = "pinned" | "unpinned";
const sectionList = (s: Section) => (s === "pinned" ? pinnedNav.value : unpinnedNav.value);

const dragId = ref<number | null>(null);
const dragSection = ref<Section | null>(null);
const dropIndex = ref<number | null>(null);
/** True once the pointer moved past the threshold — drives the drop-slot line. */
const dragging = ref(false);

/** The two sidebar sections, pinned first. */
const sections = computed(() => [
  { key: "pinned" as Section, items: pinnedNav.value },
  { key: "unpinned" as Section, items: unpinnedNav.value },
]);
let dragPointerId = -1;
let dragStartY = 0;
let dragArmed = false;
let didDrag = false;
/** Set when a drag ends, so the click that follows the pointerup is swallowed. */
let suppressNextClick = false;

const DRAG_THRESHOLD_PX = 5;
const listRef = ref<HTMLElement | null>(null);

function onItemPointerDown(e: PointerEvent, section: Section, id: number) {
  if (e.button !== 0) return;
  e.preventDefault(); // avoid text selection; click still fires on pointerup
  dragPointerId = e.pointerId;
  dragStartY = e.clientY;
  dragArmed = true;
  didDrag = false;
  dragId.value = id;
  dragSection.value = section;
  document.addEventListener("pointermove", onDragMove);
  document.addEventListener("pointerup", onDragEnd, { once: true });
}

function onDragMove(e: PointerEvent) {
  if (!dragArmed || e.pointerId !== dragPointerId) return;
  if (!didDrag) {
    if (Math.abs(e.clientY - dragStartY) < DRAG_THRESHOLD_PX) return;
    didDrag = true;
    dragging.value = true;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "grabbing";
  }
  // Drop slot = index within the dragged section whose items the cursor passed.
  const section = dragSection.value;
  if (!section || !listRef.value) return;
  const items = [...listRef.value.querySelectorAll<HTMLElement>(`.pl-item[data-section="${section}"]`)];
  let idx = items.length;
  for (let i = 0; i < items.length; i++) {
    const rect = items[i].getBoundingClientRect();
    if (e.clientY < rect.top + rect.height / 2) { idx = i; break; }
  }
  dropIndex.value = idx;
}

function onDragEnd(e: PointerEvent) {
  if (e.pointerId !== dragPointerId) return;
  document.removeEventListener("pointermove", onDragMove);
  if (didDrag && dragSection.value && dragId.value != null && dropIndex.value != null) {
    applyReorder(dragSection.value, dragId.value, dropIndex.value);
  }
  if (didDrag) {
    suppressNextClick = true;
    setTimeout(() => { suppressNextClick = false; }, 0);
  }
  dragId.value = null;
  dragSection.value = null;
  dropIndex.value = null;
  dragArmed = false;
  didDrag = false;
  dragging.value = false;
  document.body.style.userSelect = "";
  document.body.style.cursor = "";
}

/** Move `id` to `index` within its section and persist the new order. */
function applyReorder(section: Section, id: number, index: number) {
  const list = [...sectionList(section)];
  const from = list.findIndex((p) => p.id === id);
  if (from === -1) return;
  const [moved] = list.splice(from, 1);
  const insertAt = Math.min(index > from ? index - 1 : index, list.length);
  list.splice(Math.max(0, insertAt), 0, moved);
  if (section === "pinned") {
    void playlistStore.reorderPins(list.map((p) => p.id));
  } else {
    // Server sort_order covers the whole list; pinned keep their pin order on top.
    const full = [...pinnedNav.value.map((p) => p.id), ...list.map((p) => p.id)];
    void playlistStore.reorderPlaylists(full);
  }
}

function onItemClick(e: MouseEvent, id: number) {
  if (suppressNextClick) {
    suppressNextClick = false;
    e.preventDefault();
    e.stopPropagation();
    return;
  }
  openPlaylist(id);
}
const { backendMode } = storeToRefs(settingsStore);

const NAV: { id: ViewName; label: string; icon: string }[] = [
  { id: "home", label: "Home", icon: "home" },
  { id: "search", label: "Search", icon: "search" },
  { id: "albums", label: "Library", icon: "disc" },
  { id: "playlists", label: "Playlists", icon: "music" },
  { id: "queue", label: "Queue", icon: "layers" },
  { id: "reports", label: "Reports", icon: "file-text" },
  { id: "stats", label: "Stats", icon: "pie-chart" },
  { id: "settings", label: "Settings", icon: "settings" },
];

// The Albums/List/Artists display switch and album detail pages are all
// subpages of Library — the Library nav item stays active on all of them.
const LIBRARY_VIEWS = new Set(["albums", "list", "artists", "album"]);
const activeName = computed(() =>
  LIBRARY_VIEWS.has(currentView.value.name) ? "albums" : currentView.value.name,
);

function go(id: ViewName) {
  // The Library nav item opens the configured library layout view.
  if (id === "albums") {
    navigate({ name: settingsStore.libraryView });
    return;
  }
  navigate({ name: id });
}

/** Quick-add from the PLAYLISTS header "+": create and open the new playlist. */
async function quickAddPlaylist() {
  const pl = await playlistStore.quickCreatePlaylist();
  if (pl) navigate({ name: "playlist", id: pl.id });
}

function openPlaylist(id: number) {
  navigate({ name: "playlist", id });
}

// ── Right-click context menu on a playlist ──────────────────────────────────
const plMenu = ref<{ x: number; y: number; pl: Playlist } | null>(null);
function openPlMenu(e: MouseEvent, pl: Playlist) {
  plMenu.value = { x: e.clientX, y: e.clientY, pl };
}

// The footer names the connection mode, never both: local sidecar up does not
// make the app "online" — localServerReady only means the local server is up.
const modeLabel = computed(() => (backendMode.value === "local" ? "Local" : "Online"));
const trackCount = computed(() => totalTracks.value || tracks.value.length);

let loadedOnce = false;
onMounted(async () => {
  if (backendMode.value === "local") return; // ServerStartupModal drives the initial load
  if (!loadedOnce) {
    await store.loadRoots();
    await store.loadTracks();
    await playlistStore.loadPlaylists();
    if (settingsStore.sessionQueueTrackIds.length > 0) {
      store.restoreSession(settingsStore.sessionQueueTrackIds, settingsStore.sessionQueueSplitIndex);
    }
    loadedOnce = true;
  }
});
</script>

<template>
  <aside class="flex h-full min-h-0 w-full flex-col">
    <!-- Brand row: logo centered when collapsed; click logo to expand -->
    <div class="flex h-14 shrink-0 items-center gap-2.5 px-5 pt-2" :class="{ '!px-0 !justify-center': sidebarCollapsed }">
      <button
        type="button"
        class="shrink-0 cursor-pointer rounded-lg transition-colors"
        :class="sidebarCollapsed ? 'p-1 hover:bg-surface-container' : 'cursor-default'"
        :aria-label="sidebarCollapsed ? 'Expand sidebar' : 'Muorg'"
        :title="sidebarCollapsed ? 'Expand sidebar' : 'Muorg'"
        @click="sidebarCollapsed = false"
      >
        <img :src="logoUrl" alt="Muorg" class="h-[34px] w-[34px]" />
      </button>
      <span v-if="!sidebarCollapsed" class="text-[17px] font-bold tracking-tight text-on-surface">Muorg</span>
      <button
        v-if="!sidebarCollapsed"
        type="button"
        class="ml-auto rounded p-0.5 text-on-surface-variant/70 hover:bg-surface-container hover:text-on-surface"
        aria-label="Collapse sidebar"
        title="Collapse sidebar"
        @click="sidebarCollapsed = true"
      >
        <FeatherIcon name="chevron-left" class="h-4 w-4" />
      </button>
    </div>

    <!-- Nav pills (icon-only when collapsed) -->
    <nav class="flex shrink-0 flex-col gap-0.5 px-3 py-2" :class="{ '!px-2 !items-center': sidebarCollapsed }">
      <button
        v-for="item in NAV"
        :key="item.id"
        type="button"
        class="nav-pill"
        :class="{ active: activeName === item.id, '!justify-center !px-0 !w-10': sidebarCollapsed }"
        :title="item.label"
        @click="go(item.id)"
      >
        <FeatherIcon :name="item.icon" />
        <span v-if="!sidebarCollapsed">{{ item.label }}</span>
      </button>
    </nav>

    <!-- Playlists -->
    <div v-if="!sidebarCollapsed" class="flex min-h-0 flex-1 flex-col border-t border-outline/20">
      <div class="flex shrink-0 items-center px-5 pb-1 pt-3 text-[11px] font-bold uppercase tracking-wider text-on-surface-variant">
        <span class="flex-1">Playlists</span>
        <button
          type="button"
          class="rounded p-0.5 text-on-surface-variant hover:bg-surface-variant hover:text-on-surface"
          title="New playlist"
          aria-label="New playlist"
          @click="quickAddPlaylist"
        >
          <FeatherIcon name="plus" class="h-3.5 w-3.5" />
        </button>
      </div>
      <div ref="listRef" class="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        <template v-for="(section, si) in sections" :key="section.key">
          <template v-if="section.items.length">
            <!-- Divider where the pinned playlists end -->
            <div v-if="si > 0 && sections[0].items.length" class="mx-2 my-1.5 border-t border-outline/40" />
            <template v-for="(pl, i) in section.items" :key="pl.id">
              <!-- Drop-slot line while dragging inside this section -->
              <div
                v-if="dragging && dragSection === section.key && dropIndex === i"
                class="mx-2 my-0.5 h-0.5 rounded bg-primary"
              />
              <button
                type="button"
                class="pl-item w-full cursor-grab active:cursor-grabbing"
                :class="{
                  active: currentView.name === 'playlist' && currentView.id === pl.id,
                  'opacity-40': dragging && dragId === pl.id,
                }"
                :data-section="section.key"
                @pointerdown="onItemPointerDown($event, section.key, pl.id)"
                @click="onItemClick($event, pl.id)"
                @contextmenu.prevent="openPlMenu($event, pl)"
              >
                <span class="pl-icon pl-icon-glass shrink-0">
                  <PlaylistIcon :icon="pl.icon" />
                </span>
                <span class="min-w-0 flex-1 truncate">{{ pl.name }}</span>
                <span class="flex w-[15px] shrink-0 items-center justify-end">
                  <EqualizerBars
                    v-if="playingPlaylistIds.has(pl.id)"
                    class="text-[#8ab55a]"
                    :paused="!isPlayingNow"
                  />
                </span>
              </button>
            </template>
            <!-- Drop-slot line at the end of the section -->
            <div
              v-if="dragging && dragSection === section.key && dropIndex === section.items.length"
              class="mx-2 my-0.5 h-0.5 rounded bg-primary"
            />
          </template>
        </template>
      </div>
    </div>

    <!-- Volume: slider when expanded, centered mute/unmute only when collapsed -->
    <div class="shrink-0 border-t border-outline/20 px-3 py-2" :class="{ '!px-0 !flex !justify-center': sidebarCollapsed }">
      <div v-if="!sidebarCollapsed" class="px-2 pb-1.5 text-[11px] font-bold uppercase tracking-wider text-on-surface-variant">
        Volume
      </div>
      <div class="sidebar-volume" :class="{ 'sidebar-volume-collapsed': sidebarCollapsed }">
        <VolumeControl mode="metadata" />
      </div>
    </div>

    <!-- Connection mode footer -->
    <div class="shrink-0 px-5 py-3" :class="{ '!px-0 !flex !justify-center': sidebarCollapsed }">
      <div class="flex items-center gap-2 rounded-full bg-surface-container px-3 py-1.5 w-fit" :class="{ '!px-2': sidebarCollapsed }">
        <span
          class="h-2 w-2 rounded-full"
          :style="{ background: 'var(--primary)', boxShadow: '0 0 6px var(--primary)' }"
        />
        <span v-if="!sidebarCollapsed" class="text-xs text-on-surface-variant">
          {{ modeLabel }}, {{ trackCount }} tracks
        </span>
      </div>
    </div>
  </aside>

  <PlaylistContextMenu
    v-if="plMenu"
    :x="plMenu.x"
    :y="plMenu.y"
    :playlist="plMenu.pl"
    @close="plMenu = null"
  />
</template>
