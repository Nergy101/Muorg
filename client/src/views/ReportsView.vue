<script setup lang="ts">
import { computed, ref } from "vue";
import { storeToRefs } from "pinia";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import DuplicateResolveDialog from "../components/modals/DuplicateResolveDialog.vue";
import { useCatalogStore } from "../stores/catalog";
import { usePlaylistStore } from "../stores/playlists";
import { useSettingsStore } from "../stores/settings";
import type { DuplicateResolveResponse } from "../api/catalog";
import type { CatalogTrack } from "../types";
import {
  REPORT_KINDS,
  REPORT_LABELS,
  duplicateGroups,
  remapDuplicateIds,
  remapDuplicatePlaylistEntries,
  remapDuplicateQueue,
  remapDuplicateTrackId,
  reportCount,
} from "@shared/reports";
import { navigate } from "../state/navigation";

const store = useCatalogStore();
const playlistStore = usePlaylistStore();
const settingsStore = useSettingsStore();
const { tracks, reportFilter } = storeToRefs(store);

const cards = computed(() =>
  REPORT_KINDS.map((kind) => ({
    kind,
    label: REPORT_LABELS[kind],
    count: reportCount(kind, tracks.value),
  })),
);

const icons: Record<string, string> = {
  missing_metadata: "alert-circle",
  duplicates: "copy",
  missing_album_cover: "image",
  recently_played: "clock",
  most_played: "trending-up",
};

const showingDuplicates = computed(() => reportFilter.value === "duplicates");
const groups = computed(() => duplicateGroups(tracks.value));
const resolveGroup = ref<CatalogTrack[] | null>(null);
const resolveNotice = ref("");

function open(kind: string) {
  store.setReportFilter(kind as never);
  resolveNotice.value = "";
  // Duplicate groups need the comparison/actions below, rather than the
  // orphaned LibraryTable report modal. Other reports keep their existing flow.
  navigate({ name: kind === "duplicates" ? "reports" : "list" });
}

function closeDuplicateReport() {
  store.setReportFilter(null);
  resolveGroup.value = null;
  resolveNotice.value = "";
}

function groupKey(group: CatalogTrack[]): string {
  return group.map((track) => track.id).join("-");
}

function groupTitle(group: CatalogTrack[]): string {
  const track = group[0];
  return [track?.artist, track?.album, track?.title].filter(Boolean).join(" · ") || "Unknown duplicate group";
}

function openResolve(group: CatalogTrack[]) {
  resolveNotice.value = "";
  resolveGroup.value = [...group];
}

async function onDuplicateResolved(response: DuplicateResolveResponse): Promise<void> {
  const keeperId = response.keeper.id;
  const loserId = response.archived_loser.id;
  const keeper = store.tracks.find((track) => track.id === keeperId);
  if (keeper) Object.assign(keeper, response.keeper);
  store.tracks = store.tracks.filter((track) => track.id !== loserId);

  // Keep local playback/selection contexts pointed at live catalog rows. The
  // server has already merged durable playlist membership and play history.
  store.selectedTrackIds = remapDuplicateIds(store.selectedTrackIds, keeperId, loserId);
  const queue = remapDuplicateQueue(store.queueTrackIds, store.queueSplitIndex, keeperId, loserId);
  store.queueTrackIds = queue.ids;
  store.queueSplitIndex = queue.split;
  store.shuffleAllPoolIds = remapDuplicateIds(store.shuffleAllPoolIds, keeperId, loserId);
  if (store.activePlaylistTrackIds) {
    const entries = remapDuplicatePlaylistEntries(
      store.activePlaylistTrackIds,
      store.activePlaylistEntryIds,
      keeperId,
      loserId,
    );
    store.activePlaylistTrackIds = entries.trackIds;
    store.activePlaylistEntryIds = entries.entryIds;
  }
  store.currentPlayingTrackId = remapDuplicateTrackId(
    store.currentPlayingTrackId,
    keeperId,
    loserId,
  );
  store.playRequestTrackId = remapDuplicateTrackId(
    store.playRequestTrackId,
    keeperId,
    loserId,
  );

  resolveGroup.value = null;
  resolveNotice.value = `Merged into #${keeperId}. Duplicate #${loserId} was archived; its file remains on disk or remote storage at its current path, but is hidden from the library.`;

  // A playlist refresh failure must not make the durable resolve look undone.
  try {
    await playlistStore.loadPlaylists();
  } catch {
    // The store exposes refresh errors; the catalog merge above is already done.
  }
}

function formatLastPlayed(value: number | null | undefined): string {
  if (value == null) return "Never played";
  return new Date(value * 1000).toLocaleString();
}
</script>

