<template>
  <!-- Device-side model status: progress while downloading, green check +
       "Downloaded" when complete, "Removed from device" after the toggle was
       switched off. State is the shared reactive model status. -->
  <p class="mt-1 flex items-center gap-1.5 text-xs" :class="statusClass">
    <MageIcon v-if="status === 'downloaded'" name="box-3d-download" class="h-3.5 w-3.5 text-green-500" />
    <span v-if="status === 'downloading'" class="tabular-nums">
      Downloading… {{ Math.round(progress * 100) }}%
    </span>
    <span v-else-if="status === 'downloaded'">Downloaded · {{ approxSize }}</span>
    <span v-else-if="status === 'removed'">Removed from device</span>
    <span v-else>Not downloaded ({{ approxSize }})</span>
  </p>
  <div v-if="status === 'downloading'" class="mt-1 h-1.5 w-full max-w-48 overflow-hidden rounded-full bg-surface-variant">
    <div
      class="h-full rounded-full bg-primary transition-[width]"
      :style="{ width: `${Math.round(progress * 100)}%` }"
    />
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import MageIcon from "./MageIcon.vue";
import { LABS_MODELS, modelProgress, modelStatus, type LabsModelId } from "../assistant/models";

const props = defineProps<{ modelId: LabsModelId }>();

const status = computed(() => modelStatus[props.modelId]);
const progress = computed(() => modelProgress[props.modelId]);
const approxSize = computed(() => LABS_MODELS[props.modelId].approxSize);

const statusClass = computed(() =>
  status.value === "downloaded" ? "text-green-600 dark:text-green-400" : "text-on-surface-variant",
);
</script>
