import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick, reactive, type App } from "vue";
import type { CatalogTrack } from "../types";

/**
 * The command palette component, with its collaborators mocked at the module
 * edge (stores, router, metadata editor, key map) so the tests stay focused on
 * the palette's own contract: open/close, filtering, keyboard navigation and
 * action dispatch. The palette open state (useCommandPalette) and the shared
 * filtering/scoring helper are the real modules.
 *
 * SelectionBar is mounted real in the Escape regression tests: its window
 * keydown handler is one of the listeners that used to ignore
 * defaultPrevented and clear the selection behind the palette.
 */

const mocks = vi.hoisted(() => ({
  routerPush: vi.fn(),
  playPause: vi.fn(),
  skipNext: vi.fn(),
  skipPrevious: vi.fn(),
  toggleShuffle: vi.fn(),
  cycleRepeatMode: vi.fn(),
  toggleMute: vi.fn(),
  clearQueue: vi.fn(),
  playTrack: vi.fn(),
  openMetadataEditor: vi.fn(),
  openKeyMap: vi.fn(),
  closeKeyMap: vi.fn(),
  toggleKeyMap: vi.fn(),
  selectionClear: vi.fn(),
  // Set per-test to fresh reactive stand-ins for the stores.
  player: null as any,
  library: null as any,
  selection: null as any,
  playlists: null as any,
  route: null as any,
  // Controllable overlay state read through the mocked composables.
  keyMapOpen: null as any,
  editorOpen: null as any,
}));

vi.mock("../router", () => ({
  router: {
    currentRoute: { value: { name: "home" } },
    push: mocks.routerPush,
    back: vi.fn(),
  },
}));

vi.mock("vue-router", () => ({
  useRoute: () => mocks.route,
}));

vi.mock("../stores/player", () => ({ usePlayerStore: () => mocks.player }));
vi.mock("../stores/library", () => ({ useLibraryStore: () => mocks.library }));
vi.mock("../stores/selection", () => ({ useSelectionStore: () => mocks.selection }));
vi.mock("../stores/playlists", () => ({ usePlaylistStore: () => mocks.playlists }));

vi.mock("../composables/useMetadataEditor", async () => {
  const { computed, ref } = await import("vue");
  mocks.editorOpen = ref(false);
  return {
    openMetadataEditor: mocks.openMetadataEditor,
    closeMetadataEditor: vi.fn(),
    isEditorOpen: mocks.editorOpen,
    editorIds: computed(() => []),
  };
});

vi.mock("../composables/useKeyMapModal", async () => {
  const { ref } = await import("vue");
  mocks.keyMapOpen = ref(false);
  return {
    keyMapOpen: mocks.keyMapOpen,
    openKeyMap: mocks.openKeyMap,
    closeKeyMap: mocks.closeKeyMap,
    toggleKeyMap: mocks.toggleKeyMap,
  };
});

import CommandPalette from "./CommandPalette.vue";
import SelectionBar from "./SelectionBar.vue";
import KeyboardSettingsSection from "./settings/KeyboardSettingsSection.vue";
import { useKeyboardShortcuts } from "../composables/useKeyboardShortcuts";
import {
  closeCommandPalette,
  commandPaletteOpen,
  openCommandPalette,
} from "../composables/useCommandPalette";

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

const apps: App[] = [];

function mountComponent(comp: unknown): void {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(comp as never);
  app.mount(root);
  apps.push(app);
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

function keydown(el: Element | Window, key: string, opts: KeyboardEventInit = {}): void {
  el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...opts }));
}

function optionTexts(): string[] {
  return [...document.body.querySelectorAll("[role='option']")].map((o) => o.textContent ?? "");
}

/** Simulate an unrelated modal dialog being open (aria-modal marker in DOM). */
function injectModalDialog(): HTMLElement {
  const el = document.createElement("div");
  el.setAttribute("role", "dialog");
  el.setAttribute("aria-modal", "true");
  el.dataset.testModal = "true";
  document.body.append(el);
  return el;
}

