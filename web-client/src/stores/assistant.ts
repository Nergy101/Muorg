import { defineStore } from "pinia";
import { computed, ref } from "vue";
import type { CatalogTrack } from "../types";
import { useSettingsStore } from "./settings";
import { useLibraryStore } from "./library";
import { usePlayerStore } from "./player";
import { completeWithNeedle, onEngineStatus, type ChatMessage, type EngineStatus } from "@shared/assistant/engine";
import { ASSISTANT_TOOLS, SYSTEM_PROMPT, resolveToolCall } from "@shared/assistant/tools";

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

  function close(): void {
    open.value = false;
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
      const call = result.toolCalls[0];
      // Only execute when the model is confident — low-confidence calls land
      // in suppressed_calls and must become a text reply instead.
      if (call && (result.confidence ?? 1) >= 0.5) {
        const action = resolveToolCall(call, useLibraryStore().tracks);
        await execute(action, result.confidence);
      } else {
        messages.value.push({ role: "assistant", text: result.text.trim() || "I'm not sure how to help with that.", confidence: result.confidence });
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
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
      case "play_album":
      case "play_artist":
      case "shuffle_all": {
        const first = action.queue[0];
        if (action.kind === "shuffle_all") player.startShuffleAll(action.queue);
        else await player.playTrack(first, action.queue);
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
      }
      case "ambiguous":
        messages.value.push({ role: "assistant", text: action.reply, candidates: action.candidates });
        break;
      case "no_match":
        messages.value.push({ role: "assistant", text: action.reply, action: true, confidence });
        break;
    }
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

  function useExample(prompt: string): void {
    input.value = prompt;
  }

  return { enabled, open, messages, status, thinking, input, toggle, close, send, playCandidate, useExample };
});
