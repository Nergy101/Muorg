import { describe, expect, it } from "vitest";
import type { CatalogTrack } from "../api";
import { CONFIDENCE_THRESHOLD, actionScore, buildSuggestions, expandToolCalls, hasSuggestions, matchAlbums, matchTracks, pickBestAction, resolveToolCall } from "./tools";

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
  track({ id: 5, title: "Dancing Queen", artist: "ABBA", album: "Greatest Hits", album_artist: "ABBA", track_number: 1, genre: "Pop" }),
  track({ id: 6, title: "Bohemian Rhapsody", artist: "Queen", album: "Greatest Hits", album_artist: "Queen", track_number: 1, genre: "Rock" }),
  track({ id: 7, title: "Chop Suey!", artist: "System of a Down", album: "Toxicity", album_artist: "System of a Down", track_number: 1, genre: "Metalcore" }),
  track({ id: 8, title: "Basket Case", artist: "Green Day", album: "Dookie", album_artist: "Green Day", track_number: 1, genre: "Punk Rock" }),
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
      { tracks: library },
    );
    expect(action.kind).toBe("play_track");
    if (action.kind === "play_track") expect(action.track.id).toBe(2);
  });

  it("asks for disambiguation when two tracks share a title", () => {
    const action = resolveToolCall({ name: "play_track", arguments: { title: "Blue in Green" } }, { tracks: library });
    expect(action.kind).toBe("ambiguous");
    if (action.kind === "ambiguous") expect(action.candidates.length).toBe(2);
  });

  it("plays a confident album match as a queue", () => {
    const action = resolveToolCall({ name: "play_album", arguments: { name: "Kind of Blue" } }, { tracks: library });
    expect(action.kind).toBe("play_album");
    if (action.kind === "play_album") expect(action.queue.map((t) => t.id)).toEqual([2, 1]);
  });

  it("plays a confident artist match", () => {
    const action = resolveToolCall({ name: "play_artist", arguments: { name: "Bill Evans" } }, { tracks: library });
    expect(action.kind).toBe("play_artist");
  });

  it("shuffles everything", () => {
    const action = resolveToolCall({ name: "shuffle_all", arguments: {} }, { tracks: library });
    expect(action.kind).toBe("shuffle_all");
    if (action.kind === "shuffle_all") expect(action.queue.length).toBe(8);
  });

  it("asks when an album name is ambiguous across artists", () => {
    const action = resolveToolCall({ name: "play_album", arguments: { name: "Greatest Hits" } }, { tracks: library });
    expect(action.kind).toBe("ambiguous");
  });

  it("resolves 'play <album> from <artist>' via the artist hint", () => {
    const action = resolveToolCall(
      { name: "play_album", arguments: { name: "Greatest Hits", artist: "ABBA" } },
      { tracks: library },
    );
    expect(action.kind).toBe("play_album");
    if (action.kind === "play_album") expect(action.queue.map((t) => t.id)).toEqual([5]);
  });

  it("shuffles an album ('shuffle <album>')", () => {
    const action = resolveToolCall({ name: "shuffle_album", arguments: { name: "Kind of Blue" } }, { tracks: library });
    expect(action.kind).toBe("shuffle_album");
    if (action.kind === "shuffle_album") expect(action.queue.map((t) => t.id)).toEqual([2, 1]);
  });

  it("shuffles an artist ('shuffle <artist>')", () => {
    const action = resolveToolCall({ name: "shuffle_artist", arguments: { name: "Miles Davis" } }, { tracks: library });
    expect(action.kind).toBe("shuffle_artist");
    if (action.kind === "shuffle_artist") expect(action.queue.length).toBe(2);
  });

  it("plays a track with artist hint ('play <track> from <artist>')", () => {
    const action = resolveToolCall(
      { name: "play_track", arguments: { title: "Blue in Green", artist: "Bill Evans" } },
      { tracks: library },
    );
    expect(action.kind).toBe("play_track");
    if (action.kind === "play_track") expect(action.track.id).toBe(3);
  });

  it("shuffles an exact genre match ('play Metalcore')", () => {
    const action = resolveToolCall({ name: "play_genre", arguments: { name: "Metalcore" } }, { tracks: library });
    expect(action.kind).toBe("shuffle_genre");
    if (action.kind === "shuffle_genre") {
      expect(action.genre).toBe("metalcore");
      expect(action.queue.map((t) => t.id)).toEqual([7]);
    }
  });

  it("asks 'did you mean' with genre options when no exact genre match", () => {
    const action = resolveToolCall({ name: "play_genre", arguments: { name: "punk" } }, { tracks: library });
    expect(action.kind).toBe("ambiguous");
    if (action.kind === "ambiguous") expect(action.genreOptions).toContain("punk rock");
  });

  it("reports no match for unknown genres", () => {
    const action = resolveToolCall({ name: "play_genre", arguments: { name: "zworg" } }, { tracks: library });
    expect(action.kind).toBe("no_match");
  });

  it("maps playback controls", () => {
    expect(resolveToolCall({ name: "pause", arguments: {} }, { tracks: library }).kind).toBe("control");
    const next = resolveToolCall({ name: "next_track", arguments: {} }, { tracks: library });
    expect(next.kind === "control" && next.command).toBe("next");
    expect(resolveToolCall({ name: "stop", arguments: {} }, { tracks: library }).kind).toBe("control");
  });

  it("opens a known page", () => {
    const action = resolveToolCall({ name: "open", arguments: { name: "settings" } }, { tracks: library });
    expect(action.kind).toBe("open_page");
    if (action.kind === "open_page") expect(action.route).toBe("settings");
  });

  it("opens a playlist by name, or asks when ambiguous", () => {
    const playlists = [
      { id: 1, name: "Favorites" },
      { id: 2, name: "Workout Mix" },
      { id: 3, name: "Workout Mix 2" },
    ];
    const exact = resolveToolCall({ name: "open", arguments: { name: "Workout Mix", kind: "playlist" } }, { tracks: library, playlists });
    expect(exact.kind).toBe("open_playlist");
    if (exact.kind === "open_playlist") expect(exact.playlistId).toBe(2);
    const fuzzy = resolveToolCall({ name: "open", arguments: { name: "workout", kind: "playlist" } }, { tracks: library, playlists });
    expect(fuzzy.kind).toBe("ambiguous");
  });

  it("reports no match for unknown titles", () => {
    const action = resolveToolCall({ name: "play_track", arguments: { title: "zzz-no-such-song" } }, { tracks: library });
    expect(action.kind).toBe("no_match");
  });
});

