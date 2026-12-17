<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { storeToRefs } from "pinia";
import PrettySelect from "../components/shared/PrettySelect.vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { useCatalogStore } from "../stores/catalog";
import { useSettingsStore } from "../stores/settings";
import { api, getOnlineServerUrl } from "../api/client";
import { getStats, type LibraryStats } from "../api/catalog";
import { navigate } from "../state/navigation";
import { albumIdentityKey } from "@shared/utils/albumIdentity";
import type { ListeningSummary, TopAlbumStat, TopArtistStat, TopTrackStat } from "@shared/api";

const store = useCatalogStore();
const { tracks } = storeToRefs(store);
const settingsStore = useSettingsStore();

const stats = ref<LibraryStats | null>(null);

/** Which backend the stats below come from — local sidecar or online server. */
const backendLabel = computed(() =>
  settingsStore.backendMode === "local" ? "Local sidecar" : `Online · ${getOnlineServerUrl() || "—"}`,
);
const backendIcon = computed(() => (settingsStore.backendMode === "local" ? "server" : "globe"));

async function loadStats() {
  try {
    stats.value = await getStats();
  } catch {
    stats.value = null;
  }
}
onMounted(loadStats);
// Switching local/online swaps the data source — reload everything shown here.
watch(() => settingsStore.backendMode, () => {
  void loadStats();
  void loadListening();
  coverUrls.value = {};
  coverTrackIds.value = {};
});

function fmtDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : `${m}m`;
}

// ── Listening section (web-client Statistics page) ─────────────────────────
const days = ref(30);
const RANGES = [
  { value: "7", label: "Last 7 days" },
  { value: "30", label: "Last 30 days" },
  { value: "90", label: "Last 90 days" },
];
const summary = ref<ListeningSummary | null>(null);
const topTracks = ref<TopTrackStat[]>([]);
const topArtists = ref<TopArtistStat[]>([]);
const topAlbums = ref<TopAlbumStat[]>([]);

async function loadListening() {
  const d = days.value;
  try {
    const [s, t, ar, al] = await Promise.all([
      api.getListeningSummary(d),
      api.getTopTracksByTime(10, d),
      api.getTopArtistsByTime(10, d),
      api.getTopAlbumsByTime(10, d),
    ]);
    summary.value = s;
    topTracks.value = t;
    topArtists.value = ar;
    topAlbums.value = al;
  } catch {
    // server without play history: leave empty
  }
}
onMounted(loadListening);
watch(days, loadListening);

// ── Cover thumbnails for the top lists ──────────────────────────────────────
// Covers are only served per track id, so artist/album rows resolve a
// representative track via search first. Object URLs are cached per key.
const coverUrls = ref<Record<string, string>>({});
const coverTrackIds = ref<Record<string, number>>({});

async function resolveCoverTrackId(key: string, trackId: number | undefined, query: string): Promise<void> {
  if (trackId != null) {
    coverTrackIds.value[key] = trackId;
    return;
  }
  if (coverTrackIds.value[key] != null) return;
  try {
    const hits = await api.searchTracks(query);
    const first = hits.find((h) => h.id != null);
    if (first?.id != null) coverTrackIds.value[key] = first.id;
  } catch { /* offline */ }
}

async function loadCovers() {
  const jobs: Promise<void>[] = [];
  for (const t of topTracks.value) jobs.push(resolveCoverTrackId(`t:${t.track_id}`, t.track_id, t.title ?? ""));
  for (const a of topAlbums.value) jobs.push(resolveCoverTrackId(`al:${a.album}`, undefined, `${a.album} ${a.album_artist}`.trim()));
  for (const a of topArtists.value) jobs.push(resolveCoverTrackId(`ar:${a.artist}`, undefined, a.artist));
  await Promise.all(jobs);
  const fetches: Promise<void>[] = [];
  for (const [key, id] of Object.entries(coverTrackIds.value)) {
    if (coverUrls.value[key]) continue;
    fetches.push(
      api.getCoverBlob(id, 96).then((blob) => {
        coverUrls.value = { ...coverUrls.value, [key]: URL.createObjectURL(blob) };
      }).catch(() => { /* no cover for this track */ }),
    );
  }
  await Promise.all(fetches);
}
watch([topTracks, topArtists, topAlbums], () => void loadCovers(), { deep: true });

// ── Click actions on the top lists ──────────────────────────────────────────
function playTopTrack(t: TopTrackStat) {
  if (t.track_id == null) return;
  store.setQueueFromContext([t.track_id]);
  store.setSelection([t.track_id]);
  store.setPlayRequestTrackId(t.track_id);
}
function openTopArtist(a: TopArtistStat) {
  if (a.artist) navigate({ name: "artist", key: a.artist });
}
function openTopAlbum(a: TopAlbumStat) {
  navigate({ name: "album", key: albumIdentityKey(a.album, a.album_artist) });
}

// ── Listening insights (from the raw play timeline) ─────────────────────────
const timeline = ref<{ played_at: number; listening_secs: number }[]>([]);
const timelineFailed = ref(false);
async function loadTimeline() {
  try {
    timeline.value = await api.getPlayTimeline(days.value);
    timelineFailed.value = false;
  } catch {
    timeline.value = [];
    timelineFailed.value = true;
  }
}
onMounted(loadTimeline);
watch(days, loadTimeline);

