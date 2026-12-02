import { describe, expect, it, beforeEach } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import Sidebar from "./Sidebar.vue";
import { useCatalogStore } from "../../stores/catalog";
import { usePlaylistStore } from "../../stores/playlists";
import { useSettingsStore } from "../../stores/settings";

describe("Sidebar playing indicator", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  function mountSidebar() {
    const catalog = useCatalogStore();
    const playlists = usePlaylistStore();
    const settings = useSettingsStore();
    playlists.playlists = [
      { id: 1, name: "Mix A", icon: null, track_count: 3, smart_rules: null, sort_order: 0, pinned: false },
      { id: 2, name: "Mix B", icon: null, track_count: 5, smart_rules: null, sort_order: 1, pinned: false },
    ] as never;
    void settings;
    return { wrapper: mount(Sidebar), catalog };
  }

  it("shows the 3-bar animation on the playing playlist row", async () => {
    const { wrapper, catalog } = mountSidebar();
    catalog.setPlayingFromPlaylistId(2);
    await wrapper.vm.$nextTick();
    const rows = wrapper.findAll(".pl-item");
    expect(rows).toHaveLength(2);
    const bars = rows[1].findAll('[style*="animation"]');
    expect(bars).toHaveLength(3);
    expect(rows[0].findAll('[style*="animation"]')).toHaveLength(0);
  });

  it("hides the animation when no playlist is playing", () => {
    const { wrapper } = mountSidebar();
    expect(wrapper.findAll('[style*="animation"]')).toHaveLength(0);
  });
});
