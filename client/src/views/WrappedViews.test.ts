import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import WrappedOverviewView from "./WrappedOverviewView.vue";
import WrappedTopView from "./WrappedTopView.vue";
import WrappedCalendarView from "./WrappedCalendarView.vue";
import { useWrapped } from "../composables/useWrapped";
import { currentView, navigate } from "../state/navigation";
import type { WrappedReport } from "@shared/api";

const mocks = vi.hoisted(() => ({
  fetchCombinedWrapped: vi.fn(),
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
    daily: [
      { day_unix: Date.UTC(YEAR, 0, 10) / 1000, plays: 4, listening_secs: 1800 },
      { day_unix: Date.UTC(YEAR, 5, 15) / 1000, plays: 10, listening_secs: 3600 },
    ],
    weekly: [{ week_unix: Date.UTC(YEAR, 5, 14) / 1000, plays: 10, listening_secs: 3600 }],
    hours: [
      { hour: 9, plays: 3, listening_secs: 1200 },
      { hour: 21, plays: 7, listening_secs: 2400 },
    ],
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
  navigate({ name: "home" });
  await useWrapped().load();
});

describe("desktop Wrapped reel", () => {
  it("overview renders totals, streak, monthly chart and ratings", async () => {
    navigate({ name: "wrapped" });
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain(`Wrapped ${YEAR}`);
    expect(text).toContain("123"); // plays
    expect(text).toContain("5h 30m"); // listening time
    expect(text).toContain("6 days"); // streak
    expect(text).toContain("Listening by month");
    expect(mocks.fetchCombinedWrapped).toHaveBeenCalledWith(YEAR);
    view.unmount();
  });

  it("top screen renders top tracks with play counts", async () => {
    navigate({ name: "wrapped-top" });
    const view = renderView(WrappedTopView);
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain("Blue in Green");
    expect(text).toContain("5 plays");
    expect(text).toContain("Studio PC");
    view.unmount();
  });

  it("calendar screen renders month axis, hour axis 0-23 and weekday labels", async () => {
    navigate({ name: "wrapped-calendar" });
    const view = renderView(WrappedCalendarView);
    await nextTick();
    await nextTick();
    const text = view.root.textContent ?? "";
    expect(text).toContain("Daily listening");
    expect(text).toContain("By hour of day");
    expect(text).toContain("By weekday");
    // hour x-axis labels 0..23
    for (const h of [0, 9, 21, 23]) expect(text).toContain(String(h));
    // month labels appear on the daily strip (Jan and Jun for the sample days)
    expect(text).toContain("Jan");
    expect(text).toContain("Jun");
    view.unmount();
  });

  it("clicking the reel advances to the next view", async () => {
    navigate({ name: "wrapped" });
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    (view.root.firstElementChild as HTMLElement).click();
    await nextTick();
    expect(currentView.value.name).toBe("wrapped-top");
    view.unmount();
  });

  it("auto-advance walks the whole reel and loops back to the first view", async () => {
    vi.useFakeTimers();
    try {
      const { defineComponent, h } = await import("vue");
      const Harness = defineComponent({
        setup() {
          return () => {
            const n = currentView.value.name;
            if (n === "wrapped") return h(WrappedOverviewView);
            if (n === "wrapped-top") return h(WrappedTopView);
            if (n === "wrapped-calendar") return h(WrappedCalendarView);
            return h("div");
          };
        },
      });
      navigate({ name: "wrapped" });
      const view = renderView(Harness);
      await nextTick();
      await nextTick();
      vi.advanceTimersByTime(7500);
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-top");
      vi.advanceTimersByTime(7500);
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-calendar");
      vi.advanceTimersByTime(7500);
      await nextTick();
      expect(currentView.value.name).toBe("wrapped");
      view.unmount();
    } finally {
      vi.useRealTimers();
    }
  });

  it("auto-advance is not stalled by the pointer hovering the card", async () => {
    vi.useFakeTimers();
    try {
      navigate({ name: "wrapped" });
      const view = renderView(WrappedOverviewView);
      await nextTick();
      await nextTick();
      // Desktop: the pointer rests over the window; hovering must not pause the reel.
      (view.root.firstElementChild as HTMLElement).dispatchEvent(new MouseEvent("mouseenter"));
      vi.advanceTimersByTime(7500);
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-top");
      view.unmount();
    } finally {
      vi.useRealTimers();
    }
  });

  it("manual navigation (segment tap) stops the auto-advance — the reel stands still", async () => {
    vi.useFakeTimers();
    try {
      navigate({ name: "wrapped" });
      const view = renderView(WrappedOverviewView);
      await nextTick();
      await nextTick();
      view.root.querySelector<HTMLButtonElement>('button[aria-label="Go to Top fives"]')!.click();
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-top");
      vi.advanceTimersByTime(30000);
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-top"); // no auto-advance anymore
      view.unmount();
    } finally {
      vi.useRealTimers();
    }
  });

  it("leaving the reel re-arms the auto-advance", async () => {
    vi.useFakeTimers();
    try {
      navigate({ name: "wrapped" });
      const view = renderView(WrappedOverviewView);
      await nextTick();
      await nextTick();
      (view.root.firstElementChild as HTMLElement).click(); // manual -> wrapped-top, auto off
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-top");
      navigate({ name: "settings" }); // leave the reel
      await nextTick(); // let the leave be observed before re-entering
      navigate({ name: "wrapped" }); // re-enter at the first screen
      vi.advanceTimersByTime(7500);
      await nextTick();
      expect(currentView.value.name).toBe("wrapped-top"); // auto-advance is back on
      view.unmount();
    } finally {
      vi.useRealTimers();
    }
  });

  it("ArrowRight advances and does not propagate to app-level shortcuts", async () => {
    navigate({ name: "wrapped" });
    const view = renderView(WrappedOverviewView);
    await nextTick();
    await nextTick();
    const other = vi.fn();
    document.addEventListener("keydown", other);
    const evt = new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true });
    window.dispatchEvent(evt);
    await nextTick();
    expect(currentView.value.name).toBe("wrapped-top");
    expect(other).not.toHaveBeenCalled();
    document.removeEventListener("keydown", other);
    view.unmount();
  });
});
