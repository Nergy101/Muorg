import { describe, expect, it } from "vitest";
import {
  filterPaletteEntries,
  groupPaletteEntries,
  moveActiveIndex,
  scorePaletteEntry,
  type PaletteEntry,
} from "./commandPalette";

function entry(partial: Partial<PaletteEntry> & { id: string }): PaletteEntry {
  return { group: "Actions", label: partial.id, ...partial };
}

describe("scorePaletteEntry", () => {
  it("scores an empty query as 0 so every entry matches", () => {
    expect(scorePaletteEntry("", { label: "Anything" })).toBe(0);
    expect(scorePaletteEntry("   ", { label: "Anything" })).toBe(0);
  });

  it("ranks label matches above hint and keyword matches", () => {
    const label = scorePaletteEntry("foo", { label: "Foo Fighters" })!;
    const hint = scorePaletteEntry("foo", { label: "Bar", hint: "Foo Fighters" })!;
    const keywords = scorePaletteEntry("foo", { label: "Bar", keywords: "foo" })!;
    expect(label).toBeGreaterThan(hint);
    expect(hint).toBeGreaterThan(keywords);
  });

  it("ranks a prefix above a word-start above a plain substring", () => {
    const prefix = scorePaletteEntry("foo", { label: "Foobar" })!;
    const wordStart = scorePaletteEntry("foo", { label: "The Foo" })!;
    const substring = scorePaletteEntry("foo", { label: "Afoobar" })!;
    expect(prefix).toBeGreaterThan(wordStart);
    expect(wordStart).toBeGreaterThan(substring);
  });

  it("is case-insensitive", () => {
    expect(scorePaletteEntry("FOO", { label: "foo bar" })).not.toBeNull();
    expect(scorePaletteEntry("foo", { label: "FOO BAR" })).not.toBeNull();
  });

  it("requires every term of a multi-term query to match (AND)", () => {
    expect(scorePaletteEntry("foo bar", { label: "Foo", hint: "bar" })).not.toBeNull();
    expect(scorePaletteEntry("foo baz", { label: "Foo", hint: "bar" })).toBeNull();
  });

  it("sums term scores so more matching terms rank higher", () => {
    const one = scorePaletteEntry("foo bar", { label: "Foo", hint: "bar" })!;
    const both = scorePaletteEntry("foo bar", { label: "Foo bar" })!;
    expect(both).toBeGreaterThan(one);
  });

  it("returns null when nothing matches", () => {
    expect(scorePaletteEntry("zzz", { label: "Foo", hint: "bar", keywords: "baz" })).toBeNull();
  });

  it("treats regex characters in the query literally", () => {
    expect(scorePaletteEntry("a.b", { label: "a.b" })).not.toBeNull();
    expect(scorePaletteEntry("a.b", { label: "axb" })).toBeNull();
    expect(scorePaletteEntry("(foo)", { label: "(foo) bar" })).not.toBeNull();
  });
});

describe("filterPaletteEntries", () => {
  const entries = [
    entry({ id: "a", label: "Play or pause", group: "Actions" }),
    entry({ id: "b", label: "Go to Settings", group: "Navigate" }),
    entry({ id: "c", label: "Song", hint: "Foo Fighters — Album", group: "Music" }),
  ];

  it("returns every entry in original order for an empty query", () => {
    expect(filterPaletteEntries("", entries).map((e) => e.id)).toEqual(["a", "b", "c"]);
    expect(filterPaletteEntries("   ", entries).map((e) => e.id)).toEqual(["a", "b", "c"]);
  });

  it("drops non-matching entries", () => {
    expect(filterPaletteEntries("settings", entries).map((e) => e.id)).toEqual(["b"]);
  });

  it("matches against the hint (artist/album for music rows)", () => {
    expect(filterPaletteEntries("fighters", entries).map((e) => e.id)).toEqual(["c"]);
  });

  it("sorts best score first and keeps original order on ties", () => {
    const list = [
      entry({ id: "sub", label: "Afoobar" }),
      entry({ id: "pre", label: "Foobar" }),
      entry({ id: "pre2", label: "Foobaz" }),
    ];
    expect(filterPaletteEntries("foo", list).map((e) => e.id)).toEqual(["pre", "pre2", "sub"]);
  });
});

describe("groupPaletteEntries", () => {
  it("buckets entries under their group, dropping empty groups", () => {
    const groups = groupPaletteEntries([
      entry({ id: "a", group: "Actions", label: "A" }),
      entry({ id: "b", group: "Music", label: "B" }),
      entry({ id: "c", group: "Actions", label: "C" }),
    ]);
    expect(groups.map((g) => g.group)).toEqual(["Actions", "Music"]);
    expect(groups[0].items.map((e) => e.id)).toEqual(["a", "c"]);
    expect(groups[1].items.map((e) => e.id)).toEqual(["b"]);
  });

  it("follows the caller's group order even when a later group ranks first", () => {
    // Ranked list: the music row outscored the action, but Actions stays on top.
    const ranked = [
      entry({ id: "m", group: "Music", label: "Foo" }),
      entry({ id: "a", group: "Actions", label: "Foo action" }),
    ];
    const groups = groupPaletteEntries(ranked, ["Actions", "Navigate", "Music"]);
    expect(groups.map((g) => g.group)).toEqual(["Actions", "Music"]);
  });

  it("appends groups missing from the order in first-appearance order", () => {
    const groups = groupPaletteEntries(
      [entry({ id: "x", group: "Extra", label: "X" }), entry({ id: "a", group: "Actions", label: "A" })],
      ["Actions"],
    );
    expect(groups.map((g) => g.group)).toEqual(["Actions", "Extra"]);
  });

  it("returns an empty list for no entries", () => {
    expect(groupPaletteEntries([])).toEqual([]);
  });
});

describe("moveActiveIndex", () => {
  it("moves by delta and wraps around both ends", () => {
    expect(moveActiveIndex(0, 1, 3)).toBe(1);
    expect(moveActiveIndex(2, 1, 3)).toBe(0);
    expect(moveActiveIndex(0, -1, 3)).toBe(2);
    expect(moveActiveIndex(1, -1, 3)).toBe(0);
  });

  it("returns 0 for an empty list", () => {
    expect(moveActiveIndex(0, 1, 0)).toBe(0);
    expect(moveActiveIndex(5, -1, 0)).toBe(0);
  });
});
