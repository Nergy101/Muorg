import { beforeEach, describe, expect, it } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useAssistantStore } from "./assistant";
import { useCatalogStore } from "./catalog";
import { usePlaylistStore } from "./playlists";
import type { CatalogTrack } from "../types";

function makeTrack(partial: Partial<CatalogTrack> & { id: number }): CatalogTrack {
  return { path: `/music/${partial.id}.mp3`, title: `Track ${partial.id}`, ...partial } as CatalogTrack;
}

describe("assistant example prompts", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  function seedLibrary() {
    const catalog = useCatalogStore();
    catalog.tracks = [
      makeTrack({ id: 1, title: "Song One", artist: "Artist A", album: "Album X", album_artist: "Artist A", genre: "Rock" }),
      makeTrack({ id: 2, title: "Song Two", artist: "Artist A", album: "Album X", album_artist: "Artist A", genre: "Rock" }),
      makeTrack({ id: 3, title: "Song Three", artist: "Artist B", album: "Album Y", album_artist: "Artist B", genre: "Jazz" }),
    ];
    const playlists = usePlaylistStore();
    playlists.playlists = [
      { id: 5, name: "Road trip", icon: null, track_count: 2, smart_rules: null, sort_order: 0, pinned: false },
    ] as never;
  }

  it("generates real examples from the library plus capability examples", () => {
    seedLibrary();
    const assistant = useAssistantStore();
    const prompts = assistant.examplePrompts;

    // real library picks are present (2 tracks, 1 album, 1 artist, 1 playlist, 1 genre)
    expect(prompts.some((p) => p.startsWith('Play "Song') && p.includes(" by Artist"))).toBe(true);
    expect(prompts.some((p) => p.startsWith('Play the album "Album'))).toBe(true);
    expect(prompts.some((p) => p.startsWith("Play everything by Artist"))).toBe(true);
    expect(prompts).toContain('Open the playlist "Road trip"');
    expect(prompts.some((p) => p === "Play some Rock" || p === "Play some Jazz")).toBe(true);

    // capability examples
    expect(prompts).toContain("Open settings");
    expect(prompts).toContain("Shuffle my library");
    expect(prompts).toContain("Pause");
    expect(prompts).toContain("Next track");
  });

  it("caches the chips until the chat starts fresh again", () => {
    seedLibrary();
    const assistant = useAssistantStore();
    const first = assistant.examplePrompts;
    expect(assistant.examplePrompts).toBe(first); // same array, not re-rolled
    assistant.clear();
    const second = assistant.examplePrompts;
    expect(second).not.toBe(first); // regenerated after clear
  });

  it("falls back to capability examples when the library is empty", () => {
    const assistant = useAssistantStore();
    const prompts = assistant.examplePrompts;
    expect(prompts).toContain("Open settings");
    expect(prompts.every((p) => !p.startsWith('Play "'))).toBe(true);
  });
});
