import { describe, expect, it } from "vitest";
import { KEY_MAP_ENTRIES } from "./keyMap";

describe("KEY_MAP_ENTRIES", () => {
  it("has entries with a key combo and a description", () => {
    expect(KEY_MAP_ENTRIES.length).toBeGreaterThan(0);
    for (const entry of KEY_MAP_ENTRIES) {
      expect(entry.keys.trim()).not.toBe("");
      expect(entry.description.trim()).not.toBe("");
    }
  });

  it("has no duplicate key combos", () => {
    const keys = KEY_MAP_ENTRIES.map((e) => e.keys);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("lists only shortcuts with live handlers", () => {
    // Live: TopBar (mod+K), state/globalKeys.ts (Space, Escape, ?),
    // LibraryTableBody (row arrows/Space), PlayerBar (Enter),
    // MetadataEditor (Ctrl+Z / Ctrl+Shift+Z / Escape while open).
    const keys = KEY_MAP_ENTRIES.map((e) => e.keys);
    for (const live of ["Ctrl+K / ⌘K", "?", "Space", "Enter", "Escape", "Ctrl+Z / ⌘Z", "Ctrl+Shift+Z / ⌘⇧Z"]) {
      expect(keys).toContain(live);
    }
  });

  it("does not advertise shortcuts whose only handlers were in the orphaned LibraryHeader/LibraryTable", () => {
    // Those components are not mounted anywhere; advertising their keys sent
    // users hunting for shortcuts that do nothing. Exact combo matching —
    // substring checks would false-positive on e.g. Ctrl+S inside Ctrl+Shift+Z.
    const keys = KEY_MAP_ENTRIES.map((e) => e.keys);
    for (const dead of [
      "Ctrl+F / ⌘F",
      "Ctrl+A / ⌘A",
      "Ctrl+M / ⌘M",
      "Ctrl+S / ⌘S",
      "Ctrl+1 / ⌘1",
      "Ctrl+2 / ⌘2",
      "Ctrl+3 / ⌘3",
      "Ctrl+4 / ⌘4",
      "Ctrl+T / ⌘T",
      "1–5",
      "0",
    ]) {
      expect(keys).not.toContain(dead);
    }
  });
});
