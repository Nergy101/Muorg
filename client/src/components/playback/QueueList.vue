<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref } from "vue";
import { storeToRefs } from "pinia";
import { useCatalogStore } from "../../stores/catalog";
import { usePlaylistStore } from "../../stores/playlists";
import type { CatalogTrack } from "../../types";
import { useOverlayScrollbars } from "../../composables/useOverlayScrollbars";
import TrackAlbumArt from "../shared/TrackAlbumArt.vue";
import StarRating from "../shared/StarRating.vue";
import TrackContextMenu from "../shared/TrackContextMenu.vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { navigate } from "../../state/navigation";
import { albumIdentityKey } from "@shared/utils/albumIdentity";
import { albumArtistOf } from "../../composables/useAlbums";

function goArtist(t: CatalogTrack) {
  const name = albumArtistOf(t);
  if (name && name !== "Unknown Artist") navigate({ name: "artist", key: name });
}
function goAlbum(t: CatalogTrack) {
  navigate({ name: "album", key: albumIdentityKey(t.album, albumArtistOf(t)) });
}

const store = useCatalogStore();
const playlistStore = usePlaylistStore();
const { queueTracks, currentPlayingTrackId } = storeToRefs(store);

const saveAsPlaylistMode = ref(false);
const saveAsPlaylistName = ref("");
const saveAsPlaylistInput = ref<HTMLInputElement | null>(null);
const saveAsPlaylistSaving = ref(false);

function startSaveAsPlaylist() {
  saveAsPlaylistName.value = "";
  saveAsPlaylistMode.value = true;
  nextTick(() => saveAsPlaylistInput.value?.focus());
}

function cancelSaveAsPlaylist() {
  saveAsPlaylistMode.value = false;
  saveAsPlaylistName.value = "";
}

async function confirmSaveAsPlaylist() {
  const name = saveAsPlaylistName.value.trim();
  if (!name || !queueTracks.value.length) return;
  saveAsPlaylistSaving.value = true;
  try {
    const trackIds = queueTracks.value.map((t) => t.id);
    await playlistStore.createPlaylistFromTracks(name, trackIds);
    saveAsPlaylistMode.value = false;
    saveAsPlaylistName.value = "";
  } finally {
    saveAsPlaylistSaving.value = false;
  }
}

const contextMenu = ref<{ x: number; y: number; track: CatalogTrack; index: number } | null>(null);

const draggedIndex = ref<number | null>(null);
const dropSlotIndex = ref<number | null>(null);
const listContainerRef = ref<HTMLElement | null>(null);
const { viewportRef: queueViewportRef } = useOverlayScrollbars(listContainerRef);

function getQueueScrollElement(): HTMLElement | null {
  return queueViewportRef.value ?? listContainerRef.value;
}

const DRAG_THRESHOLD_PX = 5;
const AUTO_SCROLL_ZONE_PX = 48;
const AUTO_SCROLL_SPEED_PX = 10;
let pointerDownIndex: number | null = null;
let pointerDownY = 0;
let hasCrossedThreshold = false;
let lastClientY = 0;
let scrollDirection: "up" | "down" | null = null;
let autoScrollRafId: number | null = null;

function stopAutoScroll() {
  scrollDirection = null;
  if (autoScrollRafId !== null) {
    cancelAnimationFrame(autoScrollRafId);
    autoScrollRafId = null;
  }
}

function autoScrollTick() {
  if (scrollDirection === null || draggedIndex.value === null) {
    autoScrollRafId = null;
    return;
  }
  const el = getQueueScrollElement();
  if (!el) {
    autoScrollRafId = requestAnimationFrame(autoScrollTick);
    return;
  }
  const maxScroll = el.scrollHeight - el.clientHeight;
  if (scrollDirection === "down" && maxScroll > 0) {
    el.scrollTop = Math.min(maxScroll, el.scrollTop + AUTO_SCROLL_SPEED_PX);
  } else if (scrollDirection === "up") {
    el.scrollTop = Math.max(0, el.scrollTop - AUTO_SCROLL_SPEED_PX);
  }
  updateDropSlotFromClientY(lastClientY);
  autoScrollRafId = requestAnimationFrame(autoScrollTick);
}

