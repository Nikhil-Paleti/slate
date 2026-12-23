// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Sidebar from './Sidebar.svelte';
import WeekMeter from './WeekMeter.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'project', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('project', 'home', { space_id: 'w', name: 'Home', position: 'a' });
  put('task', 'i1', { space_id: 'w', title: 'Profile the sweep', number: 1 });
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
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Sidebar, { target, props: { screen } });
  flushSync();
  return { ui, target, comp, screen };
}

const button = (root: ParentNode, name: string) =>
  [...root.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === name)!;

describe('sidebar', () => {
  it('has one New menu that creates a task, a topic, a habit or an area', async () => {
    const { ui, target, comp } = await setup();
    const buttons = [...target.querySelectorAll('button')].map((b) => b.textContent?.trim());
    expect(buttons.filter((b) => b?.startsWith('New'))).toEqual(['New']);

    button(target, 'New').click();
    flushSync();
    const items = [...document.querySelectorAll('[role="menuitem"]')].map((i) => [
      i.querySelector('.mica-menu-label')?.textContent,
      [...i.querySelectorAll('.mica-kbd-cap')].map((c) => c.textContent),
    ]);
    expect(items).toEqual([
      ['Task', ['C']],
      ['Note', ['N', 'N']],
      ['Topic', ['N', 'T']],
      ['Habit', ['N', 'H']],
      ['Area', ['N', 'A']],
    ]);
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')][2]!.click();
    flushSync();
    expect(ui.ask).toEqual({ kind: 'new-topic', area: null });
    unmount(comp);
  });

  it('switches space from the switcher at the top and shows no totals', async () => {
    const { ui, target, comp } = await setup();
    const switcher = target.querySelector<HTMLElement>('.mica-switcher')!;
    expect(switcher.getAttribute('aria-label')).toBe('Switch space: Work');
    const pick = (name: string) => {
      switcher.click();
      flushSync();
      const rows = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')];
      expect(rows.map((r) => r.querySelector('.mica-menu-label')?.textContent)).toEqual(['Work', 'Personal', 'All spaces']);
      rows.find((r) => r.querySelector('.mica-menu-label')?.textContent === name)!.click();
      flushSync();
    };
    pick('Personal');
    expect(ui.space).toBe('p');
    pick('All spaces');
    expect(ui.space).toBe('all');
    pick('Work');
    expect(ui.space).toBe('w');
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('Inbox');
    expect(target.querySelector('[aria-current="page"] .count')).toBeNull();
    unmount(comp);
  });

  it('opens Today, Upcoming and the Calendar, which it keeps across a reload', async () => {
    const { ui, target, comp } = await setup();
    button(target, 'Today').click();
    flushSync();
    expect(ui.page).toBe('today');
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('Today');
    expect(new Ui(localStorage).page).toBe('today');
    button(target, 'Upcoming').click();
    flushSync();
    expect(ui.page).toBe('upcoming');
    expect(new Ui(localStorage).page).toBe('upcoming');
    button(target, 'Calendar').click();
    flushSync();
    expect(ui.page).toBe('calendar');
    expect(new Ui(localStorage).page).toBe('calendar');
    unmount(comp);
  });

  it('has one Inbox, which keeps the filters it was left with', async () => {
    const { ui, target, comp, screen } = await setup();
    const r = screen.session.replica;
    r.edit('task', 'i2', { space_id: 'w', title: 'Filed', project_id: 'home' });
    r.edit('task', 'i3', { space_id: 'w', title: 'Done already', status: 'done' });
    r.edit('task', 'i4', { space_id: 'p', title: 'Call the bank' });
    flushSync();
    const inbox = () => [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.includes('Inbox'))!;
    expect(inbox().querySelector('.mica-nav-item-count')).toBeNull();
    ui.showCalendar();
    screen.filter({ area: ['none'] });
    flushSync();
    inbox().click();
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('Inbox');
    expect(screen.tasks.map((t) => t.id)).toEqual(['i1', 'i3']);
    expect(ui.page).toBe('tasks');
    screen.filter({});
    expect(screen.tasks.map((t) => t.id)).toEqual(['i1', 'i2', 'i3']);
    unmount(comp);
  });

  it('has a short list of places, with Search beside New and Archive beside Settings', async () => {
    const { ui, target, comp } = await setup();
    const sections = [...target.querySelectorAll('.mica-nav-section')].map((s) => [
      s.querySelector('.mica-nav-section-caption span')?.textContent,
      ...[...s.querySelectorAll('.mica-nav-item-label')].map((l) => l.textContent),
    ]);
    expect(sections).toEqual([
      ['Plan', 'Inbox', 'Today', 'Upcoming', 'Calendar'],
      ['Track', 'Habits', 'Review'],
      ['Areas', '1 topic to sort'],
    ]);
    expect(target.querySelector('.week')).toBeNull();
    target.querySelector<HTMLElement>('button[aria-label="Search"]')!.click();
    expect(ui.palette).toBe(true);
    const archive = () => target.querySelector<HTMLElement>('button[aria-label="Archive"]')!;
    archive().click();
    flushSync();
    expect(ui.page).toBe('archive');
    expect(archive().getAttribute('aria-current')).toBe('page');
    unmount(comp);
  });

  it('shows the week, warns past his hours, and points to Settings where none are set', async () => {
    const { ui, comp, screen } = await setup();
    unmount(comp);
    const target = document.createElement('div');
    let shown = mount(WeekMeter, { target, props: { screen, spaceIds: ['w'], label: 'Work' } });
    flushSync();
    const r = screen.session.replica;
    const week = () => target.querySelector<HTMLElement>('.week')!;
    expect(week().dataset.spaces).toBe('w');
    expect(week().textContent).toContain('No hours set');
    button(week(), 'Set your hours').click();
    expect(ui.settings).toBe('spaces');

    // 10h in progress and 2h done of it, against 8h: 2h over, never blocked.
    screen.now = new Date(2026, 11, 9, 12);
    const now = screen.now.getTime();
    r.edit('space', 'w', { weekly_min: 480 });
    r.edit('task', 'i1', { status: 'in_progress', estimate: 600 });
    r.edit('timeentry', 'e1', { task_id: 'i1', started_at: now - 120 * 60_000, ended_at: now });
    r.edit('task', 'i2', { space_id: 'w', status: 'in_progress' });
    flushSync();
    const meter = week().querySelector<HTMLElement>('.mica-capacity-meter')!;
    expect(meter.classList).toContain('over');
    expect(meter.textContent).toContain('2h of 8h');
    expect(meter.textContent).toContain('2h over');
    expect(week().textContent).toContain('1 planned task without an estimate');
    // Hours are changed in Settings, not here.
    expect([...week().querySelectorAll('button')]).toEqual([]);

    // All adds the spaces up into one meter.
    r.edit('space', 'p', { weekly_min: 120 });
    unmount(shown);
    shown = mount(WeekMeter, { target, props: { screen, spaceIds: ['w', 'p'], label: 'All spaces' } });
    flushSync();
    expect(target.querySelectorAll('.week').length).toBe(1);
    expect(week().dataset.spaces).toBe('w p');
    expect(week().textContent).toContain('All spaces');
    expect(week().textContent).toContain('2h of 10h');
    unmount(shown);
  });

  it('shows sync as a status dot that announces changes', async () => {
    const { target, comp } = await setup();
    const status = target.querySelector<HTMLElement>('[role="status"]')!;
    expect(status.dataset.state).toBe('ok');
    expect(status.textContent).toContain('Synced');
    unmount(comp);
  });
});
