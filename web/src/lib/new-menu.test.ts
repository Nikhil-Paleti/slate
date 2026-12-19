// The New menu shows each item's shortcut only where there is a keyboard.
import { describe, expect, it, vi } from 'vitest';
import type { MenuItem } from 'mica';
import type { Screen } from './screen.svelte';

let pointer = true;
vi.mock('./keyboard.svelte', () => ({ hasPointer: () => pointer, keyHint: (k: string) => (pointer ? k : undefined) }));
const { newMenu } = await import('./palette');

const ui = {} as Screen['ui'];
const keysOf = (items: MenuItem[]) => items.map((i) => ('keys' in i ? i.keys : undefined));

describe('New menu', () => {
  it('shows each shortcut on a device with a keyboard', () => {
    pointer = true;
    expect(keysOf(newMenu(ui))).toEqual([['C'], ['N', 'N'], ['N', 'P'], ['N', 'H'], ['N', 'I']]);
  });

  it('leaves the shortcuts out on a touch screen', () => {
    pointer = false;
    const items = newMenu(ui);
    expect(items.map((i) => ('label' in i ? i.label : ''))).toEqual(['Task', 'Note', 'Project', 'Habit', 'Interest']);
    expect(keysOf(items)).toEqual([undefined, undefined, undefined, undefined, undefined]);
  });
});
