<template>
  <div>
    <div :class="[SECTION, 'flex items-center gap-1.5']">
      <MageIcon name="stack" class="h-3.5 w-3.5" />
      <span>Library Folders</span>
    </div>

    <p class="px-4 pb-1 text-body-sm text-on-surface-variant">
      Automatic rescan default: {{ scanIntervalLabel(folders.globalIntervalSecs) }}.
      Server default inherits it; a saved choice overrides it, and Off is an explicit opt-out.
    </p>
    <p v-if="folders.scanError" class="px-4 py-1 text-body-sm text-error">
      {{ folders.scanError }}
    </p>

    <p
      v-if="!folders.loading && folders.roots.length === 0"
      class="px-4 py-2 text-body-sm text-on-surface-variant"
    >
      No folders configured yet — add one below.
    </p>

    <div v-for="root in folders.roots" :key="root" :class="ROW">
      <div class="min-w-0 flex-1">
        <p class="truncate text-body-lg text-on-surface" :title="root">{{ root }}</p>
        <p class="text-body-sm text-on-surface-variant">
          {{ trackCount(root).toLocaleString() }} track{{ trackCount(root) === 1 ? "" : "s" }}
        </p>

        <div class="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1">
          <label class="flex items-center gap-1.5 text-body-sm text-on-surface-variant">
            <span>Auto rescan</span>
            <select
              :value="folders.hasExplicitPref(root) ? folders.intervalFor(root) : SCAN_INHERIT_VALUE"
              :aria-label="`Automatic rescan interval for ${root}`"
              :disabled="folders.savingPrefRoot === root"
              class="rounded border border-outline bg-surface px-2 py-1 text-body-sm text-on-surface disabled:opacity-60"
              @change="onInterval(root, $event)"
            >
              <option v-for="option in SCAN_INTERVAL_OPTIONS" :key="option.value" :value="option.value">
                {{ option.label }}
              </option>
            </select>
          </label>
          <span v-if="folders.savingPrefRoot === root" class="text-body-sm text-on-surface-variant">Saving…</span>
        </div>

        <p class="mt-1 text-body-sm text-on-surface-variant">
          Last result: {{ scanResultLabel(folders.latestRun(root)) }}
        </p>
        <p v-if="folders.latestRun(root)?.error" class="mt-1 text-body-sm text-error break-words">
          {{ folders.latestRun(root)?.error }}
        </p>
        <div
          v-if="folders.latestRun(root)?.failures.length"
          class="mt-1 max-h-32 space-y-1 overflow-y-auto rounded bg-error/10 p-2 text-body-sm text-error"
        >
          <p v-for="(failure, index) in folders.latestRun(root)?.failures" :key="index" class="break-all">
            <span class="font-medium">{{ failure.path }}</span>: {{ failure.error }}
          </p>
        </div>
        <button
          v-if="folders.canRetry(root)"
          type="button"
          class="mt-2 rounded border border-error px-2 py-1 text-label-lg text-error disabled:opacity-60"
          :disabled="folders.retryingRun !== null"
          @click="onRetry(root)"
        >
          {{ folders.retryingRun === folders.latestRun(root)?.id ? "Retrying…" : "Retry" }}
        </button>
      </div>

      <div class="flex shrink-0 items-center gap-1 self-end sm:self-auto">
        <button
          type="button"
          class="px-2 text-label-lg text-primary disabled:opacity-60"
          :disabled="folders.scanningRoot !== null"
          @click="folders.rescanOne(root)"
        >{{ folders.scanningRoot === root ? "Rescanning…" : "Rescan" }}</button>
        <button
          type="button"
          class="px-2 text-label-lg text-error disabled:opacity-60"
          :disabled="folders.removingRoot !== null"
          @click="removeTarget = root"
        >{{ folders.removingRoot === root ? "Removing…" : "Remove" }}</button>
      </div>
    </div>

    <div v-if="folders.roots.length > 0" :class="ROW">
      <div class="min-w-0 flex-1">
        <p class="text-body-lg text-on-surface">Rescan all folders</p>
        <p class="text-body-sm text-on-surface-variant">Scan every configured folder and record the detailed result</p>
      </div>
      <button
        type="button"
        class="self-end px-2 text-label-lg text-primary disabled:opacity-60 sm:self-auto"
        :disabled="folders.scanningRoot !== null"
        @click="folders.rescanAll()"
      >{{ folders.scanningRoot === "*" ? "Rescanning…" : "Rescan all" }}</button>
    </div>

    <button type="button" :class="[ROW, 'w-full text-left']" @click="pickerOpen = true">
      <div class="flex min-w-0 flex-1 items-center gap-3">
        <MageIcon name="plus" class="h-5 w-5 shrink-0 text-primary" />
        <p class="text-body-lg text-primary">Add folder</p>
      </div>
    </button>

    <FolderPickerSheet :open="pickerOpen" @close="pickerOpen = false" />

    <ConfirmDialog
      :open="removeTarget !== null"
      title="Remove folder?"
      :message="removeMessage"
      confirm-label="Remove"
      danger
      @confirm="onConfirmRemove"
      @cancel="removeTarget = null"
    />
  </div>
</template>

<script setup lang="ts">
/** Live folder settings with per-root scheduling, last-run history and Retry. */
import { computed, onMounted, ref } from "vue";
import MageIcon from "../MageIcon.vue";
import ConfirmDialog from "../ConfirmDialog.vue";
import FolderPickerSheet from "../FolderPickerSheet.vue";
import { useFoldersStore } from "../../stores/folders";
import {
  SCAN_INTERVAL_OPTIONS,
  SCAN_INHERIT_VALUE,
  scanIntervalLabel,
  scanResultLabel,
} from "@shared/utils/scanPresentation";

const SECTION = "px-4 pt-5 pb-1 text-label-sm uppercase tracking-[0.8px] text-primary";
const ROW = "flex min-h-14 flex-col gap-3 px-4 py-3 sm:flex-row sm:items-center sm:justify-between sm:gap-4 sm:py-2";

const folders = useFoldersStore();
const pickerOpen = ref(false);
const removeTarget = ref<string | null>(null);
const removeMessage = computed(
  () =>
    `Tracks under “${removeTarget.value}” leave the catalog and are purged after the grace period. Files on disk are left untouched.`,
);

onMounted(() => {
  void folders.loadRoots();
  void folders.loadScanHistory();
});

function trackCount(root: string): number {
  return folders.rootTrackCounts.get(root) ?? 0;
}

async function onInterval(root: string, event: Event): Promise<void> {
  const value = Number((event.target as HTMLSelectElement).value);
  if (!Number.isFinite(value) || value < 0 && value !== SCAN_INHERIT_VALUE) return;
  try {
    if (value === SCAN_INHERIT_VALUE) {
      await folders.clearInterval(root);
    } else {
      await folders.setInterval(root, value);
    }
  } catch {
    // The store already displayed the server error.
  }
}

async function onRetry(root: string): Promise<void> {
  try {
    await folders.retry(root);
  } catch {
    // The store already displayed the server error.
  }
}

async function onConfirmRemove(): Promise<void> {
  const root = removeTarget.value;
  removeTarget.value = null;
  if (!root) return;
  try {
    await folders.removeFolder(root);
  } catch {
    // The store already surfaced a toast with the server's message.
  }
}
</script>
