/**
 * Shared loader for the Cactus on-device engine (WASM) and model files.
 * Used by both Whistle (speech-to-text) and Needle (assistant/tool-calling).
 *
 * The engine script is fetched lazily from the Cactus CDN, and model files
 * (.cact) are downloaded once and cached via the Cache API — nothing is
 * fetched until the corresponding Labs setting is enabled and first used.
 *
 * NOTE: the exact browser entry point of the Cactus engine should be confirmed
 * against the needle repo's browser target (github.com/cactus-compute/needle)
 * when wiring this up — see docs/ai-sparkle-plan.md open questions.
 */

export const ENGINE_URL =
  "https://huggingface.co/Cactus-Compute/cactus/resolve/main/releases/4.2.2/wasm/cactus.js";

interface CactusGlobal {
  load(model: ArrayBuffer): Promise<unknown>;
}

declare global {
  interface Window {
    Cactus?: CactusGlobal;
  }
}

/** Loads the Cactus WASM engine script exactly once. */
export function loadEngineScript(): Promise<void> {
  if (window.Cactus) return Promise.resolve();
  return new Promise((resolve, reject) => {
    const existing = document.querySelector<HTMLScriptElement>(`script[src="${ENGINE_URL}"]`);
    if (existing) {
      existing.addEventListener("load", () => resolve(), { once: true });
      existing.addEventListener("error", () => reject(new Error("Cactus engine script failed to load")), {
        once: true,
      });
      return;
    }
    const script = document.createElement("script");
    script.src = ENGINE_URL;
    script.onload = () => resolve();
    script.onerror = () => reject(new Error("Cactus engine script failed to load"));
    document.head.appendChild(script);
  });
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
