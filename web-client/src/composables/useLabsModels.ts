import { ensureModelDownloaded, modelStatus, modelProgress, refreshModelStates, removeModelFromDevice, type LabsModelId, type LabsModelStatus } from "@shared/assistant/models";
import { loadPref, savePref } from "../stores/prefs";

const removedKey = (id: LabsModelId) => `muorg-web-labs-removed-${id}`;

/**
 * Reactive device-side status of the Labs model files, surfaced in the Labs
 * settings section. State lives in the shared module (@shared/assistant/models)
 * so the assistant overlay and the engine loaders report the same progress;
 * this composable adds the persisted "removed from device" markers and the
 * toggle actions.
 */
export function useLabsModels() {
  /** Derives initial status from the device cache + removal markers. */
  async function refresh(): Promise<void> {
    await refreshModelStates({
      needle: loadPref(removedKey("needle"), false),
      whistle: loadPref(removedKey("whistle"), false),
    });
  }

  /** Turning a model on: download it now, showing progress. */
  async function enable(id: LabsModelId): Promise<void> {
    if (modelStatus[id] === "downloaded" || modelStatus[id] === "downloading") return;
    await ensureModelDownloaded(id);
    savePref(removedKey(id), false);
  }

  /** Turning a model off: delete the cached file from this device. */
  async function disable(id: LabsModelId): Promise<void> {
    await removeModelFromDevice(id);
    savePref(removedKey(id), true);
  }

  return {
    status: modelStatus as Record<LabsModelId, LabsModelStatus>,
    progress: modelProgress,
    refresh,
    enable,
    disable,
  };
}
