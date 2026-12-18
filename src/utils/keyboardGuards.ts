/**
 * DOM guards for global keyboard handlers, shared by the desktop and web apps
 * so "don't hijack typing, focused controls, or modal dialogs" behaves
 * identically in both. Pure DOM — covered by the root vitest suite.
 */

/**
 * Typing contexts: keys must never hijack text entry. Real keydown targets are
 * the focused element (input, contenteditable child, …), so closest() covers
 * both the field and anything inside it. Non-element targets (document.body
 * when nothing is focused) are not editable.
 */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  ) {
    return true;
  }
  if (target.isContentEditable) return true;
  return Boolean(target.closest("input, textarea, select, [contenteditable]"));
}

/**
 * Space-only guard: browsers activate a focused control (button, link, slider)
 * on Space, so hijacking it too would double-toggle playback. Includes
 * editable targets. Other keys (K, arrows, M) do not activate controls and
 * stay live with a focused button.
 */
export function isControlTarget(target: EventTarget | null): boolean {
  if (isEditableTarget(target)) return true;
  if (!(target instanceof HTMLElement)) return false;
  const role = target.getAttribute("role");
  if (role === "button" || role === "slider" || role === "menuitem" || role === "switch") return true;
  return Boolean(target.closest("button, a[href], [role='button'], [role='slider']"));
}

/** A modal dialog is open: single-key shortcuts must not act on the page behind it. */
export function isDialogOpen(): boolean {
  return document.querySelector("[role='dialog'][aria-modal='true']") !== null;
}
