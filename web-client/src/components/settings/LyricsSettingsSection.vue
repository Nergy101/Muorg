<template>
  <div :class="ROW">
    <div class="min-w-0 flex-1">
      <p class="text-body-lg text-on-surface">Fetch missing lyrics online</p>
      <p class="text-body-sm text-on-surface-variant">
        Uses LRCLIB, then LastWave, then lyrics.ovh when embedded lyrics are
        unavailable. Requires internet access.
      </p>
    </div>
    <button
      type="button"
      :class="switchClass(settings.onlineLyricsEnabled)"
      role="switch"
      aria-label="Fetch missing lyrics online"
      :data-tip="`Online lyrics are ${settings.onlineLyricsEnabled ? 'on' : 'off'} — click to turn ${settings.onlineLyricsEnabled ? 'off' : 'on'}`"
      :aria-checked="settings.onlineLyricsEnabled"
      @click="settings.setOnlineLyricsEnabled(!settings.onlineLyricsEnabled)"
    >
      <span :class="knobClass(settings.onlineLyricsEnabled)" />
    </button>
  </div>
</template>

<script setup lang="ts">
import { useSettingsStore } from "../../stores/settings";

const ROW = "flex min-h-14 items-center justify-between gap-4 px-4 py-2";
const settings = useSettingsStore();

function switchClass(on: boolean): string {
  return `flex h-8 w-[52px] shrink-0 items-center rounded-full px-1 transition-colors duration-200 ${
    on ? "bg-primary" : "bg-surface-variant"
  }`;
}

function knobClass(on: boolean): string {
  return `block h-6 w-6 rounded-full bg-white transition-transform duration-200 ${
    on ? "translate-x-5" : "translate-x-0"
  }`;
}
</script>
