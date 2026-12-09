<template>
  <!-- Square artist card: cover collage fills the card, with the artist
       title and total song count on a bottom fade — same caption treatment
       as the album grid, following the shared caption mode setting:
       "overlay" on the frosted scrim (default), "hover" reveals it on
       hover/focus, "below" under the art, "none" not at all. -->
  <button
    type="button"
    :class="[
      'group w-full select-none text-left',
      overlayLike
        ? 'relative aspect-square overflow-hidden rounded-xl bg-surface-variant ring-1 ring-white/10'
        : 'flex flex-col',
    ]"
    :aria-label="`Browse artist ${name}`"
    :style="overlayLike ? scrimStyle : undefined"
    @click="$emit('open', name)"
  >
    <!-- Art box: in overlay mode the wrapper is display:contents so the
         absolutely-positioned children anchor to the button as before. -->
    <div
      :class="overlayLike
        ? 'contents'
        : 'relative aspect-square w-full overflow-hidden rounded-xl bg-surface-variant ring-1 ring-white/10'"
    >
    <div v-if="coverUrls.length === 0" class="absolute inset-0 flex items-center justify-center">
      <MageIcon name="user" class="h-10 w-10 text-on-surface-variant/50" />
    </div>
    <img
      v-else-if="coverUrls.length === 1"
      :src="coverUrls[0] ?? undefined"
      :alt="name"
      class="absolute inset-0 h-full w-full object-cover"
    />
    <!-- 2 or 3 covers: vertical split, each cover centered in its
         own panel instead of a 2x2 grid with empty cells. -->
    <div v-else-if="coverUrls.length < 4" class="flex h-full w-full">
      <div
        v-for="(url, i) in coverUrls"
        :key="i"
        class="relative h-full flex-1 bg-surface-variant/50"
      >
        <img
          v-if="url"
          :src="url"
          :alt="name"
          class="absolute inset-0 h-full w-full object-cover"
        />
      </div>
    </div>
    <div v-else class="grid h-full w-full grid-cols-2 grid-rows-2">
      <template v-for="(url, i) in coverUrls" :key="i">
        <img v-if="url" :src="url" :alt="name" class="h-full w-full object-cover" />
        <div v-else class="h-full w-full bg-surface-variant/50" />
      </template>
    </div>

    <!-- Dark bottom fade so the caption stays legible over any artwork
         (overlay modes only; "hover" reveals it on hover/focus) -->
    <template v-if="overlayLike">
      <div
        class="glass-scrim pointer-events-none absolute inset-x-0 bottom-0 h-[64px]"
        :class="hoverRevealClass"
        aria-hidden="true"
      />
      <div
        class="scrim-label absolute inset-x-0 bottom-0 flex h-[64px] items-end pb-2 gap-2 px-2.5"
        :class="hoverRevealClass"
      >
        <div class="min-w-0 flex-1">
          <MarqueeText :text="name" :class="scrimTitleClass" />
        </div>
        <div class="flex shrink-0 items-center gap-1" :class="scrimMutedClass">
          <MageIcon name="music" class="h-3 w-3" />
          <span class="text-label-sm tabular-nums">{{ trackCount }}</span>
        </div>
      </div>
    </template>
    </div>

    <!-- Caption underneath the art (below mode): plain theme text on the page
         background, no scrim. -->
    <div v-if="captionMode === 'below'" class="flex items-center gap-2 px-1 pt-1.5">
      <p class="min-w-0 flex-1 truncate text-body-md font-semibold text-on-surface">{{ name }}</p>
      <div class="flex shrink-0 items-center gap-1 text-label-sm text-on-surface-variant">
        <MageIcon name="music" class="h-3 w-3" />
        <span class="tabular-nums">{{ trackCount }}</span>
      </div>
    </div>
  </button>
</template>

<script setup lang="ts">
import { computed } from "vue";
import MageIcon from "./MageIcon.vue";
import MarqueeText from "./MarqueeText.vue";
import { useSettingsStore } from "../stores/settings";
import { useCardScrim } from "../composables/useDominantColor";

/** A large artist card: up to 4 album covers in a collage, with the artist
 *  name and total song count on the bottom scrim — used for search artist
 *  matches and recent artists. */
const props = defineProps<{
  name: string;
  coverUrls: (string | null)[];
  trackCount: number;
}>();
defineEmits<{ open: [name: string] }>();

// Art-dependent scrim tone, sampled from the cover sitting under the bottom
// fade: the bottom-left tile of the 2x2 collage when all 4 covers loaded,
// otherwise the first cover.
const scrimSourceUrl = computed<string | null>(
  () => (props.coverUrls.length >= 4 ? props.coverUrls[2] : props.coverUrls[0]) ?? null,
);
const { scrimStyle, scrimTitleClass, scrimMutedClass } = useCardScrim(scrimSourceUrl);

const settings = useSettingsStore();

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
</script>
