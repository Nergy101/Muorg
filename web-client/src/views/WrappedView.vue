<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import MageIcon from "../components/MageIcon.vue";
import { fetchCombinedWrapped, type CombinedWrapped } from "../stores/wrappedLog";
import { useProfilesStore } from "../stores/profiles";
import type { WrappedEntityStat, WrappedReport } from "@shared/api";

/**
 * Year-end "Wrapped" reel. Data comes from fetchCombinedWrapped: the server's
 * /api/stats/wrapped report with this device's unsynced local events merged in,
 * or a local-only report when no server is reachable (Android local-only mode,
 * offline). The year is a route param so /wrapped/2026 deep-links.
 */

const router = useRouter();
const route = useRoute();
const profilesStore = useProfilesStore();

const MIN_YEAR = 1970;
const currentYear = new Date().getFullYear();
const MAX_YEAR = currentYear + 1;

const year = ref(clampYear(Number(route.params.year) || currentYear));

const data = ref<CombinedWrapped | null>(null);
const loading = ref(true);
const error = ref(false);

let fetchToken = 0;

async function load(): Promise<void> {
  const token = ++fetchToken;
  loading.value = true;
  error.value = false;
  try {
    data.value = await fetchCombinedWrapped(year.value, profilesStore.activeFilter);
  } catch {
    if (token === fetchToken) {
      error.value = true;
      data.value = null;
    }
  } finally {
    if (token === fetchToken) loading.value = false;
  }
}

watch(
  () => route.params.year,
  (p) => {
    const y = clampYear(Number(p) || currentYear);
    if (y !== year.value) year.value = y;
  },
);

watch(
  () => profilesStore.activeFilter,
  () => void load(),
);

function clampYear(y: number): number {
  if (!Number.isFinite(y)) return currentYear;
  return Math.min(MAX_YEAR, Math.max(MIN_YEAR, Math.floor(y)));
}

function goYear(delta: number): void {
  const y = clampYear(year.value + delta);
  if (y !== year.value) void router.push({ name: "wrapped", params: { year: y } });
}

watch(year, () => void load(), { immediate: true });

const report = computed<WrappedReport | null>(() => data.value?.report ?? null);
const isLocal = computed(() => data.value?.source === "local");

const sourceLine = computed(() => {
  if (!data.value) return "";
  if (data.value.source === "local") return "Local-only — no server reachable, built from this device's log";
  return data.value.pendingCount > 0
    ? `Includes ${data.value.pendingCount} unsynced event${data.value.pendingCount === 1 ? "" : "s"} from this device`
    : "Server report";
});

function fmtDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h >= 24) {
    const d = Math.floor(h / 24);
    return `${d}d ${h % 24}h`;
  }
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

function fmtDate(unix: number | null | undefined): string {
  if (unix == null) return "—";
  return new Date(unix * 1000).toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
}

const WEEKDAY_LABELS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/** Bar rows scaled against the busiest bucket. */
function barRows<T>(rows: T[], secs: (r: T) => number): { row: T; pct: number }[] {
  const max = Math.max(1, ...rows.map(secs));
  return rows.map((row) => ({ row, pct: Math.max(4, Math.round((secs(row) / max) * 100)) }));
}

const dailyBars = computed(() =>
  barRows(report.value?.daily ?? [], (r) => r.listening_secs),
);
const weeklyBars = computed(() =>
  barRows(report.value?.weekly ?? [], (r) => r.listening_secs),
);
const hourBars = computed(() => {
  const hours = report.value?.hours ?? [];
  const byHour = new Map(hours.map((h) => [h.hour, h]));
  return barRows(
    Array.from({ length: 24 }, (_, hour) => byHour.get(hour) ?? { hour, plays: 0, listening_secs: 0 }),
    (r) => r.listening_secs,
  );
});
const weekdayBars = computed(() => {
  const days = report.value?.weekdays ?? [];
  const byWd = new Map(days.map((d) => [d.weekday, d]));
  return barRows(
    Array.from({ length: 7 }, (_, weekday) => byWd.get(weekday) ?? { weekday, plays: 0, listening_secs: 0 }),
    (r) => r.listening_secs,
  );
});

