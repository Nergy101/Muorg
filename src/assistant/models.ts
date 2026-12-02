/**
 * Device-side lifecycle of the Labs model files (Needle 3, Whistle): whether
 * each is downloaded, downloading it with progress, and removing it from the
 * device cache when its Labs setting is turned off.
 *
 * Download state is reactive and shared: the engine loaders and the settings
 * UI both read/write it, so a progress bar shows wherever the download was
 * triggered from.
 */

import { reactive } from "vue";
import { deleteCached, downloadCached, isCached } from "./cactusEngine";
import { resetNeedleEngine } from "./engine";
import { resetWhistleEngine } from "./whistle";

export type LabsModelId = "needle" | "whistle";

export type LabsModelStatus = "not-downloaded" | "downloading" | "downloaded" | "removed";

export const LABS_MODELS: Record<
  LabsModelId,
  { label: string; url: string; cacheName: string; approxSize: string }
> = {
  needle: {
    label: "Needle",
    url: "https://huggingface.co/Cactus-Compute/needle3/resolve/main/needle3.cact",
    cacheName: "muorg-needle-model",
    approxSize: "~35 MB",
  },
  whistle: {
    label: "Whistle",
    url: "https://huggingface.co/Cactus-Compute/whistle/resolve/main/whistle.cact",
    cacheName: "muorg-whistle-model",
    approxSize: "~17 MB",
  },
};

/** Shared reactive download state, keyed by model. */
export const modelStatus = reactive<Record<LabsModelId, LabsModelStatus>>({
  needle: "not-downloaded",
  whistle: "not-downloaded",
});

/** Shared reactive download progress (0–1), keyed by model. */
export const modelProgress = reactive<Record<LabsModelId, number>>({ needle: 0, whistle: 0 });

/** True when the model file is already stored on this device. */
export function modelDownloaded(id: LabsModelId): Promise<boolean> {
  return isCached(LABS_MODELS[id].url, LABS_MODELS[id].cacheName);
}

/** Downloads the model if missing, updating the shared progress state.
 *  Returns the full model bytes whether freshly downloaded or cache-hit. */
export async function ensureModelDownloaded(id: LabsModelId): Promise<ArrayBuffer> {
  if (await modelDownloaded(id)) {
    modelStatus[id] = "downloaded";
    modelProgress[id] = 1;
  } else {
    modelStatus[id] = "downloading";
    modelProgress[id] = 0;
  }
  try {
    const buf = await downloadCached(LABS_MODELS[id].url, LABS_MODELS[id].cacheName, (f) => {
      if (modelStatus[id] === "downloading") modelProgress[id] = f;
    });
    modelStatus[id] = "downloaded";
    modelProgress[id] = 1;
    return buf;
  } catch (err) {
    // Failed (e.g. 404/offline): reset so the UI doesn't hang at 0%.
    modelStatus[id] = "not-downloaded";
    modelProgress[id] = 0;
    throw err;
  }
}

/** Deletes the model file from the device cache and drops the loaded engine. */
export async function removeModelFromDevice(id: LabsModelId): Promise<boolean> {
  const removed = await deleteCached(LABS_MODELS[id].url, LABS_MODELS[id].cacheName);
  if (id === "needle") resetNeedleEngine();
  else resetWhistleEngine();
  modelStatus[id] = "removed";
  modelProgress[id] = 0;
  return removed;
}

/** Derives shared status from the device cache (call on app start). */
export async function refreshModelStates(removedMarkers: Record<LabsModelId, boolean>): Promise<void> {
  for (const id of Object.keys(LABS_MODELS) as LabsModelId[]) {
    if (await modelDownloaded(id)) {
      modelStatus[id] = "downloaded";
      modelProgress[id] = 1;
    } else {
      modelStatus[id] = removedMarkers[id] ? "removed" : "not-downloaded";
      modelProgress[id] = 0;
    }
  }
}
