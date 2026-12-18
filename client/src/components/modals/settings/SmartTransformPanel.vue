<script setup lang="ts">
/**
 * Smart Transform tab: server-previewed, reversible bulk path rewriting.
 *
 * Nothing moves until the server has diffed the exact selected plan. Apply is
 * one batch call with no overwrite option, and its persistent manifest stays
 * available below for detail inspection and rollback.
 */
import { computed, onMounted, ref, watch } from "vue";
import * as catalogApi from "../../../api/catalog";
import { useCatalogStore } from "../../../stores/catalog";
import { buildTransformPath, hasDotTemplateSegment } from "@shared/utils/pathFormat";
import { isLibraryStillLoading, libraryLoadingBlockMessage } from "@shared/utils/libraryLoading";
import { countSmartTransformOutcomes } from "@shared/utils/smartTransformOutcome";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import type {
  SmartTransformDiffItem,
  SmartTransformManifestDetail,
  SmartTransformManifestStatus,
  SmartTransformManifestSummary,
  SmartTransformPlanItem,
} from "@shared/api";

const store = useCatalogStore();

const transformOrigin = ref("");
const transformDest = ref("");
const transformSelectedIds = ref<Set<number>>(new Set());
const transformError = ref<string | null>(null);
const transformNotice = ref<string | null>(null);
const busy = ref<"preview" | "apply" | "manifest" | "rollback" | null>(null);

const previewItems = ref<SmartTransformDiffItem[]>([]);
const previewKey = ref<string | null>(null);
const showHistory = ref(false);
const manifests = ref<SmartTransformManifestSummary[]>([]);
const manifestDetail = ref<SmartTransformManifestDetail | null>(null);
const manifestError = ref<string | null>(null);

interface TransformMatch {
  track: (typeof store.tracks)[0];
  newPath: string;
}

const templateSafetyError = computed(() =>
  hasDotTemplateSegment(transformOrigin.value) || hasDotTemplateSegment(transformDest.value)
    ? "Dot and dot-dot template segments are not allowed."
    : null,
);
const libraryStillLoading = computed(() =>
  isLibraryStillLoading({
    loading: store.loading,
    loadingMore: store.loadingMore,
    loadedCount: store.tracks.length,
    totalCount: store.totalTracks,
  }),
);
const previewAndApplyBlocked = computed(
  () => templateSafetyError.value !== null || libraryStillLoading.value,
);

const transformMatches = computed<TransformMatch[]>(() => {
  const origin = transformOrigin.value.trim();
  const dest = transformDest.value.trim();
  if (!origin || !dest || previewAndApplyBlocked.value) return [];
  return store.tracks
    .map((t) => {
      const newPath = buildTransformPath(origin, dest, t.path);
      return newPath && newPath !== t.path ? { track: t, newPath } : null;
    })
    .filter((x): x is TransformMatch => x !== null);
});

const transformAllSelected = computed(
  () =>
    transformMatches.value.length > 0 &&
    transformMatches.value.every((m) => transformSelectedIds.value.has(m.track.id)),
);

const selectedPlan = computed<SmartTransformPlanItem[]>(() =>
  transformMatches.value
    .filter((m) => transformSelectedIds.value.has(m.track.id))
    .map((m) => ({
      // Keep the desktop store's established path-based server-id lookup.
      id: store._trackIdByPath(m.track.path) ?? m.track.id,
      newPath: m.newPath,
    })),
);
const planKey = computed(() => JSON.stringify(selectedPlan.value));
const previewIsCurrent = computed(
  () => previewKey.value !== null && previewKey.value === planKey.value,
);
const previewProblemCount = computed(() =>
  previewIsCurrent.value
    ? previewItems.value.filter((item) => item.status !== "ready").length
    : 0,
);
const canPreview = computed(
  () =>
    busy.value === null &&
    selectedPlan.value.length > 0 &&
    !previewAndApplyBlocked.value,
);
const canApply = computed(
  () =>
    canPreview.value &&
    previewIsCurrent.value &&
    previewItems.value.length > 0 &&
    previewItems.value.length === selectedPlan.value.length &&
    previewItems.value.every((item) => item.status === "ready"),
);

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function reloadLibrary() {
  transformError.value = null;
  await store.loadTracks();
  if (store.error) transformError.value = `Library reload failed: ${store.error}`;
}

