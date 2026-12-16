import { computed, nextTick, onMounted, onUnmounted, ref, watch, type Ref } from "vue";

/** Distance kept between the menu and the viewport edges. */
const VIEWPORT_MARGIN = 8;

/**
 * Positions a fixed context menu at (x, y) but clamped so the whole menu
 * stays inside the viewport — a three-dots button near the right edge opens
 * the menu shifted left instead of mostly off-screen.
 *
 * `menuRef` must point at the rendered menu element (measured after mount /
 * whenever the menu opens). `isOpen` tells the composable when to re-clamp
 * (opening, window resize while open).
 */
export function useClampedMenuPosition(
  pos: () => { x: number; y: number },
  menuRef: Ref<HTMLElement | null>,
  isOpen: () => boolean,
  opts: { clampY?: boolean } = {},
) {
  const clampY = opts.clampY ?? true;
  const left = ref(pos().x);
  const top = ref(pos().y);

  async function update() {
    await nextTick();
    const el = menuRef.value;
    if (!el) return;
    left.value = Math.max(VIEWPORT_MARGIN, Math.min(pos().x, window.innerWidth - el.offsetWidth - VIEWPORT_MARGIN));
    if (clampY) {
      top.value = Math.max(VIEWPORT_MARGIN, Math.min(pos().y, window.innerHeight - el.offsetHeight - VIEWPORT_MARGIN));
    }
  }

  function onResize() {
    if (isOpen()) void update();
  }

  onMounted(() => {
    void update();
    window.addEventListener("resize", onResize);
  });
  onUnmounted(() => window.removeEventListener("resize", onResize));
  watch(isOpen, (open) => {
    if (open) void update();
  });

  const style = computed(() => ({ left: `${left.value}px`, top: `${top.value}px` }));
  return { left, top, style, update };
}
