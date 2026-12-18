<template>
  <div class="absolute inset-0 flex flex-col overflow-hidden bg-background">
    <div class="content-col flex h-14 shrink-0 items-center gap-1 px-2">
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface transition-colors lg:w-auto lg:gap-1 lg:px-3 lg:text-label-lg lg:hover:bg-surface-container"
        aria-label="Back"
        @click="router.back()"
      >
        <MageIcon name="chevron-left" class="h-5 w-5" />
        <span class="hidden lg:inline">Back</span>
      </button>

      <div class="min-w-0 flex-1">
        <h1 class="truncate text-title-md text-on-surface">Smart Transform</h1>
        <p class="text-body-sm text-on-surface-variant">Preview, apply, and roll back bulk path rewrites</p>
      </div>
    </div>

    <div
      v-if="busy"
      class="content-col flex shrink-0 items-center gap-3 px-4 py-2 text-body-sm text-on-surface-variant"
    >
      <MageIcon name="refresh" class="h-4 w-4 shrink-0 animate-spin" />
      <span class="min-w-0 flex-1 truncate">{{ busyLabel }}</span>
    </div>

    <div class="content-col min-h-0 flex-1 overflow-y-auto pb-[var(--bottom-inset)]">
      <div class="px-4 py-3">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label class="mb-1 block text-label-sm text-on-surface-variant">Origin pattern</label>
            <input
              v-model="origin"
              type="text"
              class="w-full rounded-xl bg-surface-variant px-3 py-2 font-mono text-body-sm text-on-surface outline-none placeholder:text-on-surface-variant/60"
              placeholder="<Artist>/<Album>/<TrackNumber> - <TrackTitle>.<Format>"
            />
          </div>
          <div>
            <label class="mb-1 block text-label-sm text-on-surface-variant">Destination pattern</label>
            <input
              v-model="dest"
              type="text"
              class="w-full rounded-xl bg-surface-variant px-3 py-2 font-mono text-body-sm text-on-surface outline-none placeholder:text-on-surface-variant/60"
              placeholder="<Artist>/<Album> (Remastered)/<TrackNumber> - <TrackTitle>.<Format>"
            />
          </div>
        </div>
        <p class="mt-2 text-body-sm text-on-surface-variant">
          Tracks whose path matches the Origin pattern are listed below. The path prefix before the matched
          segments is preserved; only the matched segments are rewritten using the Destination pattern.
        </p>
        <p v-if="templateSafetyError" class="mt-2 text-body-sm text-error">{{ templateSafetyError }}</p>
        <div v-else-if="libraryStillLoading" class="mt-2 flex items-center gap-2 text-body-sm text-error">
          <p>{{ libraryLoadingBlockMessage(lib.tracks.length, lib.totalTracks) }}</p>
          <button
            type="button"
            class="shrink-0 rounded-full border border-outline px-3 py-1 text-label-sm text-on-surface disabled:opacity-40"
            :disabled="lib.loading || lib.loadingMore"
            @click="reloadLibrary"
          >
            Reload library
          </button>
        </div>

        <div v-if="examplePatterns.length > 0" class="mt-3">
          <p class="mb-1 text-label-sm text-on-surface-variant">Examples</p>
          <div
            v-for="(pattern, i) in examplePatterns"
            :key="i"
            class="flex items-center gap-2 border-b border-surface-variant/40 py-1.5 last:border-0"
          >
            <span class="min-w-0 flex-1 truncate font-mono text-body-sm text-on-surface" :title="pattern">
              {{ pattern }}
            </span>
            <button
              type="button"
              class="shrink-0 rounded-full glass-field px-3 py-1 text-label-sm text-primary"
              @click="origin = pattern"
            >
              Origin
            </button>
            <button
              type="button"
              class="shrink-0 rounded-full glass-field px-3 py-1 text-label-sm text-primary"
              @click="dest = pattern"
            >
              Destination
            </button>
          </div>
        </div>
      </div>

      <div v-if="!origin.trim() || !dest.trim()" class="flex flex-col items-center gap-2 px-6 py-12 text-center">
        <MageIcon name="exchange" class="h-12 w-12 text-on-surface-variant/40" />
        <span class="text-body-md text-on-surface-variant">
          Enter an Origin and Destination pattern to see matching tracks.
        </span>
      </div>
      <div v-else-if="previewAndApplyBlocked" class="flex flex-col items-center gap-2 px-6 py-12 text-center">
        <MageIcon name="exchange" class="h-12 w-12 text-on-surface-variant/40" />
        <span class="text-body-md text-on-surface-variant">
          {{ templateSafetyError || libraryLoadingBlockMessage(lib.tracks.length, lib.totalTracks) }}
        </span>
      </div>
      <div v-else-if="matches.length === 0" class="flex flex-col items-center gap-2 px-6 py-12 text-center">
        <MageIcon name="check" class="h-12 w-12 text-on-surface-variant/40" />
        <span class="text-body-md text-on-surface-variant">No tracks match the Origin pattern.</span>
      </div>

      <template v-else>
        <div class="flex items-center gap-3 border-b border-surface-variant/60 px-4 py-2">
          <input
            type="checkbox"
            :checked="allSelected"
            :indeterminate="selectedIds.size > 0 && !allSelected"
            class="h-4 w-4 shrink-0"
            @change="toggleSelectAll"
          />
          <span class="text-body-sm text-on-surface-variant">
            {{ selectedIds.size }} of {{ matches.length }} selected
          </span>
        </div>

        <button
          v-for="m in matches"
          :key="m.track.id"
          type="button"
          class="flex w-full items-start gap-3 px-4 py-2 text-left transition-colors hover:bg-surface-container/50"
          :class="selectedIds.has(m.track.id) ? 'bg-surface-container/30' : ''"
          @click="toggleTrack(m.track.id)"
        >
          <input
            type="checkbox"
            :checked="selectedIds.has(m.track.id)"
            class="pointer-events-none mt-1 h-4 w-4 shrink-0"
          />
          <div class="min-w-0 flex-1">
            <p class="truncate font-mono text-body-sm text-on-surface-variant">
              {{ previewFor(m.track.id)?.old_path || m.track.path }}
            </p>
            <div class="mt-0.5 flex items-center gap-1">
              <MageIcon name="chevron-right" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant/60" />
              <p class="truncate font-mono text-body-sm text-on-surface">
                {{ previewFor(m.track.id)?.new_path || m.newPath }}
              </p>
            </div>
            <p
              v-if="previewFor(m.track.id)"
              class="mt-1 text-label-sm"
              :class="previewFor(m.track.id)?.status === 'ready' ? 'text-primary' : 'text-error'"
            >
              {{ smartTransformStatusLabel(previewFor(m.track.id)!.status) }}
              <span v-if="previewFor(m.track.id)?.detail">— {{ previewFor(m.track.id)?.detail }}</span>
            </p>
          </div>
        </button>

        <div class="sticky bottom-0 z-10 flex items-center justify-between gap-3 border-t border-surface-variant/60 bg-background/95 px-4 py-3 backdrop-blur">
          <p v-if="applyError" class="truncate text-body-sm text-error">{{ applyError }}</p>
          <p v-else-if="previewProblemCount > 0" class="text-body-sm text-error">
            {{ previewProblemCount }} path{{ previewProblemCount === 1 ? "" : "s" }} need attention; apply is disabled.
          </p>
          <span v-else class="text-body-sm text-on-surface-variant">
            {{ selectedIds.size }} of {{ matches.length }} selected
          </span>
          <div class="flex shrink-0 items-center gap-2">
            <button
              type="button"
              class="rounded-full border border-outline px-4 py-2 text-label-lg text-on-surface disabled:opacity-40"
              :disabled="!canPreview"
              @click="runPreview"
            >
              {{ busy === "preview" ? "Checking…" : "Preview" }}
            </button>
            <button
              type="button"
              class="rounded-full bg-primary px-4 py-2 text-label-lg text-on-primary disabled:opacity-40"
              :disabled="!canApply"
              @click="startApply"
            >
              {{ busy === "apply" ? "Applying…" : "Apply" }}
            </button>
          </div>
        </div>
      </template>

      <div class="border-t border-surface-variant/60">
        <button
          type="button"
          class="flex w-full items-center justify-between px-4 py-3 text-left text-body-sm font-medium text-on-surface-variant"
          @click="historyVisible = !historyVisible"
        >
          <span>Rename history ({{ manifests.length }})</span>
          <MageIcon :name="historyVisible ? 'chevron-up' : 'chevron-down'" class="h-4 w-4" />
        </button>
        <div v-if="historyVisible" class="border-t border-surface-variant/40">
          <p v-if="manifestError" class="px-4 py-3 text-body-sm text-error">{{ manifestError }}</p>
          <p v-else-if="manifests.length === 0" class="px-4 py-3 text-body-sm text-on-surface-variant">
            No Smart Transform batches have been applied on this server.
          </p>
          <div
            v-for="manifest in manifests"
            :key="manifest.id"
            class="flex items-center gap-3 border-b border-surface-variant/40 px-4 py-3 last:border-0"
          >
            <button
              type="button"
              class="min-w-0 flex-1 text-left"
              @click="showManifest(manifest.id)"
            >
              <p class="text-body-sm text-on-surface">
                #{{ manifest.id }} · {{ smartTransformStatusLabel(manifest.status) }}
              </p>
              <p class="text-label-sm text-on-surface-variant">{{ formatDate(manifest.created_at) }}</p>
              <p class="mt-0.5 text-label-sm text-on-surface-variant">
                {{ manifest.total }} entries · {{ manifest.applied }} applied ·
                {{ manifest.rolled_back }} rolled back · {{ manifest.failed }} failed ·
                {{ manifest.unconfirmed }} unconfirmed
              </p>
            </button>
            <button
              v-if="canRollbackSmartTransform(manifest.status)"
              type="button"
              class="shrink-0 rounded-full border border-outline px-3 py-1.5 text-label-sm text-on-surface disabled:opacity-40"
              :disabled="busy !== null"
              @click="requestRollback(manifest)"
            >
              Rollback
            </button>
          </div>

          <div v-if="manifestDetail" class="border-t border-surface-variant/60 bg-surface-container/30 px-4 py-3">
            <div class="flex items-center justify-between gap-3">
              <p class="text-body-sm font-medium text-on-surface">Manifest #{{ manifestDetail.id }} detail</p>
              <button type="button" class="text-label-sm text-on-surface-variant" @click="manifestDetail = null">
                Close
              </button>
            </div>
            <div
              v-for="entry in manifestDetail.entries"
              :key="entry.id"
              class="mt-3 border-t border-surface-variant/40 pt-2"
            >
              <p class="break-all font-mono text-label-sm text-on-surface-variant">{{ entry.old_path }}</p>
              <p class="break-all font-mono text-label-sm text-on-surface">→ {{ entry.new_path }}</p>
              <p
                class="mt-1 text-label-sm"
                :class="['applied', 'rolled-back'].includes(entry.status) && !entry.error ? 'text-primary' : 'text-error'"
              >
                {{ smartTransformStatusLabel(entry.status) }}<span v-if="entry.error"> — {{ entry.error }}</span>
              </p>
            </div>
          </div>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="confirmOpen"
      title="Move files on disk?"
      :message="confirmMessage"
      confirm-label="Apply"
      danger
      @confirm="confirmApply"
      @cancel="confirmOpen = false"
    />

    <ConfirmDialog
      :open="rollbackTarget !== null"
      title="Roll back this manifest?"
      :message="rollbackMessage"
      confirm-label="Rollback"
      danger
      @confirm="confirmRollback"
      @cancel="rollbackTarget = null"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import MageIcon from "../components/MageIcon.vue";
