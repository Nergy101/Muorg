<template>
  <div
    v-if="assistant.open && assistant.enabled"
    class="glass-deep fixed bottom-24 right-3 z-40 flex max-h-[70vh] w-[min(92vw,380px)] flex-col overflow-hidden rounded-2xl ring-1 ring-outline/10"
    role="dialog"
    aria-label="Muork AI assistant"
  >
    <!-- Header -->
    <div class="flex items-center gap-2 border-b border-outline/10 px-3 py-2">
      <MageIcon name="robot-happy" class="h-5 w-5 shrink-0 text-primary" />
      <span class="min-w-0 flex-1">
        <span class="block text-body-lg font-semibold text-on-surface">Muork</span>
        <span class="block truncate text-body-sm text-on-surface-variant">{{ statusLabel }}</span>
      </span>
      <button
        type="button"
        class="text-on-surface-variant"
        aria-label="Close Muork"
        @click="assistant.close()"
      >
        <MageIcon name="multiply" class="h-4 w-4" />
      </button>
    </div>

    <!-- Model download progress (shared state from @shared/assistant/models) -->
    <div v-if="assistant.status === 'downloading-model'" class="px-3 pt-2">
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-surface-variant">
        <div
          class="h-full rounded-full bg-primary transition-[width]"
          :style="{ width: `${Math.round(modelProgress.needle * 100)}%` }"
        />
      </div>
      <p class="pt-1 text-body-sm text-on-surface-variant">
        Downloading Needle model… {{ Math.round(modelProgress.needle * 100) }}%
      </p>
    </div>

    <!-- Messages -->
    <div ref="scrollEl" class="flex-1 space-y-2 overflow-y-auto px-3 py-2">
      <div v-if="assistant.messages.length === 0" class="flex flex-wrap gap-2 py-1">
        <button
          v-for="prompt in EXAMPLE_PROMPTS"
          :key="prompt"
          type="button"
          class="glass-field rounded-full px-3 py-1.5 text-body-sm text-on-surface lg:hover:opacity-80"
          @click="assistant.useExample(prompt)"
        >
          {{ prompt }}
        </button>
      </div>
      <div v-for="(m, i) in assistant.messages" :key="i" class="flex" :class="m.role === 'user' ? 'justify-end' : 'justify-start'">
        <div
          class="max-w-[85%] rounded-2xl px-3 py-1.5 text-body-md"
          :class="m.role === 'user' ? 'bg-primary text-on-primary' : 'bg-surface-container text-on-surface'"
        >
          <p class="whitespace-pre-wrap">
            <span v-if="m.action" class="mr-1 inline-flex items-center gap-1 font-semibold text-green-600 dark:text-green-400">
              <MageIcon name="check-circle-fill" class="h-3.5 w-3.5" />Did:
            </span>{{ m.text }}
          </p>
          <p v-if="m.confidence != null" class="pt-0.5 text-body-sm text-on-surface-variant">
            confidence {{ Math.round(m.confidence * 100) }}%
          </p>
          <button
            v-if="m.error"
            type="button"
            class="mt-1 flex items-center gap-1 text-body-sm text-on-surface-variant lg:hover:text-on-surface"
            aria-label="Copy error to clipboard"
            title="Copy error to clipboard"
            @click="copyError(m.text)"
          >
            <MageIcon name="copy" class="h-3.5 w-3.5" />
            Copy
          </button>
          <div v-if="m.candidates?.length" class="mt-1 flex flex-col gap-1">
            <button
              v-for="c in m.candidates"
              :key="c.id"
              type="button"
              class="rounded-lg bg-surface px-2 py-1 text-left text-body-sm text-on-surface lg:hover:opacity-80"
              @click="void assistant.playCandidate(c)"
            >
              {{ c.title }}<span v-if="c.artist"> — {{ c.artist }}</span>
            </button>
          </div>
        </div>
      </div>
      <div v-if="assistant.thinking" class="flex justify-start">
        <div class="rounded-2xl bg-surface-container px-3 py-1.5 text-body-md text-on-surface-variant">
          Thinking…
        </div>
      </div>
    </div>

    <!-- Input -->
    <div class="flex items-center gap-2 border-t border-outline/10 p-2">
      <input
        v-model="assistant.input"
        type="text"
        placeholder="Ask about your library…"
        aria-label="Ask the assistant"
        class="search-input min-w-0 flex-1 rounded-full bg-surface-container px-3 py-2 text-body-md text-on-surface outline-none placeholder:text-on-surface-variant"
        @keyup.enter="void assistant.send(assistant.input)"
      />
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-primary text-on-primary disabled:opacity-40"
        aria-label="Send"
        :disabled="!assistant.input.trim() || assistant.thinking"
        @click="void assistant.send(assistant.input)"
      >
        <MageIcon name="arrow-up" class="h-4 w-4" />
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import MageIcon from "./MageIcon.vue";
import { useAssistantStore, EXAMPLE_PROMPTS } from "../stores/assistant";
import { modelProgress } from "@shared/assistant/models";
import { showToast } from "../composables/useToast";

async function copyError(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast("Error copied to clipboard");
  } catch {
    showToast("Could not copy — clipboard unavailable", 4000);
  }
}

const assistant = useAssistantStore();
const scrollEl = ref<HTMLElement | null>(null);

const statusLabel = computed(() => {
  switch (assistant.status) {
    case "loading-engine":
      return "Loading AI engine…";
    case "downloading-model":
      return "Downloading Needle model (~20–35 MB, once)…";
    case "ready":
      return "On-device · Muork (Needle)";
    case "error":
      return "Model failed to load";
    default:
      return "On-device · Muork (Needle)";
  }
});

watch(
  () => assistant.messages.length,
  async () => {
    await nextTick();
    if (scrollEl.value) scrollEl.value.scrollTop = scrollEl.value.scrollHeight;
  },
);
</script>
