import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createGlobalKeydownHandler, type GlobalKeyHooks } from "./globalKeys";
import {
  closeCommandPalette,
  closeKeyMap,
  commandPaletteOpen,
  keyMapOpen,
  openCommandPalette,
  openKeyMap,
} from "./commandPalette";

/**
 * The desktop shell's global keydown handler (state/globalKeys.ts, wired from
 * App.vue). These pin the guard contract: consumed events are never run twice
 * (the LibraryTableBody row-Space double-fire), Space steps aside for focused
 * controls, and Escape/Space/? never act behind an open overlay.
 */

type Handler = (e: KeyboardEvent) => void;

let handler: Handler | null = null;

function makeHooks(overrides: Partial<GlobalKeyHooks> = {}): GlobalKeyHooks {
  return {
    isMetadataEditorOpen: () => false,
    isPlayerExpanded: () => false,
    minimizePlayer: vi.fn(),
    ...overrides,
  };
}

function setup(hooks: GlobalKeyHooks = makeHooks()): GlobalKeyHooks {
  handler = createGlobalKeydownHandler(hooks);
  document.addEventListener("keydown", handler);
  return hooks;
}

/** A fake `audio[data-muorg-player]` element with spyable transport. */
function installAudio() {
  let paused = true;
  const audio = document.createElement("audio");
  audio.setAttribute("data-muorg-player", "true");
  Object.defineProperty(audio, "paused", { get: () => paused, configurable: true });
  const play = vi.fn(() => {
    paused = false;
    return Promise.resolve();
  });
  const pause = vi.fn(() => {
    paused = true;
  });
  audio.play = play;
  audio.pause = pause;
  document.body.append(audio);
  return { audio, play, pause };
}

function dispatch(target: Element | Document, key: string, opts: KeyboardEventInit = {}): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...opts });
  target.dispatchEvent(e);
  return e;
}

beforeEach(() => {
  closeCommandPalette();
  closeKeyMap();
  document.body.innerHTML = "";
});

afterEach(() => {
  if (handler) document.removeEventListener("keydown", handler);
  handler = null;
  closeCommandPalette();
  closeKeyMap();
  document.body.innerHTML = "";
});

describe("global Space (play/pause)", () => {
  it("toggles playback on a plain Space", () => {
    setup();
    const { play } = installAudio();
    const e = dispatch(document.body, " ");
    expect(play).toHaveBeenCalledOnce();
    expect(e.defaultPrevented).toBe(true);
  });

  it("ignores held-key repeat (R6)", () => {
    setup();
    const { play } = installAudio();
    const e = dispatch(document.body, " ", { repeat: true });
    expect(play).not.toHaveBeenCalled();
    expect(e.defaultPrevented).toBe(false);
  });

  it("pauses when the element is playing", () => {
    setup();
    const { audio, pause } = installAudio();
    audio.play();
    dispatch(document.body, " ");
    expect(pause).toHaveBeenCalledOnce();
  });

  it("never double-fires with a deeper handler that consumed the event (row Space)", () => {
    setup();
    const { play } = installAudio();
    // Simulates LibraryTableBody's onTableKeydown: a focused row's Space is
    // preventDefaulted by the table before the event bubbles to document.
    const row = document.createElement("div");
    document.body.append(row);
    const rowHandler = vi.fn((e: KeyboardEvent) => e.preventDefault());
    row.addEventListener("keydown", rowHandler);
    dispatch(row, " ");
    expect(rowHandler).toHaveBeenCalledOnce();
    expect(play, "global Space must not also toggle playback").not.toHaveBeenCalled();
  });

  it("steps aside for a focused button so native Space activation still works", () => {
    setup();
    const { play } = installAudio();
    const button = document.createElement("button");
    document.body.append(button);
    const e = dispatch(button, " ");
    expect(play).not.toHaveBeenCalled();
    expect(e.defaultPrevented, "native button Space must not be preventDefaulted").toBe(false);
  });

  it("steps aside while typing in a field", () => {
    setup();
    const { play } = installAudio();
    const input = document.createElement("input");
    document.body.append(input);
    dispatch(input, " ");
    expect(play).not.toHaveBeenCalled();
  });

  it("does not act behind the command palette", () => {
    setup();
    const { play } = installAudio();
    openCommandPalette();
    dispatch(document.body, " ");
    expect(play).not.toHaveBeenCalled();
  });

  it("does not act behind the key map", () => {
    setup();
    const { play } = installAudio();
    openKeyMap();
    dispatch(document.body, " ");
    expect(play).not.toHaveBeenCalled();
  });

  it("does not act behind the metadata editor", () => {
    setup(makeHooks({ isMetadataEditorOpen: () => true }));
    const { play } = installAudio();
    dispatch(document.body, " ");
    expect(play).not.toHaveBeenCalled();
  });

  it("does not act behind the maximized player", () => {
    setup(makeHooks({ isPlayerExpanded: () => true }));
    const { play } = installAudio();
    dispatch(document.body, " ");
    expect(play).not.toHaveBeenCalled();
  });

  it("does not act behind any aria-modal dialog", () => {
    setup();
    const { play } = installAudio();
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    document.body.append(dialog);
    dispatch(document.body, " ");
    expect(play).not.toHaveBeenCalled();
  });
});