describe("buildSuggestions", () => {
  it("includes matching tracks, albums, genres and playlists", () => {
    const byTrack = buildSuggestions("Chop Suey", { tracks: library });
    expect(byTrack.tracks[0]?.id).toBe(7);
    expect(hasSuggestions(byTrack)).toBe(true);
    const byAlbum = buildSuggestions("Toxicity", { tracks: library, playlists: [{ id: 9, name: "Toxicity Live" }] });
    expect(byAlbum.albums[0]?.name).toBe("Toxicity");
    expect(byAlbum.playlists[0]?.name).toBe("Toxicity Live");
    expect(hasSuggestions(byAlbum)).toBe(true);
  });

  it("prioritizes an exact 1:1 album match in the album group", () => {
    const sugg = buildSuggestions("Dookie", { tracks: library });
    expect(sugg.albums[0]?.name).toBe("Dookie");
    expect(sugg.albums[0]?.tracks.map((t) => t.id)).toEqual([8]);
  });

  it("reports no suggestions when nothing matches", () => {
    const sugg = buildSuggestions("zzz-no-such-anything", { tracks: library });
    expect(hasSuggestions(sugg)).toBe(false);
  });
});

describe("expandToolCalls", () => {
  it("tries a bare play_track title as artist and album too", () => {
    const expanded = expandToolCalls([{ name: "play_track", arguments: { title: "Queen" } }]);
    expect(expanded.map((c) => c.name)).toEqual(["play_track", "play_artist", "play_album"]);
  });

  it("does not expand when an artist hint is present", () => {
    const expanded = expandToolCalls([{ name: "play_track", arguments: { title: "Bohemian Rhapsody", artist: "Queen" } }]);
    expect(expanded).toHaveLength(1);
  });

  it("makes 'play <artist>' resolve to the artist, not a same-named track", () => {
    // Library where a track shares the artist's name: both score 1, and the
    // artist intent must win the tie-break.
    const lib = [
      track({ id: 1, title: "Queen", artist: "Some Band", album: "Some Album", album_artist: "Some Band" }),
      track({ id: 2, title: "Radio Ga Ga", artist: "Queen", album: "The Works", album_artist: "Queen" }),
      track({ id: 3, title: "We Will Rock You", artist: "Queen", album: "News", album_artist: "Queen" }),
    ];
    const best = pickBestAction([{ name: "play_track", arguments: { title: "Queen" } }], { tracks: lib });
    expect(best?.kind).toBe("play_artist");
  });

  it("still prefers an exact track title when no artist/album shares it", () => {
    const best = pickBestAction([{ name: "play_track", arguments: { title: "Chop Suey!" } }], { tracks: library });
    expect(best?.kind).toBe("play_track");
  });

  it("resolves 'open settings'/'open queue' as confident page navigation", () => {
    const settings = pickBestAction([{ name: "open", arguments: { name: "settings", kind: "page" } }], { tracks: library });
    expect(settings?.kind).toBe("open_page");
    if (settings?.kind === "open_page") {
      expect(settings.route).toBe("settings");
      expect(actionScore(settings)).toBe(1);
    }
    const queue = pickBestAction([{ name: "open", arguments: { name: "queue" } }], { tracks: library });
    expect(queue?.kind).toBe("open_page");
    if (queue?.kind === "open_page") expect(queue.route).toBe("queue");
  });

  it("resolves navigation phrasings ('go to settings', 'go home', 'take me to the queue page') as page opens", () => {
    const cases: [string, string][] = [
      ["go to settings", "settings"],
      ["Go home", "home"],
      ["take me to the queue", "queue"],
      ["open the settings page", "settings"],
      ["show me playlists", "playlists"],
      ["navigate to stats", "stats"],
    ];
    for (const [query, route] of cases) {
      const action = pickBestAction([{ name: "open", arguments: { name: query } }], { tracks: library });
      expect(action?.kind).toBe("open_page");
      if (action?.kind === "open_page") expect(action.route).toBe(route);
    }
  });
});
