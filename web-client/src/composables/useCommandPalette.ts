import { ref } from "vue";
import { isDialogOpen } from "@shared/utils/keyboardGuards";
import { closeKeyMap, keyMapOpen } from "./useKeyMapModal";
import { isEditorOpen } from "./useMetadataEditor";

/**
 * Whether the Ctrl/⌘+K command palette is showing. The palette component in
 * App.vue renders from this; the keyboard handler in useKeyboardShortcuts
 * toggles it, and Settings → Muorg Info has a clickable row for browsers that
 * reserve the mod+K combo.
 *
 * Opening is guarded here (not only in the keyboard handler) so no path —
 * including the Settings click — can stack the palette over an unrelated
 * modal. The key map swaps over (it is closed here); the metadata editor
 * docks as a non-modal panel at lg and carries no aria-modal marker, so its
 * state counts explicitly. Closing always works.
 */
export const commandPaletteOpen = ref(false);

export function openCommandPalette(): void {
  if (commandPaletteOpen.value) return;
  const swappingFromKeyMap = keyMapOpen.value;
  closeKeyMap();
  if (!swappingFromKeyMap && (isDialogOpen() || isEditorOpen.value)) return;
  commandPaletteOpen.value = true;
}

export function closeCommandPalette(): void {
  commandPaletteOpen.value = false;
}

export function toggleCommandPalette(): void {
  if (commandPaletteOpen.value) closeCommandPalette();
  else openCommandPalette();
}
