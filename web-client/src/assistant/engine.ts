/**
 * Needle 3 (https://cactuscompute.com/needle): Cactus Compute's on-device
 * tool-calling model, running in the browser through the shared Cactus WASM
 * engine — no prompts or library data ever leave the device.
 *
 * The model file (needle3.cact) is downloaded once on first use and cached;
 * the engine script loads lazily (cactusEngine.ts). Only active while the
 * Labs → Needle setting is enabled.
 */

import { downloadCached, loadEngineScript } from "./cactusEngine";

const MODEL_URL = "https://cactuscompute.com/models/needle3.cact";
const MODEL_CACHE = "muorg-needle-model";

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
}

interface NeedleEngine {
  complete(messages: ChatMessage[], options: { tools: ToolSchema[] }): Promise<CompletionResult>;
}

interface CactusGlobal {
  load(model: ArrayBuffer): Promise<NeedleEngine>;
}

export type EngineStatus = "idle" | "loading-engine" | "downloading-model" | "ready" | "error";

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

async function loadEngine(): Promise<NeedleEngine> {
  setStatus("loading-engine");
  await loadEngineScript();
  const cactus = (window as Window & { Cactus?: CactusGlobal }).Cactus;
  if (!cactus) {
    setStatus("error");
    throw new Error("Cactus engine did not initialize");
  }
  setStatus("downloading-model");
  const modelBytes = await downloadCached(MODEL_URL, MODEL_CACHE);
  const engine = (await cactus.load(modelBytes)) as NeedleEngine;
  setStatus("ready");
  return engine;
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
