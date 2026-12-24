// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { addDays, checkIn } from '../lib/habits';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { setWeekStart } from '../lib/settings';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import { fromLocalParts } from '../lib/time';
import { today } from '../lib/view';
import CalendarPage from './CalendarPage.svelte';
import { lastToast } from '../lib/test/toast';

async function setup() {
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', fakeServer().fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  const screen = new Screen(session, ui);
  const r = session.replica;
  const t = today();
  r.edit('task', 'a', { title: 'Standup', do_on: t, do_at: '09:15', estimate: 15, status: 'todo' });
  r.edit('task', 'b', { title: 'Water the plants', do_on: t, status: 'todo' });
  r.edit('task', 'c', { title: 'Far off', do_on: addDays(t, 30), status: 'todo' });
  r.edit('task', 'd', { title: 'Call the bank', status: 'todo' });
  r.edit('habit', 'h', { name: 'Stretch', schedule: { every: 'day' }, target: 1, starts: addDays(t, -10), position: 'a' });
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(CalendarPage, { target, props: { screen } });
  flushSync();
  return { ui, target, comp, t, r };
}

const text = (el: Element) => el.textContent ?? '';

describe('calendar page', () => {
  it('opens on the week holding today, timed tasks as blocks and the rest all day', async () => {
    const { target, comp } = await setup();
    expect(target.querySelector('.mica-page-header')?.classList.contains('lg')).toBe(true);
    expect(target.querySelectorAll('.mica-time-grid-day').length).toBe(7);
    const blocks = [...target.querySelectorAll('.mica-time-grid-item')].map(text);
    expect(blocks.some((b) => b.includes('Standup'))).toBe(true);
    expect([...target.querySelectorAll('.mica-time-grid-all-day')].map(text).join(' ')).toContain('Water the plants');
    expect(text(target)).not.toContain('Far off');
    unmount(comp);
  });

  it('lists a month\'s tasks as chips, opens a chip\'s task, and opens a picked day in the day view', async () => {
    const { ui, target, comp, t } = await setup();
    const month = [...target.querySelectorAll('button, [role="radio"]')].find((b) => text(b).trim() === 'Month') as HTMLElement;
    month.click();
    flushSync();
    expect(ui.calendarView).toBe('month');
    expect(target.querySelector('.mica-time-grid')).toBeNull();
    expect(target.querySelector('[aria-label="Back"]')).toBeNull();
    const name = new Date(`${t}T12:00:00`).toLocaleDateString('en-US', { month: 'long', year: 'numeric' });
    expect(text(target.querySelector('.mica-page-header')!)).toContain(name);
    const box = target.querySelector(`.mica-month-grid-day:has([data-date="${t}"])`)!;
    expect([...box.querySelectorAll('.mica-month-grid-item')].map(text)).toEqual(['Standup', 'Water the plants']);
    (box.querySelector('.mica-month-grid-item') as HTMLElement).click();
    flushSync();
    expect(ui.open).toBe('a');
    const today = box.querySelector<HTMLElement>(`[data-date="${t}"]`)!;
    today.click();
    flushSync();
    expect(ui.calendarView).toBe('day');
    expect([...target.querySelectorAll('.mica-time-grid-item')].map(text).some((b) => b.includes('Standup'))).toBe(true);
    unmount(comp);
  });

  it('shows three chips and how many more on a busy day of the month', async () => {
    const { target, comp, r, t } = await setup();
    for (const n of [1, 2, 3, 4]) r.edit('task', `busy${n}`, { title: `Busy ${n}`, status: 'todo', do_on: t });
    ([...target.querySelectorAll('button, [role="radio"]')].find((b) => text(b).trim() === 'Month') as HTMLElement).click();
    flushSync();
    const box = target.querySelector(`.mica-month-grid-day:has([data-date="${t}"])`)!;
    expect(box.querySelectorAll('.mica-month-grid-item')).toHaveLength(3);
    expect(text(box.querySelector('.mica-month-grid-more')!)).toContain('+3');
    unmount(comp);
  });

  it('lists tasks with no day beside the grid and plans a task dropped from it, with an Undo', async () => {
    const { ui, target, comp, r, t } = await setup();
    const inbox = () => target.querySelector('aside[aria-label="Not planned"]');
    expect(text(inbox()!)).toContain('Call the bank');
    expect(text(inbox()!)).not.toContain('Standup');
    const row = inbox()!.querySelector<HTMLElement>('[draggable="true"]')!;
    const carried = new Map<string, string>();
    const drag = (type: string, el: Element) => {
      const e = new Event(type, { bubbles: true, cancelable: true });
      Object.defineProperty(e, 'dataTransfer', {
        value: { types: [...carried.keys()], setData: (k: string, v: string) => carried.set(k, v), getData: (k: string) => carried.get(k) ?? '', effectAllowed: '' },
      });
      el.dispatchEvent(e);
      flushSync();
    };
    drag('dragstart', row);
    const lane = target.querySelectorAll('.mica-time-grid-all-day')[[...target.querySelectorAll('.mica-time-grid-day')].findIndex((d) => text(d).includes(new Date(`${t}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short' })))]!;
    drag('dragover', lane);
    drag('drop', lane);
    expect(r.tasks.get('d')!.do_on).toBe(t);
    expect(r.tasks.get('d')!.do_at).toBeNull();
    expect(text(inbox()!)).not.toContain('Call the bank');
    expect(lastToast()?.text).toContain('Planned');
    lastToast()!.undo!();
    flushSync();
    expect(r.tasks.get('d')!.do_on).toBeNull();
    unmount(comp);
  });

  it('hides that list when he turns it off, and remembers', async () => {
    const { ui, target, comp } = await setup();
    (target.querySelector('button[aria-label="Not planned"]') as HTMLElement).click();
    flushSync();
    expect(target.querySelector('aside[aria-label="Not planned"]')).toBeNull();
    expect(new Ui(localStorage).calendarInbox).toBe(false);
    expect(ui.calendarInbox).toBe(false);
    unmount(comp);
  });

  it('lays tracked time over the grid when Logged is on, and opens its task', async () => {
    const { ui, target, comp, r, t } = await setup();
    const start = fromLocalParts(t, '07:00');
    r.edit('timeentry', 'e', { task_id: 'b', started_at: start, ended_at: start + 45 * 60_000 });
    flushSync();
    const tracked = () => [...target.querySelectorAll<HTMLElement>('.mica-time-grid-item')].find((b) => text(b).includes('Water the plants') && text(b).includes('7'));
    expect(tracked()).toBeUndefined();
    (target.querySelector('button[aria-label="Logged"]') as HTMLElement).click();
    flushSync();
    expect(ui.calendarTracked).toBe(true);
    expect(new Ui(localStorage).calendarTracked).toBe(true);
    tracked()!.click();
    flushSync();
    expect(ui.open).toBe('b');
    unmount(comp);
  });

  it('starts the week on the day he picked', async () => {
    const { target, comp, r, t } = await setup();
    const first = () => text(target.querySelector('.mica-time-grid-day')!);
    const name = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short' });
    expect(first()).toContain('Mon');
    setWeekStart(r, 0);
    flushSync();
    expect(first()).toContain('Sun');
    expect([...target.querySelectorAll('.mica-time-grid-day')].map(text).some((d) => d.includes(name(t)))).toBe(true);
    unmount(comp);
  });

  it('switches to one day and keeps the choice, and steps ahead a view at a time', async () => {
    const { ui, target, comp, t } = await setup();
    const day = [...target.querySelectorAll('button, [role="radio"]')].find((b) => text(b).trim() === 'Day') as HTMLElement;
    day.click();
    flushSync();
    expect(ui.calendarView).toBe('day');
    expect(new Ui(localStorage).calendarView).toBe('day');
    expect(target.querySelectorAll('.mica-time-grid-day').length).toBe(1);
    (target.querySelector('[aria-label="Ahead"]') as HTMLElement).click();
    flushSync();
    expect(text(target)).not.toContain('Standup');
    const back = new Date(`${addDays(t, 1)}T12:00:00`).toLocaleDateString('en-US', { weekday: 'long' });
    expect(text(target.querySelector('.mica-page-header')!)).toContain(back);
    unmount(comp);
  });

  it('opens a task beside the calendar', async () => {
    const { ui, target, comp } = await setup();
    const block = [...target.querySelectorAll('.mica-time-grid-item')].find((b) => text(b).includes('Standup')) as HTMLElement;
    block.click();
    flushSync();
    expect(ui.open).toBe('a');
    unmount(comp);
  });

  it('moves a block with Shift and an arrow once Shift comes up, with an Undo, and sets its estimate with Alt, Shift and an arrow', async () => {
    const { ui, target, comp, r } = await setup();
    const find = () => [...target.querySelectorAll<HTMLElement>('.mica-time-grid-item')].find((b) => text(b).includes('Standup'))!;
    // mica saves a keyboard move once, when Shift comes up.
    const letGo = () => {
      window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Shift', bubbles: true }));
      flushSync();
    };
    find().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', shiftKey: true, bubbles: true }));
    flushSync();
    expect(r.tasks.get('a')!.do_at).toBe('09:15');
    letGo();
    expect(r.tasks.get('a')!.do_at).toBe('09:30');
    expect(lastToast()?.text).toContain('9:30 AM');
    lastToast()!.undo!();
    flushSync();
    expect(r.tasks.get('a')!.do_at).toBe('09:15');
    find().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', shiftKey: true, altKey: true, bubbles: true }));
    letGo();
    expect(r.tasks.get('a')!.estimate).toBe(30);
    unmount(comp);
  });

  it('has a task that takes several days on each of them, and moves and sizes them together', async () => {
    const { target, comp, r, t } = await setup();
    r.edit('task', 'shed', { title: 'Paint the shed', status: 'todo', do_on: addDays(t, -7), do_until: addDays(t, 7), do_at: '10:00', estimate: 15 * 60 });
    flushSync();
    const blocks = () => [...target.querySelectorAll<HTMLElement>('.mica-time-grid-item')].filter((b) => text(b).includes('Paint the shed'));
    expect(blocks()).toHaveLength(7);
    const press = (el: HTMLElement, key: string, altKey = false) => {
      el.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey: true, altKey, bubbles: true }));
      window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Shift', bubbles: true }));
      flushSync();
    };
    press(blocks()[3]!, 'ArrowRight');
    expect(r.tasks.get('shed')).toMatchObject({ do_on: addDays(t, -6), do_until: addDays(t, 8), do_at: '10:00' });
    expect(lastToast()?.text).toMatch(/to \w+ \d+ – .+, 10:00 AM$/);
    lastToast()!.undo!();
    flushSync();
    expect(r.tasks.get('shed')).toMatchObject({ do_on: addDays(t, -7), do_until: addDays(t, 7) });
    // An hour a day over 15 days: a quarter more each day.
    press(blocks()[0]!, 'ArrowDown', true);
    expect(r.tasks.get('shed')!.estimate).toBe(15 * 75);
    unmount(comp);
  });

  it('shows a daily habit on each day all day, and opens it on the Habits page', async () => {
    const { ui, target, comp } = await setup();
    const lanes = [...target.querySelectorAll('.mica-time-grid-all-day')].map(text);
    expect(lanes.filter((l) => l.includes('Stretch'))).toHaveLength(7);
    const block = [...target.querySelectorAll<HTMLElement>('.mica-time-grid-item')].find((b) => text(b).includes('Stretch'))!;
    block.click();
    flushSync();
    expect([ui.page, ui.habit]).toEqual(['habits', 'h']);
    unmount(comp);
  });

  it("fills a habit's block on a day it was done", async () => {
    const { target, comp, r, t } = await setup();
    checkIn(r, r.habits.get('h')!, t, { count: 1 });
    flushSync();
    const blocks = [...target.querySelectorAll('.mica-time-grid-item')].filter((b) => text(b).includes('Stretch'));
    const filled = blocks.filter((b) => !b.querySelector('.mica-calendar-block.outline'));
    expect(filled).toHaveLength(1);
    unmount(comp);
  });
});
