import { flushSync } from 'svelte';

/** Picks a listbox option the way a mouse does: mica's lists choose on the pointer's release. */
export function choose(option: HTMLElement): void {
  const at = { bubbles: true, cancelable: true, button: 0, pointerType: 'mouse' };
  option.dispatchEvent(new PointerEvent('pointerdown', at));
  option.dispatchEvent(new PointerEvent('pointerup', at));
  flushSync();
}

/** Opens a mica Select by its trigger and picks the option with this label. */
export function pick(trigger: HTMLElement, label: string): void {
  trigger.click();
  flushSync();
  // Its words, less what's only drawn.
  const words = (o: HTMLElement) => {
    const copy = o.cloneNode(true) as HTMLElement;
    for (const hidden of copy.querySelectorAll('[aria-hidden="true"]')) hidden.remove();
    return copy.textContent?.replace(/\s+/g, ' ').trim();
  };
  const option = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => words(o) === label);
  if (!option) throw new Error(`no option "${label}"`);
  choose(option);
}
