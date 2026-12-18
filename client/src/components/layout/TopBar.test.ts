import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia, type Pinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

// TopBar's deeper collaborators are stubbed at the module edge; the catalog
// and settings stores are real (their api/tauri imports load fine in
// happy-dom, as the other store suites show).
vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
}));
vi.mock("../../stores/assistant", () => ({
  useAssistantStore: () => ({ toggle: vi.fn() }),
}));
vi.mock("@shared/composables/useDictation", async () => {
  const { ref } = await import("vue");
  return {
    useDictation: () => ({ recording: ref(false), busy: ref(false), toggle: vi.fn() }),
  };
});
vi.mock("./ProfileBadge.vue", () => ({ default: { template: "<div />" } }));

import TopBar from "./TopBar.vue";
import {
  closeCommandPalette,
  commandPaletteOpen,
} from "../../state/commandPalette";

/**
 * TopBar owns the desktop mod+K binding: it used to focus the search field,
 * now it toggles the command palette. The palette button is the clickable
 * fallback for environments where the combo is reserved.
 */

let wrapper: VueWrapper | null = null;
let pinia: Pinia;

beforeEach(() => {
  pinia = createPinia();
  setActivePinia(pinia);
  closeCommandPalette();
  document.body.innerHTML = "";
  wrapper = mount(TopBar, {
    attachTo: document.body,
    global: { plugins: [pinia] },
  });
});

afterEach(() => {
  wrapper?.unmount();
  wrapper = null;
  closeCommandPalette();
  document.body.innerHTML = "";
});

describe("TopBar command palette binding", () => {
  it("has a clickable palette button (the mod+K fallback)", async () => {
    const button = wrapper!.find("button[aria-label='Command palette']");
    expect(button.exists(), "palette button rendered").toBe(true);
    expect(button.attributes("title")).toContain("K");
    await button.trigger("click");
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("mod+K toggles the palette instead of focusing the search field", async () => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true, cancelable: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(true);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true, cancelable: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("meta+K (macOS) toggles the palette too", async () => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, bubbles: true, cancelable: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("respects mod+K events already consumed by a deeper handler", async () => {
    const inner = document.createElement("div");
    document.body.append(inner);
    inner.addEventListener("keydown", (e) => e.preventDefault());
    inner.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true, cancelable: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("ignores mod+K key repeat (no open/close flicker while held)", async () => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, repeat: true, bubbles: true, cancelable: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("the search placeholder no longer advertises mod+K for search focus", () => {
    const input = wrapper!.find("input.topbar-search");
    expect(input.exists()).toBe(true);
    expect(input.attributes("placeholder")).toBe("Search tracks, albums, artists…");
  });
});
