import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import WrappedOverviewView from "./WrappedOverviewView.vue";
import WrappedTopView from "./WrappedTopView.vue";
import WrappedCalendarView from "./WrappedCalendarView.vue";
import { useWrapped } from "../composables/useWrapped";
import type { WrappedReport } from "@shared/api";

const mocks = vi.hoisted(() => ({
  back: vi.fn(),
  push: vi.fn(),
  fetchCombinedWrapped: vi.fn(),
}));

vi.mock("vue-router", () => ({
  useRouter: () => ({ back: mocks.back, push: mocks.push }),
  useRoute: () => ({ name: "wrapped", params: { year: String(new Date().getFullYear()) } }),
}));
vi.mock("../stores/wrappedLog", () => ({
  fetchCombinedWrapped: (...a: unknown[]) => mocks.fetchCombinedWrapped(...a),
}));
vi.mock("../stores/profiles", () => ({
  useProfilesStore: () => ({ activeFilter: undefined, enabled: false }),
}));
vi.mock("../components/MageIcon.vue", () => ({
  default: { props: ["name"], template: '<span aria-hidden="true"></span>' },
}));

const YEAR = new Date().getFullYear();

function sampleReport(): WrappedReport {
  return {
    year: YEAR,
    totals: { plays: 123, listening_secs: 3600 * 5 + 1800, distinct_tracks: 40, distinct_artists: 12, distinct_albums: 9 },
    top_tracks: [
      { track_id: 1, title: "Blue in Green", artist: "Miles Davis", seconds: 300, plays: 5 },
      { track_id: 2, title: "So What", artist: "Miles Davis", seconds: 540, plays: 4 },
    ],
    top_artists: [{ key: "Miles Davis", seconds: 840, plays: 9 }],
    top_albums: [{ key: "Kind of Blue", seconds: 840, plays: 9 }],
    top_genres: [{ key: "Jazz", seconds: 840, plays: 9 }],
    top_years: [{ key: "1959", seconds: 840, plays: 9 }],
    devices: [{ key: "Studio PC", seconds: 840, plays: 9 }],
    discoveries: { artists: ["New Artist"], albums: [], genres: [], track_count: 3 },
    streak: { longest_run_days: 6, best_day_unix: Date.UTC(YEAR, 5, 15) / 1000, best_day_secs: 3600 },
    daily: [{ day_unix: Date.UTC(YEAR, 5, 15) / 1000, plays: 10, listening_secs: 3600 }],
    weekly: [{ week_unix: Date.UTC(YEAR, 5, 14) / 1000, plays: 10, listening_secs: 3600 }],
    hours: [{ hour: 12, plays: 10, listening_secs: 3600 }],
    weekdays: [{ weekday: 0, plays: 10, listening_secs: 3600 }],
    heatmap: [{ weekday: 0, hour: 12, listening_secs: 3600 }],
    ratings: { events: 7, average_rating: 4.5, five_stars: 2 },
    playlists_created: 2,
    songs_added_to_playlists: 11,
    tracks_added_to_library: 5,
  } as WrappedReport;
}

function renderView(component: unknown) {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(component as never);
  app.mount(root);
  return {
    root,
    unmount() {
      app.unmount();
      root.remove();
    },
  };
}

beforeEach(async () => {
  vi.clearAllMocks();
  mocks.fetchCombinedWrapped.mockResolvedValue({
    report: sampleReport(),
    source: "server",
    pendingCount: 0,
  });
  // useWrapped keeps module-level state, so reload explicitly per test.
  await useWrapped().load();
  // The mocked route never leaves the reel, so re-arm auto-advance manually.
  useWrapped().autoAdvance.value = true;
});

describe("Wrapped reel screens", () => {
  it("overview screen renders totals, streak and ratings", async () => {
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain(`Wrapped ${YEAR}`);
    expect(text).toContain("123"); // plays
    expect(text).toContain("5h 30m"); // listening time
    expect(text).toContain("6 days"); // streak
    expect(text).toContain("4.5"); // average rating
    expect(mocks.fetchCombinedWrapped).toHaveBeenCalledWith(YEAR, undefined);
    view.unmount();
  });

  it("top screen renders top tracks, artists and devices", async () => {
    const view = renderView(WrappedTopView);
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain("Blue in Green");
    expect(text).toContain("Miles Davis");
    expect(text).toContain("Kind of Blue");
    expect(text).toContain("Studio PC");
    view.unmount();
  });

  it("calendar screen renders the week strip, heatmap and axis labels", async () => {
    const view = renderView(WrappedCalendarView);
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain("The year, week by week");
    expect(text).toContain("Daily listening");
    expect(text).toContain("When you listen");
    expect(text).toContain("By hour of day");
    expect(text).toContain("By weekday");
    // hour x-axis covers 0-23
    for (const h of [0, 12, 23]) expect(text).toContain(String(h));
    // month axis label for the June sample day
    expect(text).toContain("Jun");
    view.unmount();
  });

  it("overview screen renders the monthly chart", async () => {
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    expect(view.root.textContent).toContain("Listening by month");
    view.unmount();
  });

  it("clicking the reel advances to the next route", async () => {
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    (view.root.firstElementChild as HTMLElement).click();
    expect(mocks.push).toHaveBeenCalledWith({ name: "wrapped-top", params: { year: YEAR } });
    view.unmount();
  });

  it("progress segments jump to a screen and the local banner shows for local source", async () => {
    mocks.fetchCombinedWrapped.mockResolvedValue({
      report: sampleReport(),
      source: "local",
      pendingCount: 3,
    });
    await useWrapped().load();
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    expect(view.root.textContent).toContain("Local-only report");
    view.root.querySelector<HTMLButtonElement>('button[aria-label="Go to Calendar"]')!.click();
    expect(mocks.push).toHaveBeenCalledWith({ name: "wrapped-calendar", params: { year: YEAR } });
    view.unmount();
  });

  it("auto-advances to the next route after the delay", async () => {
    vi.useFakeTimers();
    try {
      const view = renderView(WrappedOverviewView);
      await nextTick();
      await nextTick();
      vi.advanceTimersByTime(7500);
      expect(mocks.push).toHaveBeenCalledWith({ name: "wrapped-top", params: { year: YEAR } });
      view.unmount();
    } finally {
      vi.useRealTimers();
    }
  });

  it("tapping a progress segment jumps there and stops the auto-advance", async () => {
    vi.useFakeTimers();
    try {
      const view = renderView(WrappedOverviewView);
      await nextTick();
      await nextTick();
      view.root.querySelector<HTMLButtonElement>('button[aria-label="Go to Calendar"]')!.click();
      expect(mocks.push).toHaveBeenCalledWith({ name: "wrapped-calendar", params: { year: YEAR } });
      mocks.push.mockClear();
      vi.advanceTimersByTime(30000);
      expect(mocks.push).not.toHaveBeenCalled();
      view.unmount();
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows an error state when the fetch fails", async () => {
    mocks.fetchCombinedWrapped.mockRejectedValue(new Error("boom"));
    await useWrapped().load();
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    expect(view.root.textContent).toContain("Could not load the Wrapped report.");
    view.unmount();
  });
});
