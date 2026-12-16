import { beforeEach, describe, expect, it, vi } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));
vi.mock("@tauri-apps/plugin-fs", () => ({
  readTextFile: vi.fn(async () => ""),
  writeTextFile: vi.fn(async () => {}),
  BaseDirectory: { AppConfig: 0 },
}));
vi.mock("../api/client", () => ({
  getBackendMode: vi.fn(async () => "local"),
  setBackendMode: vi.fn(async () => {}),
}));
vi.mock("../api/catalog", () => ({
  getCover: vi.fn(async () => null),
  setRating: vi.fn(async () => {}),
  patchMetadata: vi.fn(async () => {}),
  getLatestBackup: vi.fn(async () => null),
  streamTracks: vi.fn(async function* () {}),
}));

import SearchView from "./SearchView.vue";
import TrackContextMenu from "../shared/TrackContextMenu.vue";
import { useCatalogStore } from "../../stores/catalog";

const TRACK = {
  id: 1,
  path: "/music/1.mp3",
  title: "One",
  artist: "Artist",
  album: "Album",
  album_artist: "Artist",
  format: "flac",
  duration_secs: 60,
  rating: null,
  has_cover: false,
  year: 2020,
} as never;

describe("SearchView track row context menu", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
  });

  async function mountWithResults() {
    const store = useCatalogStore();
    store.tracks = [TRACK];
    store.setSearchQuery("one");
    const wrapper = mount(SearchView, { attachTo: document.body });
    await wrapper.vm.$nextTick();
    return wrapper;
  }

  it("opens the shared track context menu on right-click of a result row", async () => {
    const wrapper = await mountWithResults();
    const row = wrapper.find("[data-track-id]");
    expect(row.exists()).toBe(true);
    await row.trigger("contextmenu", { clientX: 10, clientY: 20 });
    await wrapper.vm.$nextTick();
    expect(wrapper.findComponent(TrackContextMenu).exists()).toBe(true);
  });

  it("opens the shared track context menu from the 3-dots menu button", async () => {
    const wrapper = await mountWithResults();
    const btn = wrapper.find('[aria-label="More actions"]');
    expect(btn.exists()).toBe(true);
    await btn.trigger("click", { clientX: 30, clientY: 40 });
    await wrapper.vm.$nextTick();
    expect(wrapper.findComponent(TrackContextMenu).exists()).toBe(true);
  });
});
