// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { addLink } from '../lib/links';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { nextDay } from '../lib/today';
import { Ui } from '../lib/ui.svelte';
import { today } from '../lib/view';
import TodayPage from './TodayPage.svelte';

const view = (window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } }).happyDOM;
let comp: ReturnType<typeof mount> | null = null;

async function setup(width = 1024, phone = false) {
  localStorage.clear();
  view.setViewport({ width, height: 800 });
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', fakeServer().fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const now = today();
  const r = session.replica;
  r.edit('task', 'late', { title: 'Call the bank', status: 'todo', estimate: 30, do_on: '2020-01-02' });
  r.edit('task', 'now', { title: 'Sort the shed', status: 'todo', estimate: 105, do_on: now, do_at: '09:15' });
  r.edit('task', 'soon', { title: 'Paint the fence', status: 'todo', estimate: 60, do_on: nextDay(now) });
  r.edit('task', 'old', { title: 'Fix the gate', status: 'in_progress', priority: 1 });
  r.edit('task', 'note', { title: 'Which paint', status: null });
  const ui = new Ui(localStorage);
  ui.showToday();
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  comp = mount(TodayPage, { target, props: { screen, phone } });
  flushSync();
  const button = (text: string) => [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === text);
  const groups = () =>
    [...target.querySelectorAll('.mica-list-group')].map((g) => [
      g.querySelector('.mica-list-group-title')?.textContent,
      [...g.querySelectorAll('[data-task]')].map((t) => t.getAttribute('data-task')),
    ]);
  return { r, ui, screen, target, button, groups, now };
}

afterEach(() => {
  if (comp) unmount(comp);
  comp = null;
  document.body.innerHTML = '';
  view.setViewport({ width: 1024, height: 768 });
});

describe('Today', () => {
  it('adds up what is late and what is planned, and moves what is late to today', async () => {
    const { r, target, button, groups, now } = await setup();
    expect(target.querySelector('.mica-page-header-description')?.textContent).toContain('2h 15m planned');
    expect(groups()).toEqual([
      ['Late', ['late']],
      ['Today', ['now']],
    ]);
    button('Move to today')!.click();
    flushSync();
    expect(r.tasks.get('late')!.do_on).toBe(now);
    expect(groups()).toEqual([['Today', ['now', 'late']]]);
    r.edit('task', 'now', { status: 'done' });
    r.edit('task', 'late', { status: 'done' });
    flushSync();
    expect(target.textContent).toContain('Nothing left for today');
    expect(target.querySelector('.mica-page-header-description')?.textContent).not.toContain('planned');
  });

  it('keeps a task on each of its days, and in the evening moves only what ends today', async () => {
    const { r, target, button, groups, now } = await setup();
    const tomorrow = nextDay(now);
    r.edit('task', 'late', { status: 'done' });
    r.edit('task', 'shed', { title: 'Paint the shed', position: 'a', status: 'todo', estimate: 180, do_on: '2020-01-01', do_until: now });
    r.edit('task', 'beds', { title: 'Dig the beds', position: 'b', status: 'todo', estimate: 120, do_on: now, do_until: tomorrow });
    r.edit('setting', 'me', { evening_at: '00:00' });
    flushSync();
    expect(groups()).toEqual([['Still on your plate', ['now', 'shed', 'beds']]]);
    expect(target.querySelector('[data-task="beds"]')!.textContent).toMatch(/\w+ \d+ – /);
    button('Move all to tomorrow')!.click();
    flushSync();
    // The shed goes on tomorrow now, as the beds do, and both are still today's too.
    expect(groups()).toEqual([['Still on your plate', ['shed', 'beds']]]);
    expect(button('Move to tomorrow')).toBeUndefined();
    expect(r.tasks.get('shed')).toMatchObject({ do_on: '2020-01-01', do_until: tomorrow });
    expect(r.tasks.get('beds')).toMatchObject({ do_on: now, do_until: tomorrow });
  });

  it('names what is in the way of a task, on a computer', async () => {
    const wide = await setup();
    addLink(wide.r, 'now', 'soon', 'blocked_by');
    flushSync();
    const line = wide.target.querySelector<HTMLElement>('[data-task="now"] .mica-parent-line')!;
    expect(line.textContent?.trim()).toBe('Blocked by Paint the fence');
    line.click();
    expect(wide.ui.open).toBe('soon');
  });

  it('says how many tasks need a plan, and shows them in the Inbox', async () => {
    const { ui, screen, target, button } = await setup();
    ui.layout = 'board';
    expect(target.textContent).toContain('1 task has no estimate or day yet.');
    button('Show them')!.click();
    flushSync();
    expect([ui.page, ui.view, screen.filters]).toEqual(['tasks', 'list', { day: ['unplanned'] }]);
    expect(screen.tasks.map((t) => t.id)).toEqual(['old']);
  });

  it('lines up in columns on a wide screen, with the time in the Day column', async () => {
    const { target } = await setup(1600);
    const head = [...target.querySelector('.mica-list-columns-head')!.children].map((c) => c.textContent?.trim());
    expect(head).toEqual(['', '', 'Title', 'Time', 'Day', 'Due', '']);
    const day = (id: string) => target.querySelector(`[data-task="${id}"] [data-column="day"]`)!.textContent?.trim();
    expect([day('late'), day('now')]).toEqual(['Jan 2020', '9:15 AM']);
  });

  it('keeps what is under way and what comes next on a phone', async () => {
    const { groups, target } = await setup(390, true);
    expect(groups().map(([name]) => name)).toEqual(['Late', 'Today', 'In progress']);
    expect(target.textContent).not.toContain('no estimate or day');
  });
});