/** Inline style for drop slot. Collapse the slot above the dragged row so no blank gap remains. */
function slotStyle(row: { type: string; index: number }): Record<string, string> {
  if (row.type !== "slot") return {};
  const isActive = dropSlotIndex.value === row.index && draggedIndex.value !== null;
  const isSlotAboveDragged = draggedIndex.value === row.index;
  return {
    minHeight: isActive ? "20px" : isSlotAboveDragged ? "0" : "6px",
    flexShrink: "0",
    borderRadius: "4px",
    border: isActive ? "3px solid #16a34a" : "none",
    backgroundColor: isActive ? "#22c55e" : "transparent",
    boxShadow: isActive ? "0 0 12px rgba(34, 197, 94, 0.5)" : "none",
    transition: "min-height 0.12s ease, background-color 0.12s ease, border-color 0.12s ease, box-shadow 0.12s ease",
  };
}

/**
 * Rows for the list: slot 0, track 0, slot 1, track 1, ... slot n — plus the
 * "Up next" label above track 0, a divider below it, and the "Your queue" /
 * "System queue" section headers at the split boundary. The queue stays one
 * flat list; headers/labels/dividers carry no .queue-item class so drop-slot
 * hit-testing (which iterates .queue-item) is unaffected.
 */
type Row =
  | { key: string; type: "slot"; index: number }
  | { key: string; type: "track"; track: CatalogTrack; index: number; upNext: boolean }
  | { key: string; type: "label"; text: string }
  | { key: string; type: "divider" }
  | { key: string; type: "header"; text: string; line: boolean };
const queueSplit = computed(() => store.queueSplitIndex);
const queueRows = computed(() => {
  const tracks = queueTracks.value;
  const n = tracks.length;
  const split = queueSplit.value;
  const rows: Row[] = [];
  if (n > 0) rows.push({ key: "label-upnext", type: "label", text: "Up next" });
  for (let i = 0; i < n; i++) {
    rows.push({ key: "slot-" + i, type: "slot", index: i });
    rows.push({ key: "track-" + tracks[i].id, type: "track", track: tracks[i], index: i, upNext: i === 0 });
    if (i === 0 && n > 1) rows.push({ key: "divider-upnext", type: "divider" });
    if (i === 0 && split > 1) rows.push({ key: "header-your", type: "header", text: "Your queue", line: false });
    // "System queue" starts right after the last user row below the featured
    // up-next row (split 0/1 → straight after the up-next divider). The line
    // is only drawn when it does not double as the up-next divider.
    if (i === Math.max(split, 1) - 1 && split < n && n > 1) {
      rows.push({ key: "header-system", type: "header", text: "System queue", line: split > 1 });
    }
  }
  rows.push({ key: "slot-" + n, type: "slot", index: n });
  return rows;
});

function updateDropSlotFromClientY(clientY: number) {
  const el = getQueueScrollElement();
  if (!el || !queueTracks.value.length) return;
  const containerRect = el.getBoundingClientRect();
  const mouseY = clientY - containerRect.top;
  const rows = el.querySelectorAll(".queue-item");
  if (!rows.length) {
    dropSlotIndex.value = 0;
    return;
  }
  for (let i = 0; i < rows.length; i++) {
    const rowRect = (rows[i] as HTMLElement).getBoundingClientRect();
    const rowTop = rowRect.top - containerRect.top;
    const rowBottom = rowRect.bottom - containerRect.top;
    const rowMid = rowTop + (rowBottom - rowTop) / 2;
    if (mouseY < rowTop) {
      dropSlotIndex.value = i;
      return;
    }
    if (mouseY <= rowBottom) {
      dropSlotIndex.value = mouseY < rowMid ? i : i + 1;
      return;
    }
  }
  dropSlotIndex.value = rows.length;
}

