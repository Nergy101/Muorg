import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick, type App } from "vue";
import { createPinia, setActivePinia } from "pinia";

/**
 * R3 regressions: the web metadata editor's window keydown handler must not
 * undo/redo/discard behind the open command palette, and must not hijack
 * native text undo inside its own fields. Ordinary editor shortcuts keep
 * working while the palette is closed. The host component is mounted real;
 * its store/api/child edges are mocked.
 */

const mocks = vi.hoisted(() => ({
  undoLast: vi.fn(),
  redoLast: vi.fn(),
  closeMetadataEditor: vi.fn(),
  editorOpen: null as any, // ref, assigned in the factory below
}));

vi.mock("../../composables/useMetadataEditor", async () => {
  const { computed, ref } = await import("vue");
  mocks.editorOpen = ref(false);
  return {
    isEditorOpen: mocks.editorOpen,
    editorIds: computed(() => [] as number[]),
    openMetadataEditor: vi.fn(),
    closeMetadataEditor: mocks.closeMetadataEditor,
  };
});

vi.mock("../../composables/useUndo", async () => {
  const { ref } = await import("vue");
  return {
    canUndo: ref(false),
    canRedo: ref(false),
    undoLast: mocks.undoLast,
    redoLast: mocks.redoLast,
    recordUndoable: vi.fn(),
  };
});

vi.mock("../../stores/metadata", () => ({
  useMetadataStore: () => ({}),
  applyExtractedToForm: vi.fn(),
  buildFieldUpdate: vi.fn(() => ({})),
  sharedFormValue: vi.fn(() => ""),
  EMPTY_METADATA_FORM: {
    title: "",
    artist: "",
    album: "",
    album_artist: "",
    featuring: "",
    year: "",
    genre: "",
    track_number: "",
    disc_number: "",
  },
}));

vi.mock("../../stores/library", () => ({
  useLibraryStore: () => ({ trackById: new Map(), tracks: [] }),
}));

vi.mock("../../composables/useAutoTag", () => ({ applyCandidate: vi.fn() }));
vi.mock("../../api/client", () => ({
  api: { getLatestBackup: vi.fn(async () => null) },
}));
vi.mock("../../api/catalog", () => ({
  getCoverBlob: vi.fn(async () => null),
  getMetadata: vi.fn(async () => null),
}));

vi.mock("../AutoTagPanel.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("./WikipediaCoverModal.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("./GenreCombobox.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});
vi.mock("./StarRating.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent(() => () => h("div")) };
});

import MetadataEditorHost from "./MetadataEditorHost.vue";
import { commandPaletteOpen, closeCommandPalette } from "../../composables/useCommandPalette";

const apps: App[] = [];

function mountHost(): void {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(MetadataEditorHost);
  app.use(createPinia()); // the real settings store needs an active pinia
  app.mount(root);
  apps.push(app);
}

function keydown(target: Element | Window, key: string, opts: KeyboardEventInit = {}): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...opts });
  target.dispatchEvent(e);
  return e;
}

beforeEach(() => {
  vi.clearAllMocks();
  setActivePinia(createPinia());
  closeCommandPalette();
  mocks.editorOpen.value = true; // handler active; template renders the editor
  document.body.innerHTML = "";
});

afterEach(() => {
  while (apps.length > 0) apps.pop()!.unmount();
  closeCommandPalette();
  mocks.editorOpen.value = false;
  document.body.innerHTML = "";
});

describe("MetadataEditorHost window keys vs the palette (R3)", () => {
  it("Ctrl+Z with the palette open does not undo behind it", async () => {
    mountHost();
    await nextTick();
    commandPaletteOpen.value = true; // palette owns the keyboard
    const e = keydown(window, "z", { ctrlKey: true });
    expect(mocks.undoLast).not.toHaveBeenCalled();
    expect(e.defaultPrevented, "palette input keeps native text undo").toBe(false);
  });

  it("Ctrl+Shift+Z with the palette open does not redo behind it", async () => {
    mountHost();
    await nextTick();
    commandPaletteOpen.value = true;
    keydown(window, "z", { ctrlKey: true, shiftKey: true });
    expect(mocks.redoLast).not.toHaveBeenCalled();
  });

  it("Escape with the palette open does not discard the editor", async () => {
    mountHost();
    await nextTick();
    commandPaletteOpen.value = true;
    keydown(window, "Escape");
    expect(mocks.closeMetadataEditor, "discard must not fire behind the palette").not.toHaveBeenCalled();
  });

  it("ordinary editor shortcuts still work while the palette is closed", async () => {
    mountHost();
    await nextTick();
    const e = keydown(window, "z", { ctrlKey: true });
    expect(mocks.undoLast).toHaveBeenCalledOnce();
    expect(e.defaultPrevented).toBe(true);
    keydown(window, "Escape");
    expect(mocks.closeMetadataEditor).toHaveBeenCalledOnce();
  });

  it("Ctrl+Z inside an editor field preserves native text undo (palette closed)", async () => {
    mountHost();
    await nextTick();
    const input = document.createElement("input");
    document.body.append(input);
    const e = keydown(input, "z", { ctrlKey: true });
    expect(mocks.undoLast, "no app-level undo while typing in a field").not.toHaveBeenCalled();
    expect(e.defaultPrevented, "field keeps its native undo").toBe(false);
  });

  it("a consumed Escape is left alone", async () => {
    mountHost();
    await nextTick();
    const inner = document.createElement("div");
    document.body.append(inner);
    inner.addEventListener("keydown", (e) => e.preventDefault());
    keydown(inner, "Escape");
    expect(mocks.closeMetadataEditor).not.toHaveBeenCalled();
  });
});
