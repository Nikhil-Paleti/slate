// Whether this device has a keyboard and mouse, so key hints are worth
// showing. Phones and tablets have neither: a letter beside a button there
// reads as part of its label.
import { MediaQuery } from 'svelte/reactivity';

const pointer = new MediaQuery('(hover: hover) and (pointer: fine)', true);

/** The key to show beside a button or option, or nothing on a touch screen. */
export function keyHint(key: string): string | undefined {
  return pointer.current ? key : undefined;
}

/** Whether this device has a mouse (and so Alt-click and hover make sense). */
export function hasPointer(): boolean {
  return pointer.current;
}
