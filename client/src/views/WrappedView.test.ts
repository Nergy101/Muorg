import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import WrappedView from "./WrappedView.vue";
import type { WrappedReport } from "@shared/api";

const mocks = vi.hoisted(() => ({
  back: vi.fn(),
  fetchCombinedWrapped: vi.fn(),
}));

vi.mock("../state/navigation", () => ({
  back: mocks.back,
}));
vi.mock("../stores/wrappedLog", () => ({
  fetchCombinedWrapped: (...a: unknown[]) => mocks.fetchCombinedWrapped(...a),
}));
vi.mock("@shared/components/FeatherIcon.vue", () => ({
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

function renderView() {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(WrappedView);
  app.mount(root);
  return {
    root,
    unmount() {
      app.unmount();
      root.remove();
    },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.fetchCombinedWrapped.mockResolvedValue({
    report: sampleReport(),
    source: "server",
    pendingCount: 0,
  });
});

describe("WrappedView (desktop)", () => {
  it("renders totals, top tracks and streak from the report", async () => {
    const view = renderView();
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain(`Wrapped ${YEAR}`);
    expect(text).toContain("123");
    expect(text).toContain("5h 30m");
    expect(text).toContain("Blue in Green");
    expect(text).toContain("6 days");
    expect(mocks.fetchCombinedWrapped).toHaveBeenCalledWith(YEAR);
    view.unmount();
  });

  it("shows the local-only banner when the report comes from the local log", async () => {
    mocks.fetchCombinedWrapped.mockResolvedValue({
      report: sampleReport(),
      source: "local",
      pendingCount: 3,
    });
    const view = renderView();
    await nextTick();
    await nextTick();
    expect(view.root.textContent).toContain("Local-only report");
    view.unmount();
  });

  it("shows an error state when the fetch fails and back navigates back", async () => {
    mocks.fetchCombinedWrapped.mockRejectedValue(new Error("boom"));
    const view = renderView();
    await nextTick();
    await nextTick();
    expect(view.root.textContent).toContain("Could not load the Wrapped report.");
    view.root.querySelector<HTMLButtonElement>('button[aria-label="Back"]')!.click();
    expect(mocks.back).toHaveBeenCalled();
    view.unmount();
  });

  it("clamps year navigation to the allowed range", async () => {
    const view = renderView();
    await nextTick();
    const next = view.root.querySelector<HTMLButtonElement>('button[aria-label="Next year"]')!;
    next.click();
    await nextTick();
    expect(mocks.fetchCombinedWrapped).toHaveBeenLastCalledWith(YEAR + 1);
    // At next year the button is still enabled (max is currentYear + 1); go again -> stays clamped.
    next.click();
    await nextTick();
    expect(mocks.fetchCombinedWrapped).toHaveBeenLastCalledWith(YEAR + 1);
    view.unmount();
  });
});
