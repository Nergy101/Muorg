<template>
  <div
    v-if="assistant.open && assistant.enabled"
    class="glass-deep fixed z-40 flex max-h-[70vh] w-[min(92vw,380px)] flex-col overflow-hidden rounded-2xl ring-1 ring-outline/10 border-2 border-primary"
    :style="{ left: pos.x + 'px', top: pos.y + 'px' }"
    role="dialog"
    aria-label="Muork AI assistant"
  >
    <!-- Header (drag handle) -->
    <div
      class="flex cursor-move items-center gap-2 border-b border-outline/10 px-3 py-2 select-none"
      @pointerdown="onHeaderPointerDown"
    >
      <MageIcon name="robot-happy" class="h-5 w-5 shrink-0 text-primary" />
      <span class="min-w-0 flex-1">
        <span class="block text-body-lg font-semibold text-on-surface">Muork</span>
        <span class="block truncate text-body-sm text-on-surface-variant">{{ statusLabel }}</span>
      </span>
      <button
        type="button"
        class="text-on-surface-variant"
        aria-label="Restart chat (clear messages)"
        title="Restart chat (clear messages)"
        @click="assistant.clear()"
      >
        <MageIcon name="refresh" class="h-4 w-4" />
      </button>
      <button
        type="button"
        class="text-on-surface-variant"
        :aria-label="collapsed ? 'Expand Muork' : 'Collapse Muork'"
        @click="collapsed = !collapsed"
      >
        <MageIcon :name="collapsed ? 'chevron-up' : 'chevron-down'" class="h-4 w-4" />
      </button>
      <button
        type="button"
        class="text-on-surface-variant"
        aria-label="Close Muork"
        @click="assistant.close()"
      >
        <MageIcon name="multiply" class="h-4 w-4" />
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
      <p class="pt-1 text-body-sm text-on-surface-variant">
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
          <p class="whitespace-pre-wrap">{{ m.text }}</p>
          <span v-if="m.confidence != null || m.action" class="group relative mt-0.5 inline-flex">
            <MageIcon name="information-circle" class="h-3.5 w-3.5 text-on-surface-variant" />
            <span
              class="pointer-events-none absolute left-0 top-full z-10 mt-1 hidden w-52 whitespace-pre-line rounded-lg bg-surface px-2 py-1.5 text-body-sm text-on-surface shadow-lg ring-1 ring-outline/10 group-hover:block"
              role="tooltip"
            >{{ metaTip(m) }}</span>
          </span>
          <!-- Album card for "playing album" actions (obeys appearance settings) -->
          <div v-if="m.album" class="mt-2 w-40">
            <AlbumCard :item="m.album" mode="grid" />
          </div>
          <button
            v-if="m.openQueue"
            type="button"
            class="mt-2 flex h-8 w-8 items-center justify-center rounded-full bg-surface-container text-on-surface-variant ring-1 ring-outline/10 lg:hover:opacity-80"
            aria-label="Open queue"
            title="Open queue"
            @click="router.push({ name: 'queue' })"
          >
            <MageIcon name="stack" class="h-4 w-4" />
          </button>
          <!-- Track card for "playing track" actions -->
          <div v-if="m.track" class="mt-2 w-40 overflow-hidden rounded-lg bg-surface ring-1 ring-outline/10">
            <img
              v-if="m.track.has_cover && coverUrl(m.track.id)"
              :src="coverUrl(m.track.id)"
              alt=""
              class="aspect-square w-full object-cover"
            />
            <div v-else class="aspect-square w-full bg-surface-variant" />
            <div class="truncate px-1.5 py-1 text-body-sm text-on-surface">
              {{ m.track.title }}<span v-if="m.track.artist" class="block truncate text-body-sm text-on-surface-variant">{{ m.track.artist }}</span>
            </div>
          </div>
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
          <div v-if="m.genreOptions?.length" class="mt-1 flex flex-wrap gap-1">
            <button
              v-for="g in m.genreOptions"
              :key="g"
              type="button"
              class="rounded-full bg-surface px-2.5 py-1 text-body-sm text-on-surface ring-1 ring-outline/10 lg:hover:opacity-80"
              @click="void assistant.playGenre(g)"
            >
              {{ g }}
            </button>
          </div>
          <div v-if="m.playlistOptions?.length" class="mt-1 grid grid-cols-2 gap-1.5">
            <template v-for="pl in m.playlistOptions" :key="pl.id">
              <PlaylistCard
                v-if="playlistById(pl.id)"
                :playlist="playlistById(pl.id)!"
                @open="assistant.openPlaylist(pl)"
              />
              <button
                v-else
                type="button"
                class="rounded-full bg-surface px-2.5 py-1 text-body-sm text-on-surface ring-1 ring-outline/10 lg:hover:opacity-80"
                @click="assistant.openPlaylist(pl)"
              >
                {{ pl.name }}
              </button>
            </template>
          </div>
          <div v-if="m.albumOptions?.length" class="mt-1 grid grid-cols-2 gap-1.5">
            <AlbumCard
              v-for="a in m.albumOptions"
              :key="a.key"
              :item="a"
              mode="grid"
              @open="void assistant.playAlbumOption(a)"
            />
          </div>
          <div v-if="m.candidates?.length" class="mt-1 grid grid-cols-2 gap-1.5">
            <button
              v-for="c in m.candidates"
              :key="c.id"
              type="button"
              class="overflow-hidden rounded-lg bg-surface text-left ring-1 ring-outline/10 lg:hover:opacity-80"
              @click="void assistant.playCandidate(c)"
            >
              <img
                v-if="c.has_cover && coverUrl(c.id)"
                :src="coverUrl(c.id)"
                alt=""
                class="aspect-square w-full object-cover"
              />
              <div v-else class="aspect-square w-full bg-surface-variant" />
              <div class="truncate px-1.5 py-1 text-body-sm text-on-surface">
                {{ c.title }}<span v-if="c.artist" class="block truncate text-body-sm text-on-surface-variant">{{ c.artist }}</span>
              </div>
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
        v-if="whistleEnabled"
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-surface-container text-on-surface-variant ring-1 ring-outline/10 lg:hover:opacity-80"
        :class="{ 'text-primary ring-primary': dictation.recording.value }"
        :aria-label="dictation.recording.value ? 'Stop dictation' : 'Dictation'"
        :title="dictation.recording.value ? 'Listening — tap to stop' : 'Dictation'"
        @click="void dictation.toggle()"
      >
        <MageIcon name="microphone" class="h-4 w-4" />
      </button>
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
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import MageIcon from "./MageIcon.vue";
import AlbumCard from "./AlbumCard.vue";
import PlaylistCard from "./PlaylistCard.vue";
import { useAssistantStore, EXAMPLE_PROMPTS, type AssistantMessage } from "../stores/assistant";
import { useLibraryStore } from "../stores/library";
import { usePlaylistStore } from "../stores/playlists";
import { useSettingsStore } from "../stores/settings";
import { useRouter } from "vue-router";
import { modelProgress, modelStatus } from "@shared/assistant/models";
import { useDictation } from "@shared/composables/useDictation";
import { showToast, showWarning } from "../composables/useToast";

