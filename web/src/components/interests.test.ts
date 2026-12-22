// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { field } from '../lib/test/field';
import { addArea } from '../lib/areas';
import { setInterestState } from '../lib/interests';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import { commands } from '../lib/palette';
import { choose, pick } from '../lib/test/pick';
import HabitPanel from './HabitPanel.svelte';
import TaskPanel from './TaskPanel.svelte';
import InterestsPage from './InterestsPage.svelte';
import Sidebar from './Sidebar.svelte';

const HOUR = 60 * 60 * 1000;

async function setup(extraActive = 0) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: Entity, id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  const now = Date.now();
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('interest', 'k', { name: 'Kernels', why: 'Write fast GPU code', notes: 'GPU **kernels**', state: 'active', position: 'a' });
  put('interest', 'pb', { name: 'Pickleball', why: 'Play twice a week', state: 'someday', position: 'b' });
  put('interest', 'old', { name: 'Chess', state: 'archived', position: 'c' });
  for (let n = 0; n < extraActive; n++) put('interest', `x${n}`, { name: `Extra ${n}`, state: 'active', position: `d${n}` });
  put('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k', status: 'active', position: 'a' });
  put('project', 'move', { space_id: 'w', name: 'Move house', status: 'active', position: 'b' });
  put('task', 't1', { space_id: 'w', project_id: 'flash', title: 'Tile the softmax', status: 'in_progress', number: 7 });
  put('task', 't2', { space_id: 'p', interest_id: 'k', title: 'Read the CUDA book', status: 'todo', number: 3 });
  put('habit', 'h1', { space_id: 'p', name: 'Read a paper', interest_id: 'k', schedule: { per_week: 3 }, target: 1, position: 'a' });
  put('timeentry', 'e1', { task_id: 't1', started_at: now - 3 * HOUR, ended_at: now - HOUR });
  put('timeentry', 'e2', { task_id: 't2', started_at: now - 2 * HOUR, ended_at: now - HOUR });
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
  ui.showInterests();
  ui.showSpace('all');
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(InterestsPage, { target, props: { screen } });
  flushSync();
  return { session, ui, screen, target, comp };
}

const button = (root: ParentNode, name: string) =>
  [...root.querySelectorAll<HTMLButtonElement>('button')].find(
    (b) => (b.querySelector('.mica-button-text')?.textContent ?? b.textContent)?.trim() === name,
  );

