<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-3 sm:p-6"
      @click.self="cancel"
    >
      <div
        ref="dialogRef"
        class="glass-strong flex max-h-[92vh] w-full max-w-5xl flex-col overflow-hidden rounded-[28px] shadow-2xl outline-none"
        role="dialog"
        aria-modal="true"
        aria-labelledby="duplicate-resolve-title"
        aria-describedby="duplicate-resolve-description"
        tabindex="-1"
        @keydown.esc="cancel"
        @keydown.tab="trapFocus"
      >
        <header class="flex items-start justify-between gap-4 border-b border-outline/40 px-5 py-4 sm:px-6">
          <div>
            <h2 id="duplicate-resolve-title" class="text-title-lg text-on-surface">
              Resolve duplicate
            </h2>
            <p id="duplicate-resolve-description" class="mt-1 max-w-3xl text-body-sm text-on-surface-variant">
              Choose the keeper and the values to keep. Archiving keeps the file on disk (or in
              remote storage) at its current path, but hides it from the library. Nothing is
              permanently deleted.
            </p>
          </div>
          <button
            type="button"
            class="rounded-full px-3 py-1.5 text-label-lg text-on-surface-variant hover:bg-surface-container"
            :disabled="busy"
            @click="cancel"
          >
            Close
          </button>
        </header>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4 sm:px-6">
          <p
            v-if="group.length > 2"
            class="rounded-xl bg-surface-container px-4 py-3 text-body-sm text-on-surface-variant"
          >
            This group has {{ group.length }} copies. Resolve one selected duplicate against the
            keeper at a time; the remaining copies stay in the report.
          </p>
          <p v-if="setupError" class="rounded-xl bg-error/10 px-4 py-3 text-body-sm text-error" role="alert">
            {{ setupError }}
          </p>

          <div class="grid gap-3 sm:grid-cols-2">
            <label class="block text-label-lg text-on-surface">
              Keeper
              <select
                v-model.number="keeperId"
                data-testid="keeper-select"
                class="mt-1 w-full rounded-xl border border-outline bg-surface px-3 py-2 text-body-md text-on-surface"
                :disabled="busy || group.length < 2"
                @change="pairChanged"
              >
                <option v-for="track in group" :key="track.id" :value="track.id">
                  #{{ track.id }} — {{ track.title ?? track.path }}
                </option>
              </select>
            </label>
            <label class="block text-label-lg text-on-surface">
              Duplicate to archive
              <select
                v-model.number="duplicateId"
                data-testid="duplicate-select"
                class="mt-1 w-full rounded-xl border border-outline bg-surface px-3 py-2 text-body-md text-on-surface"
                :disabled="busy || group.length < 2"
                @change="resetChoices"
              >
                <option
                  v-for="track in duplicateCandidates"
                  :key="track.id"
                  :value="track.id"
                >
                  #{{ track.id }} — {{ track.title ?? track.path }}
                </option>
              </select>
            </label>
          </div>

          <template v-if="keeper && duplicate">
            <div class="grid gap-3 sm:grid-cols-2">
              <article class="rounded-2xl bg-surface-container/70 p-4" aria-label="Keeper track">
                <h3 class="text-title-sm text-primary">Keeper #{{ keeper.id }}</h3>
                <p class="mt-1 break-all text-body-sm text-on-surface">{{ keeper.path }}</p>
                <p class="mt-2 text-body-sm text-on-surface-variant">
                  {{ keeper.format }} · {{ formatDuration(keeper.duration_secs) }} ·
                  {{ keeper.play_count }} plays · rating {{ formatValue(keeper.rating) }}
                </p>
              </article>
              <article class="rounded-2xl bg-surface-container/70 p-4" aria-label="Duplicate track">
                <h3 class="text-title-sm text-error">Archive #{{ duplicate.id }}</h3>
                <p class="mt-1 break-all text-body-sm text-on-surface">{{ duplicate.path }}</p>
                <p class="mt-2 text-body-sm text-on-surface-variant">
                  {{ duplicate.format }} · {{ formatDuration(duplicate.duration_secs) }} ·
                  {{ duplicate.play_count }} plays · rating {{ formatValue(duplicate.rating) }}
                </p>
              </article>
            </div>

            <div class="overflow-x-auto rounded-2xl border border-outline/40">
              <table class="w-full border-collapse text-left text-body-sm">
                <caption class="sr-only">
                  Side-by-side metadata comparison for keeper and duplicate
                </caption>
                <thead class="bg-surface-container text-label-lg text-on-surface-variant">
                  <tr>
                    <th scope="col" class="px-4 py-3">Field</th>
                    <th scope="col" class="px-4 py-3">Keeper value</th>
                    <th scope="col" class="px-4 py-3">Duplicate value</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="diff in diffs" :key="diff.field" class="border-t border-outline/30" :data-field="diff.field">
                    <th scope="row" class="px-4 py-3 font-medium text-on-surface">
                      {{ FIELD_LABELS[diff.field] }}
                    </th>
                    <td class="px-4 py-3">
                      <label class="flex cursor-pointer items-start gap-2 rounded-lg p-2 hover:bg-surface-container">
                        <input
                          v-model="fieldChoices[diff.field]"
                          type="radio"
                          :name="`duplicate-field-${diff.field}`"
                          value="keeper"
                          class="mt-1 shrink-0"
                          :aria-label="`${FIELD_LABELS[diff.field]}: use keeper value`"
                          :disabled="busy"
                        />
                        <span class="break-words text-on-surface">{{ formatValue(diff.keeperValue) }}</span>
                      </label>
                    </td>
                    <td class="px-4 py-3">
                      <label class="flex cursor-pointer items-start gap-2 rounded-lg p-2 hover:bg-surface-container">
                        <input
                          v-model="fieldChoices[diff.field]"
                          type="radio"
                          :name="`duplicate-field-${diff.field}`"
                          value="duplicate"
                          class="mt-1 shrink-0"
                          :aria-label="`${FIELD_LABELS[diff.field]}: use duplicate value`"
                          :disabled="busy"
                        />
                        <span class="break-words text-on-surface">{{ formatValue(diff.duplicateValue) }}</span>
                      </label>
                    </td>
                  </tr>
                  <tr v-if="diffs.length === 0" class="border-t border-outline/30">
                    <td colspan="3" class="px-4 py-4 text-center text-on-surface-variant">
                      No differing metadata fields. The keeper's tags will be left unchanged.
                    </td>
                  </tr>
                  <tr class="border-t border-outline/30 text-on-surface-variant">
                    <th scope="row" class="px-4 py-3 font-medium">Last played</th>
                    <td class="px-4 py-3">{{ formatLastPlayed(keeper.last_played_at) }}</td>
                    <td class="px-4 py-3">{{ formatLastPlayed(duplicate.last_played_at) }}</td>
                  </tr>
                </tbody>
              </table>
            </div>

            <fieldset class="rounded-2xl border border-outline/40 p-4">
              <legend class="px-2 text-label-lg text-on-surface">Rating after merge</legend>
              <div class="grid gap-2 sm:grid-cols-2">
                <label
                  v-for="option in ratingOptions"
                  :key="option.value"
                  class="flex cursor-pointer items-center gap-2 rounded-xl px-3 py-2 hover:bg-surface-container"
                >
                  <input
                    v-model="ratingChoice"
                    type="radio"
                    name="duplicate-rating"
                    :value="option.value"
                    :disabled="busy"
                  />
                  <span class="text-body-md text-on-surface">{{ option.label }}</span>
                  <span class="text-body-sm text-on-surface-variant">{{ option.detail }}</span>
                </label>
              </div>
            </fieldset>

            <p class="rounded-xl bg-surface-container px-4 py-3 text-body-sm text-on-surface-variant">
              Play counts are added ({{ keeper.play_count }} + {{ duplicate.play_count }} =
              {{ keeper.play_count + duplicate.play_count }}), the latest last-played time wins,
              and raw play/rating history and playlist membership move to the keeper without
              duplicate playlist entries.
            </p>

            <label class="flex cursor-pointer items-start gap-3 rounded-2xl border border-error/40 bg-error/5 p-4">
              <input
                v-model="archiveConfirmed"
                data-testid="archive-confirm"
                type="checkbox"
                class="mt-1 shrink-0"
                :disabled="busy"
              />
              <span class="text-body-md text-on-surface">
                <strong>Archive duplicate #{{ duplicate.id }}.</strong>
                I understand its file stays on disk or remote storage at
                <code class="break-all">{{ duplicate.path }}</code>, but is hidden from the library.
                This is not a hard delete.
              </span>
            </label>
          </template>

          <p v-if="submitError" class="rounded-xl bg-error/10 px-4 py-3 text-body-sm text-error" role="alert">
            {{ submitError }}
          </p>
        </div>

        <footer class="flex justify-end gap-2 border-t border-outline/40 px-5 py-4 sm:px-6">
          <button
            type="button"
            class="rounded-full px-4 py-2 text-label-lg text-on-surface-variant hover:bg-surface-container"
            :disabled="busy"
            @click="cancel"
          >
            Cancel
          </button>
          <button
            type="button"
            data-testid="resolve-duplicate"
            class="rounded-full bg-primary px-5 py-2 text-label-lg text-on-primary disabled:cursor-not-allowed disabled:opacity-40"
            :disabled="!canResolve"
            @click="submit"
          >
            {{ busy ? "Resolving…" : "Merge & archive duplicate" }}
          </button>
        </footer>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import type { CatalogTrack } from "../../types";
