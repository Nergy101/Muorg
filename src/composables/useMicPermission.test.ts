import { describe, expect, it, vi } from "vitest";
import { requestNativeMicAccess, useMicPermission } from "./useMicPermission";

function stubTauri(invoke: ((cmd: string) => Promise<unknown>) | undefined) {
  vi.stubGlobal("window", { __TAURI__: invoke ? { core: { invoke } } : undefined });
}

describe("requestNativeMicAccess", () => {
  it("resolves true when there is no native layer (plain browser)", async () => {
    stubTauri(undefined);
    await expect(requestNativeMicAccess()).resolves.toBe(true);
  });

  it("returns the native result when available", async () => {
    stubTauri(() => Promise.resolve(false));
    await expect(requestNativeMicAccess()).resolves.toBe(false);
  });

  it("resolves true when the native call throws", async () => {
    stubTauri(() => Promise.reject(new Error("nope")));
    await expect(requestNativeMicAccess()).resolves.toBe(true);
  });
});

describe("useMicPermission", () => {
  it("reports denied on Linux without prompting", async () => {
    vi.stubGlobal("navigator", { userAgent: "X11; Linux x86_64" });
    stubTauri(undefined);
    const { state, request } = useMicPermission();
    await expect(request()).resolves.toBe("denied");
    expect(state.value).toBe("denied");
  });

  it("grants after a successful getUserMedia prompt", async () => {
    vi.stubGlobal("navigator", {
      userAgent: "Macintosh; Intel Mac OS X",
      mediaDevices: {
        getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [{ stop: vi.fn() }] }),
      },
    });
    stubTauri(() => Promise.resolve(true));
    const { state, request } = useMicPermission();
    await expect(request()).resolves.toBe("granted");
    expect(state.value).toBe("granted");
  });

  it("denies when both native and getUserMedia fail", async () => {
    vi.stubGlobal("navigator", {
      userAgent: "Macintosh; Intel Mac OS X",
      mediaDevices: { getUserMedia: vi.fn().mockRejectedValue(new Error("denied")) },
    });
    stubTauri(() => Promise.resolve(true));
    const { state, request } = useMicPermission();
    await expect(request()).resolves.toBe("denied");
    expect(state.value).toBe("denied");
  });

  it("reads the Permissions API state when no native status exists", async () => {
    vi.stubGlobal("navigator", {
      userAgent: "Macintosh; Intel Mac OS X",
      permissions: { query: vi.fn().mockResolvedValue({ state: "prompt", onchange: null }) },
    });
    stubTauri(() => Promise.resolve("not-a-known-status"));
    const { state, readCurrent } = useMicPermission();
    await readCurrent();
    expect(state.value).toBe("prompt");
  });
});