describe('areas page', () => {
  it('shows active areas as cards with their week and next step', async () => {
    const { target, ui, comp } = await setup();
    const cards = [...target.querySelectorAll('.interest')];
    expect(cards.map((c) => c.querySelector('.name')!.textContent)).toEqual(['Kernels']);
    const card = cards[0]!;
    expect(card.textContent).toContain('Write fast GPU code');
    // The same week meter as the interest page, in the interest's color.
    expect(card.querySelector('.week .interest-week')!.textContent).toContain('3h');
    expect(card.querySelector('.next')!.textContent).toContain('WRK-7');
    expect(card.querySelector('.next')!.textContent).toContain('Tile the softmax');
    expect(card.querySelector('.foot')!.textContent).toContain('1 topic');
    expect([...card.querySelectorAll('.foot .mica-badge')].map((b) => b.textContent?.trim())).toEqual(['WRK', 'PER']);

    expect([...target.querySelectorAll('.interest-row .name')].map((n) => n.textContent)).toEqual(['Pickleball']);
    // One meter for all active interests, drawn the same way.
    expect(target.querySelector('.this-week .interest-week')!.textContent).toContain('1 active area');
    expect(target.querySelector('.this-week')!.textContent).toContain('3h');

    card.querySelector<HTMLElement>('button, a')!.click();
    flushSync();
    expect(ui.interest).toBe('k');
    expect(ui.page).toBe('interest');
    unmount(comp);
  });

  it('marks each area’s budget on its week meter, and how far over', async () => {
    const { session, target, comp } = await setup();
    // 3h on Kernels in the last 7 days, against an hour a week in each space.
    session.replica.edit('interest', 'k', { budget: { w: 60, p: 60 } });
    flushSync();
    expect(target.querySelector('.this-week')!.textContent).toContain('3h of 2h');
    const card = target.querySelector('.interest .week')!;
    expect(card.textContent).toContain('3h of 2h');
    expect(card.textContent).toContain('1h over');
    unmount(comp);
  });

  it('starts a Someday area from its row, the menu saying what that does to the week', async () => {
    const { session, target, comp } = await setup();
    session.replica.edit('interest', 'pb', { budget: { w: 120 } });
    flushSync();
    const row = target.querySelector<HTMLElement>('.interest-row')!;
    const items = () => {
      row.querySelector<HTMLButtonElement>('[aria-label="More for Pickleball"]')!.click();
      flushSync();
      return [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
    };
    const start = () => items().find((i) => i.textContent?.includes('Start now'))!;
    expect(start().querySelector('.mica-menu-hint')?.textContent).toBe('+2h a week');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();

    // An hour a week in Work: starting it would put Work an hour over.
    session.replica.edit('space', 'w', { weekly_min: 60 });
    flushSync();
    const item = start();
    expect(item.querySelector('.mica-menu-hint')?.textContent).toBe('1h over');
    item.click();
    flushSync();
    expect(session.replica.interests.get('pb')!.state).toBe('active');
    unmount(comp);
  });

  it('shows one space side of an area', async () => {
    const { target, ui, comp } = await setup();
    ui.showSpace('p');
    flushSync();
    const card = target.querySelector('.interest')!;
    expect(card.querySelector('.week')!.textContent).toContain('1h');
    expect(card.querySelector('.next')!.textContent).toContain('PER-3');
    expect(card.querySelectorAll('.foot .mica-badge')).toHaveLength(0);
    unmount(comp);
  });

  it('starts a new area now while there is room', async () => {
    const { target, session, ui, comp } = await setup();
    button(target, 'New area')!.click();
    flushSync();
    const input = field(document, 'Area');
    input.value = 'Rust';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    document.querySelector('[role="dialog"] form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const made = [...session.replica.interests.values()].find((i) => i.name === 'Rust')!;
    expect(made.state).toBe('active');
    expect(ui.interest).toBe(made.id);
    expect([...target.querySelectorAll('.interest .name')].map((n) => n.textContent)).toEqual(['Kernels', 'Rust']);
    unmount(comp);
  });

  it('starts a new area now however many are active', async () => {
    const { target, session, comp } = await setup(3);
    button(target, 'New area')!.click();
    flushSync();
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.textContent).not.toContain('of 4');
    const input = field(document, 'Area');
    input.value = 'Bazel';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    button(dialog, 'Start it now')!.click();
    flushSync();
    expect([...session.replica.interests.values()].find((i) => i.name === 'Bazel')!.state).toBe('active');
    unmount(comp);
  });

  it('lists areas in the sidebar with their topics nested and foldable', async () => {
    const { screen, ui, comp } = await setup();
    unmount(comp);
    const target = document.createElement('div');
    document.body.append(target);
    let side = mount(Sidebar, { target, props: { screen } });
    flushSync();
    const section = (title: string) => [...target.querySelectorAll('.mica-nav-section')].find((s) => s.textContent?.trim().startsWith(title));
    const labels = (title: string) => [...section(title)!.querySelectorAll('.mica-nav-item-label')].map((l) => l.textContent);
    // Active areas only: someday and archived ones are on the Areas page.
    // A topic made before every topic had an area waits under a heading of its own.
    expect(labels('Areas')).toEqual(['All areas', 'All topics', 'Kernels', 'Flash attention']);
    expect(labels('Not sorted yet')).toEqual(['Move house']);
    expect(button(target, 'Move house')!.closest('.mica-nav-item-children')).toBeNull();
    // A topic wears its main area's color.
    const hue = (name: string) => button(target, name)!.querySelector<HTMLElement>('.hue')!.style.color;
    expect(hue('Flash attention')).toBe(button(target, 'Kernels')!.querySelector<HTMLElement>('.hue')!.style.color);
    button(target, 'Kernels')!.click();
    flushSync();
    expect(ui.interest).toBe('k');

    // Every area starts folded; one opened stays open on this device.
    const fold = () => target.querySelector<HTMLButtonElement>('[aria-label="Topics in Kernels"]')!;
    expect(fold().getAttribute('aria-expanded')).toBe('false');
    fold().click();
    flushSync();
    expect(fold().getAttribute('aria-expanded')).toBe('true');
    expect(new Ui(localStorage).unfolded).toEqual(['k']);
    unmount(side);
    side = mount(Sidebar, { target, props: { screen } });
    flushSync();
    expect(fold().getAttribute('aria-expanded')).toBe('true');
    fold().click();
    flushSync();

    // Opening a topic from elsewhere highlights its row and opens its area.
    ui.showProject('flash');
    flushSync();
    expect(fold().getAttribute('aria-expanded')).toBe('true');
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('Flash attention');
    // He can still fold it away while the topic shows.
    fold().click();
    flushSync();
    expect(ui.unfolded).toEqual([]);

    // In a second area it shows under both, each saying so.
    addArea(screen.session.replica, 'project', 'flash', 'pb');
    setInterestState(screen.session.replica, screen.session.replica.interests.get('pb')!, 'active');
    flushSync();
    expect(labels('Areas')).toEqual(['All areas', 'All topics', 'Kernels', 'Flash attention', 'Pickleball', 'Flash attention']);
    expect([...section('Areas')!.querySelectorAll('.mica-nav-item-children svg[role="img"]')].map((i) => i.getAttribute('aria-label'))).toEqual([
      'Also in Pickleball',
      'Also in Kernels',
    ]);
    // A someday area's page has no row of its own, so All areas stands in.
    setInterestState(screen.session.replica, screen.session.replica.interests.get('pb')!, 'someday');
    ui.showInterest('pb');
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('All areas');
    ui.showHabits();
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent).not.toContain('Flash attention');
    unmount(side);
  });
});

