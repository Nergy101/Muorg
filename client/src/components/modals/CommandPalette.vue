<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import {
  filterPaletteEntries,
  groupPaletteEntries,
  moveActiveIndex,
  type PaletteEntry,
} from "@shared/utils/commandPalette";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import { navigate, metadataEditorOpen } from "../../state/navigation";
import { playerAudioEl } from "../../state/playerControls";
import { isPlayingNow } from "../../state/playback";
import { closeCommandPalette, commandPaletteOpen, openKeyMap } from "../../state/commandPalette";
import type { CatalogTrack } from "../../types";
import type { ViewName } from "../../state/navigation";

/**
 * The Ctrl/⌘+K command palette: grouped actions (playback, queue, metadata,
 * help), navigation (the desktop shell has no router — navigate() drives the
 * view stack), and a local music search over the loaded catalog. Filtering,
 * scoring and grouping come from @shared/utils/commandPalette, so the web
 * palette behaves identically.
 *
 * TopBar also has a clickable palette button: Tauri's webview rarely reserves
 * mod+K, but the button keeps the palette reachable regardless.
 */

interface DesktopPaletteEntry extends PaletteEntry {
  icon: string;
  /** Action/navigation entries carry their handler… */
  run?: () => void;
  /** …music entries carry the track and play through the catalog store. */
  track?: CatalogTrack;
}

const GROUP_ORDER = ["Actions", "Navigate", "Music"];
/** Music rows are capped so results never flood the actions out of view. */
const MUSIC_LIMIT = 8;

const store = useCatalogStore();
const settings = useSettingsStore();

const query = ref("");
const activeIndex = ref(0);
const inputEl = ref<HTMLInputElement | null>(null);
/** Element that had focus before the palette opened, restored on close. */
let previouslyFocused: HTMLElement | null = null;

const NAV_ITEMS: { name: ViewName; label: string; icon: string }[] = [
  { name: "home", label: "Go to Home", icon: "home" },
  { name: "search", label: "Go to Search", icon: "search" },
  { name: "albums", label: "Go to Library", icon: "disc" },
  { name: "list", label: "Go to List", icon: "list" },
  { name: "artists", label: "Go to Artists", icon: "user" },
  { name: "playlists", label: "Go to Playlists", icon: "music" },
  { name: "queue", label: "Go to Queue", icon: "layers" },
  { name: "reports", label: "Go to Reports", icon: "file-text" },
  { name: "stats", label: "Go to Stats", icon: "pie-chart" },
  { name: "settings", label: "Go to Settings", icon: "settings" },
];

/**
 * Play/pause through the registered player element (PlayerBar owns it).
 * Decides from the element's own `paused` state and never writes isPlayingNow
 * optimistically: PlayerBar mirrors the element's play/pause events into that
 * ref, so a rejected play() cannot leave the UI stuck on "Pause".
 */
function togglePlayPause(): void {
  const el = playerAudioEl.value;
  if (!el) return;
  if (el.paused) void el.play().catch(() => undefined);
  else el.pause();
}

/**
 * Never open beneath a blocking overlay: the server-startup modal (z-999)
 * and the bulk-progress dialog (z-500) own the screen while they are up.
 */
function blockedByOverlay(): boolean {
  if (store.bulkProgress != null) return true;
  return settings.backendMode === "local" && !settings.localServerReady;
}

const actionEntries = computed<DesktopPaletteEntry[]>(() => {
  const entries: DesktopPaletteEntry[] = [
    {
      id: "play-pause",
      group: "Actions",
      label: isPlayingNow.value ? "Pause" : "Play",
      icon: isPlayingNow.value ? "pause" : "play",
      keywords: "playback playpause",
      run: togglePlayPause,
    },
  ];
  const selected = store.selectedTrackIds;
  if (selected.length > 0) {
    entries.push({
      id: "add-to-queue",
      group: "Actions",
      label: `Add ${selected.length} selected track${selected.length === 1 ? "" : "s"} to queue`,
      icon: "plus",
      keywords: "queue enqueue",
      run: () => store.addToQueue([...selected]),
    });
    entries.push({
      id: "edit-metadata",
      group: "Actions",
      label: `Edit metadata for ${selected.length} selected track${selected.length === 1 ? "" : "s"}`,
      icon: "edit-2",
      keywords: "tag edit",
      // App.vue watches this ref and opens the editor overlay.
      run: () => {
        metadataEditorOpen.value = true;
      },
    });
  }
  if (store.queueTrackIds.length > 0) {
    entries.push({ id: "clear-queue", group: "Actions", label: "Clear queue", icon: "trash-2", run: () => store.clearQueue() });
  }
  entries.push({ id: "keymap", group: "Actions", label: "Keyboard shortcuts", hint: "?", icon: "command", run: () => openKeyMap() });
  return entries;
});

