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
import { ensureModelDownloaded } from "./models";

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
        mod.HEAPF32.set(pcm, pcmPtr / 4);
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
  const modelBytes = await ensureModelDownloaded("whistle");
  const load = mod.cwrap("cactus_load", "number", ["array", "number"]) as (bytes: Uint8Array, n: bigint) => number;
  // cactus_load takes unsigned long long — emscripten wants a BigInt here.
  const handle = load(new Uint8Array(modelBytes), BigInt(modelBytes.byteLength));
  if (handle < 0) throw new Error("cactus_load failed (invalid model file?)");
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
