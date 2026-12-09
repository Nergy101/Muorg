<script setup lang="ts">
import { computed } from "vue";
import { storeToRefs } from "pinia";
import { useCatalogStore } from "../stores/catalog";
import QueueList from "../components/playback/QueueList.vue";
import TrackAlbumArt from "../components/shared/TrackAlbumArt.vue";
import EqualizerBars from "@shared/components/EqualizerBars.vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { isPlayingNow } from "../state/playback";
import { navigate } from "../state/navigation";
import { albumIdentityKey } from "@shared/utils/albumIdentity";
import { albumArtistOf } from "../composables/useAlbums";

const store = useCatalogStore();
const { tracks, currentPlayingTrackId } = storeToRefs(store);

const currentTrack = computed(() =>
  tracks.value.find((t) => t.id === currentPlayingTrackId.value) ?? null,
);

function openCurrentAlbum() {
  const t = currentTrack.value;
  if (!t) return;
  navigate({ name: "album", key: albumIdentityKey(t.album, albumArtistOf(t)) });
}
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
    <div class="flex shrink-0 items-baseline gap-3 px-5 pb-2 pt-4">
      <h1 class="view-title">Queue</h1>
    </div>
    <!-- Currently Playing -->
    <div v-if="currentTrack" class="shrink-0 px-5 pb-2">
      <div class="flex items-center gap-1.5 py-1 text-label-lg text-on-surface-variant">
        <FeatherIcon name="music" class="h-4 w-4" />
        <span>Currently Playing</span>
      </div>
      <button
        type="button"
        class="flex w-full items-center gap-3 rounded-xl bg-[color-mix(in_srgb,var(--primary)_13%,transparent)] px-3 py-2 text-left ring-1 ring-[var(--primary)]"
        :title="`${currentTrack.title ?? currentTrack.path} — open album`"
        @click="openCurrentAlbum"
      >
        <EqualizerBars class="shrink-0 text-primary" :paused="!isPlayingNow" />
        <TrackAlbumArt :path="currentTrack.path" size="small" class="!h-10 !w-10 shrink-0 rounded-md" />
        <span class="min-w-0 flex-1">
          <span class="block truncate text-[13.5px] font-semibold text-on-surface">{{ currentTrack.title ?? "Unknown Title" }}</span>
          <span class="block truncate text-xs text-on-surface-variant">
            {{ currentTrack.artist ?? currentTrack.album_artist ?? "" }}<template v-if="currentTrack.album"> · {{ currentTrack.album }}</template>
          </span>
        </span>
        <FeatherIcon name="chevron-right" class="h-4 w-4 shrink-0 text-on-surface-variant" />
      </button>
    </div>
    <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
      <QueueList />
    </div>
  </div>
</template>
