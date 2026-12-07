// Keyboard helpers shared by the screens.

/** The id `step` rows from `selected`, clamped to the list; the first row if none. */
export function moveSelection(order: readonly string[], selected: string | null, step: number): string | null {
  if (!order.length) return null;
  const at = selected === null ? -1 : order.indexOf(selected);
  if (at === -1) return step < 0 ? order.at(-1)! : order[0]!;
  return order[Math.min(order.length - 1, Math.max(0, at + step))]!;
}

/**
 * Whether a key press is someone typing, so single-key shortcuts stay out of
 * the way. An open list or menu counts too: its letters jump to an option.
 */
export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t || typeof t.closest !== 'function') return false;
  return Boolean(
    t.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"], [role="listbox"], [role="menu"]'),
  );
}

/** A plain key, no Cmd, Ctrl or Alt. Shift is allowed. */
export function plain(e: KeyboardEvent): boolean {
  return !e.metaKey && !e.ctrlKey && !e.altKey;
}
