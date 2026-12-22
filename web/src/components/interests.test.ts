// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { addArea, removeArea, taskAreas, topicAreas } from '../lib/areas';
import { setInterestState } from '../lib/interests';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import { commands } from '../lib/palette';
import { choose } from '../lib/test/pick';
import { lastToast } from '../lib/test/toast';
import WithDialogs from '../lib/test/WithDialogs.svelte';
import HabitPanel from './HabitPanel.svelte';
import TaskPanel from './TaskPanel.svelte';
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
  return { session, ui, screen };
}

const button = (root: ParentNode, name: string) =>
  [...root.querySelectorAll<HTMLButtonElement>('button')].find(
    (b) => (b.querySelector('.mica-button-text')?.textContent ?? b.textContent)?.trim() === name,
  );

describe('areas in the sidebar', () => {
  it('lists areas in the sidebar with their topics nested and foldable', async () => {
    const { screen, ui } = await setup();
    const target = document.createElement('div');
    document.body.append(target);
    let side = mount(Sidebar, { target, props: { screen } });
    flushSync();
    const section = (title: string) => [...target.querySelectorAll('.mica-nav-section')].find((s) => s.textContent?.trim().startsWith(title));
    const labels = (title: string) => [...section(title)!.querySelectorAll('.mica-nav-item-label')].map((l) => l.textContent);
    // Active areas only: someday and archived ones are on the Areas page.
    expect(labels('Areas')).toEqual(['1 topic to sort', 'Kernels', 'Flash attention']);
    // A topic made before every topic had an area is counted, not listed.
    button(target, '1 topic to sort')!.click();
    expect(ui.page).toBe('sort');
    // An area and its topics are the theme's color in the menu, whatever color the area has.
    const color = (name: string) => button(target, name)!.querySelector('.mica-icon')!.getAttribute('color');
    expect([color('Kernels'), color('Flash attention')]).toEqual(['var(--mica-primary)', 'var(--mica-primary)']);
    screen.session.replica.edit('interest', 'k', { color: 'teal' });
    flushSync();
    expect([color('Kernels'), color('Flash attention')]).toEqual(['var(--mica-primary)', 'var(--mica-primary)']);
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
    expect(labels('Areas')).toEqual(['1 topic to sort', 'Kernels', 'Flash attention', 'Pickleball', 'Flash attention']);
    expect([...section('Areas')!.querySelectorAll('.mica-nav-item-children li')].map((i) => i.getAttribute('title'))).toEqual([
      'Flash attention. Also in Pickleball',
      'Flash attention. Also in Kernels',
    ]);
    // A someday area's page has no row of its own, so the heading stands in.
    setInterestState(screen.session.replica, screen.session.replica.interests.get('pb')!, 'someday');
    ui.showInterest('pb');
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent?.trim()).toBe('Areas');
    // The heading opens the page with every area.
    ui.showHabits();
    flushSync();
    button(target, 'Areas')!.click();
    flushSync();
    expect(ui.page).toBe('interests');
    expect(target.querySelector('[aria-current="page"]')?.textContent?.trim()).toBe('Areas');
    ui.showHabits();
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent).not.toContain('Flash attention');
    unmount(side);
  });

  it('moves a topic to the area its row is dropped on, out of the one it came from', async () => {
    const { screen, ui } = await setup(1);
    const r = screen.session.replica;
    setInterestState(r, r.interests.get('pb')!, 'active');
    addArea(r, 'project', 'flash', 'x0');
    const target = document.createElement('div');
    document.body.replaceChildren(target);
    const side = mount(Sidebar, { target, props: { screen } });
    ui.unfold('k', true);
    flushSync();
    const areas = () => topicAreas(r.projects.get('flash')!, r).map((a) => a.id);
    const before = areas();
    expect(before).toEqual(['k', 'x0']);

    // From the keyboard: Space picks it up, an arrow chooses the area, Space drops it.
    const handle = target.querySelector<HTMLElement>('[aria-label="Move Flash attention to another area"]')!;
    const press = (key: string) => {
      handle.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
      flushSync();
    };
    press(' ');
    press('ArrowDown');
    expect(button(target, 'Pickleball')!.classList).toContain('drop');
    expect(areas()).toEqual(before);
    press(' ');
    expect(areas()).toEqual(['pb', 'x0']);
    expect(lastToast()!.text).toBe('Moved Flash attention to Pickleball');
    lastToast()!.undo!();
    flushSync();
    expect(areas()).toEqual(before);
    unmount(side);
  });
});

