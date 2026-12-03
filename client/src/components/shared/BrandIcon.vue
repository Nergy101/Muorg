<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  name: string;
  class?: string;
}>();

/**
 * Brand logos (Tauri, Vue, Rust, …) vendored as raw SVGs under
 * client/src/assets/brand/. Unlike MageIcon, fills/strokes are NOT rewritten
 * to currentColor — brand colors are the point. Eager glob so every icon
 * ships in the bundle and name → file resolution is a plain key lookup.
 */
const icons = import.meta.glob("../../assets/brand/*.svg", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

const svgContent = computed(() => {
  const raw = icons[`../../assets/brand/${props.name}.svg`];
  if (!raw) return "";
  return raw.replace("<svg", `<svg class="${props.class ?? ""}"`);
});
</script>

<template>
  <!-- eslint-disable vue/no-v-html -- svgContent is built from vendored, trusted brand SVGs only -->
  <span
    class="inline-flex shrink-0 items-center justify-center [&>svg]:block"
    role="img"
    v-html="svgContent"
  />
</template>