const dayKey = (d: Date) => `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;

/** 7×24 weekday×hour play-count grid (0=Sunday). */
const heatmap = computed(() => {
  const g = Array.from({ length: 7 }, () => Array(24).fill(0));
  for (const e of timeline.value) {
    const d = new Date(e.played_at * 1000);
    g[d.getDay()][d.getHours()] += 1;
  }
  return g;
});
const heatMax = computed(() => Math.max(1, ...heatmap.value.flat()));
const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

const streak = computed(() => {
  const daySet = new Set(timeline.value.map((e) => dayKey(new Date(e.played_at * 1000))));
  if (!daySet.size) return { longest: 0, current: 0 };
  const sorted = [...daySet].map((s) => new Date(s)).sort((a, b) => a.getTime() - b.getTime());
  let longest = 1, cur = 1;
  for (let i = 1; i < sorted.length; i++) {
    const diffDays = Math.round((sorted[i].getTime() - sorted[i - 1].getTime()) / 86400000);
    cur = diffDays === 1 ? cur + 1 : 1;
    longest = Math.max(longest, cur);
  }
  let current = 0;
  for (let t = new Date(); ; t.setDate(t.getDate() - 1)) {
    if (daySet.has(dayKey(t))) current++;
    else break;
  }
  return { longest, current };
});

/** Sessions = plays separated by more than 30 min of silence. */
const sessionStats = computed(() => {
  const evs = [...timeline.value].sort((a, b) => a.played_at - b.played_at);
  if (!evs.length) return { count: 0, avgMin: 0, longestMin: 0 };
  let count = 0, totalSecs = 0, longestSecs = 0, start = evs[0].played_at, last = evs[0].played_at;
  const close = (end: number) => {
    count++;
    totalSecs += end - start;
    longestSecs = Math.max(longestSecs, end - start);
  };
  for (let i = 1; i < evs.length; i++) {
    if (evs[i].played_at - last > 1800) {
      close(last);
      start = evs[i].played_at;
    }
    last = evs[i].played_at;
  }
  close(last);
  return { count, avgMin: Math.round(totalSecs / 60 / count), longestMin: Math.round(longestSecs / 60) };
});

const weekendSplit = computed(() => {
  let we = 0, wd = 0;
  for (const e of timeline.value) {
    const day = new Date(e.played_at * 1000).getDay();
    if (day === 0 || day === 6) we += e.listening_secs;
    else wd += e.listening_secs;
  }
  const total = we + wd;
  const weekendPct = total ? Math.round((we / total) * 100) : 0;
  return { weekendPct, weekdayPct: 100 - weekendPct, weekendMin: Math.round(we / 60), weekdayMin: Math.round(wd / 60) };
});

// ── Daily listening time for the selected window (line chart) ──────────────
const dayTotals = computed(() => {
  const map = new Map<string, number>();
  for (const e of timeline.value) {
    const d = new Date(e.played_at * 1000);
    const k = dayKey(d);
    map.set(k, (map.get(k) ?? 0) + e.listening_secs);
  }
  // Fill the whole window so the x-axis spans all days, not just played ones.
  const out: { key: string; secs: number }[] = [];
  const end = new Date();
  for (let i = days.value - 1; i >= 0; i--) {
    const d = new Date(end);
    d.setDate(d.getDate() - i);
    const k = dayKey(d);
    out.push({ key: k, secs: map.get(k) ?? 0 });
  }
  return out;
});
const DAY_W = 600, DAY_H = 170, DAY_PAD_L = 34, DAY_PAD_R = 8, DAY_PAD_T = 8, DAY_PAD_B = 20;
const dayMax = computed(() => Math.max(1, ...dayTotals.value.map((d) => d.secs)));
const dayPointX = (i: number) =>
  DAY_PAD_L + (dayTotals.value.length > 1 ? i * ((DAY_W - DAY_PAD_L - DAY_PAD_R) / (dayTotals.value.length - 1)) : 0);
const dayPointY = (secs: number) =>
  DAY_PAD_T + (1 - secs / dayMax.value) * (DAY_H - DAY_PAD_T - DAY_PAD_B);
const dayPoints = computed(() => {
  const rows = dayTotals.value;
  if (!rows.length) return "";
  return rows.map((r, i) => `${dayPointX(i).toFixed(1)},${dayPointY(r.secs).toFixed(1)}`).join(" ");
});
/** Index of the hovered data point (drives the point highlight + label). */
const hoveredDayPoint = ref<number | null>(null);
const dayYTicks = computed(() => {
  const maxH = dayMax.value / 3600;
  return [0, 0.5, 1].map((f) => Math.round(maxH * f * 10) / 10);
});
const dayY = (hours: number) =>
  DAY_PAD_T + (1 - hours / (dayMax.value / 3600)) * (DAY_H - DAY_PAD_T - DAY_PAD_B);
const dayXTicks = computed(() => {
  const rows = dayTotals.value;
  if (!rows.length) return [];
  const step = Math.max(1, Math.ceil(rows.length / 6));
  return rows.filter((_, i) => i % step === 0).map((r) => r.key);
});
const dayTickX = (key: string) => {
  const rows = dayTotals.value;
  const i = rows.findIndex((r) => r.key === key);
  if (i < 0) return DAY_W / 2;
  const step = rows.length > 1 ? (DAY_W - DAY_PAD_L - DAY_PAD_R) / (rows.length - 1) : 0;
  return DAY_PAD_L + i * step;
};
const fmtDay = (key: string) => {
  const d = new Date(key);
  return `${d.getMonth() + 1}/${d.getDate()}`;
};

// ── Library insights (from the catalog tracks) ──────────────────────────────
const ratingStats = computed(() => {
  const rated = tracks.value.filter((t) => t.rating != null);
  const dist = [0, 0, 0, 0, 0, 0];
  for (const t of rated) dist[t.rating!]++;
  const byArtist = new Map<string, { sum: number; n: number }>();
  for (const t of rated) {
    const a = t.artist ?? "Unknown Artist";
    const e = byArtist.get(a) ?? { sum: 0, n: 0 };
    e.sum += t.rating!;
    e.n++;
    byArtist.set(a, e);
  }
  const top = [...byArtist.entries()]
    .filter(([, v]) => v.n >= 3)
    .map(([artist, v]) => ({ artist, avg: v.sum / v.n, n: v.n }))
    .sort((a, b) => b.avg - a.avg || b.n - a.n)
    .slice(0, 5);
  return {
    total: tracks.value.length,
    rated: rated.length,
    pct: tracks.value.length ? Math.round((rated.length / tracks.value.length) * 100) : 0,
    dist,
    top,
  };
});

// ── All-time cumulative listening time ──────────────────────────────────────
// 100-year window ≈ all play history; cumulative sum climbs forever.
const allTimeEvents = ref<{ played_at: number; listening_secs: number }[]>([]);
onMounted(async () => {
  try {
    allTimeEvents.value = await api.getPlayTimeline(36500);
  } catch {
    allTimeEvents.value = [];
  }
});

const CUM_W = 600, CUM_H = 210, CUM_PAD_L = 40, CUM_PAD_R = 8, CUM_PAD_T = 8, CUM_PAD_B = 20;
const cumRows = computed(() => {
  const evs = [...allTimeEvents.value].sort((a, b) => a.played_at - b.played_at);
  if (!evs.length) return [] as { x: number; y: number; label: string }[];
  const t0 = evs[0].played_at, t1 = evs[evs.length - 1].played_at;
  const span = Math.max(1, t1 - t0);
  let total = 0;
  const maxTotal = evs.reduce((s, e) => s + e.listening_secs, 0);
  const plotW = CUM_W - CUM_PAD_L - CUM_PAD_R, plotH = CUM_H - CUM_PAD_T - CUM_PAD_B;
  return evs.map((e) => {
    total += e.listening_secs;
    const x = CUM_PAD_L + ((e.played_at - t0) / span) * plotW;
    const y = CUM_PAD_T + (1 - total / Math.max(1, maxTotal)) * plotH;
    return {
      x,
      y,
      label: `${new Date(e.played_at * 1000).toLocaleDateString()}: ${Math.round(total / 3600)}h`,
    };
  });
});
const cumPoints = computed(() => cumRows.value.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" "));
/** Dots are sampled down so a huge play history doesn't create thousands of DOM nodes. */
const cumDots = computed(() => {
  const rows = cumRows.value;
  if (rows.length <= 120) return rows.map((p, i) => ({ ...p, i }));
  const step = rows.length / 120;
  const out: { x: number; y: number; label: string; i: number }[] = [];
  for (let k = 0; k < 120; k++) out.push({ ...rows[Math.floor(k * step)], i: Math.floor(k * step) });
  return out;
});
/** Index of the hovered data point (drives the point highlight + label). */
const hoveredCumPoint = ref<number | null>(null);
const cumTotalHours = computed(() =>
  Math.round(allTimeEvents.value.reduce((s, e) => s + e.listening_secs, 0) / 3600),
);
const cumYTicks = computed(() => {
  const max = Math.max(1, allTimeEvents.value.reduce((s, e) => s + e.listening_secs, 0) / 3600);
  return [0, 0.25, 0.5, 0.75, 1].map((f) => Math.round(max * f));
});
const cumY = (hours: number) => {
  const max = Math.max(1, allTimeEvents.value.reduce((s, e) => s + e.listening_secs, 0) / 3600);
  return CUM_PAD_T + (1 - hours / max) * (CUM_H - CUM_PAD_T - CUM_PAD_B);
};
const cumXTicks = computed(() => {
  const evs = allTimeEvents.value;
  if (!evs.length) return [];
  const t0 = evs[0].played_at, t1 = evs[evs.length - 1].played_at;
  const y0 = new Date(t0 * 1000).getFullYear(), y1 = new Date(t1 * 1000).getFullYear();
  const ticks: number[] = [];
  for (let y = y0; y <= y1; y++) ticks.push(y);
  return ticks;
});
const cumTickX = (year: number) => {
  const evs = allTimeEvents.value;
  if (!evs.length) return CUM_W / 2;
  const t0 = evs[0].played_at, t1 = evs[evs.length - 1].played_at;
  const span = Math.max(1, t1 - t0);
  const t = Date.UTC(year, 0, 1) / 1000;
  return CUM_PAD_L + Math.min(1, Math.max(0, (t - t0) / span)) * (CUM_W - CUM_PAD_L - CUM_PAD_R);
};

// ── Genre distribution (donut) ──────────────────────────────────────────────
const genreRows = computed(() => {
  const map = new Map<string, number>();
  for (const t of tracks.value) {
    const g = (t.genre ?? "").trim() || "Unknown";
    map.set(g, (map.get(g) ?? 0) + 1);
  }
  return [...map.entries()].map(([genre, count]) => ({ genre, count })).sort((a, b) => b.count - a.count);
});
const genreTop = computed(() => genreRows.value.slice(0, 8));
const genreTotal = computed(() => genreRows.value.reduce((a, r) => a + r.count, 0));

// ── Tracks per release year (line chart) ────────────────────────────────────
const yearRows = computed(() => {
  const map = new Map<number, number>();
  for (const t of tracks.value) {
    if (t.year == null) continue;
    map.set(t.year, (map.get(t.year) ?? 0) + 1);
  }
  return [...map.entries()].map(([year, count]) => ({ year, count })).sort((a, b) => a.year - b.year);
});
// Chart geometry: viewBox 600x230, room on the left for y-axis labels.
const CHART_W = 600, CHART_H = 230, PAD_L = 34, PAD_R = 8, PAD_T = 8, PAD_B = 20;
const yearMax = computed(() => Math.max(1, ...yearRows.value.map((r) => r.count)));
/** Round the max up to a "nice" number so y-ticks land on clean values. */
const yearNiceMax = computed(() => {
  const max = yearMax.value;
  const mag = Math.pow(10, Math.floor(Math.log10(max)));
  const norm = max / mag;
  const nice = norm <= 1 ? 1 : norm <= 2 ? 2 : norm <= 2.5 ? 2.5 : norm <= 5 ? 5 : 10;
  return nice * mag;
});
const yearY = (count: number) =>
  PAD_T + (1 - count / yearNiceMax.value) * (CHART_H - PAD_T - PAD_B);
const yearX = (i: number) => {
  const rows = yearRows.value;
  const step = rows.length > 1 ? (CHART_W - PAD_L - PAD_R) / (rows.length - 1) : 0;
  return PAD_L + i * step;
};
const yearPoints = computed(() => {
  const rows = yearRows.value;
  if (!rows.length) return "";
  return rows.map((r, i) => `${yearX(i).toFixed(1)},${yearY(r.count).toFixed(1)}`).join(" ");
});
/** Horizontal gridlines + labels at 0%, 25%, 50%, 75%, 100% of the nice max. */
const yearYTicks = computed(() =>
  [0, 0.25, 0.5, 0.75, 1].map((f) => Math.round(yearNiceMax.value * f)),
);
/** Index of the hovered data point (drives the point highlight + label). */
const hoveredYearPoint = ref<number | null>(null);
/** X-axis ticks every 10 years between the first and last year. */
const yearTicks = computed(() => {
  const rows = yearRows.value;
  if (!rows.length) return [];
  const first = rows[0].year;
  const last = rows[rows.length - 1].year;
  const start = Math.floor(first / 10) * 10;
  const ticks: number[] = [];
  for (let y = start; y <= last; y += 10) ticks.push(y);
  return ticks;
});
const yearTickX = (year: number) => {
  const rows = yearRows.value;
  const first = rows[0].year, last = rows[rows.length - 1].year;
  if (last === first) return CHART_W / 2;
  return PAD_L + ((year - first) / (last - first)) * (CHART_W - PAD_L - PAD_R);
};

// ── Formats (donut) ─────────────────────────────────────────────────────────
const formatRows = computed(() => {
  const map = new Map<string, number>();
  for (const t of tracks.value) {
    const f = (t.format ?? "?").toUpperCase();
    map.set(f, (map.get(f) ?? 0) + 1);
  }
  return [...map.entries()].map(([format, count]) => ({ format, count })).sort((a, b) => b.count - a.count);
});
const formatTotal = computed(() => formatRows.value.reduce((a, r) => a + r.count, 0));

// ── Donut chart helper (SVG) ────────────────────────────────────────────────
const DONUT_COLORS = ["#5b7c32", "#4a7fc1", "#7d63b8", "#b97a2a", "#b84a4a", "#3d8f85", "#a8a29e", "#57534e"];
function donutSegments(rows: { count: number }[], total: number) {
  const r = 40, c = 2 * Math.PI * r;
  let offset = 0;
  return rows.map((row, i) => {
    const frac = total > 0 ? row.count / total : 0;
    const seg = { color: DONUT_COLORS[i % DONUT_COLORS.length], dash: `${(frac * c).toFixed(2)} ${(c - frac * c).toFixed(2)}`, offset: (-offset * c).toFixed(2) };
    offset += frac;
    return seg;
  });
}
const genreSegments = computed(() => donutSegments(genreTop.value, genreTotal.value));
const formatSegments = computed(() => donutSegments(formatRows.value, formatTotal.value));

// Hovered donut segment shown as a percentage in the donut center.
const hoveredGenre = ref<{ label: string; pct: number } | null>(null);
const hoveredFormat = ref<{ label: string; pct: number } | null>(null);
function genrePct(i: number): number {
  if (!genreTotal.value) return 0;
  return (genreTop.value[i]?.count ?? 0) / genreTotal.value * 100;
}
function formatPct(i: number): number {
  if (!formatTotal.value) return 0;
  return (formatRows.value[i]?.count ?? 0) / formatTotal.value * 100;
}
</script>

<template>
  <div class="app-main-scroll">
    <div class="view-pad">
      <div class="mb-4 flex flex-wrap items-center gap-3">
        <h1 class="view-title">Stats</h1>
        <span class="view-subtitle">Library overview</span>
        <span
          class="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1 text-[11px] font-medium text-on-surface-variant"
          :title="`Stats are shown for the ${settingsStore.backendMode} backend only`"
        >
          <FeatherIcon :name="backendIcon" class="h-3 w-3 text-primary" />
          {{ backendLabel }}
        </span>
        <button
          type="button"
          class="ml-auto inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1 text-[11px] font-medium text-primary hover:bg-surface-variant"
          @click="navigate({ name: 'wrapped' })"
        >
          <FeatherIcon name="star" class="h-3 w-3" />
          Wrapped {{ new Date().getFullYear() }}
        </button>
      </div>

      <div class="mb-6 grid gap-3" style="grid-template-columns: repeat(auto-fit, minmax(150px, 1fr))">
        <div
          v-for="card in [
            { label: 'Tracks', value: stats?.track_count ?? tracks.length, icon: 'music' },
            { label: 'Artists', value: stats?.artist_count ?? '—', icon: 'user' },
            { label: 'Albums', value: stats?.album_count ?? '—', icon: 'disc' },
            { label: 'Total time', value: stats ? fmtDuration(stats.total_duration_secs) : '—', icon: 'clock' },
          ]"
          :key="card.label"
          class="rounded-2xl bg-surface p-4"
        >
          <div class="flex items-center gap-2">
            <FeatherIcon :name="card.icon" class="h-4 w-4 shrink-0 text-primary" />
            <div class="text-2xl font-bold text-on-surface">{{ card.value }}</div>
          </div>
          <div class="mt-0.5 text-xs text-on-surface-variant">{{ card.label }}</div>
        </div>
      </div>



      <!-- Listening -->
      <section class="mb-8">
        <div class="mb-3 flex items-center gap-3">
          <h2 class="flex items-center gap-2 text-[15px] font-bold text-on-background">
            <FeatherIcon name="sound-waves" class="h-4 w-4 text-primary" /> Listening
          </h2>
          <span class="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1 text-[11px] font-medium text-on-surface-variant">
            <FeatherIcon name="clock" class="h-3 w-3" />
            last {{ days }} days
          </span>
          <div class="ml-auto">
            <PrettySelect
              :model-value="String(days)"
              :options="RANGES"
              @update:model-value="days = Number($event)"
            />
          </div>
        </div>

        <div v-if="summary" class="mb-4 grid gap-3" style="grid-template-columns: repeat(auto-fit, minmax(130px, 1fr))">
          <div
v-for="card in [
              { label: 'plays', value: summary.plays, icon: 'play' },
              { label: 'listened', value: fmtDuration(summary.listening_secs), icon: 'clock' },
              { label: 'tracks', value: summary.unique_tracks, icon: 'music' },
              { label: 'artists', value: summary.unique_artists, icon: 'user' },
              { label: 'albums', value: summary.unique_albums, icon: 'disc' },
            ]" :key="card.label" class="rounded-2xl bg-surface p-3.5">
            <div class="flex items-center gap-1.5">
              <FeatherIcon :name="card.icon" class="h-3.5 w-3.5 shrink-0 text-primary" />
              <div class="text-xl font-bold text-on-surface">{{ card.value }}</div>
            </div>
            <div class="mt-0.5 text-xs text-on-surface-variant">{{ card.label }}</div>
          </div>
        </div>

        <!-- Listening time per day for the selected range -->
        <div class="mb-4 rounded-2xl bg-surface p-4">
          <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
            <FeatherIcon name="trending-up" class="h-3.5 w-3.5" /> Listening time over last {{ days }} days
          </h3>
          <svg v-if="timeline.length" :viewBox="`0 0 ${DAY_W} ${DAY_H}`" class="h-48 w-full" preserveAspectRatio="none">
            <line
              v-for="v in dayYTicks"
              :key="v"
              :x1="DAY_PAD_L" :x2="DAY_W - DAY_PAD_R"
              :y1="dayY(v)" :y2="dayY(v)"
              stroke="var(--outline)" stroke-width="1" stroke-opacity="0.4"
              vector-effect="non-scaling-stroke"
            />
            <text
              v-for="v in dayYTicks"
              :key="`y${v}`"
              :x="DAY_PAD_L - 6" :y="dayY(v) + 3"
              text-anchor="end"
              class="fill-on-surface-variant"
              style="font-size: 9px"
            >{{ v }}h</text>
            <polyline :points="dayPoints" fill="none" stroke="var(--primary)" stroke-width="2.5" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
            <circle
              v-for="(r, i) in dayTotals"
              :key="r.key"
              :cx="dayPointX(i)" :cy="dayPointY(r.secs)"
              :r="hoveredDayPoint === i ? 5 : 2.5"
              :fill="hoveredDayPoint === i ? 'var(--primary)' : 'var(--surface)'"
              stroke="var(--primary)"
              stroke-width="1.5"
              vector-effect="non-scaling-stroke"
              class="cursor-pointer"
              @mouseenter="hoveredDayPoint = i"
              @mouseleave="hoveredDayPoint = null"
            />
            <text
              v-if="hoveredDayPoint !== null && dayTotals[hoveredDayPoint]"
              :x="dayPointX(hoveredDayPoint)"
              :y="dayPointY(dayTotals[hoveredDayPoint].secs) - 8"
              text-anchor="middle"
              class="fill-on-surface"
              style="font-size: 10px; font-weight: 600"
            >{{ fmtDay(dayTotals[hoveredDayPoint].key) }}: {{ fmtDuration(dayTotals[hoveredDayPoint].secs) }}</text>
            <text
              v-for="k in dayXTicks"
              :key="k"
              :x="dayTickX(k)" :y="DAY_H - 6"
              text-anchor="middle"
              class="fill-on-surface-variant"
              style="font-size: 9px"
            >{{ fmtDay(k) }}</text>
          </svg>
          <p v-else-if="timelineFailed && summary && summary.plays > 0" class="py-2 text-xs text-amber-400">
            This server doesn't have the play-timeline endpoint yet — update the server to see this chart.
          </p>
          <p v-else class="py-2 text-xs text-on-surface-variant">No plays in this range yet.</p>
        </div>

        <div class="mb-4 grid gap-3 lg:grid-cols-3">
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="music" class="h-3.5 w-3.5" /> Top tracks
            </h3>
            <button
              v-for="(t, i) in topTracks"
              :key="t.track_id ?? i"
              type="button"
              class="flex w-full items-center gap-2 rounded py-1 text-left hover:bg-surface-variant"
              :title="`Play ${t.title ?? 'track'}`"
              @click="playTopTrack(t)"
            >
              <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <img
                v-if="coverUrls[`t:${t.track_id}`]"
                :src="coverUrls[`t:${t.track_id}`]"
                alt=""
                class="h-6 w-6 shrink-0 rounded object-cover"
              />
              <FeatherIcon v-else name="music" class="h-6 w-6 shrink-0 text-on-surface-variant" />
              <span class="min-w-0 flex-1 truncate text-[13px] text-on-surface">
                {{ t.title ?? "—" }}<template v-if="t.artist"> · {{ t.artist }}</template>
              </span>
              <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(t.listening_secs) }}</span>
            </button>
            <p v-if="!topTracks.length" class="py-2 text-xs text-on-surface-variant">No plays in this range yet.</p>
          </div>
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="user" class="h-3.5 w-3.5" /> Top artists
            </h3>
            <button
              v-for="(a, i) in topArtists"
              :key="a.artist + i"
              type="button"
              class="flex w-full items-center gap-2 rounded py-1 text-left hover:bg-surface-variant"
              :title="`Open ${a.artist}`"
              @click="openTopArtist(a)"
            >
              <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <img
                v-if="coverUrls[`ar:${a.artist}`]"
                :src="coverUrls[`ar:${a.artist}`]"
                alt=""
                class="h-6 w-6 shrink-0 rounded-full object-cover"
              />
              <FeatherIcon v-else name="user" class="h-6 w-6 shrink-0 text-on-surface-variant" />
              <span class="min-w-0 flex-1 truncate text-[13px] text-on-surface">{{ a.artist }}</span>
              <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(a.listening_secs) }}</span>
            </button>
            <p v-if="!topArtists.length" class="py-2 text-xs text-on-surface-variant">No plays in this range yet.</p>
          </div>
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="disc" class="h-3.5 w-3.5" /> Top albums
            </h3>
            <button
              v-for="(a, i) in topAlbums"
              :key="(a.album ?? '') + i"
              type="button"
              class="flex w-full items-center gap-2 rounded py-1 text-left hover:bg-surface-variant"
              :title="`Open ${a.album ?? 'album'}`"
              @click="openTopAlbum(a)"
            >
              <span class="w-5 shrink-0 text-right text-xs tabular-nums text-on-surface-variant">{{ i + 1 }}</span>
              <img
                v-if="coverUrls[`al:${a.album}`]"
                :src="coverUrls[`al:${a.album}`]"
                alt=""
                class="h-6 w-6 shrink-0 rounded object-cover"
              />
              <FeatherIcon v-else name="disc" class="h-6 w-6 shrink-0 text-on-surface-variant" />
              <span class="min-w-0 flex-1 truncate text-[13px] text-on-surface">
                {{ a.album ?? "—" }}<template v-if="a.album_artist"> · {{ a.album_artist }}</template>
              </span>
              <span class="shrink-0 text-xs tabular-nums text-on-surface-variant">{{ fmtDuration(a.listening_secs) }}</span>
            </button>
            <p v-if="!topAlbums.length" class="py-2 text-xs text-on-surface-variant">No plays in this range yet.</p>
          </div>
        </div>

        <!-- Everything below is library-wide, not affected by the range filter -->
        <div class="mb-4 mt-6 flex items-center gap-3">
          <div class="h-px flex-1 bg-outline/30" />
          <span class="text-[11px] uppercase tracking-wider text-on-surface-variant">Library-wide · not affected by the range filter</span>
          <div class="h-px flex-1 bg-outline/30" />
        </div>

        <div class="grid gap-3 lg:grid-cols-3">
          <!-- Genre distribution donut -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="pie-chart" class="h-3.5 w-3.5" /> Genre distribution
            </h3>
            <div class="flex items-center gap-4">
              <div class="relative h-28 w-28 shrink-0">
                <svg viewBox="0 0 100 100" class="h-full w-full -rotate-90">
                  <circle cx="50" cy="50" r="40" fill="none" stroke="var(--surface-variant)" stroke-width="16" />
                  <circle
                    v-for="(s, i) in genreSegments"
                    :key="i"
                    cx="50" cy="50" r="40" fill="none"
                    :stroke="s.color" stroke-width="16"
                    :stroke-dasharray="s.dash" :stroke-dashoffset="s.offset"
                    class="cursor-pointer transition-opacity hover:opacity-80"
                    :title="`${genreTop[i]?.genre ?? ''}: ${genrePct(i).toFixed(1)}%`"
                    @mouseenter="hoveredGenre = { label: genreTop[i]?.genre ?? '', pct: genrePct(i) }"
                    @mouseleave="hoveredGenre = null"
                  />
                </svg>
                <div class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center">
                  <span v-if="hoveredGenre" class="text-sm font-bold text-on-surface">{{ hoveredGenre.pct.toFixed(1) }}%</span>
                  <span v-if="hoveredGenre" class="max-w-[80%] truncate text-[9px] text-on-surface-variant">{{ hoveredGenre.label }}</span>
                </div>
              </div>
              <div class="flex min-w-0 flex-1 flex-col gap-1">
                <div v-for="(r, i) in genreTop" :key="r.genre" class="flex items-center gap-1.5 text-xs">
                  <span class="h-2.5 w-2.5 shrink-0 rounded-sm" :style="{ background: DONUT_COLORS[i % DONUT_COLORS.length] }" />
                  <span class="min-w-0 flex-1 truncate text-on-surface">{{ r.genre }}</span>
                  <span class="shrink-0 tabular-nums text-on-surface-variant">{{ r.count }}</span>
                </div>
              </div>
            </div>
          </div>

          <!-- Formats donut -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="file" class="h-3.5 w-3.5" /> Formats
            </h3>
            <div class="flex items-center gap-4">
              <div class="relative h-28 w-28 shrink-0">
                <svg viewBox="0 0 100 100" class="h-full w-full -rotate-90">
                  <circle cx="50" cy="50" r="40" fill="none" stroke="var(--surface-variant)" stroke-width="16" />
                  <circle
                    v-for="(s, i) in formatSegments"
                    :key="i"
                    cx="50" cy="50" r="40" fill="none"
                    :stroke="s.color" stroke-width="16"
                    :stroke-dasharray="s.dash" :stroke-dashoffset="s.offset"
                    class="cursor-pointer transition-opacity hover:opacity-80"
                    :title="`${formatRows[i]?.format ?? ''}: ${formatPct(i).toFixed(1)}%`"
                    @mouseenter="hoveredFormat = { label: formatRows[i]?.format ?? '', pct: formatPct(i) }"
                    @mouseleave="hoveredFormat = null"
                  />
                </svg>
                <div class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center">
                  <span v-if="hoveredFormat" class="text-sm font-bold text-on-surface">{{ hoveredFormat.pct.toFixed(1) }}%</span>
                  <span v-if="hoveredFormat" class="max-w-[80%] truncate text-[9px] text-on-surface-variant">{{ hoveredFormat.label }}</span>
                </div>
              </div>
              <div class="flex min-w-0 flex-1 flex-col gap-1">
                <div v-for="(r, i) in formatRows" :key="r.format" class="flex items-center gap-1.5 text-xs">
                  <span class="h-2.5 w-2.5 shrink-0 rounded-sm" :style="{ background: DONUT_COLORS[i % DONUT_COLORS.length] }" />
                  <span class="min-w-0 flex-1 truncate text-on-surface">{{ r.format }}</span>
                  <span class="shrink-0 tabular-nums text-on-surface-variant">{{ r.count }}</span>
                </div>
              </div>
            </div>
          </div>
        </div>

        <!-- Tracks per release year (line chart, full width) -->
        <div class="mt-3 rounded-2xl bg-surface p-4">
          <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
            <FeatherIcon name="trending-up" class="h-3.5 w-3.5" /> Tracks per release year
          </h3>
          <svg v-if="yearRows.length" :viewBox="`0 0 ${CHART_W} ${CHART_H}`" class="h-64 w-full" preserveAspectRatio="none">
            <line
              v-for="v in yearYTicks"
              :key="v"
              :x1="PAD_L" :x2="CHART_W - PAD_R"
              :y1="yearY(v)" :y2="yearY(v)"
              stroke="var(--outline)" stroke-width="1" stroke-opacity="0.4"
              vector-effect="non-scaling-stroke"
            />
            <text
              v-for="v in yearYTicks"
              :key="`y${v}`"
              :x="PAD_L - 6" :y="yearY(v) + 3"
              text-anchor="end"
              class="fill-on-surface-variant"
              style="font-size: 9px"
            >{{ v }}</text>
            <polyline :points="yearPoints" fill="none" stroke="var(--primary)" stroke-width="2.5" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
            <circle
              v-for="(r, i) in yearRows"
              :key="r.year"
              :cx="yearX(i)" :cy="yearY(r.count)"
              :r="hoveredYearPoint === i ? 5 : 3"
              :fill="hoveredYearPoint === i ? 'var(--primary)' : 'var(--surface)'"
              :stroke="hoveredYearPoint === i ? 'var(--primary)' : 'var(--on-surface-variant)'"
              stroke-width="1.5"
              vector-effect="non-scaling-stroke"
              class="cursor-pointer"
              @mouseenter="hoveredYearPoint = i"
              @mouseleave="hoveredYearPoint = null"
            />
            <text
              v-if="hoveredYearPoint !== null && yearRows[hoveredYearPoint]"
              :x="yearX(hoveredYearPoint)"
              :y="yearY(yearRows[hoveredYearPoint].count) - 8"
              text-anchor="middle"
              class="fill-on-surface"
              style="font-size: 10px; font-weight: 600"
            >{{ yearRows[hoveredYearPoint].year }}: {{ yearRows[hoveredYearPoint].count }}</text>
            <line v-for="t in yearTicks" :key="t" :x1="yearTickX(t)" :x2="yearTickX(t)" :y1="CHART_H - PAD_B" :y2="CHART_H - PAD_B + 5" stroke="var(--outline)" stroke-width="1" vector-effect="non-scaling-stroke" />
            <text
              v-for="t in yearTicks"
              :key="`t${t}`"
              :x="yearTickX(t)" :y="CHART_H - 6"
              text-anchor="middle"
              class="fill-on-surface-variant"
              style="font-size: 9px"
            >{{ t }}</text>
          </svg>
          <p v-else class="py-2 text-xs text-on-surface-variant">No year tags.</p>
        </div>
      </section>

      <!-- Listening insights -->
      <section class="mb-8">
        <h2 class="mb-3 flex items-center gap-2 text-[15px] font-bold text-on-background">
          <FeatherIcon name="dashboard" class="h-4 w-4 text-primary" /> Listening insights
        </h2>

        <!-- All-time cumulative listening time -->
        <div class="mb-3 rounded-2xl bg-surface p-4">
          <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
            <FeatherIcon name="trending-up" class="h-3.5 w-3.5" /> Total listening time (all time)
            <span class="ml-auto font-normal normal-case tracking-normal text-on-surface-variant">{{ cumTotalHours }} h</span>
          </h3>
          <svg v-if="allTimeEvents.length" :viewBox="`0 0 ${CUM_W} ${CUM_H}`" class="h-56 w-full" preserveAspectRatio="none">
            <line
              v-for="v in cumYTicks"
              :key="v"
              :x1="CUM_PAD_L" :x2="CUM_W - CUM_PAD_R"
              :y1="cumY(v)" :y2="cumY(v)"
              stroke="var(--outline)" stroke-width="1" stroke-opacity="0.4"
              vector-effect="non-scaling-stroke"
            />
            <text
              v-for="v in cumYTicks"
              :key="`y${v}`"
              :x="CUM_PAD_L - 6" :y="cumY(v) + 3"
              text-anchor="end"
              class="fill-on-surface-variant"
              style="font-size: 9px"
            >{{ v }}h</text>
            <polyline :points="cumPoints" fill="none" stroke="var(--primary)" stroke-width="2.5" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
            <circle
              v-for="p in cumDots"
              :key="p.i"
              :cx="p.x" :cy="p.y"
              :r="hoveredCumPoint === p.i ? 5 : 2.5"
              :fill="hoveredCumPoint === p.i ? 'var(--primary)' : 'var(--surface)'"
              stroke="var(--primary)"
              stroke-width="1.5"
              vector-effect="non-scaling-stroke"
              class="cursor-pointer"
              @mouseenter="hoveredCumPoint = p.i"
              @mouseleave="hoveredCumPoint = null"
            />
            <text
              v-if="hoveredCumPoint !== null && cumRows[hoveredCumPoint]"
              :x="cumRows[hoveredCumPoint].x"
              :y="cumRows[hoveredCumPoint].y - 8"
              text-anchor="middle"
              class="fill-on-surface"
              style="font-size: 10px; font-weight: 600"
            >{{ cumRows[hoveredCumPoint].label }}</text>
            <text
              v-for="y in cumXTicks"
              :key="y"
              :x="cumTickX(y)" :y="CUM_H - 6"
              text-anchor="middle"
              class="fill-on-surface-variant"
              style="font-size: 9px"
            >{{ y }}</text>
          </svg>
          <p v-else class="py-2 text-xs text-on-surface-variant">No plays recorded yet.</p>
        </div>

        <!-- Weekday × hour heatmap -->
        <div class="mb-3 rounded-2xl bg-surface p-4">
          <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
            <FeatherIcon name="clock" class="h-3.5 w-3.5" /> Play clock (weekday × hour)
          </h3>
          <div v-if="timeline.length" class="overflow-x-auto">
            <div class="grid gap-[2px]" style="grid-template-columns: 28px repeat(24, minmax(10px, 1fr))">
              <span v-for="h in 24" :key="h" class="text-center text-[8px] text-on-surface-variant">{{ h - 1 }}</span>
              <template v-for="(row, di) in heatmap" :key="di">
                <span class="pr-1 text-[9px] text-on-surface-variant">{{ WEEKDAYS[di] }}</span>
                <span
                  v-for="(c, hi) in row"
                  :key="hi"
                  class="h-3.5 rounded-[2px]"
                  :style="{ background: `color-mix(in srgb, var(--primary) ${Math.round((c / heatMax) * 100)}%, var(--surface-variant))` }"
                  :title="`${WEEKDAYS[di]} ${hi}:00 — ${c} plays`"
                />
              </template>
            </div>
          </div>
          <p v-else class="py-2 text-xs text-on-surface-variant">No plays in this range yet.</p>
        </div>

        <div class="grid gap-3 lg:grid-cols-3">
          <!-- Streak -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="zap" class="h-3.5 w-3.5" /> Listening streak
            </h3>
            <div class="text-xl font-bold text-on-surface">{{ streak.longest }} days</div>
            <div class="text-xs text-on-surface-variant">longest streak · {{ streak.current }} day{{ streak.current === 1 ? "" : "s" }} current</div>
          </div>
          <!-- Sessions -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="play-circle" class="h-3.5 w-3.5" /> Sessions
            </h3>
            <div class="text-xl font-bold text-on-surface">{{ sessionStats.count }}</div>
            <div class="text-xs text-on-surface-variant">
              avg {{ sessionStats.avgMin }} min · longest {{ sessionStats.longestMin }} min
            </div>
          </div>
          <!-- Weekend vs weekday -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="sun" class="h-3.5 w-3.5" /> Weekend vs weekday
            </h3>
            <div class="mb-1 flex h-2.5 overflow-hidden rounded-full bg-surface-variant">
              <span class="h-full bg-primary" :style="{ width: `${weekendSplit.weekendPct}%` }" />
            </div>
            <div class="text-xs text-on-surface-variant">
              {{ weekendSplit.weekendPct }}% weekend ({{ weekendSplit.weekendMin }} min) · {{ weekendSplit.weekdayPct }}% weekday ({{ weekendSplit.weekdayMin }} min)
            </div>
          </div>
        </div>
      </section>

      <!-- Library insights -->
      <section class="mb-8">
        <h2 class="mb-3 flex items-center gap-2 text-[15px] font-bold text-on-background">
          <FeatherIcon name="library-music" class="h-4 w-4 text-primary" /> Library insights
        </h2>

        <div class="grid gap-3 lg:grid-cols-3">
          <!-- Formats with pct -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="file" class="h-3.5 w-3.5" /> Format breakdown
            </h3>
            <div v-for="(r, i) in formatRows" :key="r.format" class="mb-1.5">
              <div class="flex items-center gap-2 text-xs">
                <span class="h-2.5 w-2.5 shrink-0 rounded-sm" :style="{ background: DONUT_COLORS[i % DONUT_COLORS.length] }" />
                <span class="min-w-0 flex-1 truncate text-on-surface">{{ r.format }}</span>
                <span class="shrink-0 tabular-nums text-on-surface-variant">{{ r.count }} · {{ formatTotal ? Math.round((r.count / formatTotal) * 100) : 0 }}%</span>
              </div>
              <div class="mt-0.5 h-1.5 overflow-hidden rounded-full bg-surface-variant">
                <div class="h-full rounded-full" :style="{ width: `${formatTotal ? (r.count / formatTotal) * 100 : 0}%`, background: DONUT_COLORS[i % DONUT_COLORS.length] }" />
              </div>
            </div>
            <p v-if="!formatRows.length" class="py-2 text-xs text-on-surface-variant">No format tags.</p>
          </div>


          <!-- Ratings -->
          <div class="rounded-2xl bg-surface p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-on-surface-variant">
              <FeatherIcon name="star" class="h-3.5 w-3.5" /> Ratings
            </h3>
            <div class="mb-2 text-xs text-on-surface-variant">{{ ratingStats.rated }} of {{ ratingStats.total }} tracks rated ({{ ratingStats.pct }}%)</div>
            <div v-for="s in [5, 4, 3, 2, 1]" :key="s" class="mb-1 flex items-center gap-2 text-xs">
              <span class="w-6 shrink-0 text-on-surface-variant">{{ s }}★</span>
              <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-variant">
                <div class="h-full rounded-full bg-amber-400" :style="{ width: `${ratingStats.rated ? (ratingStats.dist[s] / ratingStats.rated) * 100 : 0}%` }" />
              </div>
              <span class="w-6 shrink-0 text-right tabular-nums text-on-surface-variant">{{ ratingStats.dist[s] }}</span>
            </div>
            <div v-if="ratingStats.top.length" class="mt-2">
              <p class="mb-1 text-[11px] font-semibold text-on-surface-variant">Top-rated artists (avg, ≥3 rated)</p>
              <p v-for="t in ratingStats.top" :key="t.artist" class="truncate text-xs text-on-surface">
                {{ t.artist }} <span class="text-on-surface-variant">— {{ t.avg.toFixed(1) }}★ ({{ t.n }})</span>
              </p>
            </div>
          </div>

        </div>

      </section>
    </div>
  </div>
</template>
