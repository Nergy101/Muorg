import { describe, expect, it, vi } from "vitest";
import type { PlaybackState } from "../api/types";
import {
  clampDeviceName,
  comparePlaybackStates,
  ensureDeviceId,
  handledThrough,
  readPlaybackMarker,
  resolvePlaybackResume,
  shouldOfferPlaybackState,
  waitForBestEffort,
  writePlaybackMarker,
  type KeyValueStorage,
} from "./continueListening";

class MemoryStorage implements KeyValueStorage {
  readonly values = new Map<string, string>();
  getItem(key: string): string | null { return this.values.get(key) ?? null; }
  setItem(key: string, value: string): void { this.values.set(key, value); }
}

function state(p: Partial<PlaybackState> = {}): PlaybackState {
  return {
    profile_id: 1,
    device_id: "remote-device",
    device_name: "Living room",
    track_id: 2,
    position_secs: 42.5,
    queue_ids: [1, 999, 2, 3],
    queue_index: 2,
    updated_at: 1_000,
    ...p,
  };
}

describe("Continue Listening device identity", () => {
  it("creates one stable UUID and reuses it", () => {
    const storage = new MemoryStorage();
    const first = ensureDeviceId(storage, "device");
    const second = ensureDeviceId(storage, "device");
    expect(first).toMatch(/^[0-9a-f-]{36}$/i);
    expect(second).toBe(first);
    expect(storage.values.get("device")).toBe(first);
  });
});

describe("Continue Listening prompt suppression", () => {
  const options = {
    localDeviceId: "local-device",
    hasActiveQueue: false,
    handledThrough: 0,
    now: 2_000,
  };

  it("suppresses self, active-queue, stale, adopted and dismissed states", () => {
    expect(shouldOfferPlaybackState(state(), options)).toBe(true);
    expect(shouldOfferPlaybackState(state(), { ...options, localDeviceId: "remote-device" })).toBe(false);
    expect(shouldOfferPlaybackState(state(), { ...options, hasActiveQueue: true })).toBe(false);
    expect(shouldOfferPlaybackState(state(), { ...options, handledThrough: 1_000 })).toBe(false);
    expect(shouldOfferPlaybackState(state({ updated_at: 10 }), { ...options, now: 100_000, staleAfterMs: 50 })).toBe(false);
  });

  it("records monotonic adopted/dismissed high-water marks", () => {
    const storage = new MemoryStorage();
    const adopted = writePlaybackMarker(storage, "adopted", state({ updated_at: 200 }), 1_500);
    const dismissed = writePlaybackMarker(storage, "dismissed", state({ updated_at: 300 }), 1_600);
    expect(adopted).toEqual({ updatedAt: 200, recordedAt: 1_500 });
    expect(handledThrough(adopted, dismissed)).toBe(300);
    expect(shouldOfferPlaybackState(state({ updated_at: 300 }), { ...options, handledThrough: handledThrough(adopted, dismissed) })).toBe(false);
    expect(shouldOfferPlaybackState(state({ updated_at: 301 }), { ...options, handledThrough: handledThrough(adopted, dismissed) })).toBe(true);

    writePlaybackMarker(storage, "adopted", state({ updated_at: 100 }), 1_700);
    expect(readPlaybackMarker(storage, "adopted")?.updatedAt).toBe(200);
  });

  it("uses a deterministic device-id tie-break for equal server stamps", () => {
    expect(comparePlaybackStates(state({ device_id: "a" }), state({ device_id: "b" }))).toBeLessThan(0);
    expect(comparePlaybackStates(state({ device_id: "b" }), state({ device_id: "a" }))).toBeGreaterThan(0);
    expect(comparePlaybackStates(state(), state())).toBe(0);
  });
});

describe("Continue Listening best-effort boundaries", () => {
  it("clamps device names to 128 Unicode characters", () => {
    const exact = "🎵".repeat(128);
    expect(clampDeviceName(`  ${exact}ignored  `)).toBe(exact);
    expect([...clampDeviceName("x".repeat(129))]).toHaveLength(128);
    expect(clampDeviceName("  Studio PC  ")).toBe("Studio PC");
  });

  it("bounds a never-resolving best-effort operation", async () => {
    vi.useFakeTimers();
    try {
      let settled = false;
      const pending = waitForBestEffort(new Promise<never>(() => {}), 3_000).then((result) => {
        settled = true;
        return result;
      });
      await vi.advanceTimersByTimeAsync(2_999);
      expect(settled).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      await expect(pending).resolves.toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("Continue Listening resume validation", () => {
  const catalog = [
    { id: 1, duration_secs: 100, title: "one" },
    { id: 2, duration_secs: 200, title: "two" },
    { id: 3, duration_secs: 300, title: "three" },
  ];

  it("filters unknown ids, remaps the index and clamps the position", () => {
    const resolved = resolvePlaybackResume(state({ position_secs: 500 }), catalog);
    expect(resolved?.queueIds).toEqual([1, 2, 3]);
    expect(resolved?.queueIndex).toBe(1);
    expect(resolved?.track.title).toBe("two");
    expect(resolved?.positionSecs).toBe(200);
    expect(resolved?.queue[1]).toBe(catalog[1]);
  });

  it("clamps an out-of-range index and rejects an unknown current track", () => {
    expect(resolvePlaybackResume(state({ queue_ids: [1, 2], queue_index: 99 }), catalog)?.queueIndex).toBe(1);
    expect(resolvePlaybackResume(state({ track_id: 999 }), catalog)).toBeNull();
    expect(resolvePlaybackResume(state({ position_secs: -1 }), catalog)).toBeNull();
  });
});
