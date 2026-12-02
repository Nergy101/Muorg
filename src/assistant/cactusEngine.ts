/**
 * Shared loader for the Cactus on-device engine (WASM) and model files.
 * Used by both Whistle (speech-to-text) and Needle (assistant/tool-calling).
 *
 * The engine script (cactus.js + cactus.wasm, ~1.4 MB) is fetched lazily from
 * Hugging Face and exposes a global `createCactus()` factory returning the
 * emscripten module; model files (.cact) are downloaded once and cached via
 * the Cache API. Nothing is fetched until the corresponding Labs setting is
 * enabled and first used.
 */

export const ENGINE_URL =
  "https://huggingface.co/Cactus-Compute/cactus/resolve/main/releases/4.2.2/wasm/cactus.js";

/** The subset of the emscripten module we use. */
export interface CactusModule {
  cwrap(ident: string, returnType: "number" | "string", argTypes: string[]): (...args: never[]) => unknown;
  _malloc(size: number): number;
  _free(ptr: number): void;
  HEAPU8: Uint8Array;
  /** Not every engine build exports the F32 view — callers must fall back to HEAPU8. */
  HEAPF32?: Float32Array;
  UTF8ToString(ptr: number): string;
}

declare global {
  interface Window {
    createCactus?: () => Promise<CactusModule>;
  }
}

/** Loads the Cactus WASM engine script exactly once. */
export function loadEngineScript(): Promise<void> {
  if (window.createCactus) return Promise.resolve();
  return new Promise((resolve, reject) => {
    const existing = document.querySelector<HTMLScriptElement>(`script[src="${ENGINE_URL}"]`);
    const onLoad = () => (window.createCactus ? resolve() : reject(new Error("Cactus engine script did not define createCactus")));
    if (existing) {
      existing.addEventListener("load", onLoad, { once: true });
      existing.addEventListener("error", () => reject(new Error("Cactus engine script failed to load")), { once: true });
      return;
    }
    const script = document.createElement("script");
    script.src = ENGINE_URL;
    script.onload = onLoad;
    script.onerror = () => reject(new Error("Cactus engine script failed to load"));
    document.head.appendChild(script);
  });
}

/** Loads the engine script and instantiates the WASM module. */
export async function createCactusEngine(): Promise<CactusModule> {
  await loadEngineScript();
  if (!window.createCactus) throw new Error("Cactus engine did not initialize");
  return window.createCactus();
}

/** Downloads a model file once and serves it from the Cache API afterwards.
 *  Reports progress as a 0–1 fraction while streaming the body. */
export async function downloadCached(
  url: string,
  cacheName: string,
  onProgress?: (fraction: number) => void,
): Promise<ArrayBuffer> {
  const cache = await caches.open(cacheName);
  const cached = await cache.match(url);
  if (cached) return cached.arrayBuffer();
  const res = await fetch(url);
  if (!res.ok) throw new Error(`Model download failed (${res.status}): ${url}`);
  const total = Number(res.headers.get("content-length")) || 0;
  if (!res.body || !total) {
    const buf = await res.arrayBuffer();
    await cache.put(url, new Response(buf));
    onProgress?.(1);
    return buf;
  }
  const reader = res.body.getReader();
  const chunks: Uint8Array[] = [];
  let received = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    received += value.byteLength;
    onProgress?.(Math.min(1, received / total));
  }
  const buf = new Uint8Array(received);
  let offset = 0;
  for (const c of chunks) {
    buf.set(c, offset);
    offset += c.byteLength;
  }
  await cache.put(url, new Response(buf));
  onProgress?.(1);
  return buf.buffer as ArrayBuffer;
}

/** True when the model file is already in the device cache. */
export async function isCached(url: string, cacheName: string): Promise<boolean> {
  const cache = await caches.open(cacheName);
  return (await cache.match(url)) != null;
}

/** Deletes the cached model file from the device. Returns true if it existed. */
export async function deleteCached(url: string, cacheName: string): Promise<boolean> {
  const cache = await caches.open(cacheName);
  return cache.delete(url);
}