import ConfirmDialog from "../components/ConfirmDialog.vue";
import { useLibraryStore } from "../stores/library";
import { loadPref, savePref } from "../stores/prefs";
import { api } from "../api/client";
import { showToast, showWarning } from "../composables/useToast";
import {
  canRollbackSmartTransform,
  computeTransformMatches,
  isSmartTransformPreviewReady,
  planSelectedRenames,
  smartTransformStatusLabel,
} from "../smartTransform";
import { PATH_FORMAT_EXAMPLES, hasDotTemplateSegment } from "@shared/utils/pathFormat";
import { isLibraryStillLoading, libraryLoadingBlockMessage } from "@shared/utils/libraryLoading";
import { countSmartTransformOutcomes } from "@shared/utils/smartTransformOutcome";
import type {
  SmartTransformDiffItem,
  SmartTransformManifestDetail,
  SmartTransformManifestSummary,
  SmartTransformPlanItem,
} from "@shared/api";

const router = useRouter();
const lib = useLibraryStore();
const examplePatterns = computed(() => [...PATH_FORMAT_EXAMPLES]);

const origin = ref(loadPref("muorg-web-transform-origin", ""));
const dest = ref(loadPref("muorg-web-transform-dest", ""));
watch(origin, (v) => savePref("muorg-web-transform-origin", v));
watch(dest, (v) => savePref("muorg-web-transform-dest", v));

