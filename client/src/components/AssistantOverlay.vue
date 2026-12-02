<template>
  <div
    v-if="assistant.open && assistant.enabled"
    class="fixed z-40 flex max-h-[70vh] w-[min(92vw,380px)] flex-col overflow-hidden rounded-2xl bg-surface shadow-xl ring-1 ring-outline/15 border-2 border-primary"
    :style="{ left: pos.x + 'px', top: pos.y + 'px' }"
    role="dialog"
    aria-label="Muork AI assistant"
  >
    <!-- Header (drag handle) -->
    <div
      class="flex cursor-move items-center gap-2 border-b border-outline/15 px-3 py-2 select-none"
      @pointerdown="onHeaderPointerDown"
    >
      <FeatherIcon name="robot-happy" class="h-5 w-5 shrink-0 text-primary" />
      <span class="min-w-0 flex-1">
        <span class="block text-sm font-semibold text-on-surface">Muork</span>
        <span class="block truncate text-xs text-on-surface-variant">{{ statusLabel }}</span>
      </span>
      <button
        type="button"
        class="text-on-surface-variant hover:text-on-surface"
        aria-label="Restart chat (clear messages)"
        title="Restart chat (clear messages)"
        @click="assistant.clear()"
      >
        <FeatherIcon name="refresh" class="h-4 w-4" />
      </button>
      <button
        type="button"
        class="text-on-surface-variant hover:text-on-surface"
        :aria-label="collapsed ? 'Expand Muork' : 'Collapse Muork'"
        @click="collapsed = !collapsed"
      >
        <FeatherIcon :name="collapsed ? 'chevron-up' : 'chevron-down'" class="h-4 w-4" />
      </button>
      <button
        type="button"
        class="text-on-surface-variant hover:text-on-surface"
        aria-label="Close Muork"
        @click="assistant.close()"
      >
        <FeatherIcon name="x" class="h-4 w-4" />
      </button>
    </div>

    <div v-show="!collapsed" class="flex min-h-0 flex-1 flex-col">

    <!-- Model download progress (shared state from @shared/assistant/models) -->
    <div v-if="assistant.status === 'downloading-model' && modelStatus.needle === 'downloading'" class="px-3 pt-2">
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-surface-variant">
        <div
          class="h-full rounded-full bg-primary transition-[width]"
          :style="{ width: `${Math.round(modelProgress.needle * 100)}%` }"
        />
      </div>
      <p class="pt-1 text-xs text-on-surface-variant">
        Downloading Needle model… {{ Math.round(modelProgress.needle * 100) }}%
      </p>
    </div>

    <!-- Messages -->
    <div ref="scrollEl" class="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 py-2">
      <div v-if="assistant.messages.length === 0" class="flex flex-wrap gap-2 py-1">
        <button
          v-for="prompt in EXAMPLE_PROMPTS"
          :key="prompt"
          type="button"
          class="rounded-full bg-surface-container px-3 py-1.5 text-xs text-on-surface hover:bg-surface-variant"
          @click="assistant.useExample(prompt)"
        >
          {{ prompt }}
        </button>
      </div>
      <div
        v-for="(m, i) in assistant.messages"
        :key="i"
        class="flex"
        :class="m.role === 'user' ? 'justify-end' : 'justify-start'"
      >
        <div
          class="max-w-[85%] rounded-2xl px-3 py-1.5 text-sm"
          :class="m.role === 'user' ? 'bg-primary text-on-primary' : 'bg-surface-container text-on-surface'"
        >
          <p class="whitespace-pre-wrap">
            <span v-if="m.action" class="mr-1 inline-flex items-center gap-1 font-semibold text-green-600 dark:text-green-400">
              <FeatherIcon name="check-circle" class="h-3.5 w-3.5" />Did:
            </span>{{ m.text }}
          </p>
          <p v-if="m.confidence != null" class="pt-0.5 text-xs text-on-surface-variant">
            confidence {{ Math.round(m.confidence * 100) }}%
          </p>
          <!-- Album card for "playing album" actions (obeys appearance settings) -->
          <div v-if="m.album" class="mt-2 w-40">
            <AlbumGridCard :album="m.album" />
          </div>
          <button
            v-if="m.openQueue"
            type="button"
            class="mt-2 rounded-full bg-surface-container px-3 py-1 text-xs text-on-surface ring-1 ring-outline/15 hover:bg-surface-variant"
            @click="navigate({ name: 'queue' })"
          >
            Open queue
          </button>
          <!-- Track card for "playing track" actions -->
          <div v-if="m.track" class="mt-2 w-40 rounded-lg bg-surface px-2 py-1.5 ring-1 ring-outline/10">
            <span class="block truncate text-xs text-on-surface">{{ m.track.title }}</span>
            <span v-if="m.track.artist" class="block truncate text-xs text-on-surface-variant">{{ m.track.artist }}</span>
          </div>
          <button
            v-if="m.error"
            type="button"
            class="mt-1 flex items-center gap-1 text-xs text-on-surface-variant hover:text-on-surface"
            aria-label="Copy error to clipboard"
            title="Copy error to clipboard"
            @click="copyError(m.text)"
          >
            <FeatherIcon name="copy" class="h-3.5 w-3.5" />
            Copy
          </button>
          <div v-if="m.genreOptions?.length" class="mt-1 flex flex-wrap gap-1">
            <button
              v-for="g in m.genreOptions"
              :key="g"
              type="button"
              class="rounded-full bg-surface px-2.5 py-1 text-xs text-on-surface ring-1 ring-outline/10 lg:hover:opacity-80"
              @click="void assistant.playGenre(g)"
            >
              {{ g }}
            </button>
          </div>
          <div v-if="m.playlistOptions?.length" class="mt-1 flex flex-wrap gap-1">
            <button
              v-for="pl in m.playlistOptions"
              :key="pl.id"
              type="button"
              class="rounded-full bg-surface px-2.5 py-1 text-xs text-on-surface ring-1 ring-outline/10 lg:hover:opacity-80"
              @click="assistant.openPlaylist(pl)"
            >
              {{ pl.name }}
            </button>
          </div>
          <div v-if="m.candidates?.length" class="mt-1 grid grid-cols-2 gap-1.5">
            <button
              v-for="c in m.candidates"
              :key="c.id"
              type="button"
              class="rounded-lg bg-surface px-2 py-1.5 text-left ring-1 ring-outline/10 hover:bg-surface-variant"
              @click="void assistant.playCandidate(c)"
            >
              <span class="block truncate text-xs text-on-surface">{{ c.title }}</span>
              <span v-if="c.artist" class="block truncate text-xs text-on-surface-variant">{{ c.artist }}</span>
            </button>
          </div>
        </div>
      </div>
      <div v-if="assistant.thinking" class="flex justify-start">
        <div class="rounded-2xl bg-surface-container px-3 py-1.5 text-sm text-on-surface-variant">
          Thinking…
        </div>
      </div>
    </div>

    <!-- Input -->
    <div class="flex items-center gap-2 border-t border-outline/15 p-2">
      <input
        v-model="assistant.input"
        type="text"
        placeholder="Ask about your library…"
        aria-label="Ask the assistant"
        class="min-w-0 flex-1 rounded-full bg-surface-container px-3 py-2 text-sm text-on-surface outline-none placeholder:text-on-surface-variant"
        @keyup.enter="void assistant.send(assistant.input)"
      />
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-primary text-on-primary disabled:opacity-40"
        aria-label="Send"
        :disabled="!assistant.input.trim() || assistant.thinking"
        @click="void assistant.send(assistant.input)"
      >
        <FeatherIcon name="arrow-up" class="h-4 w-4" />
      </button>
    </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import AlbumGridCard from "./library/AlbumGridCard.vue";
