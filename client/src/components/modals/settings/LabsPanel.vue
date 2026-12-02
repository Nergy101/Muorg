<template>
  <div>
    <h3 class="mb-2 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">
      Enable AI features
    </h3>
    <div class="flex items-start gap-3">
      <label class="flex cursor-pointer items-center gap-2 text-sm font-medium text-on-surface">
        <input
          type="checkbox"
          :checked="settings.labsAiEnabled"
          class="rounded border-outline"
          @change="onMasterToggle(($event.target as HTMLInputElement).checked)"
        />
        Enable AI features
      </label>
    </div>
    <p class="mt-1 text-xs text-on-surface-variant">
      Turns on experimental on-device AI. Models are downloaded to this device
      only when you enable them below, and nothing is sent to a server.
    </p>

    <div class="mt-4" :class="{ 'opacity-50': !settings.labsAiEnabled }">
      <label class="flex cursor-pointer items-center gap-2 text-sm font-medium text-on-surface">
        <input
          type="checkbox"
          :checked="settings.labsAiEnabled && settings.labsNeedleEnabled"
          :disabled="!settings.labsAiEnabled"
          class="rounded border-outline"
          @change="onModelToggle('needle', ($event.target as HTMLInputElement).checked)"
        />
        Needle
      </label>
      <p class="mt-1 text-xs text-on-surface-variant">
        An on-device AI assistant (model downloads on first use, ~20–35 MB). Adds
        an assistant button to the search bar that opens a small chat window —
        ask it things like “Play &lt;song title&gt; by &lt;artist&gt;” and it starts
        playing the matching track from your library.
      </p>
    </div>

    <div class="mt-4" :class="{ 'opacity-50': !settings.labsAiEnabled }">
      <label class="flex cursor-pointer items-center gap-2 text-sm font-medium text-on-surface">
        <input
          type="checkbox"
          :checked="settings.labsAiEnabled && settings.labsWhistleEnabled"
          :disabled="!settings.labsAiEnabled"
          class="rounded border-outline"
          @change="onModelToggle('whistle', ($event.target as HTMLInputElement).checked)"
        />
        Whistle
      </label>
      <p class="mt-1 text-xs text-on-surface-variant">
        On-device speech-to-text
        (<a
          href="https://cactuscompute.com/blog/whistle"
          target="_blank"
          rel="noopener noreferrer"
          class="text-primary underline"
          @click.stop
        >cactuscompute.com/blog/whistle</a>,
        16.9 MB model downloaded on first use). Adds a Dictation microphone button
        to text inputs so you can speak instead of typing.
      </p>
      <div v-if="settings.labsAiEnabled && settings.labsWhistleEnabled" class="mt-2 flex items-center gap-2">
        <button
          type="button"
          class="rounded-full bg-surface-container px-3 py-1.5 text-xs text-on-surface ring-1 ring-outline/15 hover:bg-surface-variant"
          @click="void mic.request()"
        >
          Allow Microphone Access
        </button>
        <span class="flex items-center gap-1 text-xs" :class="micClass">
          <FeatherIcon v-if="mic.state.value === 'granted'" name="check-circle" class="h-3.5 w-3.5 text-green-500" />
          {{ micLabel }}
        </span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Labs panel: the "Enable AI features" master switch plus the individual
 * on-device models (Needle assistant, Whistle dictation). Mirrors the web
 * client's LabsSettingsSection; the model switches only take effect while
 * the master switch is on (the store clears both when it is turned off).
 */
import { computed } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { useSettingsStore } from "../../../stores/settings";
import { removeModelFromDevice, type LabsModelId } from "@shared/assistant/models";
import { useMicPermission } from "@shared/composables/useMicPermission";

const settings = useSettingsStore();
const mic = useMicPermission();

const micLabel = computed(() => {
  switch (mic.state.value) {
    case "granted":
      return "Microphone access granted";
    case "denied":
      return "Microphone access denied";
    case "prompt":
      return "Not granted yet";
    default:
      return "Permission unknown";
  }
});

const micClass = computed(() =>
  mic.state.value === "granted" ? "text-green-600 dark:text-green-400" : "text-on-surface-variant",
);

/** Turning a model (or the master switch) off deletes its cached model file
 *  from this device. */
async function onModelToggle(id: LabsModelId, on: boolean): Promise<void> {
  if (id === "needle") settings.setLabsNeedleEnabled(on);
  else settings.setLabsWhistleEnabled(on);
  if (!on) await removeModelFromDevice(id);
}

async function onMasterToggle(on: boolean): Promise<void> {
  settings.setLabsAiEnabled(on);
  if (!on) {
    await removeModelFromDevice("needle");
    await removeModelFromDevice("whistle");
  }
}
</script>