const templateSafetyError = computed(() =>
  hasDotTemplateSegment(origin.value) || hasDotTemplateSegment(dest.value)
    ? "Dot and dot-dot template segments are not allowed."
    : null,
);
const libraryStillLoading = computed(() =>
  isLibraryStillLoading({
    loading: lib.loading,
    loadingMore: lib.loadingMore,
    loadedCount: lib.tracks.length,
    totalCount: lib.totalTracks,
  }),
);
const previewAndApplyBlocked = computed(
  () => templateSafetyError.value !== null || libraryStillLoading.value,
);
const matches = computed(() =>
  previewAndApplyBlocked.value
    ? []
    : computeTransformMatches(lib.tracks, origin.value, dest.value),
);
const selectedIds = ref<Set<number>>(new Set());
const allSelected = computed(
  () => matches.value.length > 0 && matches.value.every((m) => selectedIds.value.has(m.track.id)),
);
const selectedPlan = computed<SmartTransformPlanItem[]>(() =>
  planSelectedRenames(matches.value, selectedIds.value),
);
const planKey = computed(() => JSON.stringify(selectedPlan.value));

const busy = ref<"preview" | "apply" | "manifest" | "rollback" | null>(null);
const busyLabel = computed(() => {
  switch (busy.value) {
    case "preview": return "Checking the selected paths with the server…";
    case "apply": return "Applying the batch and saving its rollback manifest…";
    case "rollback": return "Rolling back successful manifest entries…";
    case "manifest": return "Loading manifest detail…";
    default: return "";
  }
});
const applyError = ref<string | null>(null);
const confirmOpen = ref(false);
const previewItems = ref<SmartTransformDiffItem[]>([]);
const previewKey = ref<string | null>(null);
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
    isSmartTransformPreviewReady(previewItems.value, selectedPlan.value.length),
);
const confirmMessage = computed(() => {
  const n = selectedPlan.value.length;
  return `Move ${n} file${n === 1 ? "" : "s"} to the previewed paths? Existing destinations are never overwritten. A rollback manifest will be saved.`;
});

