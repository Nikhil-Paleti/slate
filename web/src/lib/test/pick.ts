import { flushSync } from 'svelte';

/** Opens a mica Select by its trigger and picks the option with this label. */
export function pick(trigger: HTMLElement, label: string): void {
  trigger.click();
  flushSync();
  const option = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
    (o) => o.textContent?.trim() === label,
  );
  if (!option) throw new Error(`no option "${label}"`);
  option.click();
  flushSync();
}
