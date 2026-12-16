import { describe, expect, it } from "vitest";
import { mount } from "@vue/test-utils";
import { defineComponent, h, ref } from "vue";
import { useClampedMenuPosition } from "./useClampedMenuPosition";

function setViewport(width: number, height: number) {
  Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
}

async function mountMenu(x: number, y: number, opts: { width?: number; height?: number; clampY?: boolean } = {}) {
  const width = opts.width ?? 200;
  const height = opts.height ?? 300;
  const menuRef = ref<HTMLElement | null>(null);
  const comp = defineComponent({
    setup() {
      const { style } = useClampedMenuPosition(() => ({ x, y }), menuRef, () => true, { clampY: opts.clampY });
      return () => h("div", { ref: menuRef, style: style.value }, "menu");
    },
  });
  const wrapper = mount(comp, { attachTo: document.body });
  Object.defineProperty(wrapper.element, "offsetWidth", { value: width, configurable: true });
  Object.defineProperty(wrapper.element, "offsetHeight", { value: height, configurable: true });
  await new Promise((r) => setTimeout(r, 0));
  await wrapper.vm.$nextTick();
  return wrapper;
}

describe("useClampedMenuPosition", () => {
  it("keeps the menu position when it already fits", async () => {
    setViewport(1000, 800);
    const wrapper = await mountMenu(100, 100);
    expect(wrapper.element.style.left).toBe("100px");
    expect(wrapper.element.style.top).toBe("100px");
  });

  it("shifts the menu left when opened near the right edge", async () => {
    setViewport(1000, 800);
    const wrapper = await mountMenu(950, 100, { width: 200 });
    // 1000 - 200 - 8 margin = 792, so the whole menu stays inside
    expect(wrapper.element.style.left).toBe("792px");
  });

  it("shifts the menu up when opened near the bottom edge", async () => {
    setViewport(1000, 800);
    const wrapper = await mountMenu(100, 700, { height: 300 });
    expect(wrapper.element.style.top).toBe("492px");
  });

  it("never places the menu closer than the margin to the left/top edge", async () => {
    setViewport(1000, 800);
    const wrapper = await mountMenu(2, 2, { width: 2000, height: 2000 });
    expect(wrapper.element.style.left).toBe("8px");
    expect(wrapper.element.style.top).toBe("8px");
  });

  it("can skip vertical clamping (upward-opening menus)", async () => {
    setViewport(1000, 800);
    const wrapper = await mountMenu(950, 700, { width: 200, clampY: false });
    expect(wrapper.element.style.left).toBe("792px");
    expect(wrapper.element.style.top).toBe("700px");
  });
});
