/**
 * Tool layer for the Needle assistant: the JSON schemas handed to the model,
 * plus the resolution of a tool call against the local catalog and its
 * execution through the player store.
 *
 * Resolution is deliberately conservative: a tool call only auto-executes
 * when the best catalog match clears CONFIDENCE_THRESHOLD with a margin over
 * the runner-up; otherwise the assistant replies with clickable candidates.
 */

import type { CatalogTrack } from "../api";
import type { AssistantToolCall, ToolSchema } from "./engine";

/** Minimum score for a match to count as confident. */
export const CONFIDENCE_THRESHOLD = 0.9;
/** Required score gap between the best and second-best match. */
export const CONFIDENCE_MARGIN = 0.2;

export const SYSTEM_PROMPT = `You are Muork, Muorg's on-device assistant. The user is talking about their local music library.
You can control playback with the provided tools. Only call a tool when you are confident it matches something in the library; otherwise answer in one short sentence and ask for clarification.
Keep answers to one or two short sentences.`;

export const ASSISTANT_TOOLS: ToolSchema[] = [
  {
    name: "play_track",
    description: "Play a single track from the library, matched by title and optionally artist.",
    parameters: {
      type: "object",
      properties: {
        title: { type: "string", description: "Song title" },
        artist: { type: "string", description: "Artist name, if known" },
      },
      required: ["title"],
    },
  },
  {
    name: "play_album",
    description: "Play a whole album from the library, optionally disambiguated by artist.",
    parameters: {
      type: "object",
      properties: {
        name: { type: "string", description: "Album name" },
        artist: { type: "string", description: "Album artist, if the user said 'from <artist>'" },
      },
      required: ["name"],
    },
  },
  {
    name: "play_artist",
    description: "Play all tracks by an artist from the library.",
    parameters: {
      type: "object",
      properties: { name: { type: "string", description: "Artist name" } },
      required: ["name"],
    },
  },
  {
    name: "shuffle_album",
    description: "Shuffle a whole album from the library, optionally disambiguated by artist.",
    parameters: {
      type: "object",
      properties: {
        name: { type: "string", description: "Album name" },
        artist: { type: "string", description: "Album artist, if the user said 'from <artist>'" },
      },
      required: ["name"],
    },
  },
  {
    name: "shuffle_artist",
    description: "Shuffle all tracks by an artist from the library.",
    parameters: {
      type: "object",
      properties: { name: { type: "string", description: "Artist name" } },
      required: ["name"],
    },
  },
  {
    name: "shuffle_all",
    description: "Shuffle the entire library.",
    parameters: { type: "object", properties: {} },
  },
  {
    name: "pause",
    description: "Pause playback.",
    parameters: { type: "object", properties: {} },
  },
  {
    name: "resume",
    description: "Continue/resume playback.",
    parameters: { type: "object", properties: {} },
  },
  {
    name: "stop",
    description: "Stop playback and reset to the start of the track.",
    parameters: { type: "object", properties: {} },
  },
  {
    name: "next_track",
    description: "Skip to the next track.",
    parameters: { type: "object", properties: {} },
  },
  {
    name: "previous_track",
    description: "Go back to the previous track.",
    parameters: { type: "object", properties: {} },
  },
  {
    name: "open",
    description: "Open a page (home, library, search, playlists, queue, player, settings) or a playlist by name.",
    parameters: {
      type: "object",
      properties: {
        name: { type: "string", description: "Page or playlist name" },
        kind: { type: "string", enum: ["page", "playlist"], description: "What to open; default page" },
      },
      required: ["name"],
    },
  },
  {
    name: "play_genre",
    description: "Play a genre (e.g. Metalcore, Punk Rock) shuffled from the library.",
    parameters: {
      type: "object",
      properties: { name: { type: "string", description: "Genre name" } },
      required: ["name"],
    },
  },
];

function norm(s: string | null | undefined): string {
  return (s ?? "").toLowerCase().trim();
}

/** Album identity mirrors the server's: album name + album artist. */
export function albumKey(t: CatalogTrack): string {
  return `${norm(t.album) || "unknown album"}|||${norm(t.album_artist)}`;
}