import {
  resolveDuplicate,
  type DuplicateResolveResponse,
} from "../../api/catalog";
import type { DuplicateRatingChoice } from "@shared/api";
import {
  duplicateMetadataDiff,
  suggestDuplicateKeeper,
  suggestDuplicateResolution,
  type DuplicateFieldChoices,
  type DuplicateMetadataField,
} from "@shared/reports";

const props = withDefaults(
  defineProps<{
    open: boolean;
    group: CatalogTrack[];
    backupBeforeWrite?: boolean;
  }>(),
  { backupBeforeWrite: false },
);

const emit = defineEmits<{
  cancel: [];
  resolved: [response: DuplicateResolveResponse];
}>();

const FIELD_LABELS: Record<DuplicateMetadataField, string> = {
  title: "Title",
  artist: "Artist",
  album: "Album",
  album_artist: "Album artist",
  featuring: "Featuring",
  year: "Year",
  genre: "Genre",
  track_number: "Track #",
  disc_number: "Disc #",
};

const dialogRef = ref<HTMLElement | null>(null);
const keeperId = ref<number | null>(null);
const duplicateId = ref<number | null>(null);
const fieldChoices = ref<DuplicateFieldChoices>({});
const ratingChoice = ref<DuplicateRatingChoice>("max");
const archiveConfirmed = ref(false);
const busy = ref(false);
const setupError = ref("");
const submitError = ref("");
let previouslyFocused: HTMLElement | null = null;