<template>
  <div class="app-main-scroll">
    <div class="view-pad">
      <div class="mb-4 flex items-baseline gap-3">
        <button
          v-if="showingDuplicates"
          type="button"
          class="mr-1 rounded-full p-2 text-on-surface-variant hover:bg-surface-container"
          aria-label="Back to reports"
          @click="closeDuplicateReport"
        >
          <FeatherIcon name="arrow-left" class="h-5 w-5" />
        </button>
        <h1 class="view-title">{{ showingDuplicates ? "Duplicate tracks" : "Reports" }}</h1>
        <span class="view-subtitle">
          {{ showingDuplicates ? `${groups.length} duplicate group${groups.length === 1 ? "" : "s"}` : "Library health at a glance" }}
        </span>
      </div>

      <p v-if="resolveNotice" class="mb-4 rounded-xl bg-primary/10 px-4 py-3 text-sm text-on-surface" role="status">
        {{ resolveNotice }}
      </p>

      <section v-if="showingDuplicates" aria-label="Duplicate report">
        <div class="mb-4 max-w-3xl rounded-xl border border-outline/30 bg-surface-container/40 px-4 py-3 text-sm text-on-surface-variant">
          Compare each group, choose a keeper and the metadata to keep, then merge plays, ratings and playlists.
          Archiving keeps the losing file on disk or remote storage at its current path, but hides it from the library.
          For groups with more than two copies, resolve one selected loser at a time.
        </div>

        <div v-if="groups.length === 0" class="rounded-xl border border-outline/30 px-5 py-10 text-center text-on-surface-variant">
          <FeatherIcon name="check" class="mx-auto mb-3 h-8 w-8" />
          No duplicate tracks remain.
        </div>

        <div v-else class="space-y-4 pb-24">
          <section
            v-for="(group, index) in groups"
            :key="groupKey(group)"
            class="overflow-hidden rounded-2xl border border-outline/30 bg-surface-container/30"
            data-testid="duplicate-group"
          >
            <div class="flex flex-wrap items-center gap-3 border-b border-outline/20 px-4 py-3">
              <div class="min-w-0 flex-1">
                <h2 class="truncate text-sm font-semibold text-on-surface">{{ groupTitle(group) }}</h2>
                <p class="text-xs text-on-surface-variant">{{ group.length }} copies</p>
              </div>
              <button
                type="button"
                class="btn-primary shrink-0"
                :data-testid="`resolve-group-${index}`"
                :aria-label="`Resolve duplicate group ${index + 1}`"
                @click="openResolve(group)"
              >
                <FeatherIcon name="git-merge" class="h-4 w-4" />
                Resolve
              </button>
            </div>
            <ul class="divide-y divide-outline/10">
              <li v-for="track in group" :key="track.id" class="px-4 py-3 text-xs">
                <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
                  <span class="font-medium text-on-surface">#{{ track.id }} · {{ track.title || "Unknown title" }}</span>
                  <span class="text-on-surface-variant">{{ track.format }} · {{ track.play_count }} plays · rating {{ track.rating ?? "none" }}</span>
                  <span class="text-on-surface-variant">{{ formatLastPlayed(track.last_played_at) }}</span>
                </div>
                <p class="mt-1 break-all text-on-surface-variant">{{ track.path }}</p>
              </li>
            </ul>
          </section>
        </div>
      </section>

      <div v-else class="shelf-grid" style="grid-template-columns: repeat(auto-fill, minmax(230px, 1fr))">
        <button
          v-for="card in cards"
          :key="card.kind"
          type="button"
          class="album-card flex items-center gap-3 !text-left"
          :data-testid="`report-card-${card.kind}`"
          @click="open(card.kind)"
        >
          <span
            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
            :style="{ background: 'color-mix(in srgb, var(--primary) 18%, transparent)', color: 'var(--on-primary-container)' }"
          >
            <FeatherIcon :name="icons[card.kind] ?? 'file-text'" class="h-5 w-5" />
          </span>
          <span class="min-w-0 flex-1">
            <span class="block truncate text-[13px] font-semibold text-on-surface">{{ card.label }}</span>
            <span class="block text-[11.5px] text-on-surface-variant">
              <b class="text-on-primary-container">{{ card.count }}</b> tracks
            </span>
          </span>
          <FeatherIcon name="chevron-right" class="h-4 w-4 shrink-0 text-on-surface-variant" />
        </button>
      </div>
    </div>

    <DuplicateResolveDialog
      :open="resolveGroup !== null"
      :group="resolveGroup ?? []"
      :backup-before-write="settingsStore.backupBeforeWrite"
      @cancel="resolveGroup = null"
      @resolved="onDuplicateResolved"
    />
  </div>
</template>