export interface ScoredTrack {
  track: CatalogTrack;
  score: number;
}

function scoreText(query: string, value: string | null | undefined): number {
  const q = norm(query);
  const v = norm(value);
  if (!q || !v) return 0;
  if (v === q) return 1;
  if (v.startsWith(q)) return 0.85;
  if (v.includes(q)) return 0.7;
  // Word overlap fallback for reordered phrasing ("Song Title" vs "Title, Song").
  const qWords = q.split(/\s+/).filter(Boolean);
  const vWords = new Set(v.split(/\s+/).filter(Boolean));
  const overlap = qWords.filter((w) => vWords.has(w)).length;
  return qWords.length > 0 ? (overlap / qWords.length) * 0.6 : 0;
}

/** Ranks tracks by title match, with an artist bonus/penalty. */
export function matchTracks(title: string, artist: string | undefined, tracks: CatalogTrack[]): ScoredTrack[] {
  const artistQ = norm(artist);
  return tracks
    .map((track) => {
      let score = scoreText(title, track.title);
      if (artistQ) {
        const artistScore = Math.max(
          scoreText(artistQ, track.artist),
          scoreText(artistQ, track.album_artist),
        );
        score = score * 0.7 + artistScore * 0.3;
      }
      return { track, score };
    })
    .filter((s) => s.score > 0)
    .sort((a, b) => b.score - a.score);
}

/** Ranks distinct albums by name match, optionally restricted to an artist. */
export function matchAlbums(
  name: string,
  tracks: CatalogTrack[],
  artist?: string,
): { name: string; tracks: CatalogTrack[]; score: number }[] {
  const artistQ = norm(artist);
  const pool = artistQ
    ? tracks.filter(
        (t) =>
          scoreText(artistQ, t.album_artist) >= 0.7 ||
          scoreText(artistQ, t.artist) >= 0.7,
      )
    : tracks;
  const groups = new Map<string, CatalogTrack[]>();
  for (const t of pool) {
    const key = albumKey(t);
    const list = groups.get(key) ?? [];
    list.push(t);
    groups.set(key, list);
  }
  return [...groups.entries()]
    .map(([, list]) => {
      const albumName = list[0].album ?? "Unknown Album";
      return { name: albumName, tracks: sortAlbum(list), score: scoreText(name, albumName) };
    })
    .filter((a) => a.score > 0)
    .sort((a, b) => b.score - a.score);
}

/** Ranks distinct artists by name match. */
export function matchArtists(name: string, tracks: CatalogTrack[]): { name: string; tracks: CatalogTrack[]; score: number }[] {
  const groups = new Map<string, CatalogTrack[]>();
  for (const t of tracks) {
    const artist = norm(t.artist ?? t.album_artist);
    if (!artist) continue;
    const list = groups.get(artist) ?? [];
    list.push(t);
    groups.set(artist, list);
  }
  return [...groups.entries()]
    .map(([artist, list]) => ({ name: artist, tracks: list, score: scoreText(name, artist) }))
    .filter((a) => a.score > 0)
    .sort((a, b) => b.score - a.score);
}

/** Page names Muork can open (union of web routes and desktop views). */
export const PAGE_NAMES = [
  "home", "library", "albums", "list", "artists", "search", "playlists", "queue", "player", "settings", "reports", "stats",
];

/** Strips navigation phrasing ("go to", "take me to", "open the … page") so
 *  queries like "go to settings" or "show me the queue page" still match the
 *  bare page name. Only used for page lookup, never for playlist names. */
function normalizePageQuery(name: string): string {
  return norm(name)
    .replace(/^(please\s+)?(go to|take me to|bring me to|navigate to|nav to|switch to|open|show me|show|go)\s+(the\s+)?/i, "")
    .replace(/\s+(page|screen|tab|view)$/i, "")
    .trim();
}

/** Ranks playlists by name match. */
export function matchPlaylists(
  name: string,
  playlists: { id: number; name: string }[],
): { id: number; name: string; score: number }[] {
  return playlists
    .map((pl) => ({ id: pl.id, name: pl.name, score: scoreText(name, pl.name) }))
    .filter((p) => p.score > 0)
    .sort((a, b) => b.score - a.score);
}

