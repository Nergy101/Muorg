import { describe, expect, it, vi } from "vitest";
import { isLinux } from "./platform";

describe("isLinux", () => {
  it("is false when navigator is unavailable", () => {
    vi.stubGlobal("navigator", undefined);
    expect(isLinux()).toBe(false);
    vi.unstubAllGlobals();
  });

  it("is true for a Linux user agent", () => {
    vi.stubGlobal("navigator", { userAgent: "X11; Linux x86_64" });
    expect(isLinux()).toBe(true);
    vi.unstubAllGlobals();
  });

  it("is false for Android even though the UA contains Linux", () => {
    vi.stubGlobal("navigator", { userAgent: "Linux; Android 15" });
    expect(isLinux()).toBe(false);
    vi.unstubAllGlobals();
  });

  it("is false on other platforms", () => {
    vi.stubGlobal("navigator", { userAgent: "Macintosh; Intel Mac OS X" });
    expect(isLinux()).toBe(false);
    vi.unstubAllGlobals();
  });
});