const navEntries = computed<DesktopPaletteEntry[]>(() =>
  NAV_ITEMS.map((n) => ({
    id: `nav-${n.name}`,
    group: "Navigate",
    label: n.label,
    icon: n.icon,
    keywords: n.name,
    run: () => navigate({ name: n.name }),
  })),
);

/** Local music search over the loaded catalog; empty query → no music rows,
 *  so the palette opens on actions alone. */
const musicEntries = computed<DesktopPaletteEntry[]>(() => {
  if (!query.value.trim()) return [];
  const entries = store.tracks.map<DesktopPaletteEntry>((t) => ({
    id: `track-${t.id}`,
    group: "Music",
    label: t.title || t.path.split(/[/\\]/).pop() || `Track ${t.id}`,
    hint: [t.artist ?? t.album_artist, t.album].filter((s): s is string => Boolean(s)).join(" — "),
    keywords: [t.genre, t.album_artist, t.path].filter((s): s is string => Boolean(s)).join(" "),
    icon: "music",
    track: t,
  }));
  return filterPaletteEntries(query.value, entries).slice(0, MUSIC_LIMIT);
});

const groups = computed(() => {
  const all = [...actionEntries.value, ...navEntries.value, ...musicEntries.value];
  const ranked = filterPaletteEntries(query.value, all);
  return groupPaletteEntries(ranked, GROUP_ORDER);
});

/** The flattened visible rows — what Up/Down/Enter move through. */
const flat = computed(() => groups.value.flatMap((g) => g.items));

function optionId(item: PaletteEntry): string {
  return `command-palette-opt-${item.id}`;
}

const activeDescendant = computed(() => {
  const item = flat.value[activeIndex.value];
  return item ? optionId(item) : undefined;
});

function setActive(item: DesktopPaletteEntry): void {
  const i = flat.value.findIndex((x) => x.id === item.id);
  if (i >= 0) activeIndex.value = i;
}

function playMusic(track: CatalogTrack): void {
  // Play within the current result list as the queue context. This is the
  // established desktop play path (SearchView, the assistant): set the
  // queue, select the track, request playback — PlayerBar's selection
  // watcher loads the track and sees the play request.
  const queue = musicEntries.value
    .map((e) => e.track)
    .filter((t): t is CatalogTrack => Boolean(t));
  const context = queue.includes(track) ? queue : [track];
  store.setQueueFromContext(context.map((t) => t.id));
  store.setSelection([track.id]);
  store.setPlayRequestTrackId(track.id);
}

function runEntry(item: DesktopPaletteEntry): void {
  closeCommandPalette();
  if (item.track) playMusic(item.track);
  else item.run?.();
}

function onKeydown(e: KeyboardEvent): void {
  if (e.key === "Tab") {
    // The input is the dialog's only tabbable element; keep focus inside
    // rather than letting Tab move it onto the page behind the modal.
    e.preventDefault();
    inputEl.value?.focus();
    return;
  }
  if (e.key === "ArrowDown") {
    e.preventDefault();
    activeIndex.value = moveActiveIndex(activeIndex.value, 1, flat.value.length);
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    activeIndex.value = moveActiveIndex(activeIndex.value, -1, flat.value.length);
  } else if (e.key === "Enter") {
    // While an IME composition is active, Enter confirms the composition —
    // it must not also run the highlighted entry.
    if (e.isComposing) return;
    e.preventDefault();
    const item = flat.value[activeIndex.value];
    if (item) runEntry(item);
  } else if (e.key === "Escape") {
    e.preventDefault();
    closeCommandPalette();
  }
}

