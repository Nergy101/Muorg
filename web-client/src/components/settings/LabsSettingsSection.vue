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
        @click="onMasterToggle"
      >
        <span :class="knobClass(settings.labsAiEnabled)" />
      </button>
    </div>

    <div v-for="model in MODEL_ROWS" :key="model.id" :class="[ROW, !settings.labsAiEnabled && 'opacity-50']">
      <div class="min-w-0 flex-1">
        <p class="text-body-lg text-on-surface">{{ model.label }}</p>
        <p class="text-body-sm text-on-surface-variant">{{ model.description }}</p>
        <!-- Device-side model status -->
        <p class="pt-1 flex items-center gap-1.5 text-body-sm" :class="statusClass(model.id)">
          <MageIcon v-if="models.status[model.id] === 'downloaded'" name="check-circle-fill" class="h-4 w-4 text-green-500" />
          <span v-if="models.status[model.id] === 'downloading'" class="tabular-nums">
            Downloading… {{ Math.round(models.progress[model.id] * 100) }}%
          </span>
          <span v-else-if="models.status[model.id] === 'downloaded'">Downloaded</span>
          <span v-else-if="models.status[model.id] === 'removed'">Removed from device</span>
          <span v-else>Not downloaded ({{ model.size }})</span>
        </p>
        <div v-if="models.status[model.id] === 'downloading'" class="mt-1 h-1.5 w-full max-w-48 overflow-hidden rounded-full bg-surface-variant">
          <div class="h-full rounded-full bg-primary transition-[width]" :style="{ width: `${models.progress[model.id] * 100}%` }" />
        </div>
        <!-- Whistle needs mic access for dictation -->
        <div v-if="model.id === 'whistle' && settings.labsAiEnabled && settings.labsWhistleEnabled" class="pt-1 flex items-center gap-2">
          <button
            type="button"
            class="rounded-full bg-surface-container px-3 py-1 text-body-sm text-on-surface ring-1 ring-outline/10 lg:hover:opacity-80"
            @click="void mic.request()"
          >
            Allow Microphone Access
          </button>
          <span class="flex items-center gap-1 text-body-sm" :class="micClass">
            <MageIcon v-if="mic.state.value === 'granted'" name="check-circle-fill" class="h-4 w-4 text-green-500" />
            {{ micLabel }}
          </span>
        </div>
      </div>
      <button
        type="button"
        :class="switchClass(settings.labsAiEnabled && settings[model.pref])"
        role="switch"
        :aria-label="model.label"
        :disabled="!settings.labsAiEnabled"
        :data-tip="`${model.label} is ${settings[model.pref] ? 'on' : 'off'} — click to turn ${settings[model.pref] ? 'off' : 'on'}`"
        :aria-checked="settings[model.pref]"
        @click="onModelToggle(model)"
      >
        <span :class="knobClass(settings.labsAiEnabled && settings[model.pref])" />
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Labs settings block: the "Enable AI features" master switch plus the
 * individual on-device models (Needle assistant, Whistle dictation) with
 * their device-side download status — progress bar while downloading, a
 * green check + "Downloaded" when complete, and the cached model file is
 * deleted ("Removed from device") when a model or the master switch is
 * turned off.
 */
import { computed, onMounted } from "vue";
import MageIcon from "../MageIcon.vue";
import { useSettingsStore } from "../../stores/settings";
import { useLabsModels } from "../../composables/useLabsModels";
import { useMicPermission } from "@shared/composables/useMicPermission";
import { LABS_MODELS, type LabsModelId } from "@shared/assistant/models";

const ROW = "flex min-h-14 items-center justify-between gap-4 px-4 py-2";
const SUBHEAD =
  "px-4 pb-1 pt-3 text-label-sm font-semibold uppercase tracking-[0.8px] text-on-surface-variant";

const settings = useSettingsStore();
const models = useLabsModels();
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

interface ModelRow {
  id: LabsModelId;
  label: string;
  description: string;
  size: string;
  pref: "labsNeedleEnabled" | "labsWhistleEnabled";
  setter: (v: boolean) => void;
}

const MODEL_ROWS: ModelRow[] = [
  {
    id: "needle",
    label: "Needle",
    description:
      "An on-device AI assistant. Adds an assistant button to the search bar that opens a small chat window — ask it things like “Play <song title> by <artist>” and it starts playing the matching track from your library.",
    size: LABS_MODELS.needle.approxSize,
    pref: "labsNeedleEnabled",
    setter: (v) => settings.setLabsNeedleEnabled(v),
  },
  {
    id: "whistle",
    label: "Whistle",
    description:
      "On-device speech-to-text (cactuscompute.com/blog/whistle). Adds a Dictation microphone button to text inputs so you can speak instead of typing.",
    size: LABS_MODELS.whistle.approxSize,
    pref: "labsWhistleEnabled",
    setter: (v) => settings.setLabsWhistleEnabled(v),
  },
];

function statusClass(id: LabsModelId): string {
  switch (models.status[id]) {
    case "downloaded":
      return "text-green-600 dark:text-green-400";
    case "removed":
      return "text-on-surface-variant";
    default:
      return "text-on-surface-variant";
  }
}

async function onMasterToggle(): Promise<void> {
  const next = !settings.labsAiEnabled;
  settings.setLabsAiEnabled(next);
  if (!next) {
    // Master off: remove both model files from this device.
    await Promise.all((["needle", "whistle"] as LabsModelId[]).map((id) => models.disable(id)));
  }
}

async function onModelToggle(row: ModelRow): Promise<void> {
  const next = !(settings.labsAiEnabled && settings[row.pref]);
  row.setter(next);
  if (!settings.labsAiEnabled) return;
  if (next) await models.enable(row.id);
  else await models.disable(row.id);
}

onMounted(() => {
  void models.refresh();
});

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
