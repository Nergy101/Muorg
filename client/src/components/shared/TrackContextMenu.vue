<script setup lang="ts">
/**
 * Shared per-track context menu — the album view, playlist track list and
 * queue rows all open this same menu (right-click and 3-dots alike).
 *
 * Item order: Play now · Add to queue · Add to favorites · Add to playlist ·
 * View album · View artist · Edit metadata. Parents can append a trailing
 * item (e.g. "Remove from queue" / "Remove from playlist") via the `extra` slot.
 */
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { storeToRefs } from "pinia";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import PlaylistDuplicateDialog from "./PlaylistDuplicateDialog.vue";
import { useCatalogStore } from "../../stores/catalog";
import { usePlaylistStore } from "../../stores/playlists";
import { usePlaylistAdd } from "../../composables/usePlaylistAdd";
import { navigate, metadataEditorOpen } from "../../state/navigation";
import { albumIdentityKey } from "@shared/utils/albumIdentity";
import { albumArtistOf } from "../../composables/useAlbums";
import { useClampedMenuPosition } from "../../composables/useClampedMenuPosition";
import type { CatalogTrack } from "../../types";

const props = defineProps<{ x: number; y: number; track: CatalogTrack }>();
const emit = defineEmits<{ close: [] }>();

// Clamp the menu into the viewport: a 3-dots near the right/bottom edge
// opens the menu shifted left/up instead of mostly off-screen.
const menuRef = ref<HTMLElement | null>(null);
const { style: menuStyle } = useClampedMenuPosition(() => ({ x: props.x, y: props.y }), menuRef, () => true);

const store = useCatalogStore();
const playlistStore = usePlaylistStore();
const { playlists } = storeToRefs(playlistStore);
const { pendingAdd, tryAddToPlaylist, confirmAddAll, confirmAddDeduped, cancelPendingAdd } = usePlaylistAdd();

function close() {
  emit("close");
}

function playNow() {
  store.setSelection([props.track.id]);
  store.setCurrentPlaying(props.track.id);
  store.setPlayRequestTrackId(props.track.id);
  close();
}

function addToQueue() {
  store.addToQueue([props.track.id]);
  close();
}

async function toggleFavorite() {
  await playlistStore.toggleFavorite(props.track.id);
  close();
}
const isFavorite = computed(() => playlistStore.isFavorite(props.track.id));

function viewAlbum() {
  close();
  navigate({ name: "album", key: albumIdentityKey(props.track.album, albumArtistOf(props.track)) });
}

function viewArtist() {
  const name = albumArtistOf(props.track);
  if (!name || name === "Unknown Artist") return;
  close();
  navigate({ name: "artist", key: name });
}

function editMetadata() {
  store.setSelection([props.track.id]);
  metadataEditorOpen.value = true;
  close();
}

// ── Add-to-playlist submenu (same behavior as the library table's menu) ────
const menuPlaylists = computed(() => playlists.value.filter((p) => !p.smart_rules));
const playlistSubmenuOpen = ref(false);
const playlistBtnContainerRef = ref<HTMLElement | null>(null);
const trackPlaylistIds = ref<Set<number>>(new Set());

watch(playlistSubmenuOpen, async (open) => {
  if (!open) {
    trackPlaylistIds.value = new Set();
    return;
  }
  trackPlaylistIds.value = new Set(await playlistStore.getPlaylistsForTrack(props.track.id));
});

const playlistsAlreadyIn = computed(() => menuPlaylists.value.filter((p) => trackPlaylistIds.value.has(p.id)));
const playlistsNotYetIn = computed(() => menuPlaylists.value.filter((p) => !trackPlaylistIds.value.has(p.id)));

const submenuTopPx = computed(() => {
  if (!playlistSubmenuOpen.value || !playlistBtnContainerRef.value) return 0;
  const rect = playlistBtnContainerRef.value.getBoundingClientRect();
  const maxH = Math.min(320, window.innerHeight * 0.7);
  const overflow = rect.top + maxH - (window.innerHeight - 8);
  if (overflow <= 0) return 0;
  return Math.max(8 - rect.top, -overflow);
});

/** Flip the playlist submenu to the left side when it would overflow the right edge. */
const submenuOnLeft = computed(() => {
  const el = menuRef.value;
  if (!el) return false;
  return el.getBoundingClientRect().right + 170 > window.innerWidth - 8;
});

async function addToPlaylist(playlistId: number) {
  const playlist = playlists.value.find((p) => p.id === playlistId);
  await tryAddToPlaylist(playlistId, [props.track.id], playlist?.name ?? "");
  close();
}

// ── Dismiss on outside click / Escape ──────────────────────────────────────
function onKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") close();
}
onMounted(() => document.addEventListener("keydown", onKeydown));
onUnmounted(() => document.removeEventListener("keydown", onKeydown));
</script>

