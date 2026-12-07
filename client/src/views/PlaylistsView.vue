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

async function playlistTrackIds(id: number): Promise<number[]> {
  const entries = await playlistApi.getPlaylistEntries(id);
  return entries.map((e) => e.track_id);
}

function playIds(ids: number[]) {
  if (!ids.length) return;
  store.setQueueFromContext(ids);
  store.setSelection([ids[0]]);
  store.setPlayRequestTrackId(ids[0]);
}

async function playPlaylist(id: number) {
  playIds(await playlistTrackIds(id));
  store.setPlayingFromPlaylistId(id);
}

async function shufflePlaylist(id: number) {
  const ids = await playlistTrackIds(id);
  for (let i = ids.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [ids[i], ids[j]] = [ids[j], ids[i]];
  }
  playIds(ids);
  store.setPlayingFromPlaylistId(id);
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
          <CardHoverActions @play="playPlaylist(pl.id)" @shuffle="shufflePlaylist(pl.id)" />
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
