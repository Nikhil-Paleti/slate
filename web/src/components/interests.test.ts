// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { field } from '../lib/test/field';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import { commands } from '../lib/palette';
import { choose, pick } from '../lib/test/pick';
import HabitPanel from './HabitPanel.svelte';
import InterestPanel from './InterestPanel.svelte';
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
  put('note', 'n1', { interest_id: 'k', text: 'CUTLASS docs', url: 'https://example.com/cutlass', position: 'a' });
  put('interest', 'pb', { name: 'Pickleball', why: 'Play twice a week', state: 'someday', position: 'b' });
  put('interest', 'old', { name: 'Chess', state: 'archived', position: 'c' });
  for (let n = 0; n < extraActive; n++) put('interest', `x${n}`, { name: `Extra ${n}`, state: 'active', position: `d${n}` });
  put('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k', status: 'active', position: 'a' });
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

describe('interests page', () => {
  it('shows active interests as cards with their week and next step', async () => {
    const { target, ui, comp } = await setup();
    const cards = [...target.querySelectorAll('.interest')];
    expect(cards.map((c) => c.querySelector('.name')!.textContent)).toEqual(['Kernels']);
    const card = cards[0]!;
    expect(card.textContent).toContain('Write fast GPU code');
    expect(card.querySelector('.hours')!.textContent).toContain('3h');
    expect(card.querySelector('.next')!.textContent).toContain('WRK-7');
    expect(card.querySelector('.next')!.textContent).toContain('Tile the softmax');
    expect(card.querySelector('.foot')!.textContent).toContain('1 project');
    expect([...card.querySelectorAll('.foot .mica-badge')].map((b) => b.textContent?.trim())).toEqual(['WRK', 'PER']);

    expect([...target.querySelectorAll('.interest-row .name')].map((n) => n.textContent)).toEqual(['Pickleball']);
    expect(target.querySelector('.this-week')!.textContent).toContain('2h work, 1h personal');

    card.querySelector<HTMLElement>('button, a')!.click();
    flushSync();
    expect(ui.interest).toBe('k');
    expect(ui.page).toBe('interest');
    unmount(comp);
  });

  it('marks each interest’s budget on its bars, over it in red', async () => {
    const { session, target, comp } = await setup();
    // 3h on Kernels in the last 7 days, against an hour a week in each space.
    session.replica.edit('interest', 'k', { budget: { w: 60, p: 60 } });
    flushSync();
    expect(target.querySelector('.this-week')!.textContent).toContain('budget 2h, 1h over');
    const spark = target.querySelector('.interest .mica-sparkbars')!;
    expect(spark.querySelector('[role="table"]')!.getAttribute('aria-label')).toContain('limit 2h');
    unmount(comp);
  });

  it('starts a Someday interest from its row, the menu saying what that does to the week', async () => {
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

  it('shows one space side of an interest', async () => {
    const { target, ui, comp } = await setup();
    ui.showSpace('p');
    flushSync();
    const card = target.querySelector('.interest')!;
    expect(card.querySelector('.hours')!.textContent).toContain('1h');
    expect(card.querySelector('.next')!.textContent).toContain('PER-3');
    expect(card.querySelectorAll('.foot .mica-badge')).toHaveLength(0);
    unmount(comp);
  });

  it('starts a new interest now while there is room', async () => {
    const { target, session, ui, comp } = await setup();
    button(target, 'New interest')!.click();
    flushSync();
    const input = field(document, 'Interest');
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

  it('starts a new interest now however many are active', async () => {
    const { target, session, comp } = await setup(3);
    button(target, 'New interest')!.click();
    flushSync();
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.textContent).not.toContain('of 4');
    const input = field(document, 'Interest');
    input.value = 'Bazel';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    button(dialog, 'Start it now')!.click();
    flushSync();
    expect([...session.replica.interests.values()].find((i) => i.name === 'Bazel')!.state).toBe('active');
    unmount(comp);
  });

  it('lists active interests in the sidebar', async () => {
    const { screen, ui, comp } = await setup();
    unmount(comp);
    const target = document.createElement('div');
    document.body.append(target);
    const side = mount(Sidebar, { target, props: { screen } });
    flushSync();
    const all = button(target, 'All interests')!;
    expect(all).toBeDefined();
    button(target, 'Kernels')!.click();
    flushSync();
    expect(ui.interest).toBe('k');
    expect(button(target, 'Pickleball')).toBeUndefined();
    unmount(side);
  });
});

async function panel(extraActive = 0, id = 'k') {
  const all = await setup(extraActive);
  unmount(all.comp);
  all.ui.showInterest(id);
  all.ui.editingInterest = true;
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(InterestPanel, {
    target,
    props: {
      screen: all.screen,
      get interest() {
        return all.session.replica.interests.get(id)!;
      },
    },
  });
  flushSync();
  return { ...all, comp };
}

const sheet = () => document.querySelector<HTMLElement>('.interest-panel')!;

describe('interest panel', () => {
  it('shows the next task and what sits under the interest', async () => {
    const { ui, comp } = await panel();
    const s = sheet();
    expect(s.textContent).toContain('Interest · WRK, PER');
    expect([...s.querySelectorAll('.project .title')].map((n) => n.textContent)).toEqual(['Flash attention']);
    expect([...s.querySelectorAll('.task .title')].map((n) => n.textContent)).toEqual(['Tile the softmax', 'Read the CUDA book']);
    expect([...s.querySelectorAll('.habit .title')].map((n) => n.textContent)).toEqual(['Read a paper']);
    expect(s.textContent).toContain('3× a week');

    s.querySelector<HTMLElement>('.task button, .task [role="button"]')?.click();
    flushSync();
    expect(ui.open).toBe('t1');
    unmount(comp);
  });

  it('shows its description in full and its notes, and edits the description', async () => {
    const { session, comp } = await panel();
    const s = sheet();
    expect(s.querySelector('.mica-prose strong')?.textContent).toBe('kernels');
    expect(s.querySelector('.note [role="checkbox"]')?.getAttribute('aria-label')).toBe('CUTLASS docs');
    button(s, 'Edit description')!.click();
    flushSync();
    const box = field(document, 'Description');
    box.value = 'Fast GPU code';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    box.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(session.replica.interests.get('k')!.notes).toBe('Fast GPU code');
    unmount(comp);
  });

  it('edits why it matters and archives it', async () => {
    const { session, comp } = await panel();
    const why = field(document, 'Why it matters');
    why.value = '  Write the attention kernel myself ';
    why.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    const k = () => session.replica.interests.get('k')!;
    expect(k().why).toBe('Write the attention kernel myself');
    button(sheet(), 'Archive')!.click();
    flushSync();
    expect(k().state).toBe('archived');
    unmount(comp);
  });

  it('gives it hours a week in each space, and clears them', async () => {
    const { session, comp } = await panel();
    const budget = document.querySelector<HTMLElement>('.interest-panel .budget')!;
    const pickers = [...budget.querySelectorAll<HTMLElement>('[role="group"]')].filter((g) => g.querySelector('input'));
    expect(budget.textContent).toContain('In Work');
    expect(budget.textContent).toContain('In Personal');
    const preset = (group: HTMLElement, text: string) =>
      [...group.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === text)!;
    preset(pickers[0]!, '4h').click();
    preset(pickers[1]!, '1h').click();
    flushSync();
    expect(session.replica.interests.get('k')!.budget).toEqual({ w: 240, p: 60 });

    for (const field of budget.querySelectorAll<HTMLInputElement>('input')) {
      field.value = '';
      field.dispatchEvent(new Event('input', { bubbles: true }));
      field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    }
    flushSync();
    expect(session.replica.interests.get('k')!.budget).toBeNull();
    unmount(comp);
  });

  it('makes it active with four already active, warning when its hours go past the week', async () => {
    const { session, comp } = await panel(3, 'pb');
    const pb = () => session.replica.interests.get('pb')!;
    // An hour a week in Work, and two of them for Pickleball: an hour over once it starts.
    session.replica.edit('space', 'w', { weekly_min: 60 });
    session.replica.edit('interest', 'pb', { budget: { w: 120 } });
    flushSync();
    const note = () => sheet().querySelector('.over')?.textContent?.trim();
    expect(note()).toBe('Starting it puts Work 1h over your 1h this week.');
    sheet().querySelector<HTMLElement>('#i-state')!.click();
    flushSync();
    const active = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.includes('Active'))!;
    expect(active.textContent).toContain('+2h a week');
    choose(active);
    expect(pb().state).toBe('active');
    expect(session.replica.interests.get('k')!.state).toBe('active');
    expect(note()).toBe('This week: Work 1h over your 1h.');
    unmount(comp);
  });
});

describe('interest pickers', () => {
  it('puts a loose task under an interest, and shows a project task following its project', async () => {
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
    expect(follows.getAttribute('aria-label')).toContain('from Flash attention');
    unmount(inProject);
  });

  it('puts a habit under an interest, leaving archived ones out', async () => {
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

describe('interests in the palette', () => {
  it('jumps to an interest and makes a new one from the query', async () => {
    const { screen, session, ui, comp } = await setup(3);
    unmount(comp);
    const open = commands(screen, () => {}).find((c) => c.id === 'interest-pb')!;
    expect([open.label, open.hint]).toEqual(['Open interest Pickleball', 'Someday']);
    open.run();
    expect([ui.page, ui.interest]).toEqual(['interest', 'pb']);

    expect(commands(screen, () => {}, 'kernels').some((c) => c.id === 'new-interest-named')).toBe(false);
    const make = commands(screen, () => {}, ' Bazel ').find((c) => c.id === 'new-interest-named')!;
    expect([make.label, make.hint]).toEqual(['New interest “Bazel”', 'Starts active']);
    // Four already active: it starts active anyway, and Shift sends it to Someday.
    expect(make.actions?.map((a) => a.label)).toEqual(['Add to Someday']);
    make.run();
    const bazel = [...session.replica.interests.values()].find((i) => i.name === 'Bazel')!;
    expect(bazel.state).toBe('active');
    expect(ui.interest).toBe(bazel.id);
  });
});
