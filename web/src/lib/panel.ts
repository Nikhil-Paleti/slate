// Focus for the task and habit panels, which mica shows as a Sheet over the
// list or, on wide screens, as a SidePanel beside it.

/**
 * After the panel moves to another task or habit: a Sheet takes focus, so
 * Escape and the screen reader land in it. Beside the list, the panel takes
 * focus only if it had it (or it was lost with the old content), so J and K
 * pressed on the list stay on the list.
 */
export function focusPanel(inside: Element | undefined): void {
  const sheet = inside?.closest<HTMLElement>('.mica-sheet');
  if (sheet) {
    sheet.focus({ preventScroll: true });
    return;
  }
  const side = inside?.closest<HTMLElement>('.mica-side-panel');
  const at = document.activeElement;
  if (side && (!at || at === document.body || side.contains(at))) side.focus({ preventScroll: true });
}
