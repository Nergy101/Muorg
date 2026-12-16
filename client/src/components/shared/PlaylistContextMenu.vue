<script setup lang="ts">
import { computed, ref } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { useClampedMenuPosition } from "../../composables/useClampedMenuPosition";
import PlaylistIcon from "@shared/components/PlaylistIcon.vue";
import PlaylistIconPicker from "./PlaylistIconPicker.vue";
import PlaylistExportDialog from "./PlaylistExportDialog.vue";
import { usePlaylistStore, FAVORITES_PLAYLIST_NAME } from "../../stores/playlists";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import type { Playlist } from "../../types";

/**
 * Right-click menu for a playlist, shared by the sidenav (Sidebar.vue) and the
 * Playlists page. Closing uses the overlay pattern from TrackContextMenu (a
 * fixed backdrop that eats click + contextmenu) rather than document-level
 * listeners, which is what makes it reliable inside the WKWebView shell.
 */
const props = defineProps<{ x: number; y: number; playlist: Playlist }>();
const emit = defineEmits<{ (e: "close"): void }>();

// Clamp into the viewport so a menu opened near the right/bottom edge
// stays fully on screen. Both the action menu and the edit form share the
// ref — only one is rendered at a time.
const menuRef = ref<HTMLElement | null>(null);
const { style: menuStyle } = useClampedMenuPosition(() => ({ x: props.x, y: props.y }), menuRef, () => true);

const playlistStore = usePlaylistStore();
const store = useCatalogStore();
const settingsStore = useSettingsStore();

/** The Favorites playlist is server-owned: no rename/icon change, no delete. */
const isFavorites = computed(() => props.playlist.name === FAVORITES_PLAYLIST_NAME);
const isPinned = computed(() => playlistStore.isPinned(props.playlist.id));

// ── Play / shuffle ──────────────────────────────────────────────────────────

async function resolveEntries() {
  if (props.playlist.smart_rules) {
    const ids = await playlistStore.getSmartPlaylistTrackIds(props.playlist.id);
    return ids.map((trackId) => ({ entryId: -1, trackId }));
  }
  return playlistStore.getPlaylistEntries(props.playlist.id);
}

async function playNow() {
  const entries = await resolveEntries();
  store.setActivePlaylist(props.playlist.id, entries, props.playlist.name);
  settingsStore.setShuffle(false);
  store.setPlayingFromPlaylistId(props.playlist.id);
  if (entries.length > 0) {
    store.setPlayRequestTrackId(entries[0].trackId);
    store.clearSelection();
    store.toggleSelection(entries[0].trackId);
  }
  emit("close");
}

async function shuffle() {
  const entries = await resolveEntries();
  store.setActivePlaylist(props.playlist.id, entries, props.playlist.name);
  settingsStore.setShuffle(true);
  store.setPlayingFromPlaylistId(props.playlist.id);
  if (entries.length > 0) {
    const pick = entries[Math.floor(Math.random() * entries.length)];
    store.setPlayRequestTrackId(pick.trackId);
    store.clearSelection();
    store.toggleSelection(pick.trackId);
  }
  emit("close");
}

// ── Pin ─────────────────────────────────────────────────────────────────────

function togglePin() {
  void playlistStore.togglePin(props.playlist.id);
  emit("close");
}

// ── Edit (rename + icon, inline in the menu) ────────────────────────────────

const editing = ref(false);
const editName = ref("");
const editIcon = ref("");
const showIconPicker = ref(false);

function startEdit() {
  editing.value = true;
  editName.value = props.playlist.name;
  editIcon.value = props.playlist.icon ?? "";
  showIconPicker.value = false;
}

async function saveEdit() {
  const name = editName.value.trim();
  if (name && name !== props.playlist.name) {
    await playlistStore.renamePlaylist(props.playlist.id, name);
  }
  const icon = editIcon.value.trim();
  if (icon !== (props.playlist.icon ?? "")) {
    await playlistStore.setPlaylistIcon(props.playlist.id, icon || null);
  }
  emit("close");
}

// ── Export ──────────────────────────────────────────────────────────────────

