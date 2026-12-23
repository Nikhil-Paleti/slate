// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { startTimer, stopTask } from '../lib/time';
import { isoDate } from '../lib/view';
import { longDate } from '../lib/today';
import { setEveningAt } from '../lib/settings';
import { Ui } from '../lib/ui.svelte';
import Phone from './Phone.svelte';
import { lastToast } from '../lib/test/toast';

async function setup(open?: string) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'project' | 'checkitem', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('project', 'home', { space_id: 'p', name: 'Home', position: 'a' });
  put('task', 'rent', { space_id: 'p', title: 'Pay rent', due: isoDate(new Date()), number: 1 });
  put('task', 'paint', { space_id: 'p', project_id: 'home', title: 'Paint the fence', status: 'in_progress', number: 2 });
  put('task', 'idea', { space_id: 'p', title: 'Someday idea', priority: 4, number: 3 });
  put('checkitem', 'k1', { task_id: 'paint', text: 'Buy paint', done: false, position: 'i' });
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  ui.layout = 'board';
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Phone, { target, props: { screen, open: open ? session.replica.tasks.get(open) : undefined } });
  flushSync();
  const tab = (name: string) => [...target.querySelectorAll('.mica-tab-bar button')].find((b) => b.textContent?.trim() === name)! as HTMLButtonElement;
  return { ui, session, target, comp, tab };
}