/** 7×24 heat grid (rows = weekday, cols = hour), opacity by listening time. */
const heatmap = computed(() => {
  const cells = report.value?.heatmap ?? [];
  const byKey = new Map(cells.map((c) => [`${c.weekday}:${c.hour}`, c.listening_secs]));
  const max = Math.max(1, ...cells.map((c) => c.listening_secs));
  const grid: { weekday: number; cells: { hour: number; pct: number }[] }[] = [];
  for (let weekday = 0; weekday < 7; weekday++) {
    const row = [];
    for (let hour = 0; hour < 24; hour++) {
      const secs = byKey.get(`${weekday}:${hour}`) ?? 0;
      row.push({ hour, pct: secs > 0 ? Math.max(8, Math.round((secs / max) * 100)) : 0 });
    }
    grid.push({ weekday, cells: row });
  }
  return grid;
});

function topList(entries: WrappedEntityStat[] | undefined, n: number): WrappedEntityStat[] {
  return (entries ?? []).slice(0, n);
}
</script>

<template>
  <div class="absolute inset-0 flex flex-col overflow-hidden bg-background">
    <div class="flex h-14 shrink-0 items-center gap-1 px-2">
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
        <p class="truncate text-body-sm text-on-surface-variant">{{ sourceLine || "Your year in music" }}</p>
      </div>

      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-40"
        aria-label="Previous year"
        :disabled="year <= MIN_YEAR"
        @click="goYear(-1)"
      >
        <MageIcon name="chevron-left" class="h-5 w-5" />
      </button>
      <button
        type="button"
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-surface-container/70 disabled:opacity-40"
        aria-label="Next year"
        :disabled="year >= MAX_YEAR"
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

    <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-4 py-3 pb-[var(--bottom-inset)]">
      <div v-if="loading && !report" class="flex items-center justify-center py-12">
        <MageIcon name="refresh" class="h-7 w-7 animate-spin text-on-surface-variant" />
      </div>

      <div v-else-if="error" class="flex flex-col items-center gap-2 py-12 text-center">
        <MageIcon name="exclamation-circle" class="h-7 w-7 text-on-surface-variant" />
        <p class="text-body-md text-on-surface-variant">Could not load the Wrapped report.</p>
      </div>

      <template v-else-if="report">
        <!-- Local-only banner -->
        <div v-if="isLocal" class="flex items-center gap-2 rounded-2xl bg-surface-container px-4 py-3">
          <MageIcon name="wifi" class="h-5 w-5 shrink-0 text-on-surface-variant" />
          <p class="text-body-sm text-on-surface-variant">
            Local-only report from this device's log — top lists and discoveries need a server connection.
          </p>
        </div>

        <!-- Totals -->
        <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
          <div class="rounded-2xl bg-surface-container px-3 py-3 text-center">
            <p class="text-title-md tabular-nums text-on-surface">{{ report.totals.plays.toLocaleString() }}</p>
            <p class="text-label-sm text-on-surface-variant">Plays</p>
          </div>
          <div class="rounded-2xl bg-surface-container px-3 py-3 text-center">
            <p class="text-title-md tabular-nums text-on-surface">{{ fmtDuration(report.totals.listening_secs) }}</p>
            <p class="text-label-sm text-on-surface-variant">Listened</p>
          </div>
          <div class="rounded-2xl bg-surface-container px-3 py-3 text-center">
            <p class="text-title-md tabular-nums text-on-surface">{{ report.totals.distinct_tracks.toLocaleString() }}</p>
            <p class="text-label-sm text-on-surface-variant">Tracks</p>
          </div>
          <div class="rounded-2xl bg-surface-container px-3 py-3 text-center">
            <p class="text-title-md tabular-nums text-on-surface">{{ report.totals.distinct_artists.toLocaleString() }}</p>
            <p class="text-label-sm text-on-surface-variant">Artists</p>
          </div>
        </div>

        <!-- Top tracks -->
        <section v-if="report.top_tracks.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Top tracks</p>
          <ol class="flex flex-col gap-2">
            <li v-for="(t, i) in report.top_tracks.slice(0, 10)" :key="t.track_id" class="flex items-center gap-3">
              <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <div class="min-w-0 flex-1">
                <p class="truncate text-body-md text-on-surface">{{ t.title ?? `Track #${t.track_id}` }}</p>
                <p class="truncate text-body-sm text-on-surface-variant">{{ t.artist ?? "Unknown artist" }}</p>
              </div>
              <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(t.seconds) }}</span>
            </li>
          </ol>
        </section>

        <!-- Top artists / albums / genres / years -->
        <section v-if="report.top_artists.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Top artists</p>
          <ol class="flex flex-col gap-2">
            <li v-for="(a, i) in topList(report.top_artists, 5)" :key="a.key" class="flex items-center gap-3">
              <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ a.key }}</p>
              <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(a.seconds) }}</span>
            </li>
          </ol>
        </section>

        <section v-if="report.top_albums.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Top albums</p>
          <ol class="flex flex-col gap-2">
            <li v-for="(a, i) in topList(report.top_albums, 5)" :key="a.key" class="flex items-center gap-3">
              <span class="w-5 shrink-0 text-right text-body-sm tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ a.key }}</p>
              <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(a.seconds) }}</span>
            </li>
          </ol>
        </section>

        <div class="grid gap-2 sm:grid-cols-2">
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

        <!-- Devices -->
        <section v-if="report.devices.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Devices</p>
          <ol class="flex flex-col gap-2">
            <li v-for="d in report.devices" :key="d.key" class="flex items-center gap-3">
              <MageIcon name="screencast" class="h-4 w-4 shrink-0 text-on-surface-variant" />
              <p class="min-w-0 flex-1 truncate text-body-md text-on-surface">{{ d.key }}</p>
              <span class="shrink-0 text-body-sm tabular-nums text-on-surface-variant">{{ fmtDuration(d.seconds) }}</span>
            </li>
          </ol>
        </section>

        <!-- Discoveries + streak -->
        <div class="grid gap-2 sm:grid-cols-2">
          <section v-if="report.discoveries.track_count > 0" class="rounded-2xl bg-surface-container p-4">
            <p class="mb-1 text-label-lg text-on-surface-variant">First discoveries</p>
            <p class="mb-3 text-body-sm text-on-surface-variant">{{ report.discoveries.track_count }} new tracks</p>
            <div class="flex flex-wrap gap-1">
              <span
                v-for="a in report.discoveries.artists.slice(0, 8)"
                :key="a"
                class="rounded-full bg-surface px-2 py-0.5 text-label-sm text-on-surface"
              >{{ a }}</span>
            </div>
          </section>
          <section v-if="report.streak.longest_run_days > 0" class="rounded-2xl bg-surface-container p-4">
            <p class="mb-1 text-label-lg text-on-surface-variant">Streak</p>
            <p class="text-title-md tabular-nums text-on-surface">{{ report.streak.longest_run_days }} days</p>
            <p class="text-body-sm text-on-surface-variant">
              Best day: {{ fmtDate(report.streak.best_day_unix) }} ({{ fmtDuration(report.streak.best_day_secs) }})
            </p>
          </section>
        </div>

        <!-- Daily bars -->
        <section v-if="dailyBars.length" class="rounded-2xl bg-surface-container p-4">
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
        </section>

        <!-- Weekly bars -->
        <section v-if="weeklyBars.length" class="rounded-2xl bg-surface-container p-4">
          <p class="mb-3 text-label-lg text-on-surface-variant">Weekly listening</p>
          <div class="flex h-24 items-end gap-1">
            <div
              v-for="b in weeklyBars"
              :key="b.row.week_unix"
              class="min-w-0 flex-1 rounded-sm bg-primary/70"
              :style="{ height: `${b.pct}%` }"
              :title="`${fmtDate(b.row.week_unix)} — ${fmtDuration(b.row.listening_secs)}`"
            />
          </div>
        </section>

        <!-- Heatmap -->
        <section v-if="report.heatmap.length" class="rounded-2xl bg-surface-container p-4">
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

        <!-- Ratings + library activity -->
        <div class="grid gap-2 sm:grid-cols-2">
          <section v-if="report.ratings.events > 0" class="rounded-2xl bg-surface-container p-4">
            <p class="mb-3 text-label-lg text-on-surface-variant">Ratings</p>
            <div class="flex items-center gap-4">
              <span class="flex items-center gap-1 text-title-md text-on-surface">
                <MageIcon name="star-fill" class="h-5 w-5 text-primary" />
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
    </div>
  </div>
</template>
