import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
  getMetadata: vi.fn(async () => null),
}));
// OverlayScrollbars drives real scroll layout; inert in happy-dom.
vi.mock("../../composables/useOverlayScrollbars", async () => {
  const { ref } = await import("vue");
  return { useOverlayScrollbars: () => ({ viewportRef: ref(null) }) };
});
vi.mock("../shared/TrackAlbumArt.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("../shared/PlaylistDuplicateDialog.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});

import LibraryTableBody from "./LibraryTableBody.vue";
import CommandPalette from "../modals/CommandPalette.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import {
  closeCommandPalette,
  commandPaletteOpen,
  openCommandPalette,
} from "../../state/commandPalette";
import type { CatalogTrack } from "../../types";

/**
 * R8 regression: the library table's context-menu Escape listener must not
 * close the menu when a deeper handler (the command palette) already consumed
 * the Escape; a plain Escape still closes it.
 */

function makeTrack(p: Partial<CatalogTrack> & { id: number }): CatalogTrack {
  return {
    path: `/m/${p.id}.mp3`,
    root_id: 1,
    title: `Track ${p.id}`,
    artist: "Artist",
    album: "Album",
    album_artist: null,
    genre: null,
    format: "mp3",
    mtime_secs: 0,
    has_cover: false,
    play_count: 0,
    ...p,
  } as CatalogTrack;
}

const wrappers: VueWrapper[] = [];

function mountComp(comp: unknown): VueWrapper {
  const w = mount(comp as never, { attachTo: document.body });
  wrappers.push(w);
  return w;
}

function keydown(target: Element | Document, key: string): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  target.dispatchEvent(e);
  return e;
}

function menuOpen(): boolean {
  return [...document.body.querySelectorAll("button")].some((b) =>
    b.textContent?.includes("Add to queue"),
  );
}

beforeEach(() => {
  setActivePinia(createPinia());
  vi.clearAllMocks();
  closeCommandPalette();
  document.body.innerHTML = "";
  useSettingsStore().localServerReady = true;
  const store = useCatalogStore();
  store.tracks = [makeTrack({ id: 1 }), makeTrack({ id: 2 })];
});

afterEach(() => {
  while (wrappers.length > 0) wrappers.pop()!.unmount();
  closeCommandPalette();
  document.body.innerHTML = "";
});

describe("LibraryTableBody context-menu Escape (R8)", () => {
  it("palette Escape closes the palette but not the table's background menu", async () => {
    const table = mountComp(LibraryTableBody);
    mountComp(CommandPalette);

    // Open a row context menu (tbody rows carry the @contextmenu handler;
    // the first tr in the table is the header row).
    const row = table.find("tbody tr");
    expect(row.exists(), "a table row rendered").toBe(true);
    await row.trigger("contextmenu");
    await nextTick();
    await new Promise((r) => setTimeout(r, 0)); // menu watch registers listeners
    expect(menuOpen(), "context menu opened").toBe(true);

    // Palette open, Escape in its input: the palette consumes the event.
    openCommandPalette();
    await nextTick();
    await nextTick();
    const paletteInput = document.body.querySelector<HTMLInputElement>("input[role='combobox']")!;
    keydown(paletteInput, "Escape");
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(menuOpen(), "background menu must survive the palette's Escape").toBe(true);

    // Control: a plain Escape with the palette closed closes the menu.
    keydown(document.body, "Escape");
    await nextTick();
    expect(menuOpen()).toBe(false);
  });
});
