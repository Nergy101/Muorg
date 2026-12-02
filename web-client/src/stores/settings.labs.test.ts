import { beforeEach, describe, expect, it } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useSettingsStore } from "./settings";

/**
 * Labs prefs: AI features master switch plus the Needle/Whistle model
 * toggles. Turning the master switch off must clear both model prefs so no
 * model stays enabled underneath a disabled section.
 */
describe("settings store — Labs", () => {
  beforeEach(() => {
    localStorage.clear();
    setActivePinia(createPinia());
  });

  it("defaults every Labs pref to off", () => {
    const s = useSettingsStore();
    expect(s.labsAiEnabled).toBe(false);
    expect(s.labsNeedleEnabled).toBe(false);
    expect(s.labsWhistleEnabled).toBe(false);
  });

  it("persists the model toggles independently while AI is on", () => {
    const s = useSettingsStore();
    s.setLabsAiEnabled(true);
    s.setLabsNeedleEnabled(true);
    s.setLabsWhistleEnabled(true);
    expect(JSON.parse(localStorage.getItem("muorg-web-labs-ai")!)).toBe(true);
    expect(JSON.parse(localStorage.getItem("muorg-web-labs-needle")!)).toBe(true);
    expect(JSON.parse(localStorage.getItem("muorg-web-labs-whistle")!)).toBe(true);
  });

  it("clears both model prefs when the master switch is turned off", () => {
    const s = useSettingsStore();
    s.setLabsAiEnabled(true);
    s.setLabsNeedleEnabled(true);
    s.setLabsWhistleEnabled(true);
    s.setLabsAiEnabled(false);
    expect(s.labsAiEnabled).toBe(false);
    expect(s.labsNeedleEnabled).toBe(false);
    expect(s.labsWhistleEnabled).toBe(false);
    expect(JSON.parse(localStorage.getItem("muorg-web-labs-needle")!)).toBe(false);
    expect(JSON.parse(localStorage.getItem("muorg-web-labs-whistle")!)).toBe(false);
  });
});
