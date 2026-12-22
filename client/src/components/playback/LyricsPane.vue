<script setup lang="ts">
/**
 * Lyrics for the maximized player. Embedded file lyrics remain the first
 * choice; when enabled, missing lyrics are resolved through LRCLIB, LastWave,
 * and lyrics.ovh. Parsing lives in `@shared/lyrics`.
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getTrackLyrics } from "../../api/catalog";
import { useSettingsStore } from "../../stores/settings";
import {
  currentOnlineStatus,
  resolveTrackLyrics,
  subscribeOnlineStatus,
  type LyricsTrack,
  type ResolvedTrackLyrics,
} from "@shared/lyricsProviders";
import { activeLrcIndex, parseLrc, type LrcLine } from "@shared/lyrics";

const props = defineProps<{
  /** Full track metadata enables online provider lookups. */
  track?: LyricsTrack | null;
  /** Backwards-compatible embedded-only lookup for older call sites. */
  trackId?: number | null;
  /** Playhead in seconds, for following synced lyrics. */
  positionSecs: number;
}>();

const emit = defineEmits<{ (e: "availability", hasLyrics: boolean): void }>();
const settingsStore = useSettingsStore();
const online = ref(currentOnlineStatus());
const lyrics = ref<ResolvedTrackLyrics | null>(null);
const lrcLines = ref<LrcLine[]>([]);
const lineEls = ref<HTMLElement[]>([]);
let request = 0;
let lyricsController: AbortController | undefined;
let unsubscribe: (() => void) | undefined;

const currentTrack = computed<LyricsTrack | null>(() => {
  if (props.track) return props.track;
  return props.trackId != null ? { id: props.trackId } : null;
});
const trackKey = computed(() => {
  const track = currentTrack.value;
  if (!track) return null;
  return [track.id, track.title, track.artist, track.album, track.duration_secs].join(":");
});
const isSynced = computed(
  () => lyrics.value?.sync_format === "lrc" && lrcLines.value.length > 0,
);
const activeIndex = computed(() =>
  isSynced.value ? activeLrcIndex(lrcLines.value, props.positionSecs) : -1,
);
const sourceLabel = computed(() => {
  switch (lyrics.value?.source) {
    case "lrclib": return "LRCLIB";
    case "lastwave": return "LastWave Lyrics";
    case "lyrics_ovh": return "lyrics.ovh";
    default: return "";
  }
});

watch(activeIndex, (i) => {
  lineEls.value[i]?.scrollIntoView({ block: "center", behavior: "smooth" });
});

async function loadLyrics(): Promise<void> {
  const requested = ++request;
  lyricsController?.abort();
  const controller = new AbortController();
  lyricsController = controller;
  const track = currentTrack.value;
  lyrics.value = null;
  lrcLines.value = [];
  emit("availability", false);
  if (!track) return;

  const result = await resolveTrackLyrics(track, {
    enabled: settingsStore.onlineLyricsEnabled,
    online: online.value,
    getEmbedded: getTrackLyrics,
    signal: controller.signal,
  });
  if (requested !== request || currentTrack.value?.id !== track.id) return;
  lyrics.value = result;
  if (result?.sync_format === "lrc") lrcLines.value = parseLrc(result.lyrics);
  emit("availability", result != null);
}

watch(
  [trackKey, () => settingsStore.onlineLyricsEnabled, online],
  () => { void loadLyrics(); },
  { immediate: true },
);

onMounted(() => {
  online.value = currentOnlineStatus();
  unsubscribe = subscribeOnlineStatus((value) => { online.value = value; });
});

onBeforeUnmount(() => {
  request++;
  lyricsController?.abort();
  unsubscribe?.();
});
</script>

<template>
  <div v-if="lyrics" class="mpx-lyrics">
    <p v-if="sourceLabel" class="mpx-lyrics-source">
      via
      <a
        v-if="lyrics.source === 'lastwave'"
        href="https://clashgram.org/"
        target="_blank"
        rel="noopener noreferrer"
        @click.stop
      >{{ sourceLabel }}</a>
      <template v-else>{{ sourceLabel }}</template>
    </p>
    <template v-if="isSynced">
      <p
        v-for="(line, i) in lrcLines"
        :key="i"
        ref="lineEls"
        class="mpx-lyrics-line"
        :class="{ 'mpx-lyrics-line--active': i === activeIndex }"
      >{{ line.text }}</p>
    </template>
    <p v-else class="mpx-lyrics-plain">{{ lyrics.lyrics }}</p>
  </div>
</template>
