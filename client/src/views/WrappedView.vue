<script setup lang="ts">
import { computed, ref, watch } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { fetchCombinedWrapped, type CombinedWrapped } from "../stores/wrappedLog";
import { back } from "../state/navigation";
import type { WrappedEntityStat, WrappedReport } from "@shared/api";

/**
 * Year-end "Wrapped" reel (desktop shell). Data comes from fetchCombinedWrapped:
 * the server's /api/stats/wrapped report with this device's unsynced local
 * events merged in, or a local-only report when no server is reachable.
 */

const MIN_YEAR = 1970;
const currentYear = new Date().getFullYear();
const MAX_YEAR = currentYear + 1;

const year = ref(currentYear);
const data = ref<CombinedWrapped | null>(null);
const loading = ref(true);
const error = ref(false);

let fetchToken = 0;

async function load(): Promise<void> {
  const token = ++fetchToken;
  loading.value = true;
  error.value = false;
  try {
    data.value = await fetchCombinedWrapped(year.value);
  } catch {
    if (token === fetchToken) {
      error.value = true;
      data.value = null;
    }
  } finally {
    if (token === fetchToken) loading.value = false;
  }
}

function clampYear(y: number): number {
  if (!Number.isFinite(y)) return currentYear;
  return Math.min(MAX_YEAR, Math.max(MIN_YEAR, Math.floor(y)));
}

