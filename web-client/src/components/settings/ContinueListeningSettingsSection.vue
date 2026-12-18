<template>
  <div :class="ROW">
    <div class="min-w-0 flex-1">
      <p class="text-body-lg text-on-surface">Continue Listening on other devices</p>
      <p class="text-body-sm text-on-surface-variant">
        While connected, share your current track and queue. Other opted-in devices can ask to resume; nothing plays automatically.
      </p>
      <p v-if="settings.offlineMode" class="pt-1 text-body-sm text-on-surface-variant">
        Offline mode keeps this feature inert.
      </p>
    </div>
    <button
      type="button"
      :class="switchClass(settings.continueListeningEnabled)"
      role="switch"
      aria-label="Continue Listening on other devices"
      :aria-checked="settings.continueListeningEnabled"
      :disabled="saving"
      @click="toggle"
    >
      <span :class="knobClass(settings.continueListeningEnabled)" />
    </button>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { useContinueListeningStore } from "../../stores/continueListening";
import { useSettingsStore } from "../../stores/settings";

const ROW = "flex min-h-14 items-center justify-between gap-4 px-4 py-2";
const settings = useSettingsStore();
const continueListening = useContinueListeningStore();
const saving = ref(false);

function switchClass(on: boolean): string {
  return `flex h-8 w-[52px] shrink-0 items-center rounded-full px-1 transition-colors duration-200 disabled:opacity-60 ${
    on ? "bg-primary" : "bg-surface-variant"
  }`;
}

function knobClass(on: boolean): string {
  return `block h-6 w-6 rounded-full bg-white transition-transform duration-200 ${
    on ? "translate-x-5" : "translate-x-0"
  }`;
}

async function toggle(): Promise<void> {
  saving.value = true;
  try {
    await continueListening.setEnabled(!settings.continueListeningEnabled);
  } finally {
    saving.value = false;
  }
}
</script>
