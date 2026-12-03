<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { storeToRefs } from "pinia";
import { useCastStore } from "../../stores/cast";
import { useCatalogStore } from "../../stores/catalog";
import CastDevicePicker from "./CastDevicePicker.vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";

const props = defineProps<{ size?: 'sm' | 'md' }>();

const castStore = useCastStore();
const catalogStore = useCatalogStore();
const { isCasting, castStatus } = storeToRefs(castStore);

const pickerOpen = ref(false);
const buttonRef = ref<HTMLButtonElement | null>(null);
const pickerRef = ref<HTMLElement | null>(null);
const pickerPos = ref({ x: 0, y: 0 });

// Close picker on click outside. The listener stays attached while the picker
// is open (a `once` listener dies on the first mousedown — even one inside the
// picker — leaving later outside clicks without a close), and is removed when
// the picker closes so handlers never stack across opens.
function onDocumentMousedown(e: MouseEvent) {
  const target = e.target as Node;
  if (buttonRef.value?.contains(target)) return;
  if (pickerRef.value?.contains(target)) return;
  pickerOpen.value = false;
}

watch(pickerOpen, (open) => {
  if (open) {
    // setTimeout so this doesn't fire on the same click that opened the picker
    setTimeout(() => document.addEventListener("mousedown", onDocumentMousedown, { capture: true }), 0);
  } else {
    document.removeEventListener("mousedown", onDocumentMousedown, { capture: true });
  }
});

onUnmounted(() => {
  document.removeEventListener("mousedown", onDocumentMousedown, { capture: true });
});

const currentTrack = computed(() => {
  const ids = catalogStore.selectedTrackIds;
  if (ids.length !== 1) return null;
  return catalogStore.tracks.find((t) => t.id === ids[0]) ?? null;
});

const isConnecting = computed(() => castStatus.value.status === "connecting");
const isTranscoding = computed(() => castStatus.value.status === "transcoding");
const isActive = computed(() => isCasting.value || isTranscoding.value || isConnecting.value);
const isDisabled = computed(() => !currentTrack.value && !isActive.value);

const title = computed(() => {
  if (isActive.value) return `Casting to ${castStore.connectedDeviceName ?? "device"}`;
  if (!currentTrack.value) return "No track selected";
  return "Cast to device";
});

function openPicker() {
  if (buttonRef.value) {
    const rect = buttonRef.value.getBoundingClientRect();
    pickerPos.value = { x: rect.right, y: rect.top };
  }
  pickerOpen.value = true;
}

function handleClick() {
  // Always allow opening the picker — while a connection attempt is in
  // flight the popover is the only way to cancel/abort it.
  if (pickerOpen.value) { pickerOpen.value = false; return; }
  openPicker();
}
</script>

<template>
  <button
    ref="buttonRef"
    type="button"
    :disabled="isDisabled"
    :title="title"
    :class="[
      props.size === 'md' ? 'flex items-center justify-center rounded p-2 transition-colors' : 'flex items-center justify-center rounded p-1.5 transition-colors',
      isCasting
        ? 'text-on-surface hover:bg-surface-variant'
        : isTranscoding
          ? 'text-amber-400 hover:bg-surface-variant'
          : isConnecting
            ? 'text-on-surface'
            : isDisabled
              ? 'cursor-not-allowed text-on-surface-variant'
              : 'text-on-surface-variant hover:bg-surface-variant hover:text-on-surface',
    ]"
    @click="handleClick"
  >
    <FeatherIcon :name="isCasting ? 'cast-fill' : 'cast'" class="h-4 w-4" :class="isCasting ? 'opacity-60' : ''" />
  </button>

  <Teleport to="body">
    <CastDevicePicker
      v-if="pickerOpen"
      :ref="(el) => (pickerRef = ((el as { $el?: HTMLElement })?.$el ?? null) as HTMLElement | null)"
      :anchor-x="pickerPos.x"
      :anchor-y="pickerPos.y"
      :is-active="isActive"
      @close="pickerOpen = false"
    />
  </Teleport>
</template>
