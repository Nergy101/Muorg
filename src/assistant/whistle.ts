/**
 * Whistle (https://cactuscompute.com/blog/whistle): Cactus Compute's 16.9 MB
 * on-device speech-to-text model, running in the browser through the Cactus
 * WebAssembly engine — no audio ever leaves the device.
 *
 * The model file (whistle.cact) is downloaded once on first use and cached;
 * the engine script loads lazily. Both live behind the shared loader in
 * cactusEngine.ts.
 */

import { loadEngineScript } from "./cactusEngine";
import { ensureModelDownloaded } from "./models";

interface WhistleEngine {
  transcribe(pcm: Float32Array, sampleRate: number): Promise<string>;
}

interface CactusGlobal {
  load(model: ArrayBuffer): Promise<WhistleEngine>;
}

let enginePromise: Promise<WhistleEngine> | null = null;

async function loadEngine(): Promise<WhistleEngine> {
  await loadEngineScript();
  const cactus = (window as Window & { Cactus?: CactusGlobal }).Cactus;
  if (!cactus) throw new Error("Cactus engine did not initialize");
  const modelBytes = await ensureModelDownloaded("whistle");
  return (await cactus.load(modelBytes)) as WhistleEngine;
}

/**
 * Transcribes 16 kHz mono PCM with Whistle. Loads the engine + model on first
 * call; subsequent calls reuse the in-memory engine.
 */
export async function transcribeWithWhistle(pcm: Float32Array, sampleRate = 16000): Promise<string> {
  enginePromise ??= loadEngine();
  const engine = await enginePromise;
  return engine.transcribe(pcm, sampleRate);
}

/** Drops the in-memory engine so the next call reloads it (used when the
 *  model file is removed from the device cache). */
export function resetWhistleEngine(): void {
  enginePromise = null;
}