<template>
  <Teleport to="body">
    <div
      ref="menuRef"
      class="fixed z-[300] min-w-[180px] rounded-2xl bg-surface py-1 shadow-xl ring-1 ring-outline/20"
      :style="menuStyle"
      @click.stop
    >
      <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container" @click="playNow">
        <FeatherIcon name="play" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Play now
      </button>
      <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container" @click="addToQueue">
        <FeatherIcon name="layers" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Add to queue
      </button>
      <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container" @click="toggleFavorite">
        <FeatherIcon
          :name="isFavorite ? 'heart-fill' : 'heart'"
          class="h-4 w-4 shrink-0"
          :class="isFavorite ? 'text-primary' : 'text-on-surface-variant'"
        />
        {{ isFavorite ? "Remove from favorites" : "Add to favorites" }}
      </button>

      <div class="my-1 border-t border-outline" />
      <div
        ref="playlistBtnContainerRef"
        class="relative"
        @mouseenter="playlistSubmenuOpen = true"
        @mouseleave="playlistSubmenuOpen = false"
      >
        <button
          type="button"
          class="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container"
          @click="playlistSubmenuOpen = !playlistSubmenuOpen"
        >
          <span class="flex items-center gap-2">
            <FeatherIcon name="playlist-add" class="h-4 w-4 shrink-0 text-on-surface-variant" />
            Add to playlist
          </span>
          <FeatherIcon name="chevron-right" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
        </button>
        <!-- Transparent bridge covering the gap between button and submenu -->
        <div class="absolute top-0 h-full w-2" :class="submenuOnLeft ? 'left-0 -translate-x-full' : 'right-0 translate-x-full'" />
        <div
          v-if="playlistSubmenuOpen && menuPlaylists.length"
          class="absolute z-[310] min-w-[160px] max-w-[220px] overflow-y-auto rounded-2xl bg-surface py-1 shadow-xl ring-1 ring-outline/20"
          :class="submenuOnLeft ? 'right-full mr-[2px]' : 'left-full ml-[2px]'"
          :style="{ top: submenuTopPx + 'px', maxHeight: 'min(320px, 70vh)' }"
        >
          <template v-if="playlistsAlreadyIn.length">
            <button
              v-for="pl in playlistsAlreadyIn"
              :key="pl.id"
              type="button"
              class="flex w-full min-w-0 items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container"
              @click="addToPlaylist(pl.id)"
            >
              <PlaylistIcon v-if="pl.icon" :icon="pl.icon" class="h-3.5 w-3.5 shrink-0" />
              <FeatherIcon v-else name="list" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
              <span class="min-w-0 flex-1 truncate">{{ pl.name }}</span>
              <FeatherIcon name="check" class="h-3.5 w-3.5 shrink-0 text-primary" />
            </button>
            <div v-if="playlistsNotYetIn.length" class="my-1 border-t border-outline" />
          </template>
          <button
            v-for="pl in playlistsNotYetIn"
            :key="pl.id"
            type="button"
            class="flex w-full min-w-0 items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container"
            @click="addToPlaylist(pl.id)"
          >
            <PlaylistIcon v-if="pl.icon" :icon="pl.icon" class="h-3.5 w-3.5 shrink-0" />
            <FeatherIcon v-else name="list" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
            <span class="min-w-0 truncate">{{ pl.name }}</span>
          </button>
        </div>
        <div
          v-else-if="playlistSubmenuOpen && !menuPlaylists.length"
          class="absolute z-[310] min-w-[160px] rounded-2xl bg-surface px-3 py-2 text-xs text-on-surface-variant shadow-xl ring-1 ring-outline/20"
          :class="submenuOnLeft ? 'right-full mr-[2px]' : 'left-full ml-[2px]'"
          :style="{ top: submenuTopPx + 'px' }"
        >
          No playlists yet.
        </div>
      </div>

      <div class="my-1 border-t border-outline" />
      <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container" @click="viewAlbum">
        <FeatherIcon name="disc" class="h-4 w-4 shrink-0 text-on-surface-variant" /> View album
      </button>
      <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container" @click="viewArtist">
        <FeatherIcon name="user" class="h-4 w-4 shrink-0 text-on-surface-variant" /> View artist
      </button>

      <div class="my-1 border-t border-outline" />
      <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-on-surface hover:bg-surface-container" @click="editMetadata">
        <FeatherIcon name="edit-2" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Edit metadata
      </button>

      <!-- Trailing parent-specific item (e.g. Remove from queue) -->
      <template v-if="$slots.extra">
        <div class="my-1 border-t border-outline" />
        <slot name="extra" />
      </template>
    </div>
    <div class="fixed inset-0 z-[299]" @click="close" @contextmenu.prevent="close" />
  </Teleport>

  <PlaylistDuplicateDialog
    v-if="pendingAdd"
    :pending="pendingAdd"
    @confirm-all="confirmAddAll"
    @confirm-deduped="confirmAddDeduped"
    @cancel="cancelPendingAdd"
  />
</template>
