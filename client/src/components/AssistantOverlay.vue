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
          v-for="prompt in assistant.examplePrompts"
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
          <p class="whitespace-pre-wrap">{{ m.text }}</p>
          <span v-if="m.confidence != null || m.action" class="group relative mt-0.5 inline-flex">
            <FeatherIcon name="info" class="h-3.5 w-3.5 text-on-surface-variant" />
            <span
              class="pointer-events-none absolute left-0 top-full z-10 mt-1 hidden w-52 whitespace-pre-line rounded-lg bg-surface px-2 py-1.5 text-xs text-on-surface shadow-lg ring-1 ring-outline/15 group-hover:block"
              role="tooltip"
            >{{ metaTip(m) }}</span>
          </span>
          <!-- Album card for "playing album" actions (obeys appearance settings) -->
          <div v-if="m.album" class="mt-2 w-40">
            <AlbumGridCard :album="m.album" />
          </div>
          <button
            v-if="m.openQueue"
            type="button"
            class="mt-2 flex h-8 w-8 items-center justify-center rounded-full bg-surface-container text-on-surface-variant ring-1 ring-outline/15 hover:bg-surface-variant"
            aria-label="Open queue"
            title="Open queue"
            @click="navigate({ name: 'queue' })"
          >
            <FeatherIcon name="layers" class="h-4 w-4" />
          </button>
          <!-- Track card for "playing track" actions -->
          <div v-if="m.track" class="mt-2 w-40 overflow-hidden rounded-lg bg-surface ring-1 ring-outline/10">
            <img
              v-if="m.track.has_cover && trackCover(m.track)"
              :src="trackCover(m.track)"
              alt=""
              class="aspect-square w-full object-cover"
            />
            <div v-else class="aspect-square w-full bg-surface-variant" />
            <div class="truncate px-1.5 py-1 text-xs text-on-surface">
              {{ m.track.title }}<span v-if="m.track.artist" class="block truncate text-xs text-on-surface-variant">{{ m.track.artist }}</span>
            </div>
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
          <div v-if="m.playlistOptions?.length" class="mt-1 grid grid-cols-1 gap-1.5">
            <button
              v-for="pl in m.playlistOptions"
              :key="pl.id"
              type="button"
              class="album-card flex items-center gap-3 !text-left"
              @click="assistant.openPlaylist(pl)"
            >
              <span class="pl-icon pl-icon-glass !h-11 !w-11 !rounded-lg">
                <PlaylistIcon :icon="playlistById(pl.id)?.icon" class="!h-5 !w-5" />
              </span>
              <span class="min-w-0 flex-1">
                <span class="block truncate text-[13px] font-semibold text-on-surface">{{ pl.name }}</span>
                <span class="block text-[11.5px] text-on-surface-variant">Playlist</span>
              </span>
              <span class="flex shrink-0 items-center">
                <span
                  role="button"
                  tabindex="-1"
                  class="rounded p-1 text-on-surface-variant hover:text-primary"
                  aria-label="Play playlist"
                  title="Play"
                  @click.stop="void assistant.playPlaylistOption(pl)"
                >
                  <FeatherIcon name="play" class="h-4 w-4" />
                </span>
                <span
                  role="button"
                  tabindex="-1"
                  class="rounded p-1 text-on-surface-variant hover:text-primary"
                  aria-label="Shuffle playlist"
                  title="Shuffle"
                  @click.stop="void assistant.shufflePlaylistOption(pl)"
                >
                  <FeatherIcon name="shuffle" class="h-4 w-4" />
                </span>
              </span>
              <FeatherIcon name="chevron-right" class="h-4 w-4 shrink-0 text-on-surface-variant" />
            </button>
          </div>
          <div v-if="m.albumOptions?.length" class="mt-1 grid grid-cols-2 gap-1.5">
            <AlbumGridCard
              v-for="a in m.albumOptions"
              :key="a.key"
              :album="a"
              @open-album="void assistant.playAlbumOption(a)"
            />
          </div>
          <div v-if="m.candidates?.length" class="mt-1 grid grid-cols-2 gap-1.5">
            <button
              v-for="c in m.candidates"
              :key="c.id"
              type="button"
              class="overflow-hidden rounded-lg bg-surface text-left ring-1 ring-outline/10 hover:bg-surface-variant"
              @click="void assistant.playCandidate(c)"
            >
              <img
                v-if="c.has_cover && trackCover(c)"
                :src="trackCover(c)"
                alt=""
                class="aspect-square w-full object-cover"
              />
              <div v-else class="aspect-square w-full bg-surface-variant" />
              <div class="truncate px-1.5 py-1 text-xs text-on-surface">
                {{ c.title }}<span v-if="c.artist" class="block truncate text-xs text-on-surface-variant">{{ c.artist }}</span>
              </div>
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
        v-if="whistleEnabled"
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-surface-container text-on-surface-variant ring-1 ring-outline/15 hover:bg-surface-variant"
        :class="{ 'text-primary ring-primary': dictation.recording.value }"
        :aria-label="dictation.recording.value ? 'Stop dictation' : 'Dictation'"
        :title="dictation.recording.value ? 'Listening — tap to stop' : 'Dictation'"
        @click="void dictation.toggle()"
      >
        <FeatherIcon name="microphone" class="h-4 w-4" />
      </button>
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
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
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
import { useAssistantStore, type AssistantMessage } from "../stores/assistant";
import { useSettingsStore } from "../stores/settings";
import { useCatalogStore } from "../stores/catalog";
import { usePlaylistStore } from "../stores/playlists";
import type { CatalogTrack } from "@shared/api";
import { modelProgress, modelStatus } from "@shared/assistant/models";
import { useDictation } from "@shared/composables/useDictation";
import { showToast } from "../state/toast";
import { isLinux } from "../utils/platform";