/** Ranks distinct genres by name match. */
export function matchGenres(name: string, tracks: CatalogTrack[]): { name: string; tracks: CatalogTrack[]; score: number }[] {
  const groups = new Map<string, CatalogTrack[]>();
  for (const t of tracks) {
    const genre = norm(t.genre);
    if (!genre) continue;
    const list = groups.get(genre) ?? [];
    list.push(t);
    groups.set(genre, list);
  }
  return [...groups.entries()]
    .map(([genre, list]) => ({ name: genre, tracks: list, score: scoreText(name, genre) }))
    .filter((g) => g.score > 0)
    .sort((a, b) => b.score - a.score);
}

function sortAlbum(tracks: CatalogTrack[]): CatalogTrack[] {
  return [...tracks].sort(
    (a, b) =>
      (a.disc_number ?? 1) - (b.disc_number ?? 1) ||
      (a.track_number ?? 0) - (b.track_number ?? 0) ||
      norm(a.title).localeCompare(norm(b.title)),
  );
}

/** A match is confident when it clears the threshold AND either is an exact
 *  1:1 hit that no other candidate ties with, or beats the runner-up by the
 *  margin. */
export function isConfident(top: { score: number } | undefined, second: { score: number } | undefined): boolean {
  if (!top || top.score < CONFIDENCE_THRESHOLD) return false;
  if (top.score === 1) return !second || second.score < 1;
  return !second || top.score - second.score >= CONFIDENCE_MARGIN;
}

export type ResolvedAction =
  | { kind: "play_track"; score?: number; track: CatalogTrack; queue: CatalogTrack[]; reply: string }
  | { kind: "play_album"; score?: number; album: string; queue: CatalogTrack[]; reply: string }
  | { kind: "play_artist"; score?: number; artist: string; queue: CatalogTrack[]; reply: string }
  | { kind: "shuffle_all"; queue: CatalogTrack[]; reply: string }
  | { kind: "shuffle_album"; score?: number; album: string; queue: CatalogTrack[]; reply: string }
  | { kind: "shuffle_artist"; score?: number; artist: string; queue: CatalogTrack[]; reply: string }
  | { kind: "shuffle_genre"; score?: number; genre: string; queue: CatalogTrack[]; reply: string }
  | { kind: "control"; command: "pause" | "resume" | "stop" | "next" | "previous"; reply: string }
  | { kind: "open_page"; route: string; reply: string }
  | { kind: "open_playlist"; playlistId: number; name: string; reply: string }
  | { kind: "ambiguous"; candidates: CatalogTrack[]; reply: string; album?: { name: string; tracks: CatalogTrack[] }; genreOptions?: string[]; playlistOptions?: { id: number; name: string }[] }
  | { kind: "no_match"; reply: string };

