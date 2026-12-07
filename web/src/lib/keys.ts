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

/** The modifier for shortcuts like ⌘K: ⌘ on Apple devices, Ctrl elsewhere. */
export const MOD =
  typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent) ? '⌘' : 'Ctrl';

/**
 * A two-key shortcut such as N then P. `press` answers 'start' for the first
 * key, the second key when it is one of `then` and comes soon enough, and
 * null for anything else (which the app handles as usual).
 */
export class Chord {
  private at = -Infinity;

  constructor(
    private first: string,
    private then: readonly string[],
    private wait = 1500,
  ) {}

  press(key: string, now: number): string | null {
    const started = now - this.at <= this.wait;
    this.at = -Infinity;
    if (started && this.then.includes(key)) return key;
    if (key === this.first) {
      this.at = now;
      return 'start';
    }
    return null;
  }
}