function goYear(delta: number): void {
  const y = clampYear(year.value + delta);
  if (y !== year.value) {
    year.value = y;
    void load();
  }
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

const dailyBars = computed(() => barRows(report.value?.daily ?? [], (r) => r.listening_secs));
const weeklyBars = computed(() => barRows(report.value?.weekly ?? [], (r) => r.listening_secs));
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
  <div class="app-main-scroll">
    <div class="view-pad">
      <div class="mb-4 flex flex-wrap items-center gap-3">
        <button
          type="button"
          class="flex h-8 w-8 items-center justify-center rounded-full text-on-surface hover:bg-surface"
          aria-label="Back"
          @click="back()"
        >
          <FeatherIcon name="chevron-left" class="h-4 w-4" />
        </button>
        <h1 class="view-title">Wrapped {{ year }}</h1>
        <span class="view-subtitle">{{ sourceLine || "Your year in music" }}</span>
        <div class="ml-auto flex items-center gap-1">
          <button
            type="button"
            class="flex h-8 w-8 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface disabled:opacity-40"
            aria-label="Previous year"
            :disabled="year <= MIN_YEAR"
            @click="goYear(-1)"
          >
            <FeatherIcon name="chevron-left" class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="flex h-8 w-8 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface disabled:opacity-40"
            aria-label="Next year"
            :disabled="year >= MAX_YEAR"
            @click="goYear(1)"
          >
            <FeatherIcon name="chevron-right" class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="flex h-8 w-8 items-center justify-center rounded-full text-on-surface-variant hover:bg-surface disabled:opacity-50"
            aria-label="Refresh wrapped"
            :disabled="loading"
            @click="load"
          >
            <FeatherIcon name="refresh-cw" class="h-4 w-4" :class="loading ? 'animate-spin' : ''" />
          </button>
        </div>
      </div>

      <div v-if="loading && !report" class="flex items-center justify-center py-12">
        <FeatherIcon name="refresh-cw" class="h-6 w-6 animate-spin text-on-surface-variant" />
      </div>

      <div v-else-if="error" class="flex flex-col items-center gap-2 py-12 text-center">
        <FeatherIcon name="alert-circle" class="h-6 w-6 text-on-surface-variant" />
        <p class="text-sm text-on-surface-variant">Could not load the Wrapped report.</p>
      </div>

      <template v-else-if="report">
        <!-- Local-only banner -->
        <div v-if="isLocal" class="mb-4 flex items-center gap-2 rounded-2xl bg-surface px-4 py-3">
          <FeatherIcon name="wifi-off" class="h-4 w-4 shrink-0 text-on-surface-variant" />
          <p class="text-xs text-on-surface-variant">
            Local-only report from this device's log — top lists and discoveries need a server connection.
          </p>
        </div>

        <!-- Totals -->
        <div class="mb-6 grid gap-3" style="grid-template-columns: repeat(auto-fit, minmax(150px, 1fr))">
          <div
            v-for="card in [
              { label: 'Plays', value: report.totals.plays.toLocaleString(), icon: 'play' },
              { label: 'Listened', value: fmtDuration(report.totals.listening_secs), icon: 'clock' },
              { label: 'Tracks', value: report.totals.distinct_tracks.toLocaleString(), icon: 'music' },
              { label: 'Artists', value: report.totals.distinct_artists.toLocaleString(), icon: 'user' },
            ]"
            :key="card.label"
            class="rounded-2xl bg-surface p-4"
          >
            <div class="flex items-center gap-2">
              <FeatherIcon :name="card.icon" class="h-4 w-4 shrink-0 text-primary" />
              <div class="text-2xl font-bold tabular-nums text-on-surface">{{ card.value }}</div>
            </div>
            <div class="mt-0.5 text-xs text-on-surface-variant">{{ card.label }}</div>
          </div>
        </div>

        <!-- Top tracks -->
        <section v-if="report.top_tracks.length" class="mb-8 rounded-2xl bg-surface p-4">
          <h2 class="mb-3 flex items-center gap-2 text-[15px] font-bold text-on-background">
            <FeatherIcon name="music" class="h-4 w-4 text-primary" /> Top tracks
          </h2>
          <ol class="flex flex-col gap-2">
            <li v-for="(t, i) in report.top_tracks.slice(0, 10)" :key="t.track_id" class="flex items-center gap-3">
              <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <div class="min-w-0 flex-1">
                <p class="truncate text-sm text-on-surface">{{ t.title ?? `Track #${t.track_id}` }}</p>
                <p class="truncate text-xs text-on-surface-variant">{{ t.artist ?? "Unknown artist" }}</p>
              </div>
              <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(t.seconds) }}</span>
            </li>
          </ol>
        </section>

        <!-- Top artists / albums -->
        <div class="mb-8 grid gap-3 lg:grid-cols-2">
          <section v-if="report.top_artists.length" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 flex items-center gap-2 text-[15px] font-bold text-on-background">
              <FeatherIcon name="user" class="h-4 w-4 text-primary" /> Top artists
            </h2>
            <ol class="flex flex-col gap-2">
              <li v-for="(a, i) in topList(report.top_artists, 5)" :key="a.key" class="flex items-center gap-3">
                <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
                <p class="min-w-0 flex-1 truncate text-sm text-on-surface">{{ a.key }}</p>
                <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(a.seconds) }}</span>
              </li>
            </ol>
          </section>
          <section v-if="report.top_albums.length" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 flex items-center gap-2 text-[15px] font-bold text-on-background">
              <FeatherIcon name="disc" class="h-4 w-4 text-primary" /> Top albums
            </h2>
            <ol class="flex flex-col gap-2">
              <li v-for="(a, i) in topList(report.top_albums, 5)" :key="a.key" class="flex items-center gap-3">
                <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
                <p class="min-w-0 flex-1 truncate text-sm text-on-surface">{{ a.key }}</p>
                <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(a.seconds) }}</span>
              </li>
            </ol>
          </section>
        </div>

        <div class="mb-8 grid gap-3 lg:grid-cols-2">
          <section v-if="report.top_genres.length" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 text-[15px] font-bold text-on-background">Top genres</h2>
            <ol class="flex flex-col gap-2">
              <li v-for="(g, i) in topList(report.top_genres, 5)" :key="g.key" class="flex items-center gap-3">
                <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
                <p class="min-w-0 flex-1 truncate text-sm text-on-surface">{{ g.key }}</p>
                <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ g.plays }} plays</span>
              </li>
            </ol>
          </section>
          <section v-if="report.top_years.length" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 text-[15px] font-bold text-on-background">Top release years</h2>
            <ol class="flex flex-col gap-2">
              <li v-for="(y, i) in topList(report.top_years, 5)" :key="y.key" class="flex items-center gap-3">
                <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
                <p class="min-w-0 flex-1 truncate text-sm text-on-surface">{{ y.key }}</p>
                <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(y.seconds) }}</span>
              </li>
            </ol>
          </section>
        </div>

        <!-- Devices -->
        <section v-if="report.devices.length" class="mb-8 rounded-2xl bg-surface p-4">
          <h2 class="mb-3 text-[15px] font-bold text-on-background">Devices</h2>
          <ol class="flex flex-col gap-2">
            <li v-for="d in report.devices" :key="d.key" class="flex items-center gap-3">
              <FeatherIcon name="cast" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
              <p class="min-w-0 flex-1 truncate text-sm text-on-surface">{{ d.key }}</p>
              <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(d.seconds) }}</span>
            </li>
          </ol>
        </section>

        <!-- Discoveries + streak -->
        <div class="mb-8 grid gap-3 lg:grid-cols-2">
          <section v-if="report.discoveries.track_count > 0" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-1 text-[15px] font-bold text-on-background">First discoveries</h2>
            <p class="mb-3 text-xs text-on-surface-variant">{{ report.discoveries.track_count }} new tracks</p>
            <div class="flex flex-wrap gap-1">
              <span
                v-for="a in report.discoveries.artists.slice(0, 8)"
                :key="a"
                class="rounded-full bg-background px-2 py-0.5 text-[11px] text-on-surface"
              >{{ a }}</span>
            </div>
          </section>
          <section v-if="report.streak.longest_run_days > 0" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-1 text-[15px] font-bold text-on-background">Streak</h2>
            <p class="text-2xl font-bold tabular-nums text-on-surface">{{ report.streak.longest_run_days }} days</p>
            <p class="text-xs text-on-surface-variant">
              Best day: {{ fmtDate(report.streak.best_day_unix) }} ({{ fmtDuration(report.streak.best_day_secs) }})
            </p>
          </section>
        </div>

        <!-- Daily + weekly bars -->
        <section v-if="dailyBars.length" class="mb-8 rounded-2xl bg-surface p-4">
          <h2 class="mb-3 text-[15px] font-bold text-on-background">Daily listening</h2>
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

        <section v-if="weeklyBars.length" class="mb-8 rounded-2xl bg-surface p-4">
          <h2 class="mb-3 text-[15px] font-bold text-on-background">Weekly listening</h2>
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
        <section v-if="report.heatmap.length" class="mb-8 rounded-2xl bg-surface p-4">
          <h2 class="mb-3 text-[15px] font-bold text-on-background">When you listen</h2>
          <div class="overflow-x-auto">
            <div class="flex min-w-[560px] gap-1">
              <div class="flex w-8 shrink-0 flex-col justify-between py-1">
                <span v-for="d in 7" :key="d" class="text-[10px] leading-4 text-on-surface-variant">{{ WEEKDAY_LABELS[d - 1] }}</span>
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
            <div class="mt-1 flex justify-between text-[10px] text-on-surface-variant">
              <span>0:00</span><span>6:00</span><span>12:00</span><span>18:00</span><span>23:00</span>
            </div>
          </div>
        </section>

        <!-- Hours + weekdays -->
        <div class="mb-8 grid gap-3 lg:grid-cols-2">
          <section class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 text-[15px] font-bold text-on-background">By hour of day</h2>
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
          <section class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 text-[15px] font-bold text-on-background">By weekday</h2>
            <div class="flex h-20 items-stretch gap-1">
              <div
                v-for="b in weekdayBars"
                :key="b.row.weekday"
                class="flex h-full min-w-0 flex-1 flex-col justify-end gap-1"
              >
                <div class="w-full rounded-sm bg-primary/70" :style="{ height: `${b.pct}%` }" />
                <span class="text-center text-[10px] text-on-surface-variant">{{ WEEKDAY_LABELS[b.row.weekday] }}</span>
              </div>
            </div>
          </section>
        </div>

        <!-- Ratings + library activity -->
        <div class="grid gap-3 lg:grid-cols-2">
          <section v-if="report.ratings.events > 0" class="rounded-2xl bg-surface p-4">
            <h2 class="mb-3 text-[15px] font-bold text-on-background">Ratings</h2>
            <div class="flex items-center gap-4">
              <span class="flex items-center gap-1 text-lg font-bold text-on-surface">
                <FeatherIcon name="star" class="h-4 w-4 text-primary" />
                <span class="tabular-nums">{{ report.ratings.average_rating?.toFixed(1) ?? "—" }}</span>
              </span>
              <p class="text-xs text-on-surface-variant">
                {{ report.ratings.events }} rating{{ report.ratings.events === 1 ? "" : "s" }},
                {{ report.ratings.five_stars }} five-star
              </p>
            </div>
          </section>
          <section
            v-if="report.playlists_created > 0 || report.songs_added_to_playlists > 0 || report.tracks_added_to_library > 0"
            class="rounded-2xl bg-surface p-4"
          >
            <h2 class="mb-3 text-[15px] font-bold text-on-background">Library activity</h2>
            <div class="flex flex-wrap gap-x-4 gap-y-1 text-xs text-on-surface">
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
