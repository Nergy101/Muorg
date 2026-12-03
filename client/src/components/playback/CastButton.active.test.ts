import { describe, expect, it, beforeEach, vi } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";

vi.mock("../../api/cast", () => ({
  startDiscovery: vi.fn(async () => {}),
  stopDiscovery: vi.fn(async () => {}),
  castPlay: vi.fn(async () => "session-1"),
}));

import CastButton from "./CastButton.vue";
import { useCastStore } from "../../stores/cast";

describe("CastButton active state", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
  });

  it("shows the filled cast icon while casting", () => {
    const cast = useCastStore();
    cast.castStatus = { status: "playing", positionSecs: 0 };
    const wrapper = mount(CastButton, { attachTo: document.body });
    const classes = wrapper.find("button").classes();
    expect(classes).toContain("text-on-surface");
    expect(classes).not.toContain("text-accent");
    // the -fill mage icon is the only one whose paths carry fill="currentColor"
    expect(wrapper.find("button").html()).toContain('fill="currentColor"');
    // active icon is partly see-through, not solid
    expect(wrapper.find("button svg").attributes("class")).toContain("opacity-60");
    wrapper.unmount();
  });

  it("is neutral with the outline icon when idle", () => {
    const cast = useCastStore();
    cast.castStatus = { status: "idle" };
    const wrapper = mount(CastButton, { attachTo: document.body });
    const classes = wrapper.find("button").classes();
    expect(classes).toContain("text-on-surface-variant");
    expect(wrapper.find("button").html()).not.toContain('fill="currentColor"');
    wrapper.unmount();
  });
});