function finishPointerDrag() {
  const fromIndex = draggedIndex.value;
  const slotIndex = dropSlotIndex.value ?? 0;
  const n = queueTracks.value.length;
  if (fromIndex !== null && n > 0) {
    // slotIndex = "insert before row slotIndex". After removing the dragged item, we must pass the
    // index where the item should land. If we're moving forward (fromIndex < slotIndex), the
    // target position in the shortened array is slotIndex - 1; otherwise it's slotIndex.
    const toIndex =
      fromIndex < slotIndex ? Math.min(slotIndex - 1, n - 1) : Math.min(slotIndex, n - 1);
    if (fromIndex !== toIndex && toIndex >= 0 && toIndex < n) {
      store.reorderQueue(fromIndex, toIndex);
    }
  }
  store.setInternalQueueDrag(false);
  draggedIndex.value = null;
  dropSlotIndex.value = null;
  pointerDownIndex = null;
  hasCrossedThreshold = false;
  stopAutoScroll();
  document.removeEventListener("mousemove", onPointerMove);
  document.removeEventListener("mouseup", onPointerUp);
  document.body.style.userSelect = "";
  document.body.style.cursor = "";
}

function onPointerMove(e: MouseEvent) {
  if (pointerDownIndex === null) return;
  if (!hasCrossedThreshold) {
    if (Math.abs(e.clientY - pointerDownY) >= DRAG_THRESHOLD_PX) {
      hasCrossedThreshold = true;
      store.setInternalQueueDrag(true);
      draggedIndex.value = pointerDownIndex;
      dropSlotIndex.value = null;
      document.body.style.userSelect = "none";
      document.body.style.cursor = "grabbing";
    } else return;
  }
  lastClientY = e.clientY;
  updateDropSlotFromClientY(e.clientY);

  const el = getQueueScrollElement();
  if (el) {
    const rect = el.getBoundingClientRect();
    const distFromTop = e.clientY - rect.top;
    const distFromBottom = rect.bottom - e.clientY;
    const nextDirection: "up" | "down" | null =
      distFromBottom < AUTO_SCROLL_ZONE_PX && distFromBottom >= 0
        ? "down"
        : distFromTop < AUTO_SCROLL_ZONE_PX && distFromTop >= 0
          ? "up"
          : null;
    if (nextDirection !== scrollDirection) {
      scrollDirection = nextDirection;
      if (scrollDirection !== null && autoScrollRafId === null) {
        autoScrollRafId = requestAnimationFrame(autoScrollTick);
      }
    }
  } else {
    scrollDirection = null;
  }
}

function onPointerUp() {
  if (pointerDownIndex === null) return;
  if (hasCrossedThreshold && draggedIndex.value !== null) {
    finishPointerDrag();
  } else {
    pointerDownIndex = null;
    hasCrossedThreshold = false;
    stopAutoScroll();
    document.removeEventListener("mousemove", onPointerMove);
    document.removeEventListener("mouseup", onPointerUp);
  }
}

function onRowPointerDown(e: MouseEvent, index: number) {
  if (e.button !== 0) return;
  formatPopover.value = null;
  pointerDownIndex = index;
  pointerDownY = e.clientY;
  hasCrossedThreshold = false;
  document.addEventListener("mousemove", onPointerMove);
  document.addEventListener("mouseup", onPointerUp);
}

onUnmounted(() => {
  document.removeEventListener("mousemove", onPointerMove);
  document.removeEventListener("mouseup", onPointerUp);
  stopAutoScroll();
  if (draggedIndex.value !== null) {
    store.setInternalQueueDrag(false);
    draggedIndex.value = null;
    dropSlotIndex.value = null;
    pointerDownIndex = null;
    hasCrossedThreshold = false;
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
  }
});

