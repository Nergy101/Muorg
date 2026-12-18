import { isControlTarget, isDialogOpen, isEditableTarget } from "@shared/utils/keyboardGuards";
import {
  closeCommandPalette,
  closeKeyMap,
  commandPaletteOpen,
  keyMapOpen,
  toggleKeyMap,
} from "./commandPalette";

/**
 * The desktop shell's global keydown handler, registered on document from
 * App.vue. Extracted from the component so the guard behavior is unit-testable.
 *
 * Guards mirror the web client's useKeyboardShortcuts (via the shared
 * @shared/utils/keyboardGuards helpers):
 * - an event a deeper handler already consumed (`defaultPrevented` — e.g. the
 *   library table's row Space) is never run a second time;
 * - Space steps aside for editable targets and focused controls, so a native
 *   button Space activates the button instead of double-toggling playback;
 * - Escape / Space / ? never act on the page behind an open overlay (command
 *   palette, key map, metadata editor, maximized player, any aria-modal
 *   dialog).
 */

export interface GlobalKeyHooks {
  /** The metadata editor overlay is open (App.vue's showEditor). It handles
   *  its own Escape (discard); nothing behind it may react. */
  isMetadataEditorOpen: () => boolean;
  /** The maximized player overlay is open (App.vue's playExpanded). */
  isPlayerExpanded: () => boolean;
  minimizePlayer: () => void;
}

export function createGlobalKeydownHandler(hooks: GlobalKeyHooks): (e: KeyboardEvent) => void {
  return (e: KeyboardEvent) => {
    if (e.defaultPrevented) return;

    // --- Escape: close the topmost overlay, never the page behind one. ---
    if (e.key === "Escape") {
      // Backstops: the palette and the key map handle Escape on their own
      // dialog; these cover focus having left them. Closing twice is harmless.
      if (commandPaletteOpen.value) {
        e.preventDefault();
        closeCommandPalette();
        return;
      }
      if (keyMapOpen.value) {
        e.preventDefault();
        closeKeyMap();
        return;
      }
      if (hooks.isMetadataEditorOpen()) return;
      if (hooks.isPlayerExpanded()) {
        if (isEditableTarget(e.target)) return;
        e.preventDefault();
        hooks.minimizePlayer();
        return;
      }
      return;
    }

    // --- ? toggles the shortcut reference. ---
    if (e.key === "?") {
      if (isEditableTarget(e.target)) return;
      if (commandPaletteOpen.value || hooks.isMetadataEditorOpen() || hooks.isPlayerExpanded()) return;
      // Another modal dialog owns the keyboard; the key map itself toggles.
      if (!keyMapOpen.value && isDialogOpen()) return;
      e.preventDefault();
      toggleKeyMap();
      return;
    }

    // --- Space: play/pause via the player bar's audio element. ---
    if (e.key === " ") {
      // Holding Space must not rapidly toggle playback on key repeat.
      if (e.repeat) return;
      // Editable targets and focused controls keep their native Space — a
      // focused button must activate, not double-toggle playback.
      if (isControlTarget(e.target)) return;
      if (commandPaletteOpen.value || keyMapOpen.value) return;
      if (hooks.isMetadataEditorOpen() || hooks.isPlayerExpanded()) return;
      if (isDialogOpen()) return;
      e.preventDefault();
      const audio = document.querySelector<HTMLAudioElement>("audio[data-muorg-player]");
      if (audio) {
        if (audio.paused) void audio.play().catch(() => undefined);
        else audio.pause();
      }
    }
  };
}
