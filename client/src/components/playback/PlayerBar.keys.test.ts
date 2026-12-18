import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";

vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
  getMetadata: vi.fn(async () => null),
  issueStreamToken: vi.fn(async () => ({ token: "tok" })),
}));
vi.mock("../../api/cast", () => ({
  startDiscovery: vi.fn(async () => {}),
  stopDiscovery: vi.fn(async () => {}),
  castPlay: vi.fn(async () => "session-1"),
  castPause: vi.fn(async () => {}),
  castResume: vi.fn(async () => {}),
}));

// happy-dom media elements don't really play; stub the transport so the
// player bar's event mirroring (isPlaying → isPlayingNow) fires deterministically.
HTMLMediaElement.prototype.play = vi.fn(function (this: HTMLMediaElement) {
  this.dispatchEvent(new Event("play"));
  return Promise.resolve();
});
HTMLMediaElement.prototype.pause = vi.fn(function (this: HTMLMediaElement) {
  this.dispatchEvent(new Event("pause"));
});

import PlayerBar from "./PlayerBar.vue";
import CommandPalette from "../modals/CommandPalette.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import { isPlayingNow } from "../../state/playback";
import {
  closeCommandPalette,
  closeKeyMap,
  commandPaletteOpen,
  openCommandPalette,
  openKeyMap,
} from "../../state/commandPalette";
import type { CatalogTrack } from "../../types";

/**
 * R2/R8 regressions: PlayerBar's document-level Enter handler must not toggle
 * playback behind the palette, key map, or any modal dialog (including when
 * focus dropped to body), and must not double-fire on focused controls.
 * Its context-menu Escape listener must not close the menu when a deeper
 * handler (the palette) already consumed the Escape.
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

function menuOpen(): boolean {
  return [...document.body.querySelectorAll("button")].some((b) =>
    b.textContent?.includes("favorites"),
  );
}

beforeEach(() => {
  setActivePinia(createPinia());
  vi.clearAllMocks();
  closeCommandPalette();
  closeKeyMap();
  isPlayingNow.value = false;
  document.body.innerHTML = "";
  useSettingsStore().localServerReady = true;
  const store = useCatalogStore();
  store.tracks = [makeTrack({ id: 1, title: "Song" })];
  store.setSelection([1]); // singleTrack → the Enter handler has a target
});

afterEach(() => {
  while (wrappers.length > 0) wrappers.pop()!.unmount();
  closeCommandPalette();
  closeKeyMap();
  isPlayingNow.value = false;
  document.body.innerHTML = "";
});

describe("PlayerBar global Enter (R2)", () => {
  it("toggles playback on Enter when no overlay is open", async () => {
    mountComp(PlayerBar);
    const e = keydown(document.body, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).toHaveBeenCalled();
    expect(isPlayingNow.value).toBe(true);
    expect(e.defaultPrevented).toBe(true);
  });

  it("does not toggle behind the open palette, even with focus on body", async () => {
    mountComp(PlayerBar);
    openCommandPalette();
    await nextTick();
    keydown(document.body, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect(isPlayingNow.value).toBe(false);
  });

  it("does not toggle behind the key map", async () => {
    mountComp(PlayerBar);
    openKeyMap();
    await nextTick();
    keydown(document.body, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
  });

  it("does not toggle behind any aria-modal dialog", async () => {
    mountComp(PlayerBar);
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    document.body.append(dialog);
    keydown(document.body, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
  });

  it("keeps native Enter activation on a focused button (no double-fire)", async () => {
    mountComp(PlayerBar);
    const button = document.createElement("button");
    document.body.append(button);
    const e = keydown(button, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
    expect(e.defaultPrevented, "native button Enter must not be preventDefaulted").toBe(false);
  });

  it("never runs an Enter a deeper handler already consumed", async () => {
    mountComp(PlayerBar);
    const inner = document.createElement("div");
    document.body.append(inner);
    inner.addEventListener("keydown", (e) => e.preventDefault());
    keydown(inner, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
  });

  it("still ignores Enter from text fields", async () => {
    mountComp(PlayerBar);
    const input = document.createElement("input");
    document.body.append(input);
    keydown(input, "Enter");
    await nextTick();
    expect(HTMLMediaElement.prototype.play).not.toHaveBeenCalled();
  });
});

describe("PlayerBar context-menu Escape (R8)", () => {
  it("palette Escape closes the palette but not the background menu", async () => {
    const playerBar = mountComp(PlayerBar);
    mountComp(CommandPalette);

    // Open the player context menu via the now-playing widget's contextmenu.
    await playerBar.find('[title="Maximize player"]').trigger("contextmenu");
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
