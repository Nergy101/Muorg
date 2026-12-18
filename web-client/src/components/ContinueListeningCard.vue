<template>
  <section
    class="content-col px-4 pb-2 pt-3"
    aria-label="Continue Listening"
    data-testid="continue-listening-card"
  >
    <div class="glass flex items-center gap-3 rounded-2xl p-3">
      <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-primary/15 text-primary">
        <MageIcon name="clock" class="h-5 w-5" />
      </div>
      <div class="min-w-0 flex-1">
        <p class="text-label-sm font-semibold uppercase tracking-wide text-primary">Continue Listening</p>
        <p class="truncate text-body-md font-medium text-on-surface">{{ track.title || "Unknown track" }}</p>
        <p class="truncate text-body-sm text-on-surface-variant">
          {{ track.artist || track.album_artist || "Unknown artist" }} · {{ state.device_name }} · {{ positionLabel }}
        </p>
      </div>
      <div class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class="flex h-9 items-center gap-1 rounded-full bg-primary px-3 text-label-lg text-on-primary disabled:opacity-60"
          aria-label="Resume on this device"
          :disabled="busy"
          @click="emit('resume')"
        >
          <MageIcon name="play" class="h-4 w-4" />
          Resume
        </button>
        <button
          type="button"
          class="flex h-9 w-9 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface-container"
          aria-label="Dismiss Continue Listening"
          :disabled="busy"
          @click="emit('dismiss')"
        >
          <MageIcon name="multiply" class="h-4 w-4" />
        </button>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from "vue";
import type { PlaybackState } from "@shared/api";
import type { CatalogTrack } from "../types";
import MageIcon from "./MageIcon.vue";

const props = defineProps<{
  state: PlaybackState;
  track: CatalogTrack;
  busy?: boolean;
}>();
const emit = defineEmits<{
  (e: "resume"): void;
  (e: "dismiss"): void;
}>();

const positionLabel = computed(() => {
  const total = Math.max(0, Math.floor(props.state.position_secs));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`
    : `${minutes}:${String(seconds).padStart(2, "0")}`;
});
</script>
