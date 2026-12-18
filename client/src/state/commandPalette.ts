import { ref } from "vue";

/**
 * Overlay state for the desktop command palette (Ctrl/⌘+K) and the key map
 * help dialog (?). Module state like navigation.ts: TopBar toggles the
 * palette, App.vue's global keydown handles ?, and both dialogs mount once
 * from App.vue.
 *
 * The two never stack — opening one closes the other.
 */
export const commandPaletteOpen = ref(false);
export const keyMapOpen = ref(false);

export function openCommandPalette(): void {
  keyMapOpen.value = false;
  commandPaletteOpen.value = true;
}

export function closeCommandPalette(): void {
  commandPaletteOpen.value = false;
}

export function toggleCommandPalette(): void {
  if (commandPaletteOpen.value) closeCommandPalette();
  else openCommandPalette();
}

export function openKeyMap(): void {
  commandPaletteOpen.value = false;
  keyMapOpen.value = true;
}

export function closeKeyMap(): void {
  keyMapOpen.value = false;
}

export function toggleKeyMap(): void {
  if (keyMapOpen.value) closeKeyMap();
  else openKeyMap();
}
