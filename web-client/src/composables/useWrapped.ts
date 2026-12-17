import { computed, ref, watch, type ComputedRef, type Ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { fetchCombinedWrapped, type CombinedWrapped } from "../stores/wrappedLog";
import { useProfilesStore } from "../stores/profiles";
import type { WrappedEntityStat, WrappedReport } from "@shared/api";

/**
 * Shared state for the three Wrapped reel routes (/wrapped, /wrapped/top,
 * /wrapped/calendar). Module-level refs mean the report is fetched once per
 * year no matter how many reel screens are mounted. The year is a route
 * param so /wrapped/2026 deep-links.
 */

const MIN_YEAR = 1970;
const currentYear = new Date().getFullYear();
const MAX_YEAR = currentYear + 1;

const year = ref(currentYear);
const data = ref<CombinedWrapped | null>(null);
const loading = ref(true);
const error = ref(false);
/**
 * The reel auto-advances while this is true. Any manual navigation (segment
 * tap, click, arrow keys) switches it off so the reel stands still; leaving
 * the Wrapped routes re-arms it.
 */
const autoAdvance = ref(true);
let fetchToken = 0;
let initialized = false;

const WRAPPED_ROUTE_NAMES = new Set(["wrapped", "wrapped-top", "wrapped-calendar"]);

function clampYear(y: number): number {
  if (!Number.isFinite(y)) return currentYear;
  return Math.min(MAX_YEAR, Math.max(MIN_YEAR, Math.floor(y)));
}

async function load(): Promise<void> {
  const token = ++fetchToken;
  loading.value = true;
  error.value = false;
  try {
    data.value = await fetchCombinedWrapped(year.value, useProfilesStore().activeFilter);
  } catch {
    if (token === fetchToken) {
      error.value = true;
      data.value = null;
    }
  } finally {
    if (token === fetchToken) loading.value = false;
  }
}

export const WEEKDAY_LABELS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
export const MONTH_LABELS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

export function fmtDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h >= 24) {
    const d = Math.floor(h / 24);
    return `${d}d ${h % 24}h`;
  }
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

export function fmtDate(unix: number | null | undefined): string {
  if (unix == null) return "—";
  return new Date(unix * 1000).toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
}

/** Bar rows scaled against the busiest bucket. */
export function barRows<T>(rows: T[], secs: (r: T) => number): { row: T; pct: number }[] {
  const max = Math.max(1, ...rows.map(secs));
  return rows.map((row) => ({ row, pct: Math.max(4, Math.round((secs(row) / max) * 100)) }));
}

export function useWrapped() {
  const route = useRoute();
  const router = useRouter();
  const profilesStore = useProfilesStore();

  if (!initialized) {
    initialized = true;
    year.value = clampYear(Number(route.params.year) || currentYear);
    watch(
      () => route.params.year,
      (p) => {
        const y = clampYear(Number(p) || currentYear);
        if (y !== year.value) year.value = y;
      },
    );
    watch(year, () => void load(), { immediate: true });
    watch(() => profilesStore.activeFilter, () => void load());
    watch(
      () => route.name,
      (n) => {
        if (!WRAPPED_ROUTE_NAMES.has(String(n))) autoAdvance.value = true;
      },
    );
  }

  function goYear(delta: number): void {
    const y = clampYear(year.value + delta);
    if (y !== year.value) {
      const name = String(route.name ?? "wrapped").replace(/-top$|-calendar$/, "");
      void router.push({ name: name || "wrapped", params: { year: y } });
    }
  }

  const report: ComputedRef<WrappedReport | null> = computed(() => data.value?.report ?? null);
  const isLocal: ComputedRef<boolean> = computed(() => data.value?.source === "local");
  const sourceLine: ComputedRef<string> = computed(() => {
    if (!data.value) return "";
    if (data.value.source === "local") return "Local-only — no server reachable, built from this device's log";
    return data.value.pendingCount > 0
      ? `Includes ${data.value.pendingCount} unsynced event${data.value.pendingCount === 1 ? "" : "s"} from this device`
      : "Server report";
  });

  /** Client-local month of a unix-day/week bucket (server and client usually share a timezone). */
  const monthOf = (unix: number): number => new Date(unix * 1000).getMonth();

  /** Bar rows with a month label on the first bar of each month, for the x-axis. */
  function withMonthAxis<T extends { day_unix?: number; week_unix?: number }>(
    rows: { row: T; pct: number }[],
    unix: (r: T) => number,
  ): { row: T; pct: number; monthLabel: string }[] {
    let prev = -1;
    return rows.map((b) => {
      const m = monthOf(unix(b.row));
      const changed = m !== prev;
      prev = m;
      return { ...b, monthLabel: changed ? MONTH_LABELS[m] : "" };
    });
  }

  const dailyBars = computed(() =>
    withMonthAxis(barRows(report.value?.daily ?? [], (r) => r.listening_secs), (r) => r.day_unix),
  );
  const weeklyBars = computed(() =>
    withMonthAxis(barRows(report.value?.weekly ?? [], (r) => r.listening_secs), (r) => r.week_unix),
  );
  /** Twelve month buckets for the year, for the overview chart. */
  const monthlyBars = computed(() => {
    const secs = new Array<number>(12).fill(0);
    for (const d of report.value?.daily ?? []) secs[monthOf(d.day_unix)] += d.listening_secs;
    return barRows(
      Array.from({ length: 12 }, (_, month) => ({ month, listening_secs: secs[month] })),
      (r) => r.listening_secs,
    );
  });
  const hourBars = computed(() => {
    const byHour = new Map((report.value?.hours ?? []).map((h) => [h.hour, h]));
    return barRows(
      Array.from({ length: 24 }, (_, hour) => byHour.get(hour) ?? { hour, plays: 0, listening_secs: 0 }),
      (r) => r.listening_secs,
    );
  });
  const weekdayBars = computed(() => {
    const byWd = new Map((report.value?.weekdays ?? []).map((d) => [d.weekday, d]));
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

  return {
    year: year as Ref<number>,
    report,
    loading,
    error,
    isLocal,
    sourceLine,
    load,
    goYear,
    autoAdvance,
    minYear: MIN_YEAR,
    maxYear: MAX_YEAR,
    dailyBars,
    weeklyBars,
    monthlyBars,
    hourBars,
    weekdayBars,
    heatmap,
    topList,
  };
}
