import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
  getMetadata: vi.fn(async () => null),
  issueStreamToken: vi.fn(async (id: number) => ({ token: `tok-${id}` })),
}));
vi.mock("../../api/cast", () => ({
  startDiscovery: vi.fn(async () => {}),
  stopDiscovery: vi.fn(async () => {}),
  castPlay: vi.fn(async () => "session-1"),
  castPause: vi.fn(async () => {}),
  castResume: vi.fn(async () => {}),
}));

HTMLMediaElement.prototype.play = vi.fn(function (this: HTMLMediaElement) {
  this.dispatchEvent(new Event("play"));
  return Promise.resolve();
});
HTMLMediaElement.prototype.pause = vi.fn(function (this: HTMLMediaElement) {
  this.dispatchEvent(new Event("pause"));
});
HTMLMediaElement.prototype.load = vi.fn();

import PlayerBar from "./PlayerBar.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import { replacePlayHistory } from "../../state/playback";
import type { CatalogTrack } from "../../types";

function makeTracks(count: number): CatalogTrack[] {
  return Array.from({ length: count }, (_, index) => ({
    id: index + 1,
    path: `/music/${index + 1}.mp3`,
    title: `Track ${index + 1}`,
    format: "mp3",
  })) as CatalogTrack[];
}

async function flush(): Promise<void> {
  for (let index = 0; index < 5; index++) {
    await Promise.resolve();
    await nextTick();
  }
}

const wrappers: VueWrapper[] = [];

beforeEach(() => {
  setActivePinia(createPinia());
  replacePlayHistory([]);
  useSettingsStore().localServerReady = true;
  document.body.innerHTML = "";
});

afterEach(() => {
  while (wrappers.length) wrappers.pop()!.unmount();
  document.body.innerHTML = "";
});

async function mountPlayer(trackIds = [1, 2, 3, 4]): Promise<VueWrapper> {
  const store = useCatalogStore();
  store.tracks = makeTracks(4);
  store.playContext(trackIds, { shuffle: false });
  const wrapper = mount(PlayerBar, { attachTo: document.body });
  wrappers.push(wrapper);
  await flush();
  return wrapper;
}

describe("PlayerBar shuffle integration", () => {
  it("uses the shuffled queue for Next and drains it exactly once", async () => {
    const wrapper = await mountPlayer();
    const store = useCatalogStore();
    expect(store.currentPlayingTrackId).toBe(1);
    expect(store.queueTrackIds).toEqual([2, 3, 4]);

    await wrapper.find('button[aria-label="Shuffle next track"]').trigger("click");
    await flush();
    expect(useSettingsStore().shuffle).toBe(true);
    expect(store.queueTrackIds).toHaveLength(3);

    const played = [1];
    while (store.queueTrackIds.length > 0) {
      const expected = store.queueTrackIds[0];
      await wrapper.find('button[aria-label="Next track"]').trigger("click");
      await flush();
      expect(store.currentPlayingTrackId).toBe(expected);
      expect(store.queueTrackIds).not.toContain(expected);
      played.push(expected);
    }
    expect(played).toHaveLength(4);
    expect(new Set(played)).toEqual(new Set([1, 2, 3, 4]));
    expect(wrapper.find('button[aria-label="Next track"]').attributes("disabled")).toBeDefined();
  });

  it("auto-advances through the queue on ended", async () => {
    const wrapper = await mountPlayer([1, 2, 3]);
    const store = useCatalogStore();
    const audio = wrapper.find("audio");
    expect(store.currentPlayingTrackId).toBe(1);

    audio.element.dispatchEvent(new Event("ended"));
    await flush();
    expect(store.currentPlayingTrackId).toBe(2);
    expect(store.queueTrackIds).toEqual([3]);
  });
});
