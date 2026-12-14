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
});
