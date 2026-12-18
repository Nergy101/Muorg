import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia, type Pinia } from "pinia";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick } from "vue";
import { isDialogOpen } from "@shared/utils/keyboardGuards";

vi.mock("../../api/catalog", () => ({
  getCover: vi.fn(async () => null),
}));

// The health poll must never resolve, so the startup modal stays up.
vi.stubGlobal("fetch", vi.fn(() => new Promise(() => {})));

import ServerStartupModal from "./ServerStartupModal.vue";

/**
 * R5: the server-startup overlay is genuinely modal (full-screen, blocks all
 * interaction while the local server boots) — it must carry dialog semantics
 * so the shared isDialogOpen() keyboard guards can see it.
 */

let wrapper: VueWrapper | null = null;
let pinia: Pinia;

beforeEach(() => {
  pinia = createPinia();
  setActivePinia(pinia);
  document.body.innerHTML = "";
  // Defaults: backendMode "local" (empty localStorage) + localServerReady
  // false → the startup modal is up.
  wrapper = mount(ServerStartupModal, {
    attachTo: document.body,
    global: { plugins: [pinia] },
  });
});

afterEach(() => {
  wrapper?.unmount();
  wrapper = null;
  document.body.innerHTML = "";
});

describe("ServerStartupModal semantics (R5)", () => {
  it("renders as an aria-modal dialog visible to the keyboard guards", async () => {
    await nextTick();
    const dialog = document.body.querySelector("[role='dialog']");
    expect(dialog, "startup modal rendered").toBeTruthy();
    expect(dialog!.getAttribute("aria-modal")).toBe("true");
    expect(dialog!.getAttribute("aria-label")).toBe("Starting local Muorg server");
    expect(isDialogOpen(), "guards can see the startup modal").toBe(true);
  });
});
