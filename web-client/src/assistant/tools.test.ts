import { describe, expect, it } from "vitest";
import type { CatalogTrack } from "../types";
import { CONFIDENCE_THRESHOLD, matchAlbums, matchTracks, resolveToolCall } from "./tools";

function track(p: Partial<CatalogTrack> & { id: number }): CatalogTrack {
  return {
    path: `/m/${p.id}.mp3`,
    root_id: 1,
    format: "mp3",
    has_cover: false,
    mtime_secs: 0,
    play_count: 0,
    title: `t${p.id}`,
    ...p,
  } as CatalogTrack;
}

const library = [
  track({ id: 1, title: "Blue in Green", artist: "Miles Davis", album: "Kind of Blue", album_artist: "Miles Davis", track_number: 2 }),
  track({ id: 2, title: "So What", artist: "Miles Davis", album: "Kind of Blue", album_artist: "Miles Davis", track_number: 1 }),
  track({ id: 3, title: "Blue in Green", artist: "Bill Evans", album: "Peace Piece", album_artist: "Bill Evans", track_number: 3 }),
  track({ id: 4, title: "Autumn Leaves", artist: "Bill Evans", album: "Peace Piece", album_artist: "Bill Evans", track_number: 1 }),
];

describe("matchTracks", () => {
  it("ranks exact title matches first and applies the artist bonus", () => {
    const ranked = matchTracks("Blue in Green", "Miles Davis", library);
    expect(ranked[0].track.id).toBe(1);
    expect(ranked[0].score).toBeGreaterThanOrEqual(CONFIDENCE_THRESHOLD);
  });

  it("matches without an artist hint", () => {
    const ranked = matchTracks("So What", undefined, library);
    expect(ranked[0].track.id).toBe(2);
  });
});

describe("matchAlbums", () => {
  it("groups tracks by album and sorts them by track number", () => {
    const ranked = matchAlbums("Kind of Blue", library);
    expect(ranked[0].name).toBe("Kind of Blue");
    expect(ranked[0].tracks.map((t) => t.id)).toEqual([2, 1]);
  });
});

describe("resolveToolCall", () => {
  it("auto-plays a confident track match", () => {
    const action = resolveToolCall(
      { name: "play_track", arguments: { title: "So What", artist: "Miles Davis" } },
      library,
    );
    expect(action.kind).toBe("play_track");
    if (action.kind === "play_track") expect(action.track.id).toBe(2);
  });

  it("asks for disambiguation when two tracks share a title", () => {
    const action = resolveToolCall({ name: "play_track", arguments: { title: "Blue in Green" } }, library);
    expect(action.kind).toBe("ambiguous");
    if (action.kind === "ambiguous") expect(action.candidates.length).toBe(2);
  });

  it("plays a confident album match as a queue", () => {
    const action = resolveToolCall({ name: "play_album", arguments: { name: "Kind of Blue" } }, library);
    expect(action.kind).toBe("play_album");
    if (action.kind === "play_album") expect(action.queue.map((t) => t.id)).toEqual([2, 1]);
  });

  it("plays a confident artist match", () => {
    const action = resolveToolCall({ name: "play_artist", arguments: { name: "Bill Evans" } }, library);
    expect(action.kind).toBe("play_artist");
  });

  it("shuffles everything", () => {
    const action = resolveToolCall({ name: "shuffle_all", arguments: {} }, library);
    expect(action.kind).toBe("shuffle_all");
    if (action.kind === "shuffle_all") expect(action.queue.length).toBe(4);
  });

  it("reports no match for unknown titles", () => {
    const action = resolveToolCall({ name: "play_track", arguments: { title: "zzz-no-such-song" } }, library);
    expect(action.kind).toBe("no_match");
  });
});