describe("global Escape", () => {
  it("closes the palette as a backstop (even from an editable target)", () => {
    setup();
    openCommandPalette();
    const input = document.createElement("input");
    document.body.append(input);
    const e = dispatch(input, "Escape");
    expect(commandPaletteOpen.value).toBe(false);
    expect(e.defaultPrevented).toBe(true);
  });

  it("closes the key map as a backstop when focus has left its modal", () => {
    setup();
    openKeyMap();
    dispatch(document.body, "Escape");
    expect(keyMapOpen.value).toBe(false);
  });

  it("minimizes the maximized player", () => {
    const hooks = setup(makeHooks({ isPlayerExpanded: () => true }));
    dispatch(document.body, "Escape");
    expect(hooks.minimizePlayer).toHaveBeenCalledOnce();
  });

  it("does not minimize the player while typing", () => {
    const hooks = setup(makeHooks({ isPlayerExpanded: () => true }));
    const input = document.createElement("input");
    document.body.append(input);
    dispatch(input, "Escape");
    expect(hooks.minimizePlayer).not.toHaveBeenCalled();
  });

  it("does not minimize the player behind the metadata editor", () => {
    const hooks = setup(
      makeHooks({ isMetadataEditorOpen: () => true, isPlayerExpanded: () => true }),
    );
    dispatch(document.body, "Escape");
    expect(hooks.minimizePlayer).not.toHaveBeenCalled();
  });

  it("leaves a consumed Escape alone", () => {
    setup();
    openCommandPalette();
    const inner = document.createElement("div");
    document.body.append(inner);
    inner.addEventListener("keydown", (e) => e.preventDefault());
    dispatch(inner, "Escape");
    // The deeper handler consumed it; the global backstop must not run.
    expect(commandPaletteOpen.value).toBe(true);
  });
});

describe("global ? (key map)", () => {
  it("opens the key map when idle", () => {
    setup();
    dispatch(document.body, "?");
    expect(keyMapOpen.value).toBe(true);
  });

  it("toggles the key map shut while it is open", () => {
    setup();
    openKeyMap();
    dispatch(document.body, "?");
    expect(keyMapOpen.value).toBe(false);
  });

  it("does not open while typing", () => {
    setup();
    const input = document.createElement("input");
    document.body.append(input);
    dispatch(input, "?");
    expect(keyMapOpen.value).toBe(false);
  });

  it("does not open over the palette", () => {
    setup();
    openCommandPalette();
    dispatch(document.body, "?");
    expect(keyMapOpen.value).toBe(false);
  });

  it("does not open over the metadata editor or maximized player", () => {
    setup(makeHooks({ isMetadataEditorOpen: () => true, isPlayerExpanded: () => true }));
    dispatch(document.body, "?");
    expect(keyMapOpen.value).toBe(false);
  });

  it("does not open behind an unrelated aria-modal dialog", () => {
    setup();
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    document.body.append(dialog);
    dispatch(document.body, "?");
    expect(keyMapOpen.value).toBe(false);
  });
});
