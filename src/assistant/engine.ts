/**
 * Needle 3 (https://cactuscompute.com/needle): Cactus Compute's on-device
 * tool-calling model, running in the browser through the Cactus WASM engine
 * (createCactus + cactus_load/cactus_init/cactus_complete) — no prompts or
 * library data ever leave the device.
 *
 * The model file (needle3.cact) is downloaded once on first use and cached;
 * the engine loads lazily. Only active while Labs → Needle is enabled.
 */

import { createCactusEngine, type CactusModule } from "./cactusEngine";
import { ensureModelDownloaded, removeModelFromDevice } from "./models";

export interface ChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface ToolSchema {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
}

export interface AssistantToolCall {
  name: string;
  arguments: Record<string, unknown>;
}

export interface CompletionResult {
  text: string;
  toolCalls: AssistantToolCall[];
  /** The engine's own confidence in the call (0–1); undefined if absent. */
  confidence?: number;
}

export type EngineStatus = "idle" | "loading-engine" | "downloading-model" | "loading-model" | "ready" | "error";

/** Output buffer for cactus_complete (plenty for a short reply + tool calls). */
const OUT_CAPACITY = 64 * 1024;

let enginePromise: Promise<NeedleEngine> | null = null;
let status: EngineStatus = "idle";
const statusListeners = new Set<(s: EngineStatus) => void>();

function setStatus(s: EngineStatus): void {
  status = s;
  statusListeners.forEach((fn) => fn(s));
}

/** Subscribe to engine load progress (drives the overlay's status line). */
export function onEngineStatus(fn: (s: EngineStatus) => void): () => void {
  statusListeners.add(fn);
  fn(status);
  return () => statusListeners.delete(fn);
}

interface NeedleEngine {
  complete(messages: ChatMessage[], options: { tools: ToolSchema[] }): Promise<CompletionResult>;
}

function makeEngine(mod: CactusModule): NeedleEngine {
  const init = mod.cwrap("cactus_init", "number", ["string", "string", "string"]) as (
    systemPrompt: string,
    toolsJson: string,
    toolIndexPath: string,
  ) => number;
  const complete = mod.cwrap("cactus_complete", "number", [
    "string",
    "number",
    "number",
    "number",
    "number",
    "number",
  ]) as (input: string, pcm: number, samples: number, maxNewTokens: number, out: number, outCap: number) => number;
  const lastError = mod.cwrap("cactus_last_error", "string", []) as () => string;

  return {
    async complete(messages, { tools }) {
      const system = messages.find((m) => m.role === "system")?.content ?? "";
      const toolsJson = JSON.stringify(
        tools.map((t) => ({ type: "function", function: t })),
      );
      // cactus_init returns a non-zero count on success — only complete's
      // return code is an error signal.
      init(system, toolsJson, "");
      const outPtr = mod._malloc(OUT_CAPACITY);
      try {
        // The engine takes the latest user message as plain text — wrapping
        // it in a JSON messages array makes the model answer "respond"
        // instead of calling a tool.
        const lastUser = [...messages].reverse().find((m) => m.role === "user");
        const input = lastUser?.content ?? "";
        const written = complete(input, 0, 0, 512, outPtr, OUT_CAPACITY);
        if (written < 0) throw new Error(`cactus_complete failed: ${lastError()}`);
        const raw = mod.UTF8ToString(outPtr);
        return parseCompletion(raw);
      } finally {
        mod._free(outPtr);
      }
    },
  };
}

/** Parses the engine's JSON reply tolerantly into text + tool calls.
 *  The engine answers with { type: "call", function_calls: [...] } or a text
 *  variant; accept both that and the OpenAI-style tool_calls shape. */
function parseCompletion(raw: string): CompletionResult {
  try {
    const data = JSON.parse(raw) as {
      text?: string;
      message?: string;
      content?: string;
      /** The engine explains non-tool answers in `reasoning`. */
      reasoning?: string;
      confidence?: number;
      function_calls?: { name?: string; arguments?: unknown }[];
      tool_calls?: { name?: string; function?: { name?: string; arguments?: unknown }; arguments?: unknown }[];
    };
    const text = data.text ?? data.message ?? data.content ?? data.reasoning ?? "";
    const rawCalls: { name?: string; function?: { name?: string; arguments?: unknown }; arguments?: unknown }[] =
      data.function_calls ?? data.tool_calls ?? [];
    const calls: AssistantToolCall[] = rawCalls.map((c) => {
      const rawArgs = c.arguments ?? c.function?.arguments ?? {};
      return {
        name: c.name ?? c.function?.name ?? "",
        arguments: (typeof rawArgs === "string" ? JSON.parse(rawArgs) : rawArgs) as Record<string, unknown>,
      };
    });
    return { text, toolCalls: calls, confidence: data.confidence };
  } catch {
    return { text: raw, toolCalls: [] };
  }
}

async function loadEngine(): Promise<NeedleEngine> {
  setStatus("loading-engine");
  try {
    const mod = await createCactusEngine();
    const load = mod.cwrap("cactus_load", "number", ["number", "number"]) as (ptr: number, n: bigint) => number;
    const lastError = mod.cwrap("cactus_last_error", "string", []) as () => string;
    // Copy the model into WASM memory via _malloc — cwrap's "array" arg would
    // stack-allocate it, which fails for a 35 MB file. The length is an
    // unsigned long long, so it must be passed as a BigInt. If the load fails,
    // the cached file may be corrupt: drop it, re-download, retry once.
    for (let attempt = 0; attempt < 2; attempt++) {
      if (attempt === 1) await removeModelFromDevice("needle");
      setStatus("downloading-model");
      const modelBytes = await ensureModelDownloaded("needle");
      // Download done (or cache hit) — parsing 35 MB into WASM takes a moment.
      setStatus("loading-model");
      const modelPtr = mod._malloc(modelBytes.byteLength);
      try {
        mod.HEAPU8.set(new Uint8Array(modelBytes), modelPtr);
        if (load(modelPtr, BigInt(modelBytes.byteLength)) >= 0) break;
        if (attempt === 1) throw new Error(`cactus_load failed: ${lastError() || "invalid .cact model"}`);
      } finally {
        mod._free(modelPtr);
      }
    }
    setStatus("ready");
    return makeEngine(mod);
  } catch (err) {
    setStatus("error");
    throw err;
  }
}

/**
 * Runs one chat completion with tool schemas attached. Loads the engine and
 * model on first call; later calls reuse the in-memory engine.
 */
export async function completeWithNeedle(
  messages: ChatMessage[],
  tools: ToolSchema[],
): Promise<CompletionResult> {
  enginePromise ??= loadEngine();
  const engine = await enginePromise;
  return engine.complete(messages, { tools });
}

/** Drops the in-memory engine so the next call reloads it (used when the
 *  model file is removed from the device cache). */
export function resetNeedleEngine(): void {
  enginePromise = null;
  setStatus("idle");
}
