import { describe, expect, it } from "vitest";
import { LUCIDE_ICON_NAMES } from "./lucideIconNames";

describe("LUCIDE_ICON_NAMES", () => {
  it("is a non-empty list of unique kebab-case names", () => {
    expect(LUCIDE_ICON_NAMES.length).toBeGreaterThan(1000);
    expect(new Set(LUCIDE_ICON_NAMES).size).toBe(LUCIDE_ICON_NAMES.length);
    for (const name of LUCIDE_ICON_NAMES) {
      expect(name).toMatch(/^[a-z0-9]+(-[a-z0-9]+)*$/);
    }
  });

  it("is sorted", () => {
    const sorted = [...LUCIDE_ICON_NAMES].sort();
    expect([...LUCIDE_ICON_NAMES]).toEqual(sorted);
  });
});
