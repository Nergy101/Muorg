import { describe, expect, it, beforeEach } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import Sidebar from "./Sidebar.vue";
import { useCatalogStore } from "../../stores/catalog";
import { usePlaylistStore } from "../../stores/playlists";
import { isPlayingNow } from "../../state/playback";

/** Reproduces the exact action order of PlaylistsView.playPlaylist /
 *  PlaylistContextMenu.playNow / assistant.playPlaylistOption, then checks
 *  the sidenav row. */
describe("Sidebar playing indicator via real play path", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("shows bars after setQueueFromContext + setPlayRequestTrackId + setPlayingFromPlaylistId", async () => {
    const catalog = useCatalogStore();
    const playlists = usePlaylistStore();
    playlists.playlists = [
      { id: 7, name: "Road trip", icon: null, track_count: 3, smart_rules: null, sort_order: 0, pinned: false },
    ] as never;

    // same order as the play handlers: context queue first, flag last
    catalog.setQueueFromContext([11, 12, 13]);
    catalog.setSelection([11]);
    catalog.setPlayRequestTrackId(11);
    catalog.setPlayingFromPlaylistId(7);
    isPlayingNow.value = true; // audio element is playing

    const wrapper = mount(Sidebar);
    await wrapper.vm.$nextTick();

    expect(catalog.playingFromPlaylistId).toBe(7);
    const row = wrapper.findAll(".pl-item")[0];
    const bars = row.findAll('[style*="animation"]');
    expect(bars.length).toBe(3);
    expect(bars[0].attributes("style")).toContain("animation: eq ");
  });
});
