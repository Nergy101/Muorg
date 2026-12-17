<script setup lang="ts">
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import WrappedReel from "../components/WrappedReel.vue";
import { WEEKDAY_LABELS, fmtDate, fmtDuration, useWrapped } from "../composables/useWrapped";

/** Wrapped reel, screen 3 of 3: when you listened — week strip, heatmap, hour/weekday bars. */
const { report, loading, error, dailyBars, weeklyBars, hourBars, weekdayBars, heatmap } = useWrapped();
</script>

<template>
  <WrappedReel :step="2" title="When you listened">
    <div v-if="loading && !report" class="flex items-center justify-center py-12">
      <FeatherIcon name="refresh-cw" class="h-6 w-6 animate-spin text-on-surface-variant" />
    </div>

    <div v-else-if="error" class="flex flex-col items-center gap-2 py-12 text-center">
      <FeatherIcon name="alert-circle" class="h-6 w-6 text-on-surface-variant" />
      <p class="text-body-md text-on-surface-variant">Could not load the Wrapped report.</p>
    </div>

    <template v-else-if="report">
      <p class="mb-4 text-center text-headline-sm text-on-surface">Your year on repeat</p>

      <!-- Week strip: one column per week of the year, height = listening time. -->
      <section v-if="weeklyBars.length" class="mb-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">The year, week by week</p>
        <div class="flex h-24 items-end gap-px overflow-x-auto">
          <div
            v-for="b in weeklyBars"
            :key="b.row.week_unix"
            class="min-w-[3px] flex-1 rounded-sm bg-primary/70"
            :style="{ height: `${b.pct}%` }"
            :title="`Week of ${fmtDate(b.row.week_unix)} — ${fmtDuration(b.row.listening_secs)}`"
          />
        </div>
        <div class="flex gap-px overflow-x-auto" aria-hidden="true">
          <span
            v-for="b in weeklyBars"
            :key="`lbl-${b.row.week_unix}`"
            class="relative min-w-[3px] flex-1 text-[9px] leading-3 text-on-surface-variant"
          >
            <span v-if="b.monthLabel" class="absolute left-0 top-0 whitespace-nowrap">{{ b.monthLabel }}</span>
          </span>
        </div>
      </section>

      <!-- Daily bars -->
      <section v-if="dailyBars.length" class="mb-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">Daily listening</p>
        <div class="flex h-24 items-end gap-px overflow-hidden">
          <div
            v-for="b in dailyBars"
            :key="b.row.day_unix"
            class="min-w-0 flex-1 rounded-sm bg-primary/70"
            :style="{ height: `${b.pct}%` }"
            :title="`${fmtDate(b.row.day_unix)} — ${fmtDuration(b.row.listening_secs)}`"
          />
        </div>
        <div class="flex gap-px overflow-hidden" aria-hidden="true">
          <span
            v-for="b in dailyBars"
            :key="`lbl-${b.row.day_unix}`"
            class="relative min-w-0 flex-1 text-[9px] leading-3 text-on-surface-variant"
          >
            <span v-if="b.monthLabel" class="absolute left-0 top-0 whitespace-nowrap">{{ b.monthLabel }}</span>
          </span>
        </div>
      </section>

      <!-- Weekday × hour heatmap -->
      <section v-if="report.heatmap.length" class="mb-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">When you listen</p>
        <div class="overflow-x-auto">
          <div class="flex min-w-[560px] gap-1">
            <div class="flex w-8 shrink-0 flex-col justify-between py-1">
              <span v-for="d in 7" :key="d" class="text-label-sm leading-4 text-on-surface-variant">{{ WEEKDAY_LABELS[d - 1] }}</span>
            </div>
            <div class="flex flex-1 gap-px">
              <div v-for="col in 24" :key="col" class="flex flex-1 flex-col gap-px">
                <div
                  v-for="row in heatmap"
                  :key="row.weekday"
                  class="aspect-square w-full rounded-[2px] bg-primary"
                  :style="{ opacity: row.cells[col - 1].pct / 100 }"
                  :title="`${WEEKDAY_LABELS[row.weekday]} ${col - 1}:00`"
                />
              </div>
            </div>
          </div>
          <div class="mt-1 flex justify-between text-label-sm text-on-surface-variant">
            <span>0:00</span><span>6:00</span><span>12:00</span><span>18:00</span><span>23:00</span>
          </div>
        </div>
      </section>

      <!-- Hours + weekdays -->
      <div class="grid gap-2 lg:grid-cols-2">
        <section class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">By hour of day</p>
          <div class="flex h-20 items-end gap-px">
            <div
              v-for="b in hourBars"
              :key="b.row.hour"
              class="min-w-0 flex-1 rounded-sm bg-primary/70"
              :style="{ height: `${b.pct}%` }"
              :title="`${b.row.hour}:00 — ${fmtDuration(b.row.listening_secs)}`"
            />
          </div>
          <div class="flex gap-px" aria-hidden="true">
            <span
              v-for="b in hourBars"
              :key="`lbl-${b.row.hour}`"
              class="min-w-0 flex-1 text-center text-[9px] leading-3 tabular-nums text-on-surface-variant"
            >{{ b.row.hour }}</span>
          </div>
        </section>
        <section class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">By weekday</p>
          <div class="flex h-20 items-stretch gap-1">
            <div
              v-for="b in weekdayBars"
              :key="b.row.weekday"
              class="flex h-full min-w-0 flex-1 flex-col justify-end gap-1"
            >
              <div class="w-full rounded-sm bg-primary/70" :style="{ height: `${b.pct}%` }" />
              <span class="text-center text-label-sm text-on-surface-variant">{{ WEEKDAY_LABELS[b.row.weekday] }}</span>
            </div>
          </div>
        </section>
      </div>
    </template>
  </WrappedReel>
</template>