async function copyError(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast("Error copied to clipboard");
  } catch {
    showToast("Could not copy — clipboard unavailable", 4000);
  }
}

const assistant = useAssistantStore();
const lib = useLibraryStore();
const playlistStore = usePlaylistStore();
const settings = useSettingsStore();
const router = useRouter();
const scrollEl = ref<HTMLElement | null>(null);

/** Full playlist record for a playlist suggestion (for the card). */
function playlistById(id: number) {
  return playlistStore.playlists.find((p) => p.id === id);
}

/** Labs → "Enable AI features" + Whistle: mic button in the chat input. */
const whistleEnabled = computed(() => settings.labsAiEnabled && settings.labsWhistleEnabled);

/** Dictation appends the transcript to the chat input. */
const dictation = useDictation(
  (text) => {
    assistant.input = assistant.input ? `${assistant.input} ${text}` : text;
  },
  { toast: showToast, warn: showWarning },
);

/** Blob-URL cover for a candidate track, if cached/available. */
function coverUrl(trackId: number): string | undefined {
  return lib.coverCache.get(trackId);
}

/** Hover tooltip for the info icon: confidence and any taken action. */
function metaTip(m: AssistantMessage): string {
  const parts: string[] = [];
  if (m.confidence != null) parts.push(`Confidence ${Math.round(m.confidence * 100)}%`);
  if (m.action) parts.push(`Took action: ${m.text}`);
  return parts.join("\n");
}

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

// Unhiding the window must bring it back into the current viewport.
watch(
  () => assistant.open,
  (open) => {
    if (open) pos.value = clampPos(pos.value.x, pos.value.y);
  },
);

onMounted(() => {
  try {
    const stored = JSON.parse(localStorage.getItem(POS_KEY) ?? "null") as { x: number; y: number } | null;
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
      localStorage.setItem(POS_KEY, JSON.stringify(pos.value));
    } catch { /* ignore */ }
  }
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp, { once: true });
}

const statusLabel = computed(() => {
  switch (assistant.status) {
    case "loading-engine":
      return "Loading AI engine…";
    case "downloading-model":
      return "Downloading Needle model (~35 MB, once)…";
    case "loading-model":
      return "Loading Needle model…";
    case "ready":
      return "On-device · Needle";
    case "error":
      return "Model failed to load";
    default:
      return "On-device · Needle";
  }
});

watch(
  () => assistant.messages.length,
  async () => {
    await nextTick();
    if (scrollEl.value) scrollEl.value.scrollTop = scrollEl.value.scrollHeight;
  },
);

// Fetch cover art for every track shown in the chat (cards + 2x2 grid).
watch(
  () => assistant.messages,
  (msgs) => {
    for (const m of msgs) {
      if (m.track) lib.requestCover(m.track.id);
      for (const c of m.candidates ?? []) lib.requestCover(c.id);
    }
  },
  { deep: true, immediate: true },
);
</script>
