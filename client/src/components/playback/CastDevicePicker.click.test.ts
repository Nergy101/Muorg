import { describe, expect, it, beforeEach, vi } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";

vi.mock("../../api/cast", () => ({
  startDiscovery: vi.fn(async () => {}),
  stopDiscovery: vi.fn(async () => {}),
  castPlay: vi.fn(async () => "session-1"),
}));

import CastButton from "./CastButton.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useCastStore } from "../../stores/cast";
import * as castApi from "../../api/cast";
import type { CatalogTrack } from "../../types";

describe("CastButton device click", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
  });

  function seed() {
    const catalog = useCatalogStore();
    catalog.tracks = [{ id: 42, path: "/music/a.mp3", title: "Song" } as CatalogTrack];
    catalog.selectedTrackIds = [42];
    const cast = useCastStore();
    cast.discoveredDevices = [
      { id: "dev1", name: "Keuken", address: "192.168.1.97", port: 8009 },
    ];
    return { catalog, cast };
  }

  it("clicking a device calls castPlay with the device address/port and selected track", async () => {
    seed();
    const wrapper = mount(CastButton, { attachTo: document.body });
    // open the picker
    await wrapper.find("button").trigger("click");
    await wrapper.vm.$nextTick();
    // the picker is teleported to body
    const deviceBtn = document.body.querySelectorAll("button");
    const target = [...deviceBtn].find((b) => b.textContent?.includes("Keuken"));
    expect(target, "device button rendered in teleported picker").toBeTruthy();
    target!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    target!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await new Promise((r) => setTimeout(r, 50));
    expect(castApi.castPlay).toHaveBeenCalledWith(
      42,
      "192.168.1.97",
      8009,
      expect.objectContaining({ id: 42, title: "Song" }),
    );
    wrapper.unmount();
  });
});