watch(commandPaletteOpen, async (open) => {
  if (open) {
    if (blockedByOverlay()) {
      closeCommandPalette();
      return;
    }
    previouslyFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    query.value = "";
    activeIndex.value = 0;
    await nextTick();
    inputEl.value?.focus();
    return;
  }
  // Restore focus to whatever opened the palette (if it still exists).
  const el = previouslyFocused;
  previouslyFocused = null;
  if (el?.isConnected) el.focus();
});

watch(query, () => {
  activeIndex.value = 0;
});

// The list can shrink without the query changing (e.g. the selection was
// cleared): keep the active row inside it.
watch(
  () => flat.value.length,
  (n) => {
    if (activeIndex.value >= n) activeIndex.value = Math.max(0, n - 1);
  },
);

watch(activeIndex, async () => {
  await nextTick();
  const id = activeDescendant.value;
  // scrollIntoView is missing in some DOM implementations (happy-dom).
  if (id) document.getElementById(id)?.scrollIntoView?.({ block: "nearest" });
});
</script>

<template>
  <Teleport to="body">
    <!-- role=dialog + aria-modal keep the global key handlers (App.vue's
         Space/Escape, TopBar's mod+K) from acting on the page behind.
         Layering is deliberate: z-550 sits above the metadata editor (400),
         maximized player (350), key map (300) and bulk progress (500), below
         toasts (600) and the server-startup modal (999) — opening while those
         last two are up is refused by blockedByOverlay() instead. -->
    <div
      v-if="commandPaletteOpen"
      class="fixed inset-0 z-[550] flex items-start justify-center bg-background/70 p-4 pt-[10vh]"
      @click.self="closeCommandPalette"
    >
      <div
        class="glass-strong flex max-h-[70vh] w-full max-w-lg flex-col overflow-hidden rounded-2xl shadow-xl"
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        @keydown="onKeydown"
      >
        <div class="flex items-center gap-2 border-b border-outline px-4">
          <FeatherIcon name="search" class="h-4 w-4 shrink-0 text-on-surface-variant" />
          <input
            ref="inputEl"
            v-model="query"
            type="text"
            class="h-12 w-full bg-transparent text-sm text-on-surface outline-none placeholder:text-on-surface-variant"
            placeholder="Type a command or search your music…"
            role="combobox"
            aria-expanded="true"
            aria-controls="command-palette-listbox"
            aria-autocomplete="list"
            :aria-activedescendant="activeDescendant"
            aria-label="Search commands and music"
          />
          <kbd class="shrink-0 rounded border border-outline px-1.5 py-0.5 text-[10px] text-on-surface-variant">esc</kbd>
        </div>

        <div
          id="command-palette-listbox"
          role="listbox"
          aria-label="Commands and music"
          class="min-h-0 flex-1 overflow-y-auto p-2"
        >
          <template v-for="group in groups" :key="group.group">
            <p class="px-2 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wide text-on-surface-variant">
              {{ group.group }}
            </p>
            <div
              v-for="item in group.items"
              :id="optionId(item)"
              :key="item.id"
              role="option"
              :aria-selected="flat[activeIndex]?.id === item.id"
              class="flex cursor-pointer items-center gap-3 rounded-lg px-2 py-2 text-sm"
              :class="
                flat[activeIndex]?.id === item.id
                  ? 'bg-primary/15 text-primary'
                  : 'text-on-surface hover:bg-surface-variant'
              "
              @click="runEntry(item)"
              @mousemove="setActive(item)"
            >
              <FeatherIcon :name="item.icon" class="h-4 w-4 shrink-0" />
              <span class="min-w-0 flex-1 truncate">{{ item.label }}</span>
              <span v-if="item.hint" class="max-w-[45%] truncate text-xs text-on-surface-variant">{{ item.hint }}</span>
            </div>
          </template>
          <p v-if="flat.length === 0" class="px-2 py-6 text-center text-sm text-on-surface-variant">
            No matches
          </p>
        </div>
      </div>
    </div>
  </Teleport>
</template>
