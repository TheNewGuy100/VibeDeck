/**
 * The webview behaving like an app and not like a page: no browser menu (the app has its own, opened
 * by the same right click or long press). Text selection is turned off in the styles. Fields where
 * the user types keep both, or there would be no way to paste with the mouse or a finger.
 */

const NOT_TYPED = new Set(['button', 'checkbox', 'color', 'file', 'image', 'radio', 'range', 'reset', 'submit']);

export function isTextEntry(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  const field = target.closest('input, textarea, [contenteditable]:not([contenteditable="false"])');
  if (!field) return false;
  return !(field instanceof HTMLInputElement && NOT_TYPED.has(field.type));
}

/** Returns how to undo it. */
export function blockBrowserMenu(on: Window = window): () => void {
  const block = (event: Event) => { if (!isTextEntry(event.target)) event.preventDefault(); };
  on.addEventListener('contextmenu', block);
  return () => on.removeEventListener('contextmenu', block);
}
