<template>
  <!-- One album card PER track — not grouped by album — so every song gets
       its own cover card, labelled with the track title and artist. Same item
       shape the library's album grid renders. -->
  <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
    <template v-for="card in cards" :key="card.item.key">
      <AlbumCard
        v-if="card.item.hasCover"
        :item="card.item"
        mode="grid"
        :is-active="isActiveTrack(card.track)"
        @open="$emit('open', card.track)"
        @actions="$emit('actions', card.item)"
      />
      <!-- Tracks without artwork still get a card, with a placeholder
           sleeve instead of the cover. -->
      <button
        v-else
        type="button"
        :class="[
          'group w-full select-none text-left',
          overlayLike
            ? 'relative aspect-square overflow-hidden rounded-xl bg-surface-variant ring-1 ring-white/10'
            : 'flex flex-col',
        ]"
        @click="$emit('open', card.track)"
      >
        <div
          :class="overlayLike
            ? 'contents'
            : 'relative aspect-square w-full overflow-hidden rounded-xl bg-surface-variant ring-1 ring-white/10'"
        >
          <div class="absolute inset-0 flex items-center justify-center">
            <MageIcon name="music" class="h-10 w-10 text-on-surface-variant/60" />
          </div>
          <!-- Caption follows the shared caption mode setting: scrim overlay
               (hidden until hover/focus in "hover" mode), below, or none. -->
          <template v-if="overlayLike">
            <div
              class="glass-scrim pointer-events-none absolute inset-x-0 bottom-0 h-[64px]"
              :class="hoverRevealClass"
              aria-hidden="true"
            />
            <div
              class="scrim-label absolute inset-x-0 bottom-0 flex h-[64px] items-end pb-2 px-2.5"
              :class="hoverRevealClass"
            >
              <div class="min-w-0 flex-1">
                <AlbumLink :name="card.item.album" :album-key="card.item.key" block>
                  <MarqueeText
                    :text="card.item.album"
                    class="text-label-lg font-semibold text-on-surface"
                  />
                </AlbumLink>
                <div class="truncate text-label-sm text-on-surface-variant">
                  <ArtistLink :name="card.item.albumArtist" />
                </div>
              </div>
            </div>
          </template>
        </div>
        <div v-if="captionMode === 'below'" class="px-1 pt-1.5">
          <AlbumLink :name="card.item.album" :album-key="card.item.key" block>
            <MarqueeText
              :text="card.item.album"
              class="text-body-md font-semibold text-on-surface"
            />
          </AlbumLink>
          <div class="truncate text-body-sm text-on-surface-variant">
            <ArtistLink :name="card.item.albumArtist" />
          </div>
        </div>
      </button>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import AlbumCard from "./AlbumCard.vue";
import MageIcon from "./MageIcon.vue";
import MarqueeText from "./MarqueeText.vue";
import ArtistLink from "./ArtistLink.vue";
import AlbumLink from "./AlbumLink.vue";
import { usePlayerStore } from "../stores/player";
import { useSettingsStore } from "../stores/settings";
import type { AlbumGridItem, CatalogTrack, SearchResultCard } from "../types";

/** Album-cover grid of search-result cards (live results or recent results). */
defineProps<{ cards: SearchResultCard[] }>();
defineEmits<{
  open: [track: CatalogTrack];
  /** Right-click / long-press on a card: open the album actions sheet. */
  actions: [item: AlbumGridItem];
}>();

const player = usePlayerStore();
const settings = useSettingsStore();

/** Caption placement for the no-artwork placeholder cards — the same setting
 *  that drives album grid cards. */
const captionMode = computed(() => settings.albumCardCaption);
const overlayLike = computed(() => captionMode.value === "overlay" || captionMode.value === "hover");
const hoverRevealClass = computed(() =>
  captionMode.value === "hover"
    ? "opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-visible:opacity-100"
    : "",
);

/** Search cards are per-track, so the active one is the current track itself. */
function isActiveTrack(track: CatalogTrack): boolean {
  return player.currentTrack?.id === track.id;
}
</script>
