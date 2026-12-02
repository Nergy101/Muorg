import { defineStore } from "pinia";
import type { CatalogTrack } from "@shared/api";
import type { AlbumGridItem } from "../components/library/AlbumGridView.vue";
import { useSettingsStore } from "./settings";
import { useCatalogStore } from "./catalog";
import { usePlaylistStore } from "./playlists";
import { getPlaylistEntries, getPlaylistTracks } from "../api/playlists";
import { useSettingsStore as useDesktopSettings } from "./settings";
import { navigate, type ViewName } from "../state/navigation";
import { playerAudioEl } from "../state/playerControls";
import { isPlayingNow } from "../state/playback";
import {
  completeWithNeedle,
  onEngineStatus,
  type ChatMessage,
  type EngineStatus,
} from "@shared/assistant/engine";
import { ASSISTANT_TOOLS, SYSTEM_PROMPT, actionScore, albumKey, buildSuggestions, hasSuggestions, pickBestAction, resolveToolCall } from "@shared/assistant/tools";

export interface AssistantMessage {
  role: "user" | "assistant";
  text: string;
  /** Disambiguation candidates the user can tap to play directly. */
  candidates?: CatalogTrack[];
  /** True for error replies — the UI offers a copy-to-clipboard button. */
  error?: boolean;
  /** True when the message reports an action the agent just performed. */
  action?: boolean;
  /** The engine's confidence for this reply (0–1), if it reported one. */
  confidence?: number;
  /** Album card to show for a "playing album" action. */
  album?: AlbumGridItem;
  /** Matching albums shown as cards in a "did you mean…" reply. */
  albumOptions?: AlbumGridItem[];
  /** Genre choices for a "did you mean…" genre reply. */
  genreOptions?: string[];
  /** Playlist choices for a "did you mean…" playlist reply. */
  playlistOptions?: { id: number; name: string }[];
  /** The track that was started (for the track card on a Did: message). */
  track?: CatalogTrack;
  /** Show an "Open queue" button (shuffle actions). */
  openQueue?: boolean;
}

/** Fixed examples of things the assistant can do beyond library lookups. */
const CAPABILITY_PROMPTS = [
  "Open settings",
  "Open the queue",
  "Open playlists",
  "Shuffle my library",
  "Pause",
  "Next track",
];

function pickRandom<T>(arr: readonly T[], n: number): T[] {
  const copy = [...arr];
  for (let i = copy.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [copy[i], copy[j]] = [copy[j], copy[i]];
  }
  return copy.slice(0, Math.min(n, copy.length));
}

/** Builds the chat's starter chips: real picks from the user's library
 *  (random tracks, an album, an artist, a playlist, a genre) followed by
 *  fixed capability examples. Called lazily by the `examplePrompts` getter. */
function buildExamplePrompts(): string[] {
  const catalog = useCatalogStore();
  const playlistStore = usePlaylistStore();
  const tracks = catalog.tracks;
  const prompts: string[] = [];

  for (const t of pickRandom(tracks.filter((t) => t.title), 2)) {
    prompts.push(t.artist ? `Play "${t.title}" by ${t.artist}` : `Play "${t.title}"`);
  }

  const albums = new Map<string, CatalogTrack[]>();
  for (const t of tracks) {
    if (!t.album) continue;
    const key = albumKey(t);
    const list = albums.get(key) ?? [];
    list.push(t);
    albums.set(key, list);
  }
  const album = pickRandom([...albums.values()], 1)[0];
  if (album) prompts.push(`Play the album "${album[0].album}"`);

  const artists = [...new Set(tracks.map((t) => t.artist ?? t.album_artist).filter((a): a is string => !!a))];
  const artist = pickRandom(artists, 1)[0];
  if (artist) prompts.push(`Play everything by ${artist}`);

  const pl = pickRandom(playlistStore.playlists, 1)[0];
  if (pl) prompts.push(`Open the playlist "${pl.name}"`);

  const genres = [...new Set(tracks.map((t) => t.genre?.trim()).filter((g): g is string => !!g))];
  const genre = pickRandom(genres, 1)[0];
  if (genre) prompts.push(`Play some ${genre}`);

  return [...prompts, ...CAPABILITY_PROMPTS];
}

