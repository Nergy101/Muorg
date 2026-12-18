import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { parse as parseYaml } from "yaml";

const fs = vi.hoisted(() => ({
  readTextFile: vi.fn(),
  writeTextFile: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-fs", () => ({
  readTextFile: fs.readTextFile,
  writeTextFile: fs.writeTextFile,
  BaseDirectory: { AppConfig: "AppConfig" },
}));

import { useSettingsStore } from "./settings";

const DEVICE_ID = "123e4567-e89c-42d3-a456-426614174000";

describe("desktop Continue Listening settings", () => {
  beforeEach(() => {
    localStorage.clear();
    setActivePinia(createPinia());
    vi.clearAllMocks();
    fs.readTextFile.mockRejectedValue(new Error("missing settings"));
    fs.writeTextFile.mockResolvedValue(undefined);
  });

  it("is default-off and keeps one stable device UUID across store recreation", async () => {
    const settings = useSettingsStore();
    expect(settings.continueListeningEnabled).toBe(false);
    const deviceId = settings.continueListeningDeviceId;
    expect(deviceId).toMatch(/^[0-9a-f-]{36}$/i);
    await settings.loadFromFile();
    expect(fs.writeTextFile).not.toHaveBeenCalled();

    setActivePinia(createPinia());
    const recreated = useSettingsStore();
    expect(recreated.continueListeningEnabled).toBe(false);
    expect(recreated.continueListeningDeviceId).toBe(deviceId);
  });

  it("round-trips the toggle and UUID through YAML and clamps old long names", async () => {
    fs.readTextFile.mockResolvedValue(
      `continueListeningEnabled: true\ncontinueListeningDeviceId: ${DEVICE_ID}\ndeviceName: ${"x".repeat(129)}\n`,
    );
    const settings = useSettingsStore();
    await settings.loadFromFile();
    expect(settings.continueListeningEnabled).toBe(true);
    expect(settings.continueListeningDeviceId).toBe(DEVICE_ID);
    expect(settings.deviceName).toBe("x".repeat(128));

    settings.continueListeningEnabled = false;
    await settings.saveToFile();
    expect(fs.writeTextFile).toHaveBeenCalledTimes(1);
    const written = fs.writeTextFile.mock.calls[0][1] as string;
    const data = parseYaml(written) as Record<string, unknown>;
    expect(data.continueListeningEnabled).toBe(false);
    expect(data.continueListeningDeviceId).toBe(DEVICE_ID);
    expect(data.deviceName).toBe("x".repeat(128));

    fs.readTextFile.mockResolvedValue(written);
    setActivePinia(createPinia());
    const restored = useSettingsStore();
    await restored.loadFromFile();
    expect(restored.continueListeningEnabled).toBe(false);
    expect(restored.continueListeningDeviceId).toBe(DEVICE_ID);
  });
});
