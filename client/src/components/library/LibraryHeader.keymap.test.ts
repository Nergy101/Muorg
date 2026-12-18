import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia, type Pinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
}));

import LibraryHeader from "./LibraryHeader.vue";
import {
  closeCommandPalette,
  closeKeyMap,
  commandPaletteOpen,
  keyMapOpen,
} from "../../state/commandPalette";

/**
 * R7 regression: LibraryHeader is orphaned (nothing mounts it), but its
 * document-level mod+K handler used to emit openKeyMap — remounting
 * LibraryTable would double-fire with TopBar's live mod+K palette toggle.
 * The keyboard branch is neutralized; the header's key-map *button* keeps
 * working.
 */

let wrapper: VueWrapper | null = null;
let pinia: Pinia;

beforeEach(() => {
  pinia = createPinia();
  setActivePinia(pinia);
  closeCommandPalette();
  closeKeyMap();
  document.body.innerHTML = "";
  wrapper = mount(LibraryHeader, {
    attachTo: document.body,
    props: { activeTab: "library", sidebarCollapsed: false },
    global: { plugins: [pinia] },
  });
});

afterEach(() => {
  wrapper?.unmount();
  wrapper = null;
  closeCommandPalette();
  closeKeyMap();
  document.body.innerHTML = "";
});

describe("LibraryHeader dormant mod+K (R7)", () => {
  it("mod+K no longer fires from the header (no double-fire with TopBar)", async () => {
    document.dispatchEvent(
      new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true, cancelable: true }),
    );
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(keyMapOpen.value).toBe(false);
    expect(wrapper!.emitted("openKeyMap") ?? []).toHaveLength(0);
  });

  it("the header's key-map button still emits openKeyMap", async () => {
    const button = wrapper!.find("button[aria-label='Key map']");
    expect(button.exists(), "key-map button rendered").toBe(true);
    await button.trigger("click");
    expect(wrapper!.emitted("openKeyMap")).toHaveLength(1);
  });
});
