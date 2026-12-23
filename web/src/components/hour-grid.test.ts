// @vitest-environment happy-dom
import { flushSync, mount, tick, unmount } from 'svelte';
import { expect, it } from 'vitest';
import type { HourRow } from '../lib/look-back';
import HourGrid from './HourGrid.svelte';

const counts = (at: Record<number, number> = {}) => Array.from({ length: 24 }, (_, h) => at[h] ?? 0);
const row = (day: string, updated = counts(), finished = counts()): HourRow => ({
  day,
  days: 1,
  done: 0,
  time_ms: 0,
  you: { created: counts(), updated, finished },
  agents: { created: counts(), updated: counts(), finished: counts() },
});

it('deepens with the changes in an hour, and says what they were', async () => {
  const target = document.createElement('div');
  document.body.append(target);
  // The first count is 4 AM's, so 17 is 9 PM.
  const rows = [row('2026-05-07'), row('2026-05-08', counts({ 17: 4, 23: 1 }), counts({ 18: 2 }))];
  const comp = mount(HourGrid, { target, props: { rows, who: 'you', kind: 'all', firstHour: 4 } });
  flushSync();
  const square = (at: string) => target.querySelector<HTMLElement>(`[data-at="${at}"]`)!;
  expect(square('1-17').getAttribute('aria-label')).toBe('Fri, May 8, 9 PM to 10 PM: 4 updated');
  expect(square('1-23').getAttribute('aria-label')).toBe('Fri, May 8, 3 AM to 4 AM: 1 updated');
  expect(square('0-0').getAttribute('aria-label')).toBe('Thu, May 7, 4 AM to 5 AM: nothing');
  expect([square('1-17'), square('1-18'), square('1-23'), square('0-0')].map((s) => s.dataset.step)).toEqual(['4', '2', '1', undefined]);

  square('1-17').dispatchEvent(new Event('pointerover', { bubbles: true }));
  await tick();
  await new Promise((done) => setTimeout(done, 0));
  flushSync();
  expect(document.querySelector('[role=tooltip]')?.textContent).toContain('9 PM to 10 PM: 4 updated');

  // One square takes the focus; the arrow keys move it, and stop at the edge.
  expect(target.querySelectorAll('td[tabindex="0"]')).toHaveLength(1);
  const press = (key: string) => {
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    flushSync();
    return (document.activeElement as HTMLElement).dataset.at;
  };
  square('0-0').focus();
  expect(['ArrowRight', 'ArrowDown', 'ArrowDown', 'ArrowLeft', 'ArrowLeft'].map(press)).toEqual(['0-1', '1-1', '1-1', '1-0', '1-0']);
  await unmount(comp);
});
