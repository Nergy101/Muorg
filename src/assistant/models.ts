/**
 * Device-side lifecycle of the Labs model files (Needle 3, Whistle): whether
 * each is downloaded, downloading it with progress, and removing it from the
 * device cache when its Labs setting is turned off.
 */

import { deleteCached, downloadCached, isCached } from "./cactusEngine";
import { resetNeedleEngine } from "./engine";
import { resetWhistleEngine } from "./whistle";

export type LabsModelId = "needle" | "whistle";

export const LABS_MODELS: Record<
  LabsModelId,
  { label: string; url: string; cacheName: string; approxSize: string }
> = {
  needle: {
    label: "Needle",
    url: "https://cactuscompute.com/models/needle3.cact",
    cacheName: "muorg-needle-model",
    approxSize: "~20–35 MB",
  },
  whistle: {
    label: "Whistle",
    url: "https://cactuscompute.com/models/whistle.cact",
    cacheName: "muorg-whistle-model",
    approxSize: "~17 MB",
  },
};

/** True when the model file is already stored on this device. */
export function modelDownloaded(id: LabsModelId): Promise<boolean> {
  return isCached(LABS_MODELS[id].url, LABS_MODELS[id].cacheName);
}

/** Downloads the model if missing; progress fires with a 0–1 fraction. */
export function ensureModelDownloaded(id: LabsModelId, onProgress?: (fraction: number) => void): Promise<ArrayBuffer> {
  return downloadCached(LABS_MODELS[id].url, LABS_MODELS[id].cacheName, onProgress);
}

/** Deletes the model file from the device cache and drops the loaded engine. */
export async function removeModelFromDevice(id: LabsModelId): Promise<boolean> {
  const removed = await deleteCached(LABS_MODELS[id].url, LABS_MODELS[id].cacheName);
  if (id === "needle") resetNeedleEngine();
  else resetWhistleEngine();
  return removed;
}
