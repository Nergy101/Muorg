<template>
  <div>
    <div :class="SUBHEAD" class="flex items-center gap-2">
      <MageIcon name="robot-happy" class="h-4 w-4 text-primary" />
      <span>Enable AI features</span>
    </div>
    <div :class="ROW">
      <div class="min-w-0 flex-1">
        <p class="text-body-lg text-on-surface">Enable AI features</p>
        <p class="text-body-sm text-on-surface-variant">
          Turns on experimental on-device AI. Models are downloaded to this
          device only when you enable them below, and nothing is sent to a
          server.
        </p>
      </div>
      <button
        type="button"
        :class="switchClass(settings.labsAiEnabled)"
        role="switch"
        aria-label="Enable AI features"
        :data-tip="`AI features are ${settings.labsAiEnabled ? 'on' : 'off'} — click to turn ${settings.labsAiEnabled ? 'off' : 'on'}`"
        :aria-checked="settings.labsAiEnabled"
        @click="settings.setLabsAiEnabled(!settings.labsAiEnabled)"
      >
        <span :class="knobClass(settings.labsAiEnabled)" />
      </button>
    </div>

    <div :class="[ROW, !settings.labsAiEnabled && 'opacity-50']">
      <div class="min-w-0 flex-1">
        <p class="text-body-lg text-on-surface">Needle</p>
        <p class="text-body-sm text-on-surface-variant">
          An on-device AI assistant (model downloads on first use, ~20–35 MB).
          Adds a sparkle button to the search bar that opens a small chat window
          — ask it things like “Play &lt;song title&gt; by &lt;artist&gt;” and it
          starts playing the matching track from your library.
        </p>
      </div>
      <button
        type="button"
        :class="switchClass(settings.labsAiEnabled && settings.labsNeedleEnabled)"
        role="switch"
        aria-label="Needle"
        :disabled="!settings.labsAiEnabled"
        :data-tip="`Needle is ${settings.labsNeedleEnabled ? 'on' : 'off'} — click to turn ${settings.labsNeedleEnabled ? 'off' : 'on'}`"
        :aria-checked="settings.labsNeedleEnabled"
        @click="settings.setLabsNeedleEnabled(!settings.labsNeedleEnabled)"
      >
        <span :class="knobClass(settings.labsAiEnabled && settings.labsNeedleEnabled)" />
      </button>
    </div>

    <div :class="[ROW, !settings.labsAiEnabled && 'opacity-50']">
      <div class="min-w-0 flex-1">
        <p class="text-body-lg text-on-surface">Whistle</p>
        <p class="text-body-sm text-on-surface-variant">
          On-device speech-to-text
          (<a
            href="https://cactuscompute.com/blog/whistle"
            target="_blank"
            rel="noopener noreferrer"
            class="text-primary underline"
            @click.stop
          >cactuscompute.com/blog/whistle</a>,
          16.9 MB model downloaded on first use). Adds a Dictation microphone
          button to text inputs so you can speak instead of typing.
        </p>
      </div>
      <button
        type="button"
        :class="switchClass(settings.labsAiEnabled && settings.labsWhistleEnabled)"
        role="switch"
        aria-label="Whistle"
        :disabled="!settings.labsAiEnabled"
        :data-tip="`Whistle is ${settings.labsWhistleEnabled ? 'on' : 'off'} — click to turn ${settings.labsWhistleEnabled ? 'off' : 'on'}`"
        :aria-checked="settings.labsWhistleEnabled"
        @click="settings.setLabsWhistleEnabled(!settings.labsWhistleEnabled)"
      >
        <span :class="knobClass(settings.labsAiEnabled && settings.labsWhistleEnabled)" />
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Labs settings block: the "Enable AI features" master switch plus the
 * individual on-device models (Needle assistant, Whistle dictation). The
 * model switches are only effective while the master switch is on; turning
 * the master off in the store also clears both model prefs.
 */
import MageIcon from "../MageIcon.vue";
import { useSettingsStore } from "../../stores/settings";

const ROW = "flex min-h-14 items-center justify-between gap-4 px-4 py-2";
const SUBHEAD =
  "px-4 pb-1 pt-3 text-label-sm font-semibold uppercase tracking-[0.8px] text-on-surface-variant";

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
