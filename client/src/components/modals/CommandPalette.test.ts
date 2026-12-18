import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

// The catalog store's api module is stubbed, like the other catalog suites;
// the palette's play path (setQueueFromContext/setSelection/
// setPlayRequestTrackId) is pure state, so no network behavior is needed.
vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
}));

import CommandPalette from "./CommandPalette.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import { currentView, metadataEditorOpen } from "../../state/navigation";
import { playerAudioEl } from "../../state/playerControls";
import { isPlayingNow } from "../../state/playback";
import {
  closeCommandPalette,
  closeKeyMap,
  commandPaletteOpen,
  keyMapOpen,
  openCommandPalette,
} from "../../state/commandPalette";
import type { CatalogTrack } from "../../types";

/**
 * The desktop command palette, mounted against the real catalog store and the
 * real navigation/playback state modules — dispatch is asserted through the
 * state those actions write, not through mocks.
 */

function makeTrack(p: Partial<CatalogTrack> & { id: number }): CatalogTrack {
  return {
    path: `/m/${p.id}.mp3`,
    root_id: 1,
    title: `t${p.id}`,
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

/** A fake player element with controllable paused state and spyable transport. */
function fakeAudio(startPaused = true) {
  let paused = startPaused;
  const el = document.createElement("audio");
  Object.defineProperty(el, "paused", { get: () => paused, configurable: true });
  const play = vi.fn(() => {
    paused = false;
    return Promise.resolve();
  });
  const pause = vi.fn(() => {
    paused = true;
  });
  el.play = play;
  el.pause = pause;
  return { el, play, pause, setPaused: (v: boolean) => { paused = v; } };
}

let wrapper: VueWrapper | null = null;

function mountPalette(): void {
  wrapper = mount(CommandPalette, { attachTo: document.body });
}

async function openPalette(): Promise<{ dialog: HTMLElement; input: HTMLInputElement }> {
  openCommandPalette();
  await nextTick();
  await nextTick(); // the open watch focuses the input after a tick
  const dialog = document.body.querySelector<HTMLElement>("[role='dialog']");
  const input = document.body.querySelector<HTMLInputElement>("input[role='combobox']");
  expect(dialog, "palette dialog rendered").toBeTruthy();
  expect(input, "palette input rendered").toBeTruthy();
  return { dialog: dialog!, input: input! };
}

async function typeQuery(input: HTMLInputElement, q: string): Promise<void> {
  input.value = q;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

function keydown(el: Element, key: string, opts: KeyboardEventInit = {}): void {
  el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...opts }));
}

function optionTexts(): string[] {
  return [...document.body.querySelectorAll("[role='option']")].map((o) => o.textContent ?? "");
}

beforeEach(() => {
  setActivePinia(createPinia());
  closeCommandPalette();
  closeKeyMap();
  metadataEditorOpen.value = false;
  isPlayingNow.value = false;
  playerAudioEl.value = null;
  document.body.innerHTML = "";
  // The startup-modal guard reads these; default backendMode is "local" and
  // localServerReady starts false, which would block every palette opening.
  useSettingsStore().localServerReady = true;
});

afterEach(() => {
  wrapper?.unmount();
  wrapper = null;
  closeCommandPalette();
  closeKeyMap();
  document.body.innerHTML = "";
});

describe("desktop CommandPalette open/close", () => {
  it("opens as an accessible modal dialog and focuses the input", async () => {
    mountPalette();
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
    const { dialog, input } = await openPalette();
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.getAttribute("aria-label")).toBe("Command palette");
    expect(input.getAttribute("aria-autocomplete")).toBe("list");
    expect(document.activeElement).toBe(input);
  });

  it("closes on Escape", async () => {
    mountPalette();
    const { input } = await openPalette();
    keydown(input, "Escape");
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
  });

  it("closes on a backdrop click", async () => {
    mountPalette();
    const { dialog } = await openPalette();
    dialog.parentElement!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("restores focus to the previously focused element on close", async () => {
    mountPalette();
    const button = document.createElement("button");
    document.body.append(button);
    button.focus();
    const { input } = await openPalette();
    expect(document.activeElement).toBe(input);
    keydown(input, "Escape");
    await nextTick();
    expect(document.activeElement).toBe(button);
  });

  it("keeps Tab focus inside the dialog", async () => {
    mountPalette();
    const { input } = await openPalette();
    keydown(input, "Tab");
    await nextTick();
    expect(document.activeElement).toBe(input);
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("ignores Enter while an IME composition is active", async () => {
    mountPalette();
    const audio = fakeAudio();
    playerAudioEl.value = audio.el;
    const { input } = await openPalette();
    keydown(input, "Enter", { isComposing: true });
    await nextTick();
    expect(commandPaletteOpen.value).toBe(true);
    expect(audio.play).not.toHaveBeenCalled();
  });

  it("refuses to open while bulk progress is up", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.setBulkProgress({ current: 1, total: 10 });
    openCommandPalette();
    await nextTick();
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
  });

  it("refuses to open while the local server is still starting", async () => {
    mountPalette();
    // backendMode defaults to "local"; localServerReady false = startup modal up.
    useSettingsStore().localServerReady = false;
    openCommandPalette();
    await nextTick();
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
  });
});

describe("desktop CommandPalette filtering", () => {
  it("shows grouped actions on an empty query, with no music group", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.tracks = [makeTrack({ id: 1, title: "Hello" })];
    const { dialog } = await openPalette();
    const text = dialog.textContent ?? "";
    expect(text).toContain("Actions");
    expect(text).toContain("Navigate");
    expect(text).not.toContain("Music");
    expect(text).toContain("Play");
    expect(text).toContain("Go to Settings");
  });

  it("filters entries by the query text", async () => {
    mountPalette();
    const { input } = await openPalette();
    await typeQuery(input, "settings");
    const options = optionTexts();
    expect(options.some((t) => t.includes("Go to Settings"))).toBe(true);
    expect(options.some((t) => t.includes("Go to Home"))).toBe(false);
  });

  it("searches local music only while there is a query", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.tracks = [
      makeTrack({ id: 1, title: "Hello World", artist: "Foo Fighters", album: "One" }),
      makeTrack({ id: 2, title: "Other Song", artist: "Baz" }),
    ];
    const { input, dialog } = await openPalette();
    await typeQuery(input, "hello");
    const text = dialog.textContent ?? "";
    expect(text).toContain("Music");
    expect(text).toContain("Hello World");
    expect(text).not.toContain("Other Song");
    expect(text).toContain("Foo Fighters — One");
  });

  it("matches music by artist via the hint field", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.tracks = [
      makeTrack({ id: 1, title: "Song A", artist: "Foo Fighters" }),
      makeTrack({ id: 2, title: "Song B", artist: "Someone Else" }),
    ];
    const { input } = await openPalette();
    await typeQuery(input, "fighters");
    const options = optionTexts();
    expect(options.some((t) => t.includes("Song A"))).toBe(true);
    expect(options.some((t) => t.includes("Song B"))).toBe(false);
  });
});