/** Turns a model tool call into a concrete, confidence-checked action. */
export function resolveToolCall(call: AssistantToolCall, ctx: { tracks: CatalogTrack[]; playlists?: { id: number; name: string }[] }): ResolvedAction {
  const tracks = ctx.tracks;
  const args = call.arguments ?? {};
  switch (call.name) {
    case "play_track": {
      const title = String(args.title ?? "");
      const artist = args.artist != null ? String(args.artist) : undefined;
      const ranked = matchTracks(title, artist, tracks);
      const top = ranked[0];
      const second = ranked[1];
      if (!top) return { kind: "no_match", reply: `I couldn't find “${title}” in your library.` };
      if (isConfident(top, second)) {
        const queue = ranked.slice(0, 5).map((s) => s.track);
        return {
          kind: "play_track",
          score: top.score,
          track: top.track,
          queue,
          reply: `Playing “${top.track.title}”${top.track.artist ? ` by ${top.track.artist}` : ""}.`,
        };
      }
      return {
        kind: "ambiguous",
        candidates: ranked.slice(0, 5).map((s) => s.track),
        reply: `Did you mean one of these?`,
      };
    }
    case "play_album":
    case "shuffle_album": {
      const name = String(args.name ?? "");
      const artist = args.artist != null ? String(args.artist) : undefined;
      const ranked = matchAlbums(name, tracks, artist);
      const top = ranked[0];
      const verb = call.name === "shuffle_album" ? "Shuffling" : "Playing";
      const second = ranked[1];
      if (!top) return { kind: "no_match", reply: `I couldn't find an album called “${name}”.` };
      if (isConfident(top, second)) {
        return call.name === "shuffle_album"
          ? { kind: "shuffle_album", score: top.score, album: top.name, queue: top.tracks, reply: `${verb} the album “${top.name}”.` }
          : { kind: "play_album", score: top.score, album: top.name, queue: top.tracks, reply: `${verb} the album “${top.name}”.` };
      }
      return { kind: "ambiguous", candidates: top.tracks.slice(0, 5), reply: `Did you mean the album “${top.name}”?`, album: { name: top.name, tracks: top.tracks } };
    }
    case "play_artist":
    case "shuffle_artist": {
      const name = String(args.name ?? "");
      const ranked = matchArtists(name, tracks);
      const top = ranked[0];
      const verb = call.name === "shuffle_artist" ? "Shuffling" : "Playing";
      if (!top) return { kind: "no_match", reply: `I couldn't find an artist called “${name}”.` };
      if (isConfident(top, ranked[1])) {
        return call.name === "shuffle_artist"
          ? { kind: "shuffle_artist", score: top.score, artist: top.name, queue: top.tracks, reply: `${verb} ${top.name}.` }
          : { kind: "play_artist", score: top.score, artist: top.name, queue: top.tracks, reply: `${verb} ${top.name}.` };
      }
      return { kind: "ambiguous", candidates: top.tracks.slice(0, 5), reply: `Did you mean ${top.name}?` };
    }
    case "play_genre": {
      const name = String(args.name ?? "");
      const ranked = matchGenres(name, tracks);
      const top = ranked[0];
      if (!top) return { kind: "no_match", reply: `I couldn't find a genre called “${name}”.` };
      if (isConfident(top, ranked[1])) {
        return { kind: "shuffle_genre", score: top.score, genre: top.name, queue: top.tracks, reply: `Shuffling ${top.name}.` };
      }
      return {
        kind: "ambiguous",
        candidates: top.tracks.slice(0, 5),
        reply: "Did you mean one of these genres?",
        genreOptions: ranked.slice(0, 5).map((g) => g.name),
      };
    }
    case "pause":
      return { kind: "control", command: "pause", reply: "Paused." };
    case "resume":
      return { kind: "control", command: "resume", reply: "Resumed." };
    case "stop":
      return { kind: "control", command: "stop", reply: "Stopped." };
    case "next_track":
      return { kind: "control", command: "next", reply: "Next track." };
    case "previous_track":
      return { kind: "control", command: "previous", reply: "Previous track." };
    case "open": {
      const name = String(args.name ?? "");
      const kind = args.kind === "playlist" ? "playlist" : "page";
      if (kind === "playlist") {
        const ranked = matchPlaylists(name, ctx.playlists ?? []);
        const top = ranked[0];
        if (!top) return { kind: "no_match", reply: `I couldn't find a playlist called “${name}”.` };
        if (isConfident(top, ranked[1])) {
          return { kind: "open_playlist", playlistId: top.id, name: top.name, reply: `Opening “${top.name}”.` };
        }
        return {
          kind: "ambiguous",
          candidates: [],
          reply: "Did you mean one of these playlists?",
          playlistOptions: ranked.slice(0, 5).map((p) => ({ id: p.id, name: p.name })),
        };
      }
      const pageName = normalizePageQuery(name);
      const rankedPages = PAGE_NAMES.map((p) => ({ name: p, score: scoreText(pageName, p) }))
        .filter((p) => p.score > 0)
        .sort((a, b) => b.score - a.score);
      const topPage = rankedPages[0];
      if (!topPage) return { kind: "no_match", reply: `I don't know a page called “${name}”.` };
      if (isConfident(topPage, rankedPages[1])) {
        return { kind: "open_page", route: topPage.name, reply: `Opening ${topPage.name}.` };
      }
      return { kind: "no_match", reply: `I don't know a page called “${name}”. Try home, library, search, playlists, queue or settings.` };
    }
    case "shuffle_all": {
      if (tracks.length === 0) return { kind: "no_match", reply: "Your library is empty." };
      return { kind: "shuffle_all", queue: tracks, reply: "Shuffling your library." };
    }
    default:
      return { kind: "no_match", reply: "I don't know how to do that yet." };
  }
}