/**
 * The Needle assistant (Settings → Labs → Enable AI features → Needle).
 * Owns the chat overlay state and runs the on-device model; tool calls are
 * resolved against the catalog and executed through the catalog store.
 * Inert unless both Labs prefs are on.
 */
export const useAssistantStore = defineStore("assistant", {
  state: () => ({
    open: false,
    messages: [] as AssistantMessage[],
    thinking: false,
    input: "",
    status: "idle" as EngineStatus,
    /** Cached starter chips; null = regenerate (fresh random library picks). */
    examples: null as string[] | null,
  }),
  getters: {
    enabled(): boolean {
      const s = useSettingsStore();
      return s.labsAiEnabled && s.labsNeedleEnabled;
    },
    /** Starter chips for an empty chat — real library picks plus capability
     *  examples, regenerated each time the chat starts fresh. */
    examplePrompts(): string[] {
      if (!this.examples) this.examples = buildExamplePrompts();
      return this.examples;
    },
  },
  actions: {
    init() {
      onEngineStatus((s) => {
        this.status = s;
      });
    },
    toggle() {
      if (!this.enabled) return;
      this.open = !this.open;
      if (this.open) this.examples = null;
    },
    /** Clears the conversation without closing the window (header restart icon). */
    clear() {
      this.messages = [];
      this.input = "";
      this.examples = null;
    },
    /** Closing the window also clears the conversation — next open starts fresh. */
    close() {
      this.open = false;
      this.messages = [];
      this.input = "";
      this.examples = null;
    },
    /** Builds an album-grid item from the album's tracks for the chat card. */
    albumItem(name: string, tracks: CatalogTrack[]): AlbumGridItem {
      const withCover = tracks.find((t) => t.has_cover) ?? tracks[0];
      return {
        key: albumKey(tracks[0]),
        album: name,
        albumArtist: tracks[0].album_artist ?? "",
        year: tracks[0].year ?? null,
        trackCount: tracks.length,
        totalDurationSecs: tracks.reduce((a, t) => a + (t.duration_secs ?? 0), 0),
        coverPath: withCover?.path ?? "",
        hasCover: tracks.some((t) => t.has_cover),
        trackIds: tracks.map((t) => t.id),
      };
    },
    useExample(prompt: string) {
      this.input = prompt;
    },
    async send(text: string) {
      if (!this.enabled || this.thinking) return;
      const trimmed = text.trim();
      if (!trimmed) return;
      this.messages.push({ role: "user", text: trimmed });
      this.input = "";
      this.thinking = true;
      try {
        const history: ChatMessage[] = [
          { role: "system", content: SYSTEM_PROMPT },
          ...this.messages.map((m) => ({ role: m.role, content: m.text })),
        ];
        const result = await completeWithNeedle(history, ASSISTANT_TOOLS);
        // Consider every call the model returned and execute the best one:
        // prefer calls that resolve to a real library match, highest score wins.
        const catalog = useCatalogStore();
        const ctx = { tracks: catalog.tracks, playlists: usePlaylistStore().playlists };
        // Consider every call the model returned (plus derived artist/album
        // reads of a bare track title) and execute the best catalog match.
        const best = pickBestAction(result.toolCalls, ctx);
        const confident = result.confidence ?? 1;
        if (best && (actionScore(best) >= 0.9 || confident >= 0.5)) {
          await this.execute(best, result.confidence);
        } else {
          // No confident action: try reading the raw query as a playlist or
          // genre, then fall back to a combined did-you-mean grid.
          let handled = false;
          const pageQuery = trimmed.replace(/^(open|go to|show)\s+/i, "");
          const albumQuery = trimmed.replace(/^(play|shuffle)\s+(the\s+)?(album\s+)?/i, "");
          for (const c of [
            { name: "open", arguments: { name: trimmed, kind: "playlist" } },
            { name: "play_genre", arguments: { name: trimmed } },
            { name: "play_album", arguments: { name: albumQuery } },
            { name: "play_artist", arguments: { name: albumQuery } },
            { name: "open", arguments: { name: pageQuery, kind: "page" } },
          ]) {
            const a = resolveToolCall(c, ctx);
            if (a.kind !== "no_match" && a.kind !== "ambiguous" && actionScore(a) >= 0.9) {
              await this.execute(a, result.confidence);
              handled = true;
              break;
            }
          }
          if (!handled) {
            const sugg = buildSuggestions(trimmed, ctx);
            if (hasSuggestions(sugg)) {
              this.messages.push({
                role: "assistant",
                text: "Did you mean one of these?",
                candidates: sugg.tracks,
                albumOptions: sugg.albums.map((a) => this.albumItem(a.name, a.tracks)),
                genreOptions: sugg.genres,
                playlistOptions: sugg.playlists,
                confidence: result.confidence,
              });
            } else {
              this.messages.push({ role: "assistant", text: "I didn't understand that. Try something else.", confidence: result.confidence });
            }
          }
        }
      } catch (err) {
        this.messages.push({
          role: "assistant",
          text: `Something went wrong: ${err instanceof Error ? err.message : String(err)}`,
          error: true,
        });
      } finally {
        this.thinking = false;
      }
    },
    async execute(action: ReturnType<typeof resolveToolCall>, confidence?: number) {
      const catalog = useCatalogStore();
      switch (action.kind) {
        case "play_track":
          catalog.setQueueFromContext(action.queue.map((t) => t.id));
          catalog.setSelection([action.track.id]);
          catalog.setPlayRequestTrackId(action.track.id);
          this.messages.push({ role: "assistant", text: action.reply, action: true, confidence, track: action.track });
          break;
        case "play_album": {
          const ids = action.queue.map((t) => t.id);
          catalog.setQueueFromContext(ids);
          catalog.setSelection([ids[0]]);
          catalog.setPlayRequestTrackId(ids[0]);
          this.messages.push({
            role: "assistant",
            text: action.reply,
            action: true,
            confidence,
            album: this.albumItem(action.album, action.queue),
          });
          break;
        }
        case "shuffle_album": {
          catalog.startShuffleAll(action.queue);
          this.messages.push({
            role: "assistant",
            text: action.reply,
            action: true,
            confidence,
            album: this.albumItem(action.album, action.queue),
            track: action.queue[0],
            openQueue: true,
          });
          break;
        }
        case "play_artist": {
          const ids = action.queue.map((t) => t.id);
          catalog.setQueueFromContext(ids);
          catalog.setSelection([ids[0]]);
          catalog.setPlayRequestTrackId(ids[0]);
          this.messages.push({ role: "assistant", text: action.reply, action: true, confidence });
          break;
        }
        case "shuffle_genre":
        case "shuffle_artist":
        case "shuffle_all":
          catalog.startShuffleAll(action.queue);
          this.messages.push({
            role: "assistant",
            text: action.reply,
            action: true,
            confidence,
            track: action.queue[0],
            openQueue: true,
          });
          break;
        case "control": {
          const el = playerAudioEl.value;
          if (action.command === "pause" && isPlayingNow.value) {
            el?.pause();
            isPlayingNow.value = false;
          } else if (action.command === "resume" && !isPlayingNow.value) {
            void el?.play().catch(() => undefined);
            isPlayingNow.value = true;
          } else if (action.command === "stop") {
            if (isPlayingNow.value) {
              el?.pause();
              isPlayingNow.value = false;
            }
            if (el) el.currentTime = 0;
          } else if (action.command === "next" || action.command === "previous") {
            const settings = useDesktopSettings();
            const ids = settings.sessionQueueTrackIds;
            const cur = settings.sessionCurrentTrackId;
            const idx = cur != null ? ids.indexOf(cur) : -1;
            const nextIdx = action.command === "next" ? idx + 1 : idx - 1;
            if (idx >= 0 && nextIdx >= 0 && nextIdx < ids.length) {
              catalog.setPlayRequestTrackId(ids[nextIdx]);
            }
          }
          this.messages.push({ role: "assistant", text: action.reply, action: true, confidence });
          break;
        }
        case "open_page":
          navigate({ name: action.route as ViewName });
          this.messages.push({ role: "assistant", text: action.reply, action: true, confidence });
          break;
        case "open_playlist":
          navigate({ name: "playlist", id: action.playlistId });
          this.messages.push({ role: "assistant", text: action.reply, action: true, confidence });
          break;
        case "ambiguous":
          this.messages.push({
            role: "assistant",
            text: action.reply,
            candidates: action.candidates,
            album: action.album ? this.albumItem(action.album.name, action.album.tracks) : undefined,
            genreOptions: action.genreOptions,
            playlistOptions: action.playlistOptions,
          });
          break;
        case "no_match":
          this.messages.push({ role: "assistant", text: action.reply, action: true, confidence });
          break;
      }
    },
    /** Plays a genre tapped from a genre "did you mean" list (shuffled). */
    async playGenre(name: string) {
      const action = resolveToolCall({ name: "play_genre", arguments: { name } }, { tracks: useCatalogStore().tracks });
      await this.execute(action);
    },
    /** Opens a playlist tapped from a playlist "did you mean" list. */
    openPlaylist(opt: { id: number; name: string }) {
      navigate({ name: "playlist", id: opt.id });
      this.messages.push({ role: "assistant", text: `Opening “${opt.name}”.`, action: true });
    },
    async playCandidate(track: CatalogTrack) {
      const catalog = useCatalogStore();
      catalog.setQueueFromContext([track.id]);
      catalog.setSelection([track.id]);
      catalog.setPlayRequestTrackId(track.id);
      this.messages.push({
        role: "assistant",
        text: `Playing “${track.title}”${track.artist ? ` by ${track.artist}` : ""}.`,
        action: true,
      });
    },
    /** Plays an album tapped from an album card in a "did you mean" reply. */
    async playAlbumOption(album: AlbumGridItem) {
      const action = resolveToolCall(
        { name: "play_album", arguments: { name: album.album } },
        { tracks: useCatalogStore().tracks },
      );
      await this.execute(action);
    },
    /** Track ids of a playlist in saved order. Smart playlists are computed
     *  client-side (the server track endpoints return nothing for them), so
     *  those go through the smart-playlist endpoint — same as the sidebar.
     *  Regular playlists use the id-list endpoint with the entries endpoint
     *  as fallback. */
    async playlistTrackIds(id: number): Promise<number[]> {
      const playlistStore = usePlaylistStore();
      const pl = playlistStore.playlists.find((p) => p.id === id);
      if (pl?.smart_rules) {
        const smartIds = await playlistStore.getSmartPlaylistTrackIds(id);
        if (smartIds.length) return smartIds;
      }
      const ids = await getPlaylistTracks(id);
      if (ids.length) return ids;
      const entries = await getPlaylistEntries(id);
      return entries.map((e) => e.track_id);
    },
    /** Plays a playlist from its card's play button in the chat. */
    async playPlaylistOption(opt: { id: number; name: string }) {
      try {
        const ids = await this.playlistTrackIds(opt.id);
        if (!ids.length) {
          this.messages.push({ role: "assistant", text: `“${opt.name}” (id ${opt.id}) has no tracks on this server.` });
          return;
        }
        const catalog = useCatalogStore();
        catalog.setQueueFromContext(ids);
        catalog.setSelection([ids[0]]);
        catalog.setPlayRequestTrackId(ids[0]);
        catalog.setPlayingFromPlaylistId(opt.id);
        const track = catalog.tracks.find((t) => t.id === ids[0]);
        this.messages.push({
          role: "assistant",
          text: `Playing “${opt.name}”.`,
          action: true,
          ...(track ? { track } : {}),
        });
      } catch (err) {
        this.messages.push({
          role: "assistant",
          text: `Something went wrong: ${err instanceof Error ? err.message : String(err)}`,
          error: true,
        });
      }
    },
    /** Shuffles a playlist from its card's shuffle button in the chat. */
    async shufflePlaylistOption(opt: { id: number; name: string }) {
      try {
        const ids = await this.playlistTrackIds(opt.id);
        if (!ids.length) {
          this.messages.push({ role: "assistant", text: `“${opt.name}” (id ${opt.id}) has no tracks on this server.` });
          return;
        }
        for (let i = ids.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1));
          [ids[i], ids[j]] = [ids[j], ids[i]];
        }
        const catalog = useCatalogStore();
        catalog.setQueueFromContext(ids);
        catalog.setSelection([ids[0]]);
        catalog.setPlayRequestTrackId(ids[0]);
        catalog.setPlayingFromPlaylistId(opt.id);
        const track = catalog.tracks.find((t) => t.id === ids[0]);
        this.messages.push({
          role: "assistant",
          text: `Shuffling “${opt.name}”.`,
          action: true,
          ...(track ? { track } : {}),
          openQueue: true,
        });
      } catch (err) {
        this.messages.push({
          role: "assistant",
          text: `Something went wrong: ${err instanceof Error ? err.message : String(err)}`,
          error: true,
        });
      }
    },
  },
});