describe("desktop CommandPalette keyboard + dispatch", () => {
  it("moves the active option with ArrowDown and runs it with Enter", async () => {
    mountPalette();
    const { input } = await openPalette();
    // Empty query, nothing selected/queued: rows are Play, Keyboard shortcuts,
    // then the Navigate group.
    expect(input.getAttribute("aria-activedescendant")).toContain("play-pause");
    keydown(input, "ArrowDown");
    await nextTick();
    expect(input.getAttribute("aria-activedescendant")).toContain("opt-keymap");
    keydown(input, "Enter");
    await nextTick();
    // The Keyboard shortcuts action opens the key map (real state module) and
    // the palette has closed.
    expect(keyMapOpen.value).toBe(true);
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("toggles play/pause through the registered player element without optimistic state", async () => {
    mountPalette();
    const audio = fakeAudio(true);
    playerAudioEl.value = audio.el;
    const { input, dialog } = await openPalette();
    expect(dialog.textContent).toContain("Play");
    keydown(input, "Enter"); // first row: Play
    await nextTick();
    expect(audio.play).toHaveBeenCalledOnce();
    // No optimistic write: isPlayingNow follows the element's own events
    // (PlayerBar mirrors @play/@pause into it), not the palette.
    expect(isPlayingNow.value).toBe(false);

    // Simulate PlayerBar mirroring the play event, then reopen: the action
    // now reads Pause and pauses the element.
    isPlayingNow.value = true;
    const again = await openPalette();
    expect(again.dialog.textContent).toContain("Pause");
    keydown(again.input, "Enter");
    await nextTick();
    expect(audio.pause).toHaveBeenCalledOnce();
  });

  it("does not leave isPlayingNow stuck when play() rejects", async () => {
    mountPalette();
    const el = document.createElement("audio");
    Object.defineProperty(el, "paused", { get: () => true });
    el.play = vi.fn(() => Promise.reject(new Error("denied")));
    el.pause = vi.fn();
    playerAudioEl.value = el;
    const { input } = await openPalette();
    keydown(input, "Enter");
    await nextTick();
    await Promise.resolve(); // let the rejection land
    expect(isPlayingNow.value).toBe(false);
  });

  it("runs navigation actions through the view stack", async () => {
    mountPalette();
    const { input } = await openPalette();
    await typeQuery(input, "queue");
    keydown(input, "Enter");
    await nextTick();
    expect(currentView.value.name).toBe("queue");
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("plays a music result via the catalog play-request path", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.tracks = [
      makeTrack({ id: 1, title: "Hello World", artist: "Foo Fighters" }),
      makeTrack({ id: 2, title: "Hello Again", artist: "Bar" }),
      makeTrack({ id: 3, title: "Other Song" }),
    ];
    const { input } = await openPalette();
    await typeQuery(input, "hello");
    const option = [...document.body.querySelectorAll("[role='option']")].find((o) =>
      o.textContent?.includes("Hello World"),
    )!;
    option.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await nextTick();
    // The established desktop play path: context queue + selection + request.
    expect(store.queueTrackIds).toEqual([1, 2]);
    expect(store.selectedTrackIds).toEqual([1]);
    expect(store.playRequestTrackId).toBe(1);
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("offers metadata edit when tracks are selected and requests the editor", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.setSelection([7, 8]);
    const { input, dialog } = await openPalette();
    expect(dialog.textContent).toContain("Edit metadata for 2 selected tracks");
    await typeQuery(input, "edit metadata");
    keydown(input, "Enter");
    await nextTick();
    // App.vue watches this ref and opens the editor overlay.
    expect(metadataEditorOpen.value).toBe(true);
  });

  it("hides the metadata edit action when nothing is selected", async () => {
    mountPalette();
    const { dialog } = await openPalette();
    expect(dialog.textContent).not.toContain("Edit metadata");
  });

  it("adds the selection to the queue", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.setSelection([7, 8]);
    const { input } = await openPalette();
    await typeQuery(input, "add");
    keydown(input, "Enter");
    await nextTick();
    expect(store.queueTrackIds).toEqual([7, 8]);
  });

  it("clears the queue", async () => {
    mountPalette();
    const store = useCatalogStore();
    store.queueTrackIds = [1, 2];
    const { input, dialog } = await openPalette();
    expect(dialog.textContent).toContain("Clear queue");
    await typeQuery(input, "clear queue");
    keydown(input, "Enter");
    await nextTick();
    expect(store.queueTrackIds).toEqual([]);
  });
});
