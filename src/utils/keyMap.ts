/**
 * Single source for the desktop keyboard shortcut reference. Both the Key Map
 * modal (LibraryKeyMapModal) and Settings → Keyboard (KeyboardPanel) render
 * from this list, so they cannot drift.
 *
 * Every entry maps to a live handler — keep the two in step:
 * - `state/globalKeys.ts` (wired from `App.vue`) — Space play/pause, Escape,
 *   ?
 * - `components/layout/TopBar.vue` — Ctrl/⌘+K command palette
 * - `components/library/LibraryTableBody.vue` — row ↑/↓ focus and row Space
 * - `components/playback/PlayerBar.vue` — Enter play/pause
 * - `components/metadata/MetadataEditor.vue` — Ctrl/⌘+Z, Ctrl/⌘+Shift+Z and
 *   Escape, while the editor is open
 *
 * The old `LibraryHeader.vue` / `LibraryTable.vue` shortcut handlers are
 * orphaned (nothing mounts those components); their entries (Ctrl+F, Ctrl+A,
 * Ctrl+M, Ctrl+S, Ctrl+1…4, Ctrl+T, 0–5 ratings) were pruned from this list
 * rather than rewired into dead code.
 */

export interface KeyMapEntry {
  keys: string;
  description: string;
}

export const KEY_MAP_ENTRIES: readonly KeyMapEntry[] = [
  { keys: "Ctrl+K / ⌘K", description: "Open the command palette" },
  { keys: "?", description: "Show this key map" },
  { keys: "Space", description: "Play or pause (unless typing or on a focused control). On a focused track row: select it; on a group row: expand or collapse" },
  { keys: "Enter", description: "With one track selected: start playback or pause if already playing" },
  { keys: "↓ Arrow Down / ↑ Arrow Up", description: "Move focus down / up in the track list" },
  { keys: "Escape", description: "Close the command palette, key map or maximized player; discard unsaved changes in the metadata editor" },
  { keys: "Ctrl+Z / ⌘Z", description: "Undo last change (while the metadata editor is open)" },
  { keys: "Ctrl+Shift+Z / ⌘⇧Z", description: "Redo last undone change (while the metadata editor is open)" },
];
