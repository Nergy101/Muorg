/**
 * Whistle (https://cactuscompute.com/blog/whistle): Cactus Compute's 16.9 MB
 * on-device speech-to-text model, running in the browser through the Cactus
 * WASM engine (cactus_load + cactus_transcribe) — no audio ever leaves the
 * device.
 *
 * The model file (whistle.cact) is downloaded once on first use and cached;
 * the engine loads lazily. Only active while Labs → Whistle is enabled.
 */

import { createCactusEngine, type CactusModule } from "./cactusEngine";
import { ensureModelDownloaded, removeModelFromDevice } from "./models";

const OUT_CAPACITY = 16 * 1024;

interface WhistleEngine {
  transcribe(pcm: Float32Array, sampleRate: number): Promise<string>;
}

let enginePromise: Promise<WhistleEngine> | null = null;

function makeEngine(mod: CactusModule): WhistleEngine {
  const transcribe = mod.cwrap("cactus_transcribe", "number", [
    "number",
    "number",
    "string",
    "string",
    "number",
    "number",
    "number",
  ]) as (pcm: number, samples: number, language: string, keywords: string, wordTs: number, out: number, outCap: number) => number;
  const lastError = mod.cwrap("cactus_last_error", "string", []) as () => string;

  return {
    async transcribe(pcm) {
      const pcmPtr = mod._malloc(pcm.length * 4);
      const outPtr = mod._malloc(OUT_CAPACITY);
      try {
        // The engine build may not export HEAPF32 — write the PCM as raw
        // little-endian bytes through HEAPU8 in that case.
        if (mod.HEAPF32) mod.HEAPF32.set(pcm, pcmPtr / 4);
        else mod.HEAPU8.set(new Uint8Array(pcm.buffer, pcm.byteOffset, pcm.byteLength), pcmPtr);
        const written = transcribe(pcmPtr, pcm.length, "", "", 0, outPtr, OUT_CAPACITY);
        if (written < 0) throw new Error(`cactus_transcribe failed: ${lastError()}`);
        const raw = mod.UTF8ToString(outPtr);
        try {
          const data = JSON.parse(raw) as { text?: string };
          return data.text ?? raw;
        } catch {
          return raw;
        }
      } finally {
        mod._free(pcmPtr);
        mod._free(outPtr);
      }
    },
  };
}

async function loadEngine(): Promise<WhistleEngine> {
  const mod = await createCactusEngine();
  const load = mod.cwrap("cactus_load", "number", ["number", "number"]) as (ptr: number, n: bigint) => number;
  const lastError = mod.cwrap("cactus_last_error", "string", []) as () => string;
  // _malloc + HEAPU8 (cwrap "array" would stack-allocate the model); the
  // length is unsigned long long → BigInt. On failure, drop the cached file,
  // re-download and retry once (self-heals a corrupt cache entry).
  for (let attempt = 0; attempt < 2; attempt++) {
    if (attempt === 1) await removeModelFromDevice("whistle");
    const modelBytes = await ensureModelDownloaded("whistle");
    const modelPtr = mod._malloc(modelBytes.byteLength);
    try {
      mod.HEAPU8.set(new Uint8Array(modelBytes), modelPtr);
      if (load(modelPtr, BigInt(modelBytes.byteLength)) >= 0) break;
      if (attempt === 1) throw new Error(`cactus_load failed: ${lastError() || "invalid .cact model"}`);
    } finally {
      mod._free(modelPtr);
    }
  }
  return makeEngine(mod);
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