function invalidatePreview() {
  previewItems.value = [];
  previewKey.value = null;
}

function toggleTransformSelectAll() {
  transformSelectedIds.value = transformAllSelected.value
    ? new Set()
    : new Set(transformMatches.value.map((m) => m.track.id));
  invalidatePreview();
}

function toggleTransformTrack(id: number) {
  const next = new Set(transformSelectedIds.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  transformSelectedIds.value = next;
  invalidatePreview();
}

function previewFor(trackId: number): SmartTransformDiffItem | undefined {
  return previewIsCurrent.value
    ? previewItems.value.find((item) => item.track_id === trackId)
    : undefined;
}

async function runPreview() {
  const plan = selectedPlan.value.map((item) => ({ ...item }));
  const key = planKey.value;
  if (plan.length === 0 || !canPreview.value) return;
  busy.value = "preview";
  transformError.value = null;
  transformNotice.value = null;
  try {
    const items = await catalogApi.dryRunSmartTransform(plan);
    // A slow response must not authorize a different selection or pattern.
    if (key === planKey.value) {
      previewItems.value = items;
      previewKey.value = key;
    }
  } catch (error) {
    transformError.value = `Preview failed: ${errorMessage(error)}`;
  } finally {
    busy.value = null;
  }
}

async function runTransform() {
  if (!canApply.value) return;
  const plan = selectedPlan.value.map((item) => ({ ...item }));
  const proceed = confirm(
    `Move ${plan.length} file${plan.length === 1 ? "" : "s"} to the previewed paths?\n\n` +
      "Existing destinations are never overwritten. A rollback manifest will be saved.",
  );
  if (!proceed) return;

  busy.value = "apply";
  transformError.value = null;
  transformNotice.value = null;
  try {
    const manifest = await catalogApi.applySmartTransform(plan);
    manifestDetail.value = manifest;
    showHistory.value = true;
    const counts = countSmartTransformOutcomes(manifest.entries);
    if (counts.failed > 0 || counts.unconfirmed > 0) {
      transformError.value = `${counts.applied} confirmed moved; ${counts.failed} failed; ${counts.unconfirmed} unconfirmed (not counted as moved). Manifest #${manifest.id} is retained for inspection and rollback.`;
    } else {
      transformNotice.value = `Manifest #${manifest.id} saved: ${counts.applied} file${counts.applied === 1 ? "" : "s"} confirmed moved.`;
    }
    await store.loadTracks();
    transformSelectedIds.value = new Set();
    invalidatePreview();
    await loadManifests();
  } catch (error) {
    transformError.value = `Apply failed: ${errorMessage(error)}`;
  } finally {
    busy.value = null;
  }
}

async function loadManifests() {
  try {
    manifests.value = await catalogApi.listSmartTransformManifests();
    manifestError.value = null;
  } catch (error) {
    manifestError.value = `Could not load rename history: ${errorMessage(error)}`;
  }
}

async function showManifest(id: number) {
  if (busy.value !== null) return;
  busy.value = "manifest";
  manifestError.value = null;
  showHistory.value = true;
  try {
    manifestDetail.value = await catalogApi.getSmartTransformManifest(id);
  } catch (error) {
    manifestError.value = errorMessage(error);
  } finally {
    busy.value = null;
  }
}

function canRollback(status: SmartTransformManifestStatus): boolean {
  return ["applied", "partial", "unconfirmed", "rollback-failed"].includes(status);
}

async function rollbackManifest(manifest: SmartTransformManifestSummary) {
  if (!canRollback(manifest.status) || busy.value !== null) return;
  const proceed = confirm(
    `Roll back manifest #${manifest.id}?\n\n` +
      "Only entries with a confirmed source will be moved back. Occupied destinations are never overwritten; unconfirmed outcomes are not counted as successes.",
  );
  if (!proceed) return;

  busy.value = "rollback";
  manifestError.value = null;
  transformError.value = null;
  try {
    const detail = await catalogApi.rollbackSmartTransform(manifest.id);
    manifestDetail.value = detail;
    await store.loadTracks();
    await loadManifests();
    const counts = countSmartTransformOutcomes(detail.entries);
    if (detail.status === "rolled-back") {
      transformNotice.value = `Manifest #${manifest.id}: ${counts.rolledBack} confirmed rolled back.`;
    } else {
      manifestError.value = `Rollback for manifest #${manifest.id} is incomplete: ${counts.rolledBack} confirmed rolled back; ${counts.rollbackFailed} rollback failed; ${counts.unconfirmed} unconfirmed. Resolve the entry errors and retry.`;
    }
  } catch (error) {
    manifestError.value = `Rollback failed: ${errorMessage(error)}`;
  } finally {
    busy.value = null;
  }
}

function formatStatus(status: string): string {
  const labels: Record<string, string> = {
    ready: "Ready",
    noop: "No change",
    "source-missing": "Source missing",
    exists: "Destination exists",
    duplicate: "Duplicate target",
    "catalog-owned": "Catalog owned",
    "outside-root": "Outside root",
    error: "Storage error",
    applied: "Applied",
    unconfirmed: "Unconfirmed",
    failed: "Failed",
    "rolled-back": "Rolled back",
    "rollback-failed": "Rollback failed",
  };
  return labels[status] ?? status.replace(/-/g, " ");
}

function formatDate(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleString();
}

watch(transformMatches, () => {
  transformSelectedIds.value = new Set();
  invalidatePreview();
});
watch(planKey, invalidatePreview);
onMounted(() => {
  void loadManifests();
});
</script>

<template>
  <div class="space-y-3 flex flex-col h-full">
    <p class="flex items-center gap-2 text-xs font-semibold text-on-surface-variant shrink-0">
      <FeatherIcon name="shuffle" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
      Smart Transform
    </p>

    <div class="settings-section shrink-0">
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="block text-xs font-medium text-on-surface-variant mb-1">Origin pattern</label>
          <input
            v-model="transformOrigin"
            type="text"
            class="w-full rounded border border-outline bg-surface px-2 py-1.5 font-mono text-xs text-on-surface placeholder-on-surface-variant"
            placeholder="e.g. &lt;Artist&gt;/&lt;Album&gt;/&lt;TrackNumber&gt; - &lt;TrackTitle&gt;.&lt;Format&gt;"
          />
        </div>
        <div>
          <label class="block text-xs font-medium text-on-surface-variant mb-1">Destination pattern</label>
          <input
            v-model="transformDest"
            type="text"
            class="w-full rounded border border-outline bg-surface px-2 py-1.5 font-mono text-xs text-on-surface placeholder-on-surface-variant"
            placeholder="e.g. &lt;AlbumArtist&gt;/&lt;Year&gt; - &lt;Album&gt;/&lt;TrackNumber&gt; - &lt;TrackTitle&gt;.&lt;Format&gt;"
          />
        </div>
      </div>
      <p class="mt-2 text-xs text-on-surface-variant">
        Tracks whose path matches the Origin pattern are listed below. The path prefix before the matched segments is preserved; only the matched segments are rewritten using the Destination pattern.
      </p>
      <p v-if="templateSafetyError" class="mt-2 text-xs text-red-400">{{ templateSafetyError }}</p>
      <div v-else-if="libraryStillLoading" class="mt-2 flex items-center gap-2 text-xs text-red-400">
        <p>{{ libraryLoadingBlockMessage(store.tracks.length, store.totalTracks) }}</p>
        <button
          type="button"
          class="shrink-0 rounded border border-outline px-2 py-1 text-on-surface disabled:opacity-40"
          :disabled="store.loading || store.loadingMore"
          @click="reloadLibrary"
        >
          Reload library
        </button>
      </div>
    </div>

    <div class="settings-section flex-1 min-h-0 flex flex-col overflow-hidden p-0">
      <div class="flex items-center gap-2 border-b border-outline px-3 py-2 shrink-0">
        <input
          type="checkbox"
          :checked="transformAllSelected"
          :indeterminate="transformSelectedIds.size > 0 && !transformAllSelected"
          class="shrink-0"
          @change="toggleTransformSelectAll"
        />
        <span class="flex-1 text-xs font-medium text-on-surface-variant">Origin path</span>
        <span class="w-5 shrink-0" />
        <span class="flex-1 text-xs font-medium text-on-surface-variant">Transformed path / server diff</span>
      </div>

      <div v-if="!transformOrigin.trim() || !transformDest.trim()" class="flex-1 flex items-center justify-center">
        <p class="text-xs text-on-surface-variant">Enter an Origin and Destination pattern to see matching tracks.</p>
      </div>
      <div v-else-if="previewAndApplyBlocked" class="flex-1 flex items-center justify-center">
        <p class="text-xs text-on-surface-variant">
          {{ templateSafetyError || libraryLoadingBlockMessage(store.tracks.length, store.totalTracks) }}
        </p>
      </div>
      <div v-else-if="transformMatches.length === 0" class="flex-1 flex items-center justify-center">
        <p class="text-xs text-on-surface-variant">No tracks match the Origin pattern.</p>
      </div>
      <div v-else class="flex-1 overflow-y-auto">
        <div
          v-for="m in transformMatches"
          :key="m.track.id"
          class="flex items-start gap-2 border-b border-outline/50 px-3 py-1.5 cursor-pointer hover:bg-surface-variant/30"
          :class="transformSelectedIds.has(m.track.id) ? 'bg-surface-variant/20' : ''"
          @click="toggleTransformTrack(m.track.id)"
        >
          <input
            type="checkbox"
            :checked="transformSelectedIds.has(m.track.id)"
            class="mt-0.5 shrink-0 pointer-events-none"
          />
          <span class="flex-1 font-mono text-xs text-on-surface-variant break-all">
            {{ previewFor(m.track.id)?.old_path || m.track.path }}
          </span>
          <FeatherIcon name="arrow-right" class="h-3 w-3 shrink-0 mt-0.5 text-on-surface-variant" />
          <span class="flex-1 min-w-0">
            <span class="block font-mono text-xs text-on-surface break-all">
              {{ previewFor(m.track.id)?.new_path || m.newPath }}
            </span>
            <span
              v-if="previewFor(m.track.id)"
              class="block mt-0.5 text-[10px]"
              :class="previewFor(m.track.id)?.status === 'ready' ? 'text-green-500' : 'text-red-400'"
            >
              {{ formatStatus(previewFor(m.track.id)!.status) }}
              <span v-if="previewFor(m.track.id)?.detail">— {{ previewFor(m.track.id)?.detail }}</span>
            </span>
          </span>
        </div>
      </div>
    </div>

    <div class="shrink-0 flex items-center justify-between gap-3">
      <p v-if="transformError" class="text-xs text-red-400">{{ transformError }}</p>
      <p v-else-if="transformNotice" class="text-xs text-on-surface-variant">{{ transformNotice }}</p>
      <p v-else-if="previewProblemCount > 0" class="text-xs text-red-400">
        {{ previewProblemCount }} selected path{{ previewProblemCount === 1 ? "" : "s" }} need attention; apply is disabled.
      </p>
      <p v-else-if="transformMatches.length > 0" class="text-xs text-on-surface-variant">
        {{ transformSelectedIds.size }} of {{ transformMatches.length }} selected
      </p>
      <span v-else />
      <div class="flex shrink-0 items-center gap-2">
        <button
          type="button"
          class="rounded border border-outline px-3 py-1.5 text-xs font-medium text-on-surface disabled:opacity-40"
          :disabled="!canPreview"
          @click="runPreview"
        >
          {{ busy === "preview" ? "Checking…" : "Preview" }}
        </button>
        <button
          type="button"
          class="settings-action-btn rounded px-3 py-1.5 text-xs font-medium disabled:opacity-40"
          :disabled="!canApply"
          @click="runTransform"
        >
          {{ busy === "apply" ? "Applying…" : "Apply" }}
        </button>
      </div>
    </div>

    <div class="settings-section shrink-0 p-0 overflow-hidden">
      <button
        type="button"
        class="flex w-full items-center justify-between px-3 py-2 text-xs font-medium text-on-surface-variant hover:bg-surface-variant/30"
        @click="showHistory = !showHistory"
      >
        <span>Rename history ({{ manifests.length }})</span>
        <FeatherIcon :name="showHistory ? 'chevron-up' : 'chevron-down'" class="h-3.5 w-3.5" />
      </button>
      <div v-if="showHistory" class="border-t border-outline max-h-56 overflow-y-auto">
        <p v-if="manifestError" class="px-3 py-2 text-xs text-red-400">{{ manifestError }}</p>
        <p v-else-if="manifests.length === 0" class="px-3 py-2 text-xs text-on-surface-variant">
          No Smart Transform batches have been applied on this server.
        </p>
        <div
          v-for="manifest in manifests"
          :key="manifest.id"
          class="flex items-center gap-2 border-b border-outline/50 px-3 py-2 last:border-0"
        >
          <button
            type="button"
            class="min-w-0 flex-1 text-left text-xs text-on-surface hover:underline"
            @click="showManifest(manifest.id)"
          >
            <span class="font-medium">#{{ manifest.id }}</span>
            <span class="text-on-surface-variant"> · {{ formatDate(manifest.created_at) }} · {{ formatStatus(manifest.status) }}</span>
            <span class="block text-[10px] text-on-surface-variant">
              {{ manifest.total }} entries · {{ manifest.applied }} applied · {{ manifest.rolled_back }} rolled back · {{ manifest.failed }} failed · {{ manifest.unconfirmed }} unconfirmed
            </span>
          </button>
          <button
            v-if="canRollback(manifest.status)"
            type="button"
            class="shrink-0 rounded border border-outline px-2 py-1 text-[10px] font-medium text-on-surface disabled:opacity-40"
            :disabled="busy !== null"
            @click="rollbackManifest(manifest)"
          >
            {{ busy === "rollback" ? "Working…" : "Rollback" }}
          </button>
        </div>

        <div v-if="manifestDetail" class="border-t border-outline bg-surface-container/30 px-3 py-2">
          <div class="flex items-center justify-between gap-2">
            <p class="text-xs font-medium text-on-surface">Manifest #{{ manifestDetail.id }} detail</p>
            <button type="button" class="text-[10px] text-on-surface-variant" @click="manifestDetail = null">Close</button>
          </div>
          <div
            v-for="entry in manifestDetail.entries"
            :key="entry.id"
            class="mt-2 border-t border-outline/40 pt-2 text-[10px]"
          >
            <p class="font-mono text-on-surface-variant break-all">{{ entry.old_path }}</p>
            <p class="font-mono text-on-surface break-all">→ {{ entry.new_path }}</p>
            <p :class="['applied', 'rolled-back'].includes(entry.status) && !entry.error ? 'text-green-500' : 'text-red-400'">
              {{ formatStatus(entry.status) }}<span v-if="entry.error"> — {{ entry.error }}</span>
            </p>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
