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

  it("shows light green with the outline icon while casting", () => {
    const cast = useCastStore();
    cast.castStatus = { status: "playing", positionSecs: 0 };
    const wrapper = mount(CastButton, { attachTo: document.body });
    const classes = wrapper.find("button").classes();
    expect(classes).toContain("text-green-400");
    // outline icon: no filled paths
    expect(wrapper.find("button").html()).not.toContain('fill="currentColor"');
    wrapper.unmount();
  });

  it("is neutral when idle", () => {
    const cast = useCastStore();
    cast.castStatus = { status: "idle" };
    const wrapper = mount(CastButton, { attachTo: document.body });
    const classes = wrapper.find("button").classes();
    expect(classes).not.toContain("text-green-400");
    expect(classes).toContain("text-on-surface-variant");
    wrapper.unmount();
  });
});
