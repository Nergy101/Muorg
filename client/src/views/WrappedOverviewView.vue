<script setup lang="ts">
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import WrappedReel from "../components/WrappedReel.vue";
import { MONTH_LABELS, fmtDate, fmtDuration, useWrapped } from "../composables/useWrapped";

/** Wrapped reel, screen 1 of 3: the headline numbers for the year. */
const { report, loading, error, isLocal, monthlyBars } = useWrapped();
</script>

<template>
  <WrappedReel :step="0" title="Your year in numbers">
    <div v-if="loading && !report" class="flex items-center justify-center py-12">
      <FeatherIcon name="refresh-cw" class="h-6 w-6 animate-spin text-on-surface-variant" />
    </div>

    <div v-else-if="error" class="flex flex-col items-center gap-2 py-12 text-center">
      <FeatherIcon name="alert-circle" class="h-6 w-6 text-on-surface-variant" />
      <p class="text-body-md text-on-surface-variant">Could not load the Wrapped report.</p>
    </div>

    <template v-else-if="report">
      <div v-if="isLocal" class="mb-4 flex items-center gap-2 rounded-2xl bg-surface-container px-4 py-3">
        <FeatherIcon name="wifi-off" class="h-4 w-4 shrink-0 text-on-surface-variant" />
        <p class="text-body-sm text-on-surface-variant">
          Local-only report from this device's log — top lists and discoveries need a server connection.
        </p>
      </div>

      <p class="mb-4 text-center text-headline-sm text-on-surface">Your year in numbers</p>

      <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
        <div class="rounded-2xl bg-surface-container px-3 py-4 text-center">
          <p class="text-headline-md tabular-nums text-on-surface">{{ report.totals.plays.toLocaleString() }}</p>
          <p class="text-label-sm text-on-surface-variant">Plays</p>
        </div>
        <div class="rounded-2xl bg-surface-container px-3 py-4 text-center">
          <p class="text-headline-md tabular-nums text-on-surface">{{ fmtDuration(report.totals.listening_secs) }}</p>
          <p class="text-label-sm text-on-surface-variant">Listened</p>
        </div>
        <div class="rounded-2xl bg-surface-container px-3 py-4 text-center">
          <p class="text-headline-md tabular-nums text-on-surface">{{ report.totals.distinct_tracks.toLocaleString() }}</p>
          <p class="text-label-sm text-on-surface-variant">Tracks</p>
        </div>
        <div class="rounded-2xl bg-surface-container px-3 py-4 text-center">
          <p class="text-headline-md tabular-nums text-on-surface">{{ report.totals.distinct_artists.toLocaleString() }}</p>
          <p class="text-label-sm text-on-surface-variant">Artists</p>
        </div>
      </div>

      <!-- Monthly listening -->
      <section v-if="report.daily.length" class="mt-2 rounded-2xl bg-surface-container p-4">
        <p class="mb-3 text-label-lg text-on-surface-variant">Listening by month</p>
        <div class="flex h-20 items-stretch gap-1">
          <div
            v-for="b in monthlyBars"
            :key="b.row.month"
            class="flex h-full min-w-0 flex-1 flex-col justify-end gap-1"
          >
            <div
              class="w-full rounded-sm bg-primary/70"
              :style="{ height: `${b.pct}%` }"
              :title="`${MONTH_LABELS[b.row.month]} — ${fmtDuration(b.row.listening_secs)}`"
            />
            <span class="text-center text-[9px] leading-3 text-on-surface-variant">{{ MONTH_LABELS[b.row.month][0] }}</span>
          </div>
        </div>
      </section>

      <div class="mt-2 grid gap-2 sm:grid-cols-2">
        <section v-if="report.streak.longest_run_days > 0" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-1 text-label-lg text-on-surface-variant">Longest streak</p>
          <p class="text-title-lg tabular-nums text-on-surface">{{ report.streak.longest_run_days }} days</p>
          <p class="text-body-sm text-on-surface-variant">
            Best day: {{ fmtDate(report.streak.best_day_unix) }} ({{ fmtDuration(report.streak.best_day_secs) }})
          </p>
        </section>
        <section v-if="report.discoveries.track_count > 0" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-1 text-label-lg text-on-surface-variant">First discoveries</p>
          <p class="mb-3 text-body-sm text-on-surface-variant">
            {{ report.discoveries.track_count }} new track{{ report.discoveries.track_count === 1 ? "" : "s" }}
            · {{ report.discoveries.artists.length }} new artist{{ report.discoveries.artists.length === 1 ? "" : "s" }}
          </p>
          <div class="flex flex-wrap gap-1">
            <span
              v-for="a in report.discoveries.artists.slice(0, 8)"
              :key="a"
              class="rounded-full bg-surface px-2 py-0.5 text-label-sm text-on-surface"
            >{{ a }}</span>
          </div>
        </section>
        <section v-if="report.ratings.events > 0" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Ratings</p>
          <div class="flex items-center gap-4">
            <span class="flex items-center gap-1 text-title-lg text-on-surface">
              <FeatherIcon name="star" class="h-5 w-5 text-primary" />
              <span class="tabular-nums">{{ report.ratings.average_rating?.toFixed(1) ?? "—" }}</span>
            </span>
            <p class="text-body-sm text-on-surface-variant">
              {{ report.ratings.events }} rating{{ report.ratings.events === 1 ? "" : "s" }},
              {{ report.ratings.five_stars }} five-star
            </p>
          </div>
        </section>
        <section
          v-if="report.playlists_created > 0 || report.songs_added_to_playlists > 0 || report.tracks_added_to_library > 0"
          class="rounded-2xl bg-surface-container p-4"
        >
          <p class="mb-3 text-label-lg text-on-surface-variant">Library activity</p>
          <div class="flex flex-wrap gap-x-4 gap-y-1 text-body-sm text-on-surface">
            <span v-if="report.tracks_added_to_library > 0">{{ report.tracks_added_to_library }} added to library</span>
            <span v-if="report.playlists_created > 0">{{ report.playlists_created }} playlists created</span>
            <span v-if="report.songs_added_to_playlists > 0">{{ report.songs_added_to_playlists }} songs added to playlists</span>
          </div>
        </section>
      </div>
    </template>
  </WrappedReel>
</template>