async function copyError(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast("Error copied to clipboard");
  } catch {
    showToast("Could not copy — clipboard unavailable", 6000);
  }
}

const assistant = useAssistantStore();
const settings = useSettingsStore();
const catalog = useCatalogStore();
const playlistStore = usePlaylistStore();
const scrollEl = ref<HTMLElement | null>(null);

/** Full playlist record for a playlist suggestion (for the card icon). */
function playlistById(id: number) {
  return playlistStore.playlists.find((p) => p.id === id);
}

/** Labs → "Enable AI features" + Whistle: mic button in the chat input.
 *  Hidden on Linux, where mic access is disabled. */
const whistleEnabled = computed(
  () => settings.labsAiEnabled && settings.labsWhistleEnabled && !isLinux(),
);

/** Dictation appends the transcript to the chat input. */
const dictation = useDictation(
  (text) => {
    assistant.input = assistant.input ? `${assistant.input} ${text}` : text;
  },
  { toast: showToast, warn: (m) => showToast(m, 6000) },
);

/** Data-URL cover for a track shown in the chat, if fetched. */
function trackCover(t: CatalogTrack): string | undefined {
  return t.path ? catalog.getCoverDataUrl(t.path) ?? undefined : undefined;
}

/** Hover tooltip for the info icon: confidence and any taken action. */
function metaTip(m: AssistantMessage): string {
  const parts: string[] = [];
  if (m.confidence != null) parts.push(`Confidence ${Math.round(m.confidence * 100)}%`);
  if (m.action) parts.push(`Took action: ${m.text}`);
  return parts.join("\n");
}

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

// Fetch cover art for every track shown in the chat (cards + 2x2 grid).
watch(
  () => assistant.messages,
  (msgs) => {
    for (const m of msgs) {
      if (m.track?.path) catalog.fetchCover(m.track.path);
      for (const c of m.candidates ?? []) if (c.path) catalog.fetchCover(c.path);
    }
  },
  { deep: true, immediate: true },
);
</script>
