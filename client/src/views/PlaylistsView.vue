<script setup lang="ts">
import { computed, ref } from "vue";
import { storeToRefs } from "pinia";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import { usePlaylistStore, FAVORITES_PLAYLIST_NAME } from "../stores/playlists";
import { useCatalogStore } from "../stores/catalog";
import * as playlistApi from "../api/playlists";
import { navigate } from "../state/navigation";
import CardHoverActions from "../components/shared/CardHoverActions.vue";
import PlaylistContextMenu from "../components/shared/PlaylistContextMenu.vue";
import type { Playlist } from "../types";

const playlistStore = usePlaylistStore();
const store = useCatalogStore();
const { sortedPlaylists } = storeToRefs(playlistStore);

/** Favorites on top, the rest alphabetical. */
const playlistsOrdered = computed(() => {
  const fav = sortedPlaylists.value.filter((p) => p.name === FAVORITES_PLAYLIST_NAME);
  const rest = sortedPlaylists.value
    .filter((p) => p.name !== FAVORITES_PLAYLIST_NAME)
    .sort((a, b) => a.name.localeCompare(b.name));
  return [...fav, ...rest];
});

function open(id: number) {
  navigate({ name: "playlist", id });
}

/** Create playlist from the header button: auto-named, then open it. */
async function createPlaylist() {
  const pl = await playlistStore.quickCreatePlaylist();
  if (pl) open(pl.id);
}

// ── Right-click context menu on a playlist card ─────────────────────────────
const plMenu = ref<{ x: number; y: number; pl: Playlist } | null>(null);
function openPlMenu(e: MouseEvent, pl: Playlist) {
  plMenu.value = { x: e.clientX, y: e.clientY, pl };
}

async function playlistEntries(pl: Playlist): Promise<{ entryId: number; trackId: number }[]> {
  if (pl.smart_rules) {
    const ids = await playlistStore.getSmartPlaylistTrackIds(pl.id);
    return ids.map((trackId) => ({ entryId: -1, trackId }));
  }
  const entries = await playlistApi.getPlaylistEntries(pl.id);
  return entries.map((entry) => ({ entryId: entry.entry_id, trackId: entry.track_id }));
}

async function playPlaylist(pl: Playlist) {
  const entries = await playlistEntries(pl);
  store.playContext(entries.map((entry) => entry.trackId), {
    playlistId: pl.id,
    entries,
    shuffle: false,
  });
}

async function shufflePlaylist(pl: Playlist) {
  const entries = await playlistEntries(pl);
  store.playContext(entries.map((entry) => entry.trackId), {
    playlistId: pl.id,
    entries,
    shuffle: true,
  });
}
</script>

<template>
  <div class="app-main-scroll">
    <div class="view-pad">
      <div class="mb-4 flex items-center gap-3">
        <h1 class="view-title">Playlists</h1>
        <span class="view-subtitle">{{ playlistsOrdered.length }} playlists</span>
        <button
          type="button"
          class="ml-auto flex items-center gap-1.5 rounded-lg bg-primary px-3 py-1.5 text-xs font-semibold text-on-primary hover:bg-primary/80"
          @click="createPlaylist"
        >
          <FeatherIcon name="plus" class="h-3.5 w-3.5" />
          Create playlist
        </button>
      </div>
      <div class="shelf-grid">
        <button
          v-for="pl in playlistsOrdered"
          :key="pl.id"
          type="button"
          class="album-card flex items-center gap-3 !text-left"
          @click="open(pl.id)"
          @contextmenu.prevent="openPlMenu($event, pl)"
        >
          <span class="pl-icon pl-icon-glass !h-11 !w-11 !rounded-lg">
            <PlaylistIcon :icon="pl.icon" class="!h-5 !w-5" />
          </span>
          <span class="min-w-0 flex-1">
            <span class="marq block text-[13px] font-semibold text-on-surface">
              <span class="marq-in">{{ pl.name }}</span>
            </span>
            <span class="block text-[11.5px] text-on-surface-variant">Playlist</span>
          </span>
          <FeatherIcon name="chevron-right" class="h-4 w-4 shrink-0 text-on-surface-variant" />
          <CardHoverActions @play="playPlaylist(pl)" @shuffle="shufflePlaylist(pl)" />
        </button>
      </div>
    </div>

    <PlaylistContextMenu
      v-if="plMenu"
      :x="plMenu.x"
      :y="plMenu.y"
      :playlist="plMenu.pl"
      @close="plMenu = null"
    />
  </div>
</template>
