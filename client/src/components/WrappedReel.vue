<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { back } from "../state/navigation";
import { goWrappedStep, useWrapped } from "../composables/useWrapped";

/**
 * Chrome shared by the three Wrapped screens: header (back, year pager,
 * refresh), progress segments, and the reel behaviour — each screen
 * auto-advances to the next view after a few seconds, clicking (or →)
 * advances immediately, ← goes back, and the last screen loops to the
 * first. The timer pauses while the window is hidden. It deliberately does
 * NOT pause on pointer hover: on desktop the pointer always rests somewhere
 * over the window, which stalled the auto-advance entirely. Arrow/space
 * keys are captured on window before the app-level media shortcuts so they
 * only drive the reel while a Wrapped screen is showing.
 */

const props = defineProps<{
  /** Which of the three reel screens this is: 0 = overview, 1 = top, 2 = calendar. */
  step: 0 | 1 | 2;
  /** Card title, e.g. "Your year in numbers". */
  title: string;
}>();

const { year, loading, sourceLine, load, goYear, minYear, maxYear } = useWrapped();

const STEP_LABELS = ["Overview", "Top fives", "Calendar"];

const ADVANCE_MS = 7000;
const progress = ref(0); // 0..1 within the current screen
let raf = 0;
let startedAt = 0;
let paused = false;

function go(step: number) {
  goWrappedStep(step);
}

function tick(now: number) {
  if (!paused) {
    progress.value = Math.min(1, (now - startedAt) / ADVANCE_MS);
    if (progress.value >= 1) {
      go(props.step + 1);
      return;
    }
  }
  raf = requestAnimationFrame(tick);
}

function restartTimer() {
  cancelAnimationFrame(raf);
  progress.value = 0;
  startedAt = performance.now();
  raf = requestAnimationFrame(tick);
}

function onKey(e: KeyboardEvent) {
  const target = e.target as HTMLElement | null;
  const isEditable =
    !!target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
  if (isEditable) return;
  if (e.key === "ArrowRight" || e.key === " ") {
    // Capture-phase + stopPropagation: keep the app-level space/arrow
    // shortcuts (play/pause) from firing while the reel is showing.
    e.preventDefault();
    e.stopPropagation();
    go(props.step + 1);
  } else if (e.key === "ArrowLeft") {
    e.preventDefault();
    e.stopPropagation();
    go(props.step - 1);
  }
}

function onVisibility() {
  paused = document.hidden;
}

onMounted(() => {
  restartTimer();
  window.addEventListener("keydown", onKey, { capture: true });
  document.addEventListener("visibilitychange", onVisibility);
});

onBeforeUnmount(() => {
  cancelAnimationFrame(raf);
  window.removeEventListener("keydown", onKey, { capture: true });
  document.removeEventListener("visibilitychange", onVisibility);
});
</script>

<template>
  <div
    class="absolute inset-0 flex flex-col overflow-hidden bg-background"
    @click="go(step + 1)"
  >
    <div class="flex h-14 shrink-0 items-center gap-1 px-2" @click.stop>
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface transition-colors lg:w-auto lg:gap-1 lg:px-3 lg:text-label-lg lg:hover:bg-surface-container"
        aria-label="Back"
        @click="back()"
      >
        <FeatherIcon name="chevron-left" class="h-5 w-5" />
        <span class="hidden lg:inline">Back</span>
      </button>

      <div class="min-w-0 flex-1">
        <h1 class="truncate text-title-md text-on-surface">Wrapped {{ year }}</h1>
        <p class="truncate text-body-sm text-on-surface-variant">{{ sourceLine || title }}</p>
      </div>

      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-40"
        aria-label="Previous year"
        :disabled="year <= minYear"
        @click="goYear(-1)"
      >
        <FeatherIcon name="chevron-left" class="h-5 w-5" />
      </button>
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-40"
        aria-label="Next year"
        :disabled="year >= maxYear"
        @click="goYear(1)"
      >
        <FeatherIcon name="chevron-right" class="h-5 w-5" />
      </button>
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-50"
        aria-label="Refresh wrapped"
        :disabled="loading"
        @click="load"
      >
        <FeatherIcon name="refresh-cw" class="h-5 w-5" :class="loading ? 'animate-spin' : ''" />
      </button>
    </div>

    <!-- Progress segments: one per reel screen, current one fills over ADVANCE_MS. -->
    <div class="flex shrink-0 gap-1 px-4 pb-2">
      <button
        v-for="(label, i) in STEP_LABELS"
        :key="label"
        type="button"
        class="h-6 flex-1"
        :aria-label="`Go to ${label}`"
        @click.stop="go(i)"
      >
        <span class="relative block h-1 overflow-hidden rounded-full bg-surface-container">
          <span
            class="absolute inset-y-0 left-0 rounded-full bg-primary"
            :style="{ width: i < step ? '100%' : i === step ? `${progress * 100}%` : '0%' }"
          />
        </span>
        <span class="sr-only">{{ label }}</span>
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3 pb-[var(--bottom-inset)]">
      <slot />
    </div>
  </div>
</template>