function removeInjectedModals(): void {
  document.body.querySelectorAll("[data-test-modal]").forEach((el) => el.remove());
}

beforeEach(() => {
  vi.clearAllMocks();
  closeCommandPalette();
  mocks.keyMapOpen.value = false;
  mocks.editorOpen.value = false;
  removeInjectedModals();
  document.body.innerHTML = "";
  mocks.player = reactive({
    isPlaying: false,
    volume: 0.8,
    queue: [] as CatalogTrack[],
    currentTrack: null as CatalogTrack | null,
    playPause: mocks.playPause,
    skipNext: mocks.skipNext,
    skipPrevious: mocks.skipPrevious,
    toggleShuffle: mocks.toggleShuffle,
    cycleRepeatMode: mocks.cycleRepeatMode,
    toggleMute: mocks.toggleMute,
    clearQueue: mocks.clearQueue,
    playTrack: mocks.playTrack,
  });
  mocks.library = reactive({ tracks: [] as CatalogTrack[], trackById: new Map<number, CatalogTrack>() });
  mocks.selection = reactive({
    hasSelection: false,
    count: 0,
    ids: [] as number[],
    clear: mocks.selectionClear,
    selectAll: vi.fn(),
    prune: vi.fn(),
  });
  mocks.playlists = reactive({ playlists: [], trackIdSets: new Map(), loadAllTrackIds: vi.fn(async () => {}) });
  mocks.route = reactive({ fullPath: "/" });
});

afterEach(() => {
  while (apps.length > 0) apps.pop()!.unmount();
  closeCommandPalette();
  mocks.keyMapOpen.value = false;
  mocks.editorOpen.value = false;
  removeInjectedModals();
  document.body.innerHTML = "";
});

