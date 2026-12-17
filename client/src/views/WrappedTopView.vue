<script setup lang="ts">
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import WrappedReel from "../components/WrappedReel.vue";
import { fmtDuration, useWrapped } from "../composables/useWrapped";

/** Wrapped reel, screen 2 of 3: top tracks, artists, albums, genres, years, devices. */
const { report, loading, error, topList } = useWrapped();
</script>

<template>
  <WrappedReel :step="1" title="Your top fives">
    <div v-if="loading && !report" class="flex items-center justify-center py-12">
      <FeatherIcon name="refresh-cw" class="h-6 w-6 animate-spin text-on-surface-variant" />
    </div>

    <div v-else-if="error" class="flex flex-col items-center gap-2 py-12 text-center">
      <FeatherIcon name="alert-circle" class="h-6 w-6 text-on-surface-variant" />
      <p class="text-body-md text-on-surface-variant">Could not load the Wrapped report.</p>
    </div>

    <template v-else-if="report">
      <p class="mb-4 text-center text-headline-sm text-on-surface">What defined your year</p>

      <section v-if="report.top_tracks.length" class="mb-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">Top tracks</p>
        <ol class="flex flex-col gap-2">
          <li v-for="(t, i) in report.top_tracks.slice(0, 10)" :key="t.track_id" class="flex items-center gap-3">
            <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
            <div class="min-w-0 flex-1">
              <p class="truncate text-body-md text-on-surface">{{ t.title ?? `Track #${t.track_id}` }}</p>
              <p class="truncate text-body-sm text-on-surface-variant">{{ t.artist ?? "Unknown artist" }}</p>
            </div>
            <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(t.seconds) }} · {{ t.plays }} plays</span>
          </li>
        </ol>
      </section>

      <section v-if="report.top_artists.length" class="mb-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">Top artists</p>
        <ol class="flex flex-col gap-2">
          <li v-for="(a, i) in topList(report.top_artists, 5)" :key="a.key" class="flex items-center gap-3">
            <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
            <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ a.key }}</p>
            <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(a.seconds) }}</span>
          </li>
        </ol>
      </section>

      <section v-if="report.top_albums.length" class="mb-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">Top albums</p>
        <ol class="flex flex-col gap-2">
          <li v-for="(a, i) in topList(report.top_albums, 5)" :key="a.key" class="flex items-center gap-3">
            <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
            <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ a.key }}</p>
            <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(a.seconds) }}</span>
          </li>
        </ol>
      </section>

      <div class="mb-2 grid gap-2 sm:grid-cols-2">
        <section v-if="report.top_genres.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Top genres</p>
          <ol class="flex flex-col gap-2">
            <li v-for="(g, i) in topList(report.top_genres, 5)" :key="g.key" class="flex items-center gap-3">
              <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ g.key }}</p>
              <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ g.plays }} plays</span>
            </li>
          </ol>
        </section>
        <section v-if="report.top_years.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Top release years</p>
          <ol class="flex flex-col gap-2">
            <li v-for="(y, i) in topList(report.top_years, 5)" :key="y.key" class="flex items-center gap-3">
              <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ y.key }}</p>
              <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(y.seconds) }}</span>
            </li>
          </ol>
        </section>
      </div>

      <section v-if="report.devices.length" class="rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">Devices</p>
        <ol class="flex flex-col gap-2">
          <li v-for="d in report.devices" :key="d.key" class="flex items-center gap-3">
            <FeatherIcon name="cast" class="h-4 w-4 shrink-0 text-on-surface-variant" />
            <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ d.key }}</p>
            <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(d.seconds) }}</span>
          </li>
        </ol>
      </section>
    </template>
  </WrappedReel>
</template>