const keeper = computed(() => props.group.find((track) => track.id === keeperId.value) ?? null);
const duplicate = computed(() => props.group.find((track) => track.id === duplicateId.value) ?? null);
const duplicateCandidates = computed(() => props.group.filter((track) => track.id !== keeperId.value));
const diffs = computed(() =>
  keeper.value && duplicate.value
    ? duplicateMetadataDiff(keeper.value, duplicate.value)
    : [],
);
const canResolve = computed(() =>
  !!keeper.value &&
  !!duplicate.value &&
  keeper.value.id !== duplicate.value.id &&
  archiveConfirmed.value &&
  !busy.value &&
  !setupError.value,
);
const ratingOptions = computed(() => {
  if (!keeper.value || !duplicate.value) return [];
  return [
    { value: "max" as const, label: "Higher rating", detail: "default" },
    { value: "keeper" as const, label: "Keeper's rating", detail: formatValue(keeper.value.rating) },
    { value: "duplicate" as const, label: "Duplicate's rating", detail: formatValue(duplicate.value.rating) },
    { value: "clear" as const, label: "Clear rating", detail: "—" },
  ];
});

function formatValue(value: string | number | null | undefined): string {
  if (value == null || (typeof value === "string" && value.trim() === "")) return "—";
  return String(value);
}

function formatDuration(seconds: number | null): string {
  if (seconds == null) return "unknown duration";
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
}

function formatLastPlayed(timestamp: number | null): string {
  return timestamp == null ? "Never" : new Date(timestamp * 1000).toLocaleString();
}

function resetChoices(): void {
  submitError.value = "";
  archiveConfirmed.value = false;
  if (!keeper.value || !duplicate.value || keeper.value.id === duplicate.value.id) {
    fieldChoices.value = {};
    return;
  }
  const suggestion = suggestDuplicateResolution(keeper.value, duplicate.value);
  fieldChoices.value = { ...suggestion.fieldChoices };
  ratingChoice.value = suggestion.ratingChoice;
}

function pairChanged(): void {
  if (keeperId.value === duplicateId.value) {
    duplicateId.value = duplicateCandidates.value[0]?.id ?? null;
  }
  resetChoices();
}

function reset(): void {
  busy.value = false;
  setupError.value = "";
  submitError.value = "";
  archiveConfirmed.value = false;
  if (props.group.length < 2) {
    keeperId.value = null;
    duplicateId.value = null;
    fieldChoices.value = {};
    setupError.value = "At least two live copies are needed to resolve a duplicate.";
    return;
  }
  const suggested = suggestDuplicateKeeper(props.group) ?? props.group[0];
  keeperId.value = suggested.id;
  duplicateId.value = props.group.find((track) => track.id !== suggested.id)?.id ?? null;
  resetChoices();
}

async function submit(): Promise<void> {
  if (!canResolve.value || !keeper.value || !duplicate.value) return;
  busy.value = true;
  submitError.value = "";
  try {
    const response = await resolveDuplicate({
      keeperId: keeper.value.id,
      duplicateId: duplicate.value.id,
      fieldChoices: { ...fieldChoices.value },
      ratingChoice: ratingChoice.value,
      backupBeforeWrite: props.backupBeforeWrite,
    });
    emit("resolved", response);
  } catch (error) {
    submitError.value = `Could not resolve duplicate: ${error instanceof Error ? error.message : String(error)}`;
  } finally {
    busy.value = false;
  }
}

function cancel(): void {
  if (!busy.value) emit("cancel");
}

function trapFocus(event: KeyboardEvent): void {
  const dialog = dialogRef.value;
  if (!dialog) return;
  const focusable = Array.from(
    dialog.querySelectorAll<HTMLElement>(
      'button:not([disabled]), select:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
    ),
  ).filter((element) => element.offsetParent !== null || element === document.activeElement);
  if (focusable.length === 0) {
    event.preventDefault();
    dialog.focus();
    return;
  }
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}

watch(
  () => props.open,
  async (open) => {
    if (open) {
      previouslyFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      reset();
      await nextTick();
      dialogRef.value?.focus();
    } else {
      previouslyFocused?.focus();
      previouslyFocused = null;
    }
  },
  { immediate: true },
);
watch(() => props.group, () => {
  if (props.open) reset();
});
onUnmounted(() => previouslyFocused?.focus());
</script>