const historyVisible = ref(false);
const manifests = ref<SmartTransformManifestSummary[]>([]);
const manifestDetail = ref<SmartTransformManifestDetail | null>(null);
const manifestError = ref<string | null>(null);
const rollbackTarget = ref<SmartTransformManifestSummary | null>(null);
const rollbackMessage = computed(() =>
  rollbackTarget.value
    ? `Roll back manifest #${rollbackTarget.value.id}? Only entries with a confirmed source move back. Occupied destinations are never overwritten; unconfirmed outcomes are not counted as successes.`
    : "",
);

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function reloadLibrary(): Promise<void> {
  applyError.value = null;
  await lib.loadLibrary();
  if (lib.error) applyError.value = `Library reload failed: ${lib.error}`;
}

function invalidatePreview() {
  previewItems.value = [];
  previewKey.value = null;
}

function toggleSelectAll(): void {
  selectedIds.value = allSelected.value
    ? new Set()
    : new Set(matches.value.map((m) => m.track.id));
  invalidatePreview();
}

function toggleTrack(id: number): void {
  const next = new Set(selectedIds.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  selectedIds.value = next;
  invalidatePreview();
}

function previewFor(trackId: number): SmartTransformDiffItem | undefined {
  return previewIsCurrent.value
    ? previewItems.value.find((item) => item.track_id === trackId)
    : undefined;
}

async function runPreview(): Promise<void> {
  const plan = selectedPlan.value.map((item) => ({ ...item }));
  const key = planKey.value;
  if (plan.length === 0 || !canPreview.value) return;
  busy.value = "preview";
  applyError.value = null;
  try {
    const items = await api.dryRunSmartTransform(plan);
    if (key === planKey.value) {
      previewItems.value = items;
      previewKey.value = key;
    }
  } catch (error) {
    applyError.value = `Preview failed: ${errorMessage(error)}`;
  } finally {
    busy.value = null;
  }
}

function startApply(): void {
  if (canApply.value) confirmOpen.value = true;
}

function confirmApply(): void {
  confirmOpen.value = false;
  void runApply();
}

async function runApply(): Promise<void> {
  if (!canApply.value) return;
  const plan = selectedPlan.value.map((item) => ({ ...item }));
  busy.value = "apply";
  applyError.value = null;
  try {
    const manifest = await api.applySmartTransform(plan);
    manifestDetail.value = manifest;
    historyVisible.value = true;
    const counts = countSmartTransformOutcomes(manifest.entries);
    await lib.loadLibrary();
    selectedIds.value = new Set();
    invalidatePreview();
    await loadManifests();
    if (counts.failed > 0 || counts.unconfirmed > 0) {
      showWarning(`Confirmed moved ${counts.applied} of ${plan.length}; ${counts.failed} failed; ${counts.unconfirmed} unconfirmed (not counted as moved). Manifest #${manifest.id} is retained for inspection and rollback.`);
    } else {
      showToast(`Confirmed moved ${counts.applied} file${counts.applied === 1 ? "" : "s"}; manifest #${manifest.id} is ready to roll back`);
    }
  } catch (error) {
    applyError.value = `Apply failed: ${errorMessage(error)}`;
  } finally {
    busy.value = null;
  }
}

async function loadManifests(): Promise<void> {
  try {
    manifests.value = await api.listSmartTransformManifests();
    manifestError.value = null;
  } catch (error) {
    manifestError.value = `Could not load rename history: ${errorMessage(error)}`;
  }
}

async function showManifest(id: number): Promise<void> {
  if (busy.value !== null) return;
  busy.value = "manifest";
  manifestError.value = null;
  historyVisible.value = true;
  try {
    manifestDetail.value = await api.getSmartTransformManifest(id);
  } catch (error) {
    manifestError.value = errorMessage(error);
  } finally {
    busy.value = null;
  }
}

function requestRollback(manifest: SmartTransformManifestSummary): void {
  if (canRollbackSmartTransform(manifest.status) && busy.value === null) {
    rollbackTarget.value = manifest;
  }
}

function confirmRollback(): void {
  const target = rollbackTarget.value;
  rollbackTarget.value = null;
  if (target) void runRollback(target);
}

async function runRollback(manifest: SmartTransformManifestSummary): Promise<void> {
  busy.value = "rollback";
  manifestError.value = null;
  applyError.value = null;
  try {
    const detail = await api.rollbackSmartTransform(manifest.id);
    manifestDetail.value = detail;
    await lib.loadLibrary();
    await loadManifests();
    const counts = countSmartTransformOutcomes(detail.entries);
    if (detail.status === "rolled-back") {
      showToast(`Manifest #${manifest.id}: ${counts.rolledBack} confirmed rolled back`);
    } else {
      showWarning(`Rollback for manifest #${manifest.id} is incomplete: ${counts.rolledBack} confirmed rolled back; ${counts.rollbackFailed} rollback failed; ${counts.unconfirmed} unconfirmed. Resolve the entry errors and retry.`);
    }
  } catch (error) {
    manifestError.value = `Rollback failed: ${errorMessage(error)}`;
  } finally {
    busy.value = null;
  }
}

function formatDate(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleString();
}

watch(matches, () => {
  selectedIds.value = new Set();
  invalidatePreview();
});
watch(planKey, invalidatePreview);
onMounted(() => {
  void loadManifests();
});
</script>