function formatDuration(secs: number | null): string {
  if (secs == null) return "—";
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

// ── Format chip specs popover (same chip + hover info as the maximized player) ──
const formatPopover = ref<{
  track: CatalogTrack;
  x: number;
  y: number;
  below: boolean;
  bitrateKbps: number | null;
  sizeBytes: number | null;
} | null>(null);

async function onFormatHover(e: MouseEvent, track: CatalogTrack) {
  if (!track.format) return;
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
  let sizeBytes: number | null;
  try {
    const { stat } = await import("@tauri-apps/plugin-fs");
    const meta = await stat(track.path);
    sizeBytes = typeof meta.size === "number" ? meta.size : null;
  } catch {
    sizeBytes = null;
  }
  const dur = track.duration_secs ?? 0;
  const bitrateKbps = sizeBytes != null && dur > 0 ? Math.round((sizeBytes * 8) / dur / 1000) : null;
  // Open below the chip when there isn't room above (top rows of the queue).
  const below = rect.top < 220;
  formatPopover.value = {
    track,
    x: rect.left + rect.width / 2,
    y: below ? rect.bottom : rect.top,
    below,
    bitrateKbps,
    sizeBytes,
  };
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function openContextMenu(e: MouseEvent, track: CatalogTrack, index: number) {
  e.preventDefault();
  contextMenu.value = { x: e.clientX, y: e.clientY, track, index };
}

function closeContextMenu() {
  contextMenu.value = null;
}

function removeFromQueue() {
  const menu = contextMenu.value;
  if (!menu) return;
  closeContextMenu();
  store.removeFromQueueAtIndex(menu.index);
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col overflow-hidden">
    <div class="flex shrink-0 items-center justify-end gap-1.5 border-b border-outline/40 px-3 py-2">
      <div class="flex items-center gap-1">
          <button
            type="button"
            class="rounded border border-outline px-2 py-1 text-xs text-on-surface hover:bg-surface-variant hover:text-on-surface disabled:opacity-50 disabled:hover:bg-transparent disabled:hover:text-on-surface"
            :disabled="!queueTracks.length"
            title="Save queue as playlist"
            @click="startSaveAsPlaylist"
          >
            <FeatherIcon name="bookmark" class="inline h-3 w-3" />
            Save
          </button>
          <button
            type="button"
            class="rounded border border-outline px-2 py-1 text-xs text-on-surface hover:bg-surface-variant hover:text-on-surface disabled:opacity-50 disabled:hover:bg-transparent disabled:hover:text-on-surface"
            :disabled="!queueTracks.length"
            @click="store.clearQueue()"
          >
            Clear
          </button>
      </div>
      <div v-if="saveAsPlaylistMode" class="flex items-center gap-1">
        <input
          ref="saveAsPlaylistInput"
          v-model="saveAsPlaylistName"
          type="text"
          placeholder="Playlist name…"
          class="min-w-0 flex-1 rounded border border-outline bg-surface px-2 py-1 text-xs text-on-surface placeholder-on-surface-variant"
          @keydown.enter="confirmSaveAsPlaylist"
          @keydown.esc="cancelSaveAsPlaylist"
        />
        <button
          type="button"
          class="rounded border border-outline px-2 py-1 text-xs text-on-surface hover:bg-surface-variant hover:text-on-surface disabled:opacity-50"
          :disabled="!saveAsPlaylistName.trim() || saveAsPlaylistSaving"
          @click="confirmSaveAsPlaylist"
        >
          {{ saveAsPlaylistSaving ? '…' : 'Save' }}
        </button>
        <button
          type="button"
          class="rounded border border-outline px-2 py-1 text-xs text-on-surface-variant hover:bg-surface-variant"
          @click="cancelSaveAsPlaylist"
        >
          Cancel
        </button>
      </div>
    </div>
    <div
      ref="listContainerRef"
      class="queue-list-container table-scroll-container min-h-0 flex-1 overflow-auto p-2"
      data-overlayscrollbars-initialize
    >
      <TransitionGroup
        v-if="queueTracks.length"
        tag="div"
        name="queue-list"
        class="flex flex-col gap-0"
      >
        <template v-for="row in queueRows" :key="row.key">
          <!-- Drop slot: invisible until dragging, then green bar -->
          <div
            v-if="row.type === 'slot'"
            :data-slot-index="row.index"
            :style="slotStyle(row)"
          />
          <div v-else-if="row.type === 'label'" class="queue-section-label">{{ row.text }}</div>
          <div v-else-if="row.type === 'divider'" class="queue-divider" />
          <div
            v-else-if="row.type === 'header'"
            class="queue-section-header"
            :class="{ 'queue-section-header--line': row.line }"
          >
            {{ row.text }}
          </div>
          <!-- Track row: pointer-based drag (no native DnD, so no macOS green plus) -->
          <div
            v-else
            :data-index="row.index"
            class="queue-item"
            :class="[
              { 'queue-item--current': row.track.id === currentPlayingTrackId },
              { 'queue-item--dragging': draggedIndex === row.index },
              { 'queue-item--upnext': row.upNext },
            ]"
            @contextmenu.prevent="openContextMenu($event, row.track, row.index)"
            @mousedown.prevent="onRowPointerDown($event, row.index)"
          >
            <span class="queue-item__num">{{ row.index + 1 }}</span>
            <TrackAlbumArt :path="row.track.path" class="queue-item__art shrink-0" />
            <span class="queue-item__title" :title="row.track.title ?? row.track.path">{{ row.track.title ?? "—" }}</span>
            <button
              type="button"
              class="queue-item__link"
              :title="row.track.artist ?? ''"
              @click.stop="goArtist(row.track)"
            >
              <FeatherIcon name="user" class="h-3 w-3" />
              <span class="truncate">{{ row.track.artist ?? "—" }}</span>
            </button>
            <button
              v-if="row.track.album"
              type="button"
              class="queue-item__link"
              :title="row.track.album"
              @click.stop="goAlbum(row.track)"
            >
              <FeatherIcon name="disc" class="h-3 w-3" />
              <span class="truncate">{{ row.track.album }}</span>
            </button>
            <span
              class="ml-auto inline-flex shrink-0 items-center gap-1 text-[10px] font-bold uppercase tracking-wide text-on-surface-variant"
              @mouseenter="onFormatHover($event, row.track)"
              @mouseleave="formatPopover = null"
            >
              <FeatherIcon v-if="row.track.format" name="activity" class="h-3 w-3" />
              {{ row.track.format ? row.track.format.toUpperCase() : "" }}
            </span>
            <span class="queue-item__dur">{{ formatDuration(row.track.duration_secs) }}</span>
            <span class="shrink-0" @click.stop @mousedown.stop>
              <StarRating :model-value="row.track.rating ?? null" @update:model-value="(r) => store.setRating([row.track.path], r)" />
            </span>
            <button
              type="button"
              class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface-container"
              aria-label="More actions"
              @click.stop="openContextMenu($event, row.track, row.index)"
              @mousedown.stop
            >
              <FeatherIcon name="more-horizontal" class="h-3.5 w-3.5" />
            </button>
          </div>
        </template>
      </TransitionGroup>
      <p v-else class="p-4 text-center text-sm text-on-surface-variant">
        Queue is empty. Right‑click a track or album and choose “Add to queue”.
      </p>
    </div>
  </div>
  <TrackContextMenu
    v-if="contextMenu"
    :x="contextMenu.x"
    :y="contextMenu.y"
    :track="contextMenu.track"
    @close="closeContextMenu"
  >
    <template #extra>
      <button
        type="button"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] text-error hover:bg-surface-container"
        @click="removeFromQueue"
      >
        <FeatherIcon name="trash-2" class="h-4 w-4 shrink-0" />
        Remove from queue
      </button>
    </template>
  </TrackContextMenu>
  <!-- Specs popover on the format chip (mirrors the maximized player's) -->
  <Teleport to="body">
    <div
      v-if="formatPopover"
      class="fixed z-[400] w-64 rounded-2xl bg-surface p-3 text-xs text-on-surface shadow-xl ring-1 ring-outline/30"
      :style="{
        left: formatPopover.x + 'px',
        top: formatPopover.y + 'px',
        transform: formatPopover.below ? 'translate(-50%, 12px)' : 'translate(-50%, -110%)',
      }"
    >
      <div class="mb-1.5 text-[11px] font-bold uppercase tracking-wider text-on-surface-variant">Track specs</div>
      <div class="flex flex-col gap-1">
        <div class="flex justify-between gap-2"><span class="text-on-surface-variant">Format</span><span class="selectable">{{ formatPopover.track.format.toUpperCase() }}</span></div>
        <div class="flex justify-between gap-2"><span class="text-on-surface-variant">Duration</span><span>{{ formatDuration(formatPopover.track.duration_secs) }}</span></div>
        <div v-if="formatPopover.bitrateKbps != null" class="flex justify-between gap-2"><span class="text-on-surface-variant">Bitrate</span><span>{{ formatPopover.bitrateKbps }} kbps</span></div>
        <div v-if="formatPopover.sizeBytes != null" class="flex justify-between gap-2"><span class="text-on-surface-variant">File size</span><span>{{ formatBytes(formatPopover.sizeBytes) }}</span></div>
        <div class="flex justify-between gap-2"><span class="text-on-surface-variant">Plays</span><span>{{ formatPopover.track.play_count ?? 0 }}</span></div>
        <div class="selectable mt-1 break-all font-mono text-[10px] text-on-surface-variant">{{ formatPopover.track.path }}</div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.queue-list-container {
  scrollbar-gutter: stable;
}

.queue-item {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-height: 2rem;
  padding: 0.375rem 0.5rem;
  border-radius: 4px;
  font-size: 0.875rem;
  cursor: grab;
  flex-shrink: 0;
  transition: background-color 0.15s ease, opacity 0.15s ease, min-height 0.15s ease, padding 0.15s ease;
}
.queue-item:hover {
  background-color: rgb(41 37 36 / 0.5);
}
.queue-item:active {
  cursor: grabbing;
}
.queue-item--current {
  background-color: rgb(55 65 81 / 0.5);
  color: rgb(245 245 244);
}
.queue-item:not(.queue-item--current) {
  color: rgb(214 211 209);
}
/* Collapse dragged row so list closes the gap; no placeholder = no snap on drop */
.queue-item--dragging {
  min-height: 0 !important;
  height: 0 !important;
  padding-top: 0 !important;
  padding-bottom: 0 !important;
  overflow: hidden;
  opacity: 0;
  pointer-events: none;
  border: none;
}
.queue-item__art {
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
  flex-shrink: 0;
}
/* Up next: featured row with a larger cover, set apart by label + divider */
.queue-item--upnext {
  min-height: 3.25rem;
}
.queue-item--upnext .queue-item__art {
  width: 3rem;
  height: 3rem;
}
.queue-section-label {
  padding: 0.375rem 0.5rem 0.125rem;
  font-size: 0.65rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: rgb(120 113 108);
}
.queue-section-header {
  padding: 0.375rem 0.5rem 0.25rem;
  font-size: 0.65rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: rgb(120 113 108);
}
.queue-section-header--line {
  margin-top: 0.25rem;
  padding-top: 0.5rem;
  border-top: 1px solid rgb(41 37 36 / 0.7);
}
.queue-divider {
  height: 1px;
  margin: 0.25rem 0.5rem;
  background: rgb(41 37 36 / 0.9);
}
.queue-item__num {
  width: 1.25rem;
  flex-shrink: 0;
  text-align: right;
  font-size: 0.75rem;
  tabular-nums: tabular-nums;
  color: rgb(120 113 108);
}
.queue-item__title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.queue-item__artist {
  flex-shrink: 0;
  max-width: 40%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: rgb(120 113 108);
}
.queue-item__dur {
  flex-shrink: 0;
  font-size: 0.75rem;
  tabular-nums: tabular-nums;
  color: rgb(120 113 108);
}

/* Animated list: only track rows move when reordering */
.queue-list-move {
  transition: transform 0.2s ease;
}
/* When a track leaves the queue (e.g. started playing), remove it from flow and hide instantly so the list doesn’t look buggy */
.queue-list-leave-active {
  position: absolute;
  left: 0;
  right: 0;
  opacity: 0;
  transition: opacity 0.05s ease;
  pointer-events: none;
}
.queue-list-leave-to {
  opacity: 0;
}
</style>
