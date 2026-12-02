import { defineStore } from "pinia";
import { computed, ref } from "vue";
import type { AlbumGridItem, CatalogTrack } from "../types";
import { useSettingsStore } from "./settings";
import { useLibraryStore } from "./library";
import { usePlayerStore } from "./player";
import { usePlaylistStore } from "./playlists";
import { useRouter } from "vue-router";
import { completeWithNeedle, onEngineStatus, type ChatMessage, type EngineStatus } from "@shared/assistant/engine";
import { ASSISTANT_TOOLS, SYSTEM_PROMPT, albumKey, buildSuggestions, hasSuggestions, pickBestAction, resolveToolCall } from "@shared/assistant/tools";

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

function scoreOf(a: ReturnType<typeof resolveToolCall>): number {
  return "score" in a ? (a.score ?? 0) : 0;
}

export const EXAMPLE_PROMPTS = [
  "Play <song title> by <artist>",
  "Play the album <album name>",
  "Shuffle my library",
];

/**
 * The Needle assistant (Labs → Enable AI features → Needle). Owns the chat
 * overlay state and runs the on-device model; tool calls are resolved against
 * the library and executed through the player store. Inert unless both Labs
 * prefs are on.
 */
export const useAssistantStore = defineStore("assistant", () => {
  const settings = useSettingsStore();
  const router = useRouter();

  const enabled = computed(() => settings.labsAiEnabled && settings.labsNeedleEnabled);
  const open = ref(false);
  const messages = ref<AssistantMessage[]>([]);
  const status = ref<EngineStatus>("idle");
  const thinking = ref(false);
  const input = ref("");

  onEngineStatus((s) => {
    status.value = s;
  });

  function toggle(): void {
    if (!enabled.value) return;
    open.value = !open.value;
  }

  /** Clears the conversation without closing the window (header restart icon). */
  function clear(): void {
    messages.value = [];
    input.value = "";
  }

  /** Closing the window also clears the conversation — next open starts fresh. */
  function close(): void {
    open.value = false;
    messages.value = [];
    input.value = "";
  }

  /** Builds an album-grid item from the album's tracks (cover/year from the
   *  first track that has them), for the album card in the chat. */
  function albumItem(name: string, tracks: CatalogTrack[]): AlbumGridItem {
    const withCover = tracks.find((t) => t.has_cover) ?? tracks[0];
    return {
      key: albumKey(tracks[0]),
      album: name,
      albumArtist: tracks[0].album_artist ?? "",
      year: tracks[0].year ?? null,
      trackCount: tracks.length,
      totalDurationSecs: tracks.reduce((a, t) => a + (t.duration_secs ?? 0), 0),
      coverTrackId: withCover?.id ?? null,
      hasCover: tracks.some((t) => t.has_cover),
      trackIds: tracks.map((t) => t.id),
    };
  }

  /** Sends a user message to Needle and appends the assistant's reply. */
  async function send(text: string): Promise<void> {
    if (!enabled.value || thinking.value) return;
    const trimmed = text.trim();
    if (!trimmed) return;
    messages.value.push({ role: "user", text: trimmed });
    input.value = "";
    thinking.value = true;
    try {
      const history: ChatMessage[] = [
        { role: "system", content: SYSTEM_PROMPT },
        ...messages.value.map((m) => ({ role: m.role, content: m.text })),
      ];
      const result = await completeWithNeedle(history, ASSISTANT_TOOLS);
      // Consider every call the model returned and execute the best one:
      // prefer calls that resolve to a real library match, highest score wins.
      const ctx = { tracks: useLibraryStore().tracks, playlists: usePlaylistStore().playlists };
      // Consider every call the model returned (plus derived artist/album
      // reads of a bare track title) and execute the best catalog match.
      const best = pickBestAction(result.toolCalls, ctx);
      const confident = result.confidence ?? 1;
      if (best && (scoreOf(best) === 1 || scoreOf(best) >= 0.9 || confident >= 0.5)) {
        await execute(best, result.confidence);
      } else {
        // No confident action: try reading the raw query as a playlist or genre
        // ("playlist punk", "play me punk"), then fall back to a combined
        // did-you-mean grid of tracks / genres / playlists.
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
          if (a.kind !== "no_match" && a.kind !== "ambiguous" && scoreOf(a) >= 0.9) {
            await execute(a, result.confidence);
            handled = true;
            break;
          }
        }
        if (!handled) {
          const sugg = buildSuggestions(trimmed, ctx);
          if (hasSuggestions(sugg)) {
            messages.value.push({
              role: "assistant",
              text: "Did you mean one of these?",
              candidates: sugg.tracks,
              albumOptions: sugg.albums.map((a) => albumItem(a.name, a.tracks)),
              genreOptions: sugg.genres,
              playlistOptions: sugg.playlists,
              confidence: result.confidence,
            });
          } else {
            messages.value.push({ role: "assistant", text: "I didn't understand that. Try something else.", confidence: result.confidence });
          }
        }
      }
    } catch (err) {
      messages.value.push({
        role: "assistant",
        text: `Something went wrong: ${err instanceof Error ? err.message : String(err)}`,
        error: true,
      });
    } finally {
      thinking.value = false;
    }
  }

  /** Runs a resolved action through the player and appends the reply. */
  async function execute(action: ReturnType<typeof resolveToolCall>, confidence?: number): Promise<void> {
    const player = usePlayerStore();
    switch (action.kind) {
      case "play_track":
        await player.playTrack(action.track, action.queue);
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence, track: action.track });
        break;
      case "play_album":
        await player.playTrack(action.queue[0], action.queue);
        messages.value.push({
          role: "assistant",
          text: action.reply,
          action: true,
          confidence,
          album: albumItem(action.album, action.queue),
        });
        break;
      case "shuffle_album":
        player.startShuffleAll(action.queue);
        messages.value.push({
          role: "assistant",
          text: action.reply,
          action: true,
          confidence,
          album: albumItem(action.album, action.queue),
          track: action.queue[0],
          openQueue: true,
        });
        break;
      case "play_artist":
        await player.playTrack(action.queue[0], action.queue);
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
      case "shuffle_genre":
      case "shuffle_artist":
      case "shuffle_all":
        player.startShuffleAll(action.queue);
        messages.value.push({
          role: "assistant",
          text: action.reply,
          action: true,
          confidence,
          track: action.queue[0],
          openQueue: true,
        });
        break;
      case "control": {
        const p = player;
        if (action.command === "pause" && p.isPlaying) p.playPause();
        else if (action.command === "resume" && !p.isPlaying) p.playPause();
        else if (action.command === "stop") {
          if (p.isPlaying) p.playPause();
          await p.seekTo(0);
        } else if (action.command === "next") p.skipNext();
        else if (action.command === "previous") p.skipPrevious();
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
      }
      case "open_page":
        void router.push({ name: action.route });
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
      case "open_playlist":
        void router.push({ name: "playlist", params: { id: action.playlistId } });
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
      case "ambiguous":
        messages.value.push({
          role: "assistant",
          text: action.reply,
          candidates: action.candidates,
          album: action.album ? albumItem(action.album.name, action.album.tracks) : undefined,
          genreOptions: action.genreOptions,
          playlistOptions: action.playlistOptions,
        });
        break;
      case "no_match":
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
    }
  }

  /** Plays a genre tapped from a genre "did you mean" list (shuffled). */
  async function playGenre(name: string): Promise<void> {
    const action = resolveToolCall({ name: "play_genre", arguments: { name } }, { tracks: useLibraryStore().tracks });
    await execute(action);
  }

  /** Opens a playlist tapped from a playlist "did you mean" list. */
  async function openPlaylist(opt: { id: number; name: string }): Promise<void> {
    void router.push({ name: "playlist", params: { id: opt.id } });
    messages.value.push({ role: "assistant", text: `Opening “${opt.name}”.`, action: true });
  }

  /** Plays a track tapped from an ambiguity candidate list. */
  async function playCandidate(track: CatalogTrack): Promise<void> {
    const player = usePlayerStore();
    await player.playTrack(track, [track]);
    messages.value.push({
      role: "assistant",
      text: `Playing “${track.title}”${track.artist ? ` by ${track.artist}` : ""}.`,
      action: true,
    });
  }

  /** Plays an album tapped from an album card in a "did you mean" reply. */
  async function playAlbumOption(album: AlbumGridItem): Promise<void> {
    const action = resolveToolCall(
      { name: "play_album", arguments: { name: album.album } },
      { tracks: useLibraryStore().tracks },
    );
    await execute(action);
  }

  function useExample(prompt: string): void {
    input.value = prompt;
  }

  return { enabled, open, messages, status, thinking, input, toggle, close, clear, send, playCandidate, playAlbumOption, playGenre, openPlaylist, useExample };
});
