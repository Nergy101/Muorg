<script setup lang="ts">
import { ref } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";

const props = defineProps<{
  modelValue: number | null;
  /** If true, the component is display-only (no hover/click). */
  readonly?: boolean;
  /** If true, active stars render as outlined yellow (not filled) to indicate a partial/average rating. */
  partial?: boolean;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: number | null];
}>();

const hovered = ref<number | null>(null);

function select(star: number) {
  if (props.readonly) return;
  // Clicking the same star clears the rating.
  emit("update:modelValue", props.modelValue === star ? null : star);
}
</script>

<template>
  <div
    class="flex items-center gap-0.5"
    :class="{ 'cursor-pointer': !readonly }"
    @mouseleave="hovered = null"
  >
    <button
      v-for="star in 5"
      :key="star"
      type="button"
      class="p-0.5 leading-none focus:outline-none"
      :class="{ 'cursor-default': readonly, 'hover:scale-110 transition-transform': !readonly }"
      :aria-label="`${star} star${star > 1 ? 's' : ''}`"
      @mouseenter="!readonly && (hovered = star)"
      @click="select(star)"
    >
      <FeatherIcon
        :name="(hovered !== null ? star <= hovered : star <= (modelValue ?? 0)) && !partial ? 'star-fill' : 'star'"
        class="h-4 w-4 transition-colors"
        :class="
          (hovered !== null ? star <= hovered : star <= (modelValue ?? 0))
            ? 'text-amber-400'
            : 'text-on-surface-variant'
        "
      />
    </button>
  </div>
</template>