const exporting = ref(false);

// ── Delete ──────────────────────────────────────────────────────────────────

async function remove() {
  if (isFavorites.value) return;
  if (!confirm(`Delete playlist "${props.playlist.name}"?`)) return;
  if (store.activePlaylistId === props.playlist.id) store.clearActivePlaylist();
  await playlistStore.deletePlaylist(props.playlist.id);
  emit("close");
}
</script>

<template>
  <Teleport to="body">
    <!-- Action menu -->
    <div
      v-if="!editing"
      ref="menuRef"
      class="fixed z-[300] min-w-[150px] rounded-lg border border-outline bg-surface-container py-1 shadow-xl"
      :style="menuStyle"
      @click.stop
      @contextmenu.stop
    >
      <button
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="playNow"
      >
        <FeatherIcon name="play" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Play now
      </button>
      <button
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="shuffle"
      >
        <FeatherIcon name="shuffle" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Shuffle
      </button>
      <button
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="togglePin"
      >
        <FeatherIcon name="paperclip" class="h-4 w-4 shrink-0" :class="isPinned ? 'text-[#8ab55a]' : 'text-on-surface-variant'" />
        {{ isPinned ? "Unpin playlist" : "Pin playlist" }}
      </button>
      <div class="my-1 border-t border-outline" />
      <button
        v-if="!isFavorites"
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="startEdit"
      >
        <FeatherIcon name="edit-2" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Edit
      </button>
      <button
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="exporting = true"
      >
        <FeatherIcon name="download" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Export to M3U
      </button>
      <button
        v-if="!isFavorites"
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-red-400 hover:bg-surface-variant hover:text-red-300"
        @click="remove"
      >
        <FeatherIcon name="trash-2" class="h-4 w-4 shrink-0" /> Delete
      </button>
    </div>

    <!-- Inline edit form (rename + icon) -->
    <div
      v-else
      ref="menuRef"
      class="fixed z-[300] w-[240px] rounded-lg border border-outline bg-surface-container p-2 shadow-xl"
      :style="menuStyle"
      @click.stop
      @contextmenu.stop
    >
      <div class="flex items-center gap-1.5">
        <div class="relative">
          <button
            type="button"
            class="icon-btn h-7 w-8 shrink-0 rounded bg-surface-variant hover:bg-surface-variant"
            title="Pick icon"
            @click="showIconPicker = !showIconPicker"
          >
            <PlaylistIcon v-if="editIcon" :icon="editIcon" class="h-4 w-4" />
            <FeatherIcon v-else name="smile" class="h-3.5 w-3.5 text-on-surface-variant" />
          </button>
          <PlaylistIconPicker
            :open="showIconPicker"
            :value="editIcon"
            class="absolute left-0 top-full z-50 mt-1"
            @pick="editIcon = $event; showIconPicker = false"
          />
        </div>
        <input
          v-model="editName"
          type="text"
          maxlength="128"
          class="min-w-0 flex-1 rounded bg-surface-variant px-2 py-1 text-xs text-on-surface outline-none focus:ring-1 focus:ring-outline"
          @keydown.enter.prevent="saveEdit"
          @keydown.escape.prevent="editing = false"
        />
      </div>
      <div class="mt-2 flex justify-end gap-1">
        <button
          type="button"
          class="rounded px-2 py-1 text-xs text-on-surface-variant hover:bg-surface-variant hover:text-on-surface"
          @click="editing = false"
        >
          Cancel
        </button>
        <button
          type="button"
          class="rounded bg-primary px-2 py-1 text-xs font-semibold text-on-primary hover:opacity-90"
          @click="saveEdit"
        >
          Save
        </button>
      </div>
    </div>

    <!-- Backdrop: any click or right-click outside closes the menu -->
    <div class="fixed inset-0 z-[299]" @click="emit('close')" @contextmenu.prevent="emit('close')" />
  </Teleport>

  <PlaylistExportDialog
    v-if="exporting"
    :playlist="playlist"
    :open="true"
    @close="exporting = false; emit('close')"
  />
</template>
