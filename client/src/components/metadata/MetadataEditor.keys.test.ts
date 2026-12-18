import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

// Tauri plugins and the catalog api are stubbed; heavy child components are
// replaced with inert stubs so the mount stays focused on the keyboard handler.
vi.mock("@tauri-apps/plugin-fs", () => ({ readFile: vi.fn(async () => new Uint8Array()) }));
vi.mock("@tauri-apps/plugin-shell", () => ({ open: vi.fn(async () => null) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ confirm: vi.fn(async () => false) }));
vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
  getMetadata: vi.fn(async () => null),
  getCoverBlob: vi.fn(async () => null),
}));
vi.mock("./AutoTagSuggestions.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("./GenreCombobox.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("./WikipediaCoverModal.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("../shared/TooltipPopover.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});

import MetadataEditor from "./MetadataEditor.vue";
import CommandPalette from "../modals/CommandPalette.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import {
  closeCommandPalette,
  openCommandPalette,
} from "../../state/commandPalette";
import type { CatalogTrack } from "../../types";

/**
 * R1 regression: the editor's document-level onPanelKeydown must not undo,
 * redo, or discard behind the open command palette, and must not hijack
 * native text undo inside its own fields. Ordinary editor shortcuts keep
 * working while the palette is closed.
 */

function makeTrack(p: Partial<CatalogTrack> & { id: number }): CatalogTrack {
  return {
    path: `/m/${p.id}.mp3`,
    root_id: 1,
    title: `Track ${p.id}`,
    artist: null,
    album: null,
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

function keydown(target: Element | Document, key: string, opts: KeyboardEventInit = {}): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...opts });
  target.dispatchEvent(e);
  return e;
}

function titleInput(wrapper: VueWrapper): HTMLInputElement {
  const input = wrapper.find('input[type="text"]');
  expect(input.exists(), "editor title input rendered").toBe(true);
  return input.element as HTMLInputElement;
}

beforeEach(() => {
  setActivePinia(createPinia());
  closeCommandPalette();
  document.body.innerHTML = "";
  useSettingsStore().localServerReady = true;
  const store = useCatalogStore();
  store.tracks = [makeTrack({ id: 1, title: "Original Title" })];
  store.setSelection([1]);
});

afterEach(() => {
  while (wrappers.length > 0) wrappers.pop()!.unmount();
  closeCommandPalette();
  document.body.innerHTML = "";
});

describe("MetadataEditor onPanelKeydown vs the command palette (R1)", () => {
  it("Ctrl+Z in the palette input neither undoes the editor nor kills native text undo", async () => {
    const store = useCatalogStore();
    const undoSpy = vi.spyOn(store, "undo");
    const editor = mountComp(MetadataEditor);
    mountComp(CommandPalette);
    expect(titleInput(editor).value).toBe("Original Title");

    openCommandPalette();
    await nextTick();
    await nextTick();
    const paletteInput = document.body.querySelector<HTMLInputElement>("input[role='combobox']")!;
    expect(paletteInput).toBeTruthy();

    const e = keydown(paletteInput, "z", { ctrlKey: true });
    expect(undoSpy, "no app-level undo behind the palette").not.toHaveBeenCalled();
    expect(e.defaultPrevented, "native text undo in the palette input stays live").toBe(false);
  });

  it("Ctrl+Shift+Z in the palette input does not redo behind the palette", async () => {
    const store = useCatalogStore();
    const redoSpy = vi.spyOn(store, "redo");
    mountComp(MetadataEditor);
    mountComp(CommandPalette);
    openCommandPalette();
    await nextTick();
    await nextTick();
    const paletteInput = document.body.querySelector<HTMLInputElement>("input[role='combobox']")!;
    keydown(paletteInput, "z", { ctrlKey: true, shiftKey: true });
    expect(redoSpy).not.toHaveBeenCalled();
  });

  it("Escape with the palette open does not discard the editor's edits", async () => {
    const editor = mountComp(MetadataEditor);
    mountComp(CommandPalette);
    const input = titleInput(editor);
    input.value = "Edited Title";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();
    expect(input.value).toBe("Edited Title");

    openCommandPalette();
    await nextTick();
    await nextTick();
    // Focus dropped to body: the palette's own dialog handler never sees this.
    keydown(document.body, "Escape");
    await nextTick();
    expect(input.value, "editor edits survive palette Escape").toBe("Edited Title");
  });

  it("ordinary editor shortcuts still work while the palette is closed", async () => {
    const store = useCatalogStore();
    const undoSpy = vi.spyOn(store, "undo");
    const editor = mountComp(MetadataEditor);
    const input = titleInput(editor);
    input.value = "Edited Title";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();

    // Ctrl+Z on a non-editable target runs the editor's app-level undo.
    const e = keydown(document.body, "z", { ctrlKey: true });
    expect(undoSpy).toHaveBeenCalledOnce();
    expect(e.defaultPrevented).toBe(true);

    // Escape on a non-editable target discards (form resets from the track).
    keydown(document.body, "Escape");
    await nextTick();
    expect(input.value).toBe("Original Title");
  });

  it("Ctrl+Z inside an editor field preserves native text undo (palette closed)", async () => {
    const store = useCatalogStore();
    const undoSpy = vi.spyOn(store, "undo");
    const editor = mountComp(MetadataEditor);
    const input = titleInput(editor);
    const e = keydown(input, "z", { ctrlKey: true });
    expect(undoSpy, "no app-level undo while typing in a field").not.toHaveBeenCalled();
    expect(e.defaultPrevented, "field keeps its native undo").toBe(false);
  });
});