describe('phone', () => {
  it('opens on Today with what is due and under way', async () => {
    const { target, comp } = await setup();
    expect(target.querySelector('h1')?.textContent).toBe('Today');
    // mica's frame: the page in a panel, the tab bar under it on the frame.
    expect(target.querySelector('.phone.mica-frame > .mica-panel')).not.toBeNull();
    expect(target.querySelector('.phone.mica-frame > .mica-tab-bar')).not.toBeNull();
    // The header is just the date; each section carries its own count.
    expect(target.querySelector('.mica-page-header')?.classList.contains('lg')).toBe(true);
    expect(target.querySelector('.mica-page-header')?.textContent).toContain(longDate(new Date()));
    expect(target.querySelector('.mica-page-header')?.textContent).not.toContain('for today');
    const text = target.querySelector('.today')!.textContent!;
    expect(text).toContain('Pay rent');
    expect(text).toContain('Paint the fence');
    expect(text).not.toContain('Someday idea');
    // Tasks come first and the week last, so the day's work is on the first screen.
    const parts = [...target.querySelector('.today')!.children].map((el) => el.className);
    expect(parts.findIndex((c) => c.includes('mica-list-group'))).toBeGreaterThanOrEqual(0);
    expect(parts.findIndex((c) => c.includes('mica-list-group'))).toBeLessThan(parts.findIndex((c) => c.includes('weeks')));
    expect(parts.at(-1)).toContain('weeks');
    unmount(comp);
  });

  it('lists what is planned for today with its time, timed tasks first', async () => {
    const { session, target, comp } = await setup();
    const space = [...session.replica.spaces.values()][0]!;
    const d = new Date();
    const day = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    session.replica.edit('task', 'call', { space_id: space.id, title: 'Call the dentist', do_on: day, do_at: '15:30' });
    flushSync();
    const rows = [...target.querySelectorAll('.today .mica-list-group')].find((g) => g.textContent?.includes('Call the dentist'))!;
    expect(rows.textContent).toContain('3:30 PM');
    expect(rows.textContent!.indexOf('Call the dentist')).toBeLessThan(rows.textContent!.indexOf('Pay rent') === -1 ? Infinity : rows.textContent!.indexOf('Pay rent'));
    unmount(comp);
  });

  it('shows another day picked on the strip, with what is planned then', async () => {
    const { session, target, comp } = await setup();
    const space = [...session.replica.spaces.values()][0]!;
    const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    const next = new Date();
    next.setDate(next.getDate() + 1);
    const tomorrow = iso(next);
    session.replica.edit('task', 'wash', { space_id: space.id, title: 'Wash the car', do_on: tomorrow, do_at: '09:00' });
    flushSync();
    expect(target.querySelector('.today')!.textContent).not.toContain('Wash the car');
    if (!target.querySelector(`[role="radio"][data-date="${tomorrow}"]`)) {
      // Today is the last day of the week shown: step on a week.
      [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.getAttribute('aria-label') === 'Next week')!.click();
      flushSync();
    }
    target.querySelector<HTMLButtonElement>(`[role="radio"][data-date="${tomorrow}"]`)!.click();
    flushSync();
    const text = target.querySelector('.today')!.textContent!;
    expect(text).toContain('Wash the car');
    expect(text).toContain('9:00 AM');
    expect(target.querySelector('h1')?.textContent).not.toBe('Today');
    expect(text).not.toContain('Pay rent');
    unmount(comp);
  });

  it('moves what was left from earlier days to today, with an undo', async () => {
    const { ui, session, target, comp } = await setup();
    const space = [...session.replica.spaces.values()][0]!;
    session.replica.edit('task', 'old', { space_id: space.id, title: 'Sort the mail', do_on: '2020-01-02' });
    flushSync();
    const group = () => [...target.querySelectorAll('.today .mica-list-group')].find((g) => g.textContent?.includes('From earlier'));
    [...group()!.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Move to today')!.click();
    flushSync();
    expect(group()).toBeUndefined();
    expect(session.replica.tasks.get('old')!.do_on).not.toBe('2020-01-02');
    expect(lastToast()?.text).toMatch(/^Moved .* to today$/);
    lastToast()!.undo!();
    flushSync();
    expect(session.replica.tasks.get('old')!.do_on).toBe('2020-01-02');
    unmount(comp);
  });

  it('offers to move what is left to tomorrow once his evening starts, and not before he sets it', async () => {
    const { session, target, comp } = await setup();
    const groups = () => [...target.querySelectorAll('.today .mica-list-group')];
    expect(groups().some((g) => g.textContent?.includes('Still on your plate'))).toBe(false);
    expect(target.querySelector('.today')!.textContent).not.toContain('to tomorrow');
    setEveningAt(session.replica, '00:00');
    flushSync();
    const plate = groups().find((g) => g.textContent?.includes('Still on your plate'))!;
    const left = [...plate.querySelectorAll('.mica-list-row, li')].length;
    expect(left).toBeGreaterThan(0);
    [...plate.querySelectorAll('button')].find((b) => /^Move (all )?to tomorrow$/.test(b.textContent!.trim()))!.click();
    flushSync();
    expect(groups().some((g) => g.textContent?.includes('Still on your plate'))).toBe(false);
    unmount(comp);
  });

  it('shows the week on Today, and points to Settings for its hours', async () => {
    const { ui, session, target, comp } = await setup();
    const week = target.querySelector<HTMLElement>('.today .weeks')!;
    expect(week.textContent).toContain('This week');
    expect(week.textContent).toContain('No hours set');
    [...week.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Set your hours')!.click();
    flushSync();
    expect(ui.settings).toBe('spaces');
    const space = [...session.replica.spaces.values()][0]!;
    session.replica.edit('space', space.id, { weekly_min: 2400 });
    flushSync();
    expect(week.textContent).toContain('of 40h');
    unmount(comp);
  });

  it('says so kindly when nothing is left for today', async () => {
    const { session, target, comp } = await setup();
    for (const id of ['rent', 'paint']) session.replica.edit('task', id, { status: 'done' });
    flushSync();
    expect(target.querySelector('.today .mica-empty-state')?.textContent).toContain('Nothing left for today');
    expect(target.querySelector('.today .mica-empty-state button')).toBeNull();
    unmount(comp);
  });

  it('filters from a sheet at the bottom, with the ones that are on first', async () => {
    const { target, comp, tab } = await setup();
    tab('Inbox').click();
    flushSync();
    const chips = () => [...target.querySelectorAll<HTMLElement>('.list [data-filter]')].map((f) => f.dataset.filter);
    // One view, so grouping is by the title and the bar is only filters.
    expect(target.querySelector('.mica-page-header-actions')?.textContent).toContain('Group: Status');
    expect(target.querySelector('.view-bar')!.textContent).not.toContain('Group');
    expect(chips()).toEqual(['status', 'priority', 'due']);

    target.querySelector<HTMLButtonElement>('[data-filter="due"] button')!.click();
    flushSync();
    const sheet = () => document.querySelector<HTMLElement>('.mica-sheet');
    expect(sheet()!.getAttribute('aria-label')).toBe('Due');
    const row = (name: string) => [...sheet()!.querySelectorAll('li')].find((li) => li.textContent?.includes(name))!;
    expect(row('Today').textContent).toMatch(/1\s*$/);
    row('Today').querySelector<HTMLElement>('[role="checkbox"]')!.click();
    flushSync();
    // It stays up for another, over the list it's narrowing.
    expect(sheet()).not.toBeNull();
    expect(chips()).toEqual(['due', 'status', 'priority']);
    expect([...target.querySelectorAll<HTMLElement>('.rows [data-task]')].map((r) => r.dataset.task)).toEqual(['rent']);
    const foot = (name: string) => [...sheet()!.querySelectorAll<HTMLButtonElement>('footer button')].find((b) => b.textContent?.trim() === name)!;
    foot('Clear').click();
    flushSync();
    expect(chips()).toEqual(['status', 'priority', 'due']);
    foot('Done').click();
    flushSync();
    await new Promise((done) => setTimeout(done, 400));
    expect(sheet()).toBeNull();
    unmount(comp);
  });

  it('switches tabs, shows the list and never the board, and opens quick-add', async () => {
    const { session, ui, target, comp, tab } = await setup();
    tab('Inbox').click();
    flushSync();
    expect(target.querySelector('.list')).not.toBeNull();
    expect(target.querySelector('.mica-board')).toBeNull();
    expect(target.textContent).toContain('Someday idea');
    // Its filters sit under the title, with no views to switch between.
    const filters = () => [...target.querySelectorAll('.list [data-filter]')].map((f) => f.textContent?.trim());
    expect(filters()).toEqual(['Status', 'Priority', 'Due']);
    expect(target.querySelector('.list [aria-label="View"] [role="radio"]')).toBeNull();
    expect(target.querySelector('.list h1')?.textContent).toBe('Inbox');

    tab('Areas').click();
    flushSync();
    expect([ui.page, ui.tab]).toEqual(['interests', 'interests']);
    expect(target.textContent).toContain('1 topic still needs an area.');
    const area = session.replica.create('interest', { name: 'Around the house', state: 'active', deleted: false, position: 'a' });
    session.replica.edit('project', 'home', { interest_id: area });
    flushSync();
    expect(target.querySelector('.topic .name')?.textContent).toBe('Home');
    target.querySelector<HTMLElement>('.topic button, .topic a')!.click();
    flushSync();
    // A topic is part of Areas, so that tab stays lit.
    expect(ui.tab).toBe('interests');
    expect(ui.project).toBe('home');
    // It has the same filters, and its notes are its other view.
    expect(filters()).toEqual(['Status', 'Priority', 'Due']);
    expect([...target.querySelectorAll('.list [aria-label="View"] [role="radio"]')].map((v) => v.textContent?.trim())).toEqual(['List', 'Notes']);

    target.querySelector<HTMLButtonElement>('button[aria-label="New"]')!.click();
    flushSync();
    const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
    expect(items.map((i) => i.querySelector('.mica-menu-label')?.textContent)).toEqual(['Task', 'Note', 'Topic', 'Habit', 'Area']);
    items[0]!.click();
    expect(ui.adding).toBe('');
    unmount(comp);
  });

  it('has a Habits tab without the seven-day columns, and back to the Inbox', async () => {
    const { ui, target, comp, tab } = await setup();
    tab('Habits').click();
    flushSync();
    expect([ui.page, ui.tab]).toEqual(['habits', 'habits']);
    expect(target.querySelector('.habits h1')?.textContent).toContain('Habits');
    expect(target.querySelector('.habits .head')).toBeNull();
    // The New button by the tab bar adds habits, so the header has none.
    expect(target.querySelector('.habits .mica-page-header')?.textContent).not.toContain('New habit');
    tab('Inbox').click();
    flushSync();
    expect([ui.page, ui.tab]).toEqual(['tasks', 'tasks']);
    unmount(comp);
  });

  it('has a Calendar tab with a day or three days, and no Inbox or month', async () => {
    const { ui, target, comp, tab } = await setup();
    tab('Calendar').click();
    flushSync();
    expect([ui.page, ui.tab]).toEqual(['calendar', 'calendar']);
    expect(target.querySelectorAll('.mica-time-grid-day').length).toBe(1);
    expect(target.querySelector('aside.inbox')).toBeNull();
    const views = [...target.querySelectorAll('[role="radio"]')].map((b) => b.textContent?.trim());
    expect(views).toEqual(['Day', '3 days']);
    ([...target.querySelectorAll('[role="radio"]')].find((b) => b.textContent?.trim() === '3 days') as HTMLElement).click();
    flushSync();
    expect(target.querySelectorAll('.mica-time-grid-day').length).toBe(3);
    // The desktop's own choice stays as it was.
    expect(ui.calendarView).toBe('week');
    unmount(comp);
  });

  it("keeps Today's rows to the title with its day line under it, and shows the checklist when it's open", async () => {
    const today = await setup();
    // Counts and time stay in the editor, so the title has the row.
    expect(today.target.querySelector('.today [aria-label="Checklist 0 of 1 done"]')).toBeNull();
    const rent = [...today.target.querySelectorAll('.today [data-task]')].find((r) => r.textContent?.includes('Pay rent'))!;
    expect(rent.querySelector('.meta .when')?.textContent).toBe('Today');
    expect(rent.querySelector('.meta .key')?.textContent).toBe('PER-1');
    // No due date, no empty date in the line under the title.
    const paint = [...today.target.querySelectorAll('.today [data-task]')].find((r) => r.textContent?.includes('Paint the fence'))!;
    expect(paint.querySelector('.when')).toBeNull();
    // Its project still shows on a phone, under the title.
    expect(paint.querySelector('.meta .place')?.textContent).toBe('Home');
    unmount(today.comp);

    // A running timer stays in its bar above the tab bar, not in the row, so the title keeps its room.
    const timed = await setup();
    startTimer(timed.session.replica, 'rent', Date.now());
    flushSync();
    const row = [...timed.target.querySelectorAll('.today [data-task]')].find((r) => r.textContent?.includes('Pay rent'))!;
    expect(row.querySelector('[aria-label*="timer running"]')).toBeNull();
    expect(timed.target.querySelector('.timing')!.textContent).toContain('Pay rent');
    unmount(timed.comp);

    const { session, comp } = await setup('paint');
    // The open task covers the screen, with the page and the tab bar out of reach under it.
    const panel = document.querySelector<HTMLElement>('.task-page')!;
    expect(document.querySelector('.mica-tab-bar')!.closest('[inert]')).not.toBeNull();
    const tick = panel.querySelector<HTMLElement>('[role="checkbox"][aria-label="Buy paint"]')!;
    tick.click();
    flushSync();
    expect(session.replica.checkitems.get('k1')!.done).toBe(true);
    expect(panel.textContent).toContain('1 of 1');
    unmount(comp);
  });

  it('keeps the details of an open task in a sheet, with status and priority at hand', async () => {
    const { comp } = await setup('paint');
    const page = document.querySelector<HTMLElement>('.task-page')!;
    expect(page.querySelector('.quick #q-status')).not.toBeNull();
    expect(page.querySelector('.quick #q-priority')).not.toBeNull();
    expect(document.querySelector('#p-due')).toBeNull();
    [...page.querySelectorAll<HTMLButtonElement>('.quick button')].find((b) => b.textContent?.trim() === 'Details')!.click();
    flushSync();
    const sheet = document.querySelector<HTMLElement>('.mica-sheet')!;
    expect(sheet.getAttribute('aria-label')).toBe('Details');
    expect(sheet.querySelector('#p-due')).not.toBeNull();
    unmount(comp);
  });

  it('puts the back link above the Archive, with no tab current', async () => {
    const { ui, target, comp, tab } = await setup();
    ui.showArchive();
    flushSync();
    const stack = target.querySelector('.stack')!;
    expect(stack.firstElementChild?.classList.contains('back')).toBe(true);
    expect(stack.querySelector('main.archive')).not.toBeNull();
    expect(target.querySelector('.mica-tab-bar-tab[aria-current="page"]')).toBeNull();
    tab('Today').click();
    flushSync();
    expect(target.querySelector('main.archive')).toBeNull();
    expect(target.querySelector('h1')?.textContent).toBe('Today');
    unmount(comp);
  });

  it('covers the whole screen with Settings, and Back returns to the tab', async () => {
    const { target, comp, tab } = await setup();
    tab('Habits').click();
    flushSync();
    target.querySelector<HTMLButtonElement>('button[aria-label="Settings"]')!.click();
    flushSync();
    expect(target.querySelector('.cover main.settings')).not.toBeNull();
    expect(target.querySelector('.phone > .mica-panel')!.hasAttribute('inert')).toBe(true);
    expect(target.querySelector('.mica-tab-bar')!.hasAttribute('inert')).toBe(true);
    target.querySelector<HTMLButtonElement>('main.settings [aria-label="Back"]')!.click();
    flushSync();
    expect(target.querySelector('main.settings')).toBeNull();
    expect(target.querySelector('h1')?.textContent).toBe('Habits');
    expect(target.querySelector('.phone > .mica-panel')!.hasAttribute('inert')).toBe(false);
    unmount(comp);
  });

  it('shows the running timer above the tab bar on every tab', async () => {
    // A phone's width, so no min-width media query matches.
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: false,
      media: query,
      addEventListener() {},
      removeEventListener() {},
    }));
    const { session, target, comp, tab } = await setup();
    expect(target.querySelector('.timing')).toBeNull();
    startTimer(session.replica, 'paint', Date.now());
    flushSync();
    expect(target.querySelector('.timing')!.textContent).toContain('Paint the fence');
    // Just above the tab bar, where a thumb reaches it.
    expect(target.querySelector('.timing')!.previousElementSibling?.classList.contains('body')).toBe(true);
    tab('Areas').click();
    flushSync();
    expect(target.querySelector('.timing')!.textContent).toContain('PER-2');
    // A second timer: the newest bar shows with a +1 that opens the other, each with its own stop.
    startTimer(session.replica, 'rent', Date.now() + 1000);
    flushSync();
    expect(target.querySelectorAll('.timing [aria-label="Stop timer"]')).toHaveLength(1);
    const more = target.querySelector<HTMLButtonElement>('.timing [aria-label="Show 1 more running"]')!;
    expect(more.textContent?.trim()).toBe('+1');
    more.click();
    flushSync();
    expect(target.querySelectorAll('.timing [aria-label="Stop timer"]')).toHaveLength(2);
    expect(more.getAttribute('aria-expanded')).toBe('true');
    stopTask(session.replica, 'rent', Date.now());
    flushSync();
    expect(target.querySelector('.timing [aria-expanded]')).toBeNull();
    target.querySelector<HTMLButtonElement>('[aria-label="Stop timer"]')!.click();
    flushSync();
    expect(target.querySelector('.timing')).toBeNull();
    unmount(comp);
    vi.unstubAllGlobals();
  });

  it('opens an area from the Areas tab', async () => {
    const { session, ui, target, comp, tab } = await setup();
    const id = session.replica.create('interest', { name: 'Kernels', state: 'active', deleted: false, position: 'a' });
    session.replica.edit('project', 'home', { interest_id: id });
    tab('Areas').click();
    flushSync();
    expect(target.querySelector('.areas .mica-page-header')?.textContent).not.toContain('New area');
    // Each area with its topics under it, as on a wide screen.
    const block = target.querySelector(`[data-area="${id}"]`)!;
    expect(block.querySelector('.topic .name')?.textContent).toBe('Home');
    block.querySelector<HTMLElement>('button, a')!.click();
    flushSync();
    expect([ui.page, ui.interest]).toEqual(['interest', id]);
    expect(target.querySelector('.interest-page h1')?.textContent).toBe('Kernels');
    expect(target.querySelector('button[aria-label="New"]')).toBeNull();
    unmount(comp);
  });
});
