<template>
  <!-- Render the card once its covers have settled (4 loaded, or the whole
       candidate pool resolved — some may have failed). While still fetching,
       nothing renders so the Home grid reflows and the card pops in whole. The
       cover-request watch lives in setup, so it still runs while hidden. -->
  <!-- The caption mode setting (shared with album cards) decides where the
       mix name goes: "overlay" on the frosted scrim (default), "hover" reveals
       it on hover/focus, "below" under the art, "none" not at all. -->
  <div
    v-if="ready"
    class="group flex select-none flex-col"
    role="button"
    tabindex="0"
    @click="emit('open')"
    @keydown.enter="emit('open')"
  >
    <div
      class="relative aspect-square w-full overflow-hidden rounded-xl bg-surface-variant shadow-[0_12px_30px_-8px_rgba(0,0,0,0.55),0_2px_6px_rgba(0,0,0,0.35),inset_0_0_0_1px_rgba(255,255,255,0.06)] ring-1 ring-white/10 transition-transform duration-150 active:scale-95 lg:hover:scale-[1.02] lg:hover:shadow-[0_16px_36px_-8px_rgba(0,0,0,0.6)]"
      :style="overlayLike ? scrimStyle : undefined"
    >
      <div v-if="coverCount === 0" class="absolute inset-0 flex items-center justify-center">
        <MageIcon name="music" class="h-10 w-10 text-white/40" />
      </div>
      <img
        v-else-if="coverCount === 1"
        :src="coverUrls[0] ?? undefined"
        :alt="mix.name"
        class="absolute inset-0 h-full w-full object-cover"
        decoding="async"
      />
      <div v-else class="grid h-full w-full grid-cols-2 grid-rows-2">
        <template v-for="(url, i) in coverUrls" :key="i">
          <img
            v-if="url"
            :src="url"
            :alt="mix.name"
            class="h-full w-full object-cover"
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
             Text color follows the art-dependent scrim tone. -->
        <div
          class="scrim-label absolute inset-x-0 bottom-0 flex h-[72px] items-end pb-2 gap-1.5 px-2.5"
          :class="hoverRevealClass"
        >
          <PlaylistIcon :icon="mix.icon" class="h-4 w-4 shrink-0" :class="scrimMutedClass" />
          <p class="min-w-0 flex-1 truncate" :class="scrimTitleClass">{{ mix.name }}</p>
          <span class="flex shrink-0 items-center gap-1 text-label-sm" :class="scrimMutedClass">
            <MageIcon name="music" class="h-3.5 w-3.5" />
            <span class="tabular-nums">{{ mix.trackIds.length }}</span>
          </span>
        </div>
      </template>
    </div>

    <!-- Caption underneath the art (below mode): plain theme text on the page
         background, no scrim. -->
    <div v-if="captionMode === 'below'" class="flex items-center gap-2 px-1 pt-1.5">
      <PlaylistIcon :icon="mix.icon" class="h-4 w-4 shrink-0 text-on-surface-variant" />
      <p class="min-w-0 flex-1 truncate text-body-md font-semibold text-on-surface">{{ mix.name }}</p>
      <span class="flex shrink-0 items-center gap-1 text-label-sm text-on-surface-variant">
        <MageIcon name="music" class="h-3 w-3" />
        <span class="tabular-nums">{{ mix.trackIds.length }}</span>
      </span>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, watch } from "vue";
import MageIcon from "./MageIcon.vue";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import { useLibraryStore, albumKeyFor } from "../stores/library";
import { useSettingsStore } from "../stores/settings";
import { useCardScrim } from "../composables/useDominantColor";
import type { Mix } from "@shared/composables/useMixes";

/**
 * How many distinct album covers we scan from the mix's track order before
 * giving up. Scanning beyond the first 4 gives us a pool of fallbacks: if one
 * of the first four albums has no artwork (or its fetch fails), we substitute
 * the next distinct cover in the mix instead of leaving an empty tile.
 */
const MAX_DISTINCT_COVERS = 16;

const props = defineProps<{ mix: Mix }>();
const emit = defineEmits<{ open: [] }>();

const lib = useLibraryStore();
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

const trackById = computed(() => new Map(lib.tracks.map((t) => [t.id, t])));

/** Distinct album covers in the mix's track order, capped at MAX_DISTINCT_COVERS. */
const coverCandidates = computed<number[]>(() => {
  const seen = new Set<string>();
  const out: number[] = [];
  for (const id of props.mix.trackIds) {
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

/**
 * The covers we render: the first MAX_DISTINCT_COVERS distinct albums' covers
 * that successfully loaded, in track order. Albums whose cover failed are
 * skipped, so a failure naturally falls through to the 5th/6th/... distinct
 * cover instead of leaving an empty tile.
 */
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

/**
 * Still fetching while we have fewer than 4 covers AND some candidate is still
 * pending. Once every candidate has settled (loaded or failed), loading ends
 * and the card renders — so a mix with genuinely fewer than 4 distinct covers
 * still appears instead of vanishing.
 */
const loading = computed(() => {
  if (coverCount.value >= 4) return false;
  return coverCandidates.value.some((id) => lib.coverPending.has(id));
});

/** Render once loading settles — always shows every mix. */
const ready = computed(() => !loading.value);

// Request covers for the candidate pool whenever the mix's distinct covers
// change — both on mount and when the Home refresh swaps in a new mix (same
// card instance, new trackIds). requestCover dedupes (pending/cached/failed),
// so re-requesting an already-settled candidate is a no-op. This runs even
// while the card is hidden, so covers load in the background and the card
// appears as soon as they settle.
watch(
  coverCandidates,
  (ids) => {
    for (const id of ids) lib.requestCover(id);
  },
  { immediate: true },
);
</script>
