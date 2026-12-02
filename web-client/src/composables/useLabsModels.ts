import { reactive, ref } from "vue";
import { ensureModelDownloaded, LABS_MODELS, modelDownloaded, removeModelFromDevice, type LabsModelId } from "@shared/assistant/models";
import { loadPref, savePref } from "../stores/prefs";

export type LabsModelStatus = "not-downloaded" | "downloading" | "downloaded" | "removed";

const removedKey = (id: LabsModelId) => `muorg-web-labs-removed-${id}`;

/**
 * Reactive device-side status of the Labs model files, surfaced in the Labs
 * settings section: not-downloaded / downloading (with progress) / downloaded
 * / removed-from-device. Enabling a model downloads it immediately; disabling
 * deletes the cached file from this device.
 */
export function useLabsModels() {
  const status = reactive<Record<LabsModelId, LabsModelStatus>>({
    needle: "not-downloaded",
    whistle: "not-downloaded",
  });
  const progress = reactive<Record<LabsModelId, number>>({ needle: 0, whistle: 0 });
  const busy = ref(false);

  /** Derives the initial status from the device cache + removal markers. */
  async function refresh(): Promise<void> {
    for (const id of Object.keys(LABS_MODELS) as LabsModelId[]) {
      if (await modelDownloaded(id)) status[id] = "downloaded";
      else status[id] = loadPref(removedKey(id), false) ? "removed" : "not-downloaded";
    }
  }

  /** Turning a model on: download it now, showing progress. */
  async function enable(id: LabsModelId): Promise<void> {
    if (busy.value) return;
    busy.value = true;
    try {
      if (await modelDownloaded(id)) {
        status[id] = "downloaded";
        return;
      }
      status[id] = "downloading";
      progress[id] = 0;
      await ensureModelDownloaded(id, (f) => {
        progress[id] = f;
      });
      status[id] = "downloaded";
      savePref(removedKey(id), false);
    } finally {
      busy.value = false;
    }
  }

  /** Turning a model off: delete the cached file from this device. */
  async function disable(id: LabsModelId): Promise<void> {
    await removeModelFromDevice(id);
    status[id] = "removed";
    savePref(removedKey(id), true);
  }

  return { status, progress, busy, refresh, enable, disable };
}