describe('area pickers', () => {
  /** A task's details with the dialogs over it, and what its Area field shows. */
  async function details(task: string, prep?: (r: Session['replica']) => void) {
    const { screen, session, ui } = await setup();
    prep?.(session.replica);
    const target = document.createElement('div');
    document.body.replaceChildren(target);
    const shown = mount(WithDialogs, {
      target,
      props: {
        page: TaskPanel,
        screen,
        get task() {
          return session.replica.tasks.get(task)!;
        },
      },
    });
    flushSync();
    const field = () => document.querySelector<HTMLElement>('.areas')!;
    const badges = () => [...field().querySelectorAll('.mica-badge')].map((b) => [b.textContent?.trim(), !!b.querySelector('button')]);
    const dialog = () => [...document.querySelectorAll<HTMLElement>('[role="dialog"]')].at(-1)!;
    const open = () => {
      [...field().querySelectorAll<HTMLButtonElement>('button')].find((b) => /Change|Choose/.test(b.textContent ?? ''))!.click();
      flushSync();
    };
    const box = (name: string) => dialog().querySelector<HTMLButtonElement>(`[aria-label="${name}"]`)!;
    const save = () => {
      dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
      flushSync();
    };
    return { r: session.replica, ui, field, badges, dialog, open, box, save, close: () => unmount(shown) };
  }

  it('puts a task with no topic in more areas, and takes it out again', async () => {
    const { r, badges, open, box, save, field, close } = await details('t2');
    expect(badges()).toEqual([['Kernels', true]]);
    open();
    box('Pickleball').click();
    flushSync();
    save();
    expect(badges()).toEqual([['Kernels', true], ['Pickleball', true]]);
    expect(taskAreas(r.tasks.get('t2')!, r).map((a) => a.id)).toEqual(['k', 'pb']);
    // Out of the main one, the other leads.
    field().querySelector<HTMLButtonElement>('[aria-label="Take out of Kernels"]')!.click();
    flushSync();
    expect(badges()).toEqual([['Pickleball', true]]);
    expect(r.tasks.get('t2')!.interest_id).toBe('pb');
    lastToast()!.undo!();
    flushSync();
    expect(badges()).toEqual([['Kernels', true], ['Pickleball', true]]);
    close();
  });

  it('keeps a topic’s areas apart from the ones a task was put in itself', async () => {
    const { r, badges, field, open, box, save, close } = await details('t1');
    expect(badges()).toEqual([['Kernels', false]]);
    expect(field().textContent).toContain('The topic Flash attention brings Kernels');
    open();
    // Only the topic takes it out of Kernels.
    expect(box('Kernels').disabled).toBe(true);
    box('Pickleball').click();
    flushSync();
    save();
    expect(badges()).toEqual([['Kernels', false], ['Pickleball', true]]);
    expect(r.tasks.get('t1')!.interest_id ?? null).toBeNull();
    // Its topic joins that area too, then leaves: the task stays where he put it.
    addArea(r, 'project', 'flash', 'pb');
    flushSync();
    expect(badges()).toEqual([['Kernels', false], ['Pickleball', false]]);
    removeArea(r, 'project', 'flash', 'pb');
    flushSync();
    expect(badges()).toEqual([['Kernels', false], ['Pickleball', true]]);
    close();
  });

  it('keeps a note with no topic in at least one area', async () => {
    const { r, field, open, box, dialog, close } = await details('n', (r) =>
      r.edit('task', 'n', { space_id: 'p', interest_id: 'k', title: 'A link', kind: 'note', status: 'todo' }),
    );
    field().querySelector<HTMLButtonElement>('[aria-label="Take out of Kernels"]')!.click();
    flushSync();
    expect(r.tasks.get('n')!.interest_id).toBe('k');
    expect(lastToast()!.text).toBe('A note needs a topic or an area');
    open();
    box('Kernels').click();
    flushSync();
    expect([...dialog().querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Save')!.disabled).toBe(true);
    close();
  });

  it('puts a habit under an area, leaving archived ones out', async () => {
    const { screen, session } = await setup();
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
    const { screen, session, ui } = await setup(3);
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
