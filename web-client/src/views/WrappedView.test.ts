import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import WrappedView from "./WrappedView.vue";
import type { WrappedReport } from "@shared/api";

const mocks = vi.hoisted(() => ({
  back: vi.fn(),
  push: vi.fn(),
  fetchCombinedWrapped: vi.fn(),
}));

vi.mock("vue-router", () => ({
  useRouter: () => ({ back: mocks.back, push: mocks.push }),
  useRoute: () => ({ params: { year: String(new Date().getFullYear()) } }),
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

describe("WrappedView", () => {
  it("renders totals, top tracks and streak from the report", async () => {
    const view = renderView();
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain(`Wrapped ${YEAR}`);
    expect(text).toContain("123"); // plays
    expect(text).toContain("5h 30m"); // listening time
    expect(text).toContain("Blue in Green");
    expect(text).toContain("Miles Davis");
    expect(text).toContain("6 days"); // streak
    expect(mocks.fetchCombinedWrapped).toHaveBeenCalledWith(YEAR, undefined);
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

  it("shows an error state when the fetch fails", async () => {
    mocks.fetchCombinedWrapped.mockRejectedValue(new Error("boom"));
    const view = renderView();
    await nextTick();
    await nextTick();
    expect(view.root.textContent).toContain("Could not load the Wrapped report.");
    view.unmount();
  });

  it("navigates years via the router and back button works", async () => {
    const view = renderView();
    await nextTick();
    view.root.querySelector<HTMLButtonElement>('button[aria-label="Next year"]')!.click();
    await nextTick();
    expect(mocks.push).toHaveBeenCalledWith({ name: "wrapped", params: { year: YEAR + 1 } });
    view.root.querySelector<HTMLButtonElement>('button[aria-label="Back"]')!.click();
    expect(mocks.back).toHaveBeenCalled();
    view.unmount();
  });
});