describe("CommandPalette open/close", () => {
  it("opens as an accessible modal dialog and focuses the input", async () => {
    mountComponent(CommandPalette);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
    const { dialog, input } = await openPalette();
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.getAttribute("aria-label")).toBe("Command palette");
    expect(input.getAttribute("aria-controls")).toBe("command-palette-listbox");
    expect(input.getAttribute("aria-autocomplete")).toBe("list");
    expect(document.activeElement).toBe(input);
  });

  it("closes on Escape", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    keydown(input, "Escape");
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(document.body.querySelector("[role='dialog']")).toBeNull();
  });

  it("closes on a backdrop click", async () => {
    mountComponent(CommandPalette);
    const { dialog } = await openPalette();
    const backdrop = dialog.parentElement!;
    backdrop.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("restores focus to the previously focused element on close", async () => {
    mountComponent(CommandPalette);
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
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    keydown(input, "Tab");
    await nextTick();
    expect(document.activeElement).toBe(input);
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("ignores Enter while an IME composition is active", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    keydown(input, "Enter", { isComposing: true });
    await nextTick();
    expect(mocks.playPause).not.toHaveBeenCalled();
    expect(commandPaletteOpen.value).toBe(true);
  });
});

describe("CommandPalette filtering", () => {
  it("shows grouped actions on an empty query, with no music group", async () => {
    mountComponent(CommandPalette);
    mocks.library.tracks = [makeTrack({ id: 1, title: "Hello" })];
    const { dialog } = await openPalette();
    const text = dialog.textContent ?? "";
    expect(text).toContain("Actions");
    expect(text).toContain("Navigate");
    expect(text).not.toContain("Music");
    expect(text).toContain("Play");
    expect(text).toContain("Go to Settings");
  });

  it("filters entries by the query text", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    await typeQuery(input, "settings");
    const options = optionTexts();
    expect(options.some((t) => t.includes("Go to Settings"))).toBe(true);
    expect(options.some((t) => t.includes("Go to Home"))).toBe(false);
  });

  it("shows a no-matches hint when nothing fits", async () => {
    mountComponent(CommandPalette);
    const { input, dialog } = await openPalette();
    await typeQuery(input, "zzz-no-such-thing");
    expect(optionTexts()).toEqual([]);
    expect(dialog.textContent).toContain("No matches");
  });

  it("searches local music only while there is a query, ranked by relevance", async () => {
    mountComponent(CommandPalette);
    mocks.library.tracks = [
      makeTrack({ id: 1, title: "Hello World", artist: "Foo Fighters", album: "One" }),
      makeTrack({ id: 2, title: "Hello Again", artist: "Bar", album: "Two" }),
      makeTrack({ id: 3, title: "Other Song", artist: "Baz", album: "Three" }),
    ];
    const { input, dialog } = await openPalette();
    await typeQuery(input, "hello");
    const text = dialog.textContent ?? "";
    expect(text).toContain("Music");
    expect(text).toContain("Hello World");
    expect(text).toContain("Hello Again");
    expect(text).not.toContain("Other Song");
    // Hint line carries artist — album for the music rows.
    expect(text).toContain("Foo Fighters — One");
  });

  it("matches music by artist via the hint field", async () => {
    mountComponent(CommandPalette);
    mocks.library.tracks = [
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

describe("CommandPalette keyboard + dispatch", () => {
  it("moves the active option with ArrowDown/ArrowUp (wrapping) and runs it with Enter", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    // Empty query: first row is the Play action.
    expect(input.getAttribute("aria-activedescendant")).toContain("play-pause");
    keydown(input, "ArrowDown");
    await nextTick();
    expect(input.getAttribute("aria-activedescendant")).toContain("opt-next");
    keydown(input, "ArrowUp");
    await nextTick();
    expect(input.getAttribute("aria-activedescendant")).toContain("play-pause");
    // Wrap-around: ArrowUp on the first row goes to the last row overall
    // (the Navigate group's last entry).
    keydown(input, "ArrowUp");
    await nextTick();
    expect(input.getAttribute("aria-activedescendant")).toContain("opt-nav-settings");
    keydown(input, "Enter");
    await nextTick();
    expect(mocks.routerPush).toHaveBeenCalledWith({ name: "settings" });
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("dispatches play/pause to the player store", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    keydown(input, "Enter"); // first row: Play
    await nextTick();
    expect(mocks.playPause).toHaveBeenCalledOnce();
  });

  it("runs navigation actions through the router", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    await typeQuery(input, "settings");
    keydown(input, "Enter");
    await nextTick();
    expect(mocks.routerPush).toHaveBeenCalledWith({ name: "settings" });
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("plays a music result with the current match list as the queue", async () => {
    mountComponent(CommandPalette);
    const t1 = makeTrack({ id: 1, title: "Hello World", artist: "Foo Fighters" });
    const t2 = makeTrack({ id: 2, title: "Hello Again", artist: "Bar" });
    mocks.library.tracks = [t1, t2, makeTrack({ id: 3, title: "Other Song" })];
    const { input } = await openPalette();
    await typeQuery(input, "hello");
    const option = [...document.body.querySelectorAll("[role='option']")].find((o) =>
      o.textContent?.includes("Hello World"),
    )!;
    option.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await nextTick();
    expect(mocks.playTrack).toHaveBeenCalledOnce();
    const [track, queue] = mocks.playTrack.mock.calls[0] as [CatalogTrack, CatalogTrack[]];
    expect(track.id).toBe(1);
    expect(queue.map((t) => t.id)).toEqual([1, 2]);
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("offers metadata edit for the selection and dispatches it", async () => {
    mountComponent(CommandPalette);
    mocks.selection.hasSelection = true;
    mocks.selection.ids = [7, 8];
    const { input, dialog } = await openPalette();
    expect(dialog.textContent).toContain("Edit metadata for 2 selected tracks");
    await typeQuery(input, "edit metadata");
    keydown(input, "Enter");
    await nextTick();
    expect(mocks.openMetadataEditor).toHaveBeenCalledWith([7, 8]);
  });

  it("falls back to the playing track for metadata edit, and hides the action otherwise", async () => {
    mountComponent(CommandPalette);
    const { dialog } = await openPalette();
    expect(dialog.textContent).not.toContain("Edit metadata");
    closeCommandPalette();
    await nextTick();
    mocks.player.currentTrack = makeTrack({ id: 5, title: "Playing" });
    const again = await openPalette();
    expect(again.dialog.textContent).toContain("Edit metadata for the playing track");
    await typeQuery(again.input, "edit metadata");
    keydown(again.input, "Enter");
    await nextTick();
    expect(mocks.openMetadataEditor).toHaveBeenCalledWith([5]);
  });

  it("dispatches the queue actions", async () => {
    mountComponent(CommandPalette);
    mocks.player.queue = [makeTrack({ id: 1 })];
    const { input, dialog } = await openPalette();
    expect(dialog.textContent).toContain("Clear queue");
    await typeQuery(input, "clear queue");
    keydown(input, "Enter");
    await nextTick();
    expect(mocks.clearQueue).toHaveBeenCalledOnce();
  });
});

describe("global shortcuts (useKeyboardShortcuts)", () => {
  // Installs the window keydown handler once for this file.
  beforeEach(() => useKeyboardShortcuts());

  it("mod+K toggles the palette", () => {
    keydown(window, "k", { ctrlKey: true });
    expect(commandPaletteOpen.value).toBe(true);
    keydown(window, "k", { ctrlKey: true });
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("mod+K does not stack the palette over an unrelated modal dialog", () => {
    injectModalDialog();
    keydown(window, "k", { ctrlKey: true });
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("mod+K does not stack the palette over the metadata editor", () => {
    mocks.editorOpen.value = true;
    keydown(window, "k", { ctrlKey: true });
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("mod+K swaps the key map for the palette (never stacked)", () => {
    mocks.keyMapOpen.value = true;
    keydown(window, "k", { ctrlKey: true });
    expect(commandPaletteOpen.value).toBe(true);
    expect(mocks.closeKeyMap).toHaveBeenCalled();
  });

  it("openCommandPalette() closes the key map", () => {
    openCommandPalette();
    expect(mocks.closeKeyMap).toHaveBeenCalledOnce();
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("openCommandPalette() is idempotent while already open (R4)", () => {
    openCommandPalette();
    openCommandPalette();
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("the stacking guard lives in openCommandPalette itself (R4)", () => {
    // No keyboard handler involved: a direct call is guarded too.
    injectModalDialog();
    openCommandPalette();
    expect(commandPaletteOpen.value).toBe(false);
    mocks.editorOpen.value = true;
    removeInjectedModals();
    openCommandPalette();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("? opens the key map help, not the palette", () => {
    keydown(window, "?");
    expect(mocks.toggleKeyMap).toHaveBeenCalledOnce();
    expect(commandPaletteOpen.value).toBe(false);
  });

  it("? leaves the key map alone while the palette is open", () => {
    openCommandPalette();
    keydown(window, "?");
    expect(mocks.toggleKeyMap).not.toHaveBeenCalled();
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("? does not open help behind an unrelated modal dialog", () => {
    injectModalDialog();
    keydown(window, "?");
    expect(mocks.toggleKeyMap).not.toHaveBeenCalled();
  });

  it("? still toggles the key map shut while the key map itself is open", () => {
    // The key map's own modal is in the DOM and its state ref is set.
    injectModalDialog();
    mocks.keyMapOpen.value = true;
    keydown(window, "?");
    expect(mocks.toggleKeyMap).toHaveBeenCalledOnce();
  });

  it("Ctrl+ArrowRight skips tracks normally", () => {
    keydown(window, "ArrowRight", { ctrlKey: true });
    expect(mocks.skipNext).toHaveBeenCalledOnce();
  });

  it("Ctrl+ArrowRight does not skip behind a modal dialog", () => {
    injectModalDialog();
    keydown(window, "ArrowRight", { ctrlKey: true });
    expect(mocks.skipNext).not.toHaveBeenCalled();
  });

  it("Ctrl+ArrowRight does not skip behind the metadata editor", () => {
    mocks.editorOpen.value = true;
    keydown(window, "ArrowRight", { ctrlKey: true });
    expect(mocks.skipNext).not.toHaveBeenCalled();
  });

  it("completes a g-sequence when no dialog is open", () => {
    keydown(window, "g");
    keydown(window, "h");
    expect(mocks.routerPush).toHaveBeenCalledWith({ name: "home" });
  });

  it("does not complete a g-sequence behind a modal dialog", () => {
    keydown(window, "g");
    injectModalDialog();
    keydown(window, "h");
    expect(mocks.routerPush).not.toHaveBeenCalled();
  });

  it("Escape closes the palette from the window handler too", () => {
    openCommandPalette();
    keydown(window, "Escape");
    expect(commandPaletteOpen.value).toBe(false);
  });
});

describe("Escape leak regressions", () => {
  it("palette Escape arrives at window listeners with defaultPrevented already set", async () => {
    mountComponent(CommandPalette);
    const { input } = await openPalette();
    let seen: boolean | null = null;
    const listener = (e: KeyboardEvent) => {
      seen = e.defaultPrevented;
    };
    window.addEventListener("keydown", listener);
    keydown(input, "Escape");
    window.removeEventListener("keydown", listener);
    expect(seen).toBe(true);
  });

  it("palette Escape closes only the palette — the selection survives (SelectionBar)", async () => {
    mountComponent(CommandPalette);
    mountComponent(SelectionBar);
    mocks.selection.hasSelection = true;
    mocks.selection.count = 2;
    mocks.selection.ids = [1, 2];
    const { input } = await openPalette();
    keydown(input, "Escape");
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
    expect(mocks.selectionClear, "selection must not be cleared behind the palette").not.toHaveBeenCalled();
  });

  it("SelectionBar still clears the selection on a plain Escape", async () => {
    mountComponent(SelectionBar);
    mocks.selection.hasSelection = true;
    mocks.selection.count = 1;
    mocks.selection.ids = [1];
    await nextTick();
    keydown(window, "Escape");
    expect(mocks.selectionClear).toHaveBeenCalledOnce();
  });

  it("SelectionBar does not clear the selection behind an unrelated modal", async () => {
    mountComponent(SelectionBar);
    mocks.selection.hasSelection = true;
    mocks.selection.count = 1;
    mocks.selection.ids = [1];
    await nextTick();
    injectModalDialog();
    keydown(window, "Escape");
    expect(mocks.selectionClear).not.toHaveBeenCalled();
  });

  it("SelectionBar does not clear the selection while typing in a field", async () => {
    mountComponent(SelectionBar);
    mocks.selection.hasSelection = true;
    mocks.selection.count = 1;
    mocks.selection.ids = [1];
    const input = document.createElement("input");
    document.body.append(input);
    await nextTick();
    keydown(input, "Escape");
    expect(mocks.selectionClear).not.toHaveBeenCalled();
  });
});

describe("clickable fallback (browsers may reserve mod+K)", () => {
  it("Settings → Muorg Info has a row that opens the palette", async () => {
    mountComponent(KeyboardSettingsSection);
    const row = [...document.body.querySelectorAll("button")].find((b) =>
      b.textContent?.includes("Command palette"),
    )!;
    expect(row, "command palette row exists").toBeTruthy();
    row.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(true);
  });

  it("the Settings click path cannot bypass the stacking guard (R4)", async () => {
    mountComponent(KeyboardSettingsSection);
    injectModalDialog();
    const row = [...document.body.querySelectorAll("button")].find((b) =>
      b.textContent?.includes("Command palette"),
    )!;
    row.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await nextTick();
    expect(commandPaletteOpen.value).toBe(false);
  });
});
