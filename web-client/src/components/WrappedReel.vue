<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import MageIcon from "./MageIcon.vue";
import { useWrapped } from "../composables/useWrapped";

/**
 * Chrome shared by the three Wrapped screens: header (back, year pager,
 * refresh), progress segments, and the reel behaviour — each screen
 * auto-advances to the next route after a few seconds, clicking (or →)
 * advances immediately, ← goes back, and the last screen loops to the
 * first. The timer pauses while the tab is hidden. It deliberately does NOT
 * pause on pointer hover: with a desktop pointer resting over the window the
 * reel never advanced. Any manual navigation (clicking the card, a progress
 * segment, or the arrow/space keys) goes to that screen and stops the
 * auto-advance so the reel stands still; leaving the Wrapped routes re-arms
 * it. Arrow/space keys are captured on window before the app-level media
 * shortcuts so they only drive the reel while a Wrapped screen is showing.
 */

const props = defineProps<{
  /** Which of the three reel screens this is: 0 = overview, 1 = top, 2 = calendar. */
  step: 0 | 1 | 2;
  /** Card title, e.g. "Your year in numbers". */
  title: string;
}>();

const router = useRouter();
const { year, loading, sourceLine, load, goYear, minYear, maxYear, autoAdvance } = useWrapped();

const STEPS = [
  { name: "wrapped", label: "Overview" },
  { name: "wrapped-top", label: "Top fives" },
  { name: "wrapped-calendar", label: "Calendar" },
] as const;

const ADVANCE_MS = 7000;
const progress = ref(0); // 0..1 within the current screen
let raf = 0;
let startedAt = 0;
let paused = false;

function routeFor(step: number) {
  return { name: STEPS[step].name, params: { year: year.value } };
}

/** Navigate to a reel screen. Manual navigation (user gesture) stops the auto-advance. */
function go(step: number, manual = false) {
  if (manual) autoAdvance.value = false;
  const next = (step + STEPS.length) % STEPS.length;
  void router.push(routeFor(next));
}

function tick(now: number) {
  if (!paused && autoAdvance.value) {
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
    // shortcuts (play/pause, seek) from firing while the reel is showing.
    e.preventDefault();
    e.stopPropagation();
    go(props.step + 1, true);
  } else if (e.key === "ArrowLeft") {
    e.preventDefault();
    e.stopPropagation();
    go(props.step - 1, true);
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
    @click="go(step + 1, true)"
  >
    <div class="flex h-14 shrink-0 items-center gap-1 px-2" @click.stop>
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
        <MageIcon name="chevron-left" class="h-5 w-5" />
      </button>
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-40"
        aria-label="Next year"
        :disabled="year >= maxYear"
        @click="goYear(1)"
      >
        <MageIcon name="chevron-right" class="h-5 w-5" />
      </button>
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-50"
        aria-label="Refresh wrapped"
        :disabled="loading"
        @click="load"
      >
        <MageIcon name="refresh" class="h-5 w-5" :class="loading ? 'animate-spin' : ''" />
      </button>
    </div>

    <!-- Progress segments: one per reel screen, current one fills over ADVANCE_MS. -->
    <div class="flex shrink-0 gap-1 px-4 pb-2">
      <button
        v-for="(s, i) in STEPS"
        :key="s.name"
        type="button"
        class="group h-6 flex-1"
        :aria-label="`Go to ${s.label}`"
        @click.stop="go(i, true)"
      >
        <span class="relative block h-1 overflow-hidden rounded-full bg-surface-container">
          <span
            class="absolute inset-y-0 left-0 rounded-full bg-primary transition-none"
            :style="{
              width: i < step ? '100%' : i === step ? (autoAdvance ? `${progress * 100}%` : '100%') : '0%',
            }"
          />
        </span>
        <span class="sr-only">{{ s.label }}</span>
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3 pb-[var(--bottom-inset)]">
      <slot />
    </div>
  </div>
</template>