describe('area pickers', () => {
  it('puts a loose task under an area, and shows a topic task following its topic', async () => {
    const { screen, session, comp } = await setup();
    unmount(comp);
    const target = document.createElement('div');
    document.body.append(target);
    const loose = mount(TaskPanel, { target, props: { screen, task: session.replica.tasks.get('t2')! } });
    flushSync();
    const own = document.querySelector<HTMLElement>('#p-interest')!;
    expect(own.textContent).toContain('Kernels');
    own.click();
    flushSync();
    choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.trim().startsWith('Pickleball'))!);
    expect(session.replica.tasks.get('t2')!.interest_id).toBe('pb');
    pick(document.querySelector<HTMLElement>('#p-interest')!, 'None');
    expect(session.replica.tasks.get('t2')!.interest_id).toBeNull();
    unmount(loose);

    const inProject = mount(TaskPanel, { target, props: { screen, task: session.replica.tasks.get('t1')! } });
    flushSync();
    const follows = document.querySelector<HTMLButtonElement>('#p-interest')!;
    expect(follows.textContent).toContain('Kernels');
    expect(follows.disabled).toBe(true);
    const why = document.getElementById(follows.getAttribute('aria-describedby')!.split(' ')[0]!)!;
    expect(why.textContent).toContain('Set by the topic Flash attention');
    unmount(inProject);

    // A project with no interest still decides: its tasks get none of their own.
    session.replica.edit('project', 'flash', { interest_id: null });
    flushSync();
    const none = mount(TaskPanel, { target, props: { screen, task: session.replica.tasks.get('t1')! } });
    flushSync();
    const locked = document.querySelector<HTMLButtonElement>('#p-interest')!;
    expect(locked.disabled).toBe(true);
    const lockedWhy = document.getElementById(locked.getAttribute('aria-describedby')!.split(' ')[0]!)!;
    expect(lockedWhy.textContent).toContain('Set by the topic Flash attention');
    unmount(none);
  });

  it('puts a habit under an area, leaving archived ones out', async () => {
    const { screen, session, comp } = await setup();
    unmount(comp);
    const target = document.createElement('div');
    document.body.append(target);
    const h = mount(HabitPanel, { target, props: { screen, habit: session.replica.habits.get('h1')! } });
    flushSync();
    const trigger = document.querySelector<HTMLElement>('#h-interest')!;
    trigger.click();
    flushSync();
    const options = [...document.querySelectorAll('[role="option"]')].map((o) => o.textContent?.trim());
    expect(options.some((o) => o?.startsWith('Chess'))).toBe(false);
    choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.trim() === 'None')!);
    expect(session.replica.habits.get('h1')!.interest_id).toBeNull();
    unmount(h);
  });
});

describe('areas in the palette', () => {
  it('jumps to an area and makes a new one from the query', async () => {
    const { screen, session, ui, comp } = await setup(3);
    unmount(comp);
    const open = commands(screen, () => {}).find((c) => c.id === 'interest-pb')!;
    expect([open.label, open.hint]).toEqual(['Open area Pickleball', 'Someday']);
    open.run();
    expect([ui.page, ui.interest]).toEqual(['interest', 'pb']);

    expect(commands(screen, () => {}, 'kernels').some((c) => c.id === 'new-interest-named')).toBe(false);
    const make = commands(screen, () => {}, ' Bazel ').find((c) => c.id === 'new-interest-named')!;
    expect([make.label, make.hint]).toEqual(['New area “Bazel”', 'Starts active']);
    // Four already active: it starts active anyway, and Shift sends it to Someday.
    expect(make.actions?.map((a) => a.label)).toEqual(['Add to Someday']);
    make.run();
    const bazel = [...session.replica.interests.values()].find((i) => i.name === 'Bazel')!;
    expect(bazel.state).toBe('active');
    expect(ui.interest).toBe(bazel.id);
  });
});