/** Derives extra calls to try when the model only emitted one: a
 *  `play_track` with a bare title and no artist hint often really means the
 *  artist or album of that name, so those are tried as well and the best
 *  catalog match wins. */
export function expandToolCalls(calls: AssistantToolCall[]): AssistantToolCall[] {
  const out = [...calls];
  for (const c of calls) {
    if (c.name === "play_track" && c.arguments?.artist == null) {
      const title = String(c.arguments?.title ?? "").trim();
      if (title) {
        out.push({ name: "play_artist", arguments: { name: title } });
        out.push({ name: "play_album", arguments: { name: title } });
      }
    }
  }
  return out;
}

/** Tie-break priority between equally-scored actions: playback controls and
 *  navigation are explicit; artist/album/genre intents beat a bare track
 *  that happens to share the name. */
function kindPriority(kind: ResolvedAction["kind"]): number {
  switch (kind) {
    case "control":
      return 5;
    case "open_page":
    case "open_playlist":
      return 4;
    case "play_artist":
    case "shuffle_artist":
    case "play_album":
    case "shuffle_album":
    case "shuffle_genre":
      return 3;
    case "shuffle_all":
      return 2;
    case "play_track":
      return 1;
    default:
      return 0;
  }
}

/** Effective confidence of a resolved action: catalog matches carry their
 *  match score, while deterministic actions (controls, page/playlist opens,
 *  shuffle-all) have no fuzzy match and count as fully confident. */
export function actionScore(a: ResolvedAction): number {
  return "score" in a && a.score != null ? a.score : 1;
}

/** Resolves every (expanded) tool call against the catalog and picks the best
 *  action: highest match score wins; on a tie the kind priority decides. */
export function pickBestAction(
  calls: AssistantToolCall[],
  ctx: { tracks: CatalogTrack[]; playlists?: { id: number; name: string }[] },
): ResolvedAction | null {
  let best: ResolvedAction | null = null;
  let bestScore = -1;
  for (const c of expandToolCalls(calls)) {
    const a = resolveToolCall(c, ctx);
    if (a.kind === "no_match") continue;
    const s = actionScore(a);
    if (!best || s > bestScore || (s === bestScore && kindPriority(a.kind) > kindPriority(best.kind))) {
      best = a;
      bestScore = s;
    }
  }
  return best;
}

/** Combined "did you mean" suggestions for a free-text query: top tracks,
 *  albums, genres and playlists, used when no tool action applies. */
export function buildSuggestions(
  query: string,
  ctx: { tracks: CatalogTrack[]; playlists?: { id: number; name: string }[] },
): {
  tracks: CatalogTrack[];
  albums: { name: string; tracks: CatalogTrack[] }[];
  genres: string[];
  playlists: { id: number; name: string }[];
} {
  return {
    tracks: matchTracks(query, undefined, ctx.tracks).slice(0, 4).map((s) => s.track),
    albums: matchAlbums(query, ctx.tracks).slice(0, 4).map((a) => ({ name: a.name, tracks: a.tracks })),
    genres: matchGenres(query, ctx.tracks).slice(0, 5).map((g) => g.name),
    playlists: matchPlaylists(query, ctx.playlists ?? []).slice(0, 5).map((p) => ({ id: p.id, name: p.name })),
  };
}

/** True when any suggestion group is non-empty. */
export function hasSuggestions(s: {
  tracks: CatalogTrack[];
  albums: { name: string; tracks: CatalogTrack[] }[];
  genres: string[];
  playlists: { id: number; name: string }[];
}): boolean {
  return s.tracks.length > 0 || s.albums.length > 0 || s.genres.length > 0 || s.playlists.length > 0;
}