import { navigate } from "../state/navigation";

// --- Draggable + collapsible window -----------------------------------------

const collapsed = ref(false);
const POS_KEY = "muorg-assistant-pos";
const pos = ref({ x: 0, y: 0 });

function clampPos(x: number, y: number): { x: number; y: number } {
  const w = Math.min(380, window.innerWidth - 8);
  const h = Math.min(window.innerHeight - 8, 80);
  return {
    x: Math.max(0, Math.min(x, window.innerWidth - w)),
    y: Math.max(0, Math.min(y, window.innerHeight - h)),
  };
}

onMounted(() => {
  try {
    const stored = JSON.parse(window.localStorage.getItem(POS_KEY) ?? "null") as { x: number; y: number } | null;
    pos.value = stored
      ? clampPos(stored.x, stored.y)
      : clampPos(window.innerWidth - 400, window.innerHeight - 480);
  } catch {
    pos.value = clampPos(window.innerWidth - 400, window.innerHeight - 480);
  }
});

function onHeaderPointerDown(e: PointerEvent): void {
  if ((e.target as HTMLElement).closest("button")) return;
  const dx = e.clientX - pos.value.x;
  const dy = e.clientY - pos.value.y;
  function onMove(ev: PointerEvent): void {
    pos.value = clampPos(ev.clientX - dx, ev.clientY - dy);
  }
  function onUp(): void {
    window.removeEventListener("pointermove", onMove);
    try {
      window.localStorage.setItem(POS_KEY, JSON.stringify(pos.value));
    } catch { /* ignore */ }
  }
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp, { once: true });
}
import { useAssistantStore, EXAMPLE_PROMPTS } from "../stores/assistant";
import { modelProgress, modelStatus } from "@shared/assistant/models";
import { showToast } from "../state/toast";

async function copyError(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast("Error copied to clipboard");
  } catch {
    showToast("Could not copy — clipboard unavailable", 6000);
  }
}

const assistant = useAssistantStore();
const scrollEl = ref<HTMLElement | null>(null);

const statusLabel = computed(() => {
  switch (assistant.status) {
    case "loading-engine":
      return "Loading AI engine…";
    case "downloading-model":
      return "Downloading Needle model (~35 MB, once)…";
    case "loading-model":
      return "Loading Needle model…";
    case "error":
      return "Model failed to load";
    default:
      return "On-device · Needle";
  }
});

onMounted(() => assistant.init());

// Unhiding the window must bring it back into the current viewport.
watch(
  () => assistant.open,
  (open) => {
    if (open) pos.value = clampPos(pos.value.x, pos.value.y);
  },
);

watch(
  () => assistant.messages.length,
  async () => {
    await nextTick();
    if (scrollEl.value) scrollEl.value.scrollTop = scrollEl.value.scrollHeight;
  },
);
</script>
