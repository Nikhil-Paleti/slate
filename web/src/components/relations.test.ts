// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { addLink } from '../lib/links';
import { MemoryStore } from '../lib/persist';
import { planning } from '../lib/planning.svelte';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { choose, pick } from '../lib/test/pick';
import { lastToast } from '../lib/test/toast';
import { Ui } from '../lib/ui.svelte';
import TaskPage from './TaskPage.svelte';

/** The box is made again after each one added. */
const settled = () => new Promise((done) => setTimeout(done));

let comp: Record<string, unknown> | undefined;
afterEach(() => {
  planning.asked = null;
  if (comp) unmount(comp);
  document.body.innerHTML = '';
});

/** "Put up the shed" is open, in the topic Shed. */
async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'topic', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('topic', 'p', { name: 'Shed', status: 'active' });
  put('task', 'shed', { title: 'Put up the shed', topic_id: 'p', status: 'todo', do_on: '2026-12-23', estimate: 60 });
  put('task', 'drill', { title: 'Get the drill', status: 'todo', do_on: '2026-12-24', estimate: 30 });
  put('task', 'floor', { title: 'Lay the floor', status: 'todo', do_on: '2026-12-26', do_until: '2026-12-28', estimate: 90 });
  put('task', 'paint', { title: 'Paint it', status: 'todo' });
  put('task', 'plan', { title: 'Draw the plan', status: 'done' });
  put('task', 'roofs', { title: 'Roofing choices' });
  const session = new Session({ storage: localStorage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
  await session.open();
  const screen = new Screen(session, new Ui(localStorage));
  screen.now = new Date('2026-12-23T10:00:00');
  screen.ui.open = 'shed';
  const r = session.replica;
  comp = mount(TaskPage, { target: document.body, props: { screen, place: null, onstep: () => {}, get task() { return r.tasks.get('shed')!; } } });
  flushSync();
  const box = () => document.querySelector<HTMLElement>('.relations')!;
  const words = (el: Element) => el.textContent!.replace(/\s+/g, ' ').trim();
  /** Each group's heading and its rows. */
  const shown = () =>
    [...box().querySelectorAll('.mica-list-group')].map((g) => [words(g.querySelector('.mica-list-group-title')!), ...[...g.querySelectorAll('li')].map(words)]);
  const find = (text: string) => {
    const input = box().querySelector<HTMLInputElement>('input[role="combobox"]')!;
    input.focus();
    input.value = text;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    return [...document.querySelectorAll<HTMLElement>('.mica-combobox-option')];
  };
  return { r, screen, box, shown, find, words };
}

it('shows what is in the way, and what it is related to, by day', async () => {
  const { r, screen, box, shown } = await setup();
  expect(shown()).toEqual([]);
  for (const id of ['plan', 'roofs', 'paint', 'floor']) addLink(r, 'shed', id, 'relates');
  addLink(r, 'shed', 'drill', 'blocked_by');
  flushSync();
  expect(shown()).toEqual([
    ['Blocked by', 'Get the drill Tomorrow'],
    ['Related to 3 tasks, 1 done, and 1 note', 'Lay the floor Dec 26 – 28', 'Paint it Plan it', 'Roofing choices', 'Draw the plan'],
  ]);
  // Under the title too, while it's in the way.
  const line = () => document.querySelector<HTMLButtonElement>('button[aria-label="Blocked by Get the drill"]');
  line()!.click();
  expect(screen.ui.open).toBe('drill');
  box().querySelector<HTMLElement>('[role="checkbox"][aria-label="Done: Get the drill"]')!.click();
  flushSync();
  expect(r.tasks.get('drill')!.status).toBe('done');
  expect(line()).toBeNull();
  expect(shown()[0]).toEqual(['Blocked by', 'Get the drill']);
});

it('connects a task, changes how, and lets it go', async () => {
  const { r, box, shown, find } = await setup();
  choose(find('Lay')[0]!);
  await settled();
  expect(shown()).toEqual([['Related to 1 task', 'Lay the floor Dec 26 – 28']]);
  pick(box().querySelector<HTMLElement>('button[aria-haspopup="listbox"]')!, 'Blocked by');
  // It says how it's connected now, and picking it changes that. A note can't be in the way.
  expect(find('Roofing')).toHaveLength(1);
  expect(find('Roofing')[0]!.textContent).toContain('New task');
  const floor = find('Lay')[0]!;
  expect(floor.textContent).toContain('Related to');
  choose(floor);
  expect(shown()).toEqual([['Blocked by', 'Lay the floor Dec 26 – 28']]);
  box().querySelector<HTMLElement>('[aria-label="Remove Lay the floor from here"]')!.click();
  flushSync();
  expect(shown()).toEqual([]);
  lastToast()!.undo!();
  flushSync();
  expect(shown()).toHaveLength(1);
  expect(r.tasks.get('floor')!.deleted).toBe(false);
});

it('makes a new task from what is typed, several in a row', async () => {
  const { r, shown, find } = await setup();
  const add = async (text: string) => {
    choose(find(text).at(-1)!);
    await settled();
  };
  await add('Buy screws 15m fri');
  await add('Sand the walls 2h sat-mon');
  expect(shown()).toEqual([['Related to 2 tasks', 'Buy screws Dec 25', 'Sand the walls Dec 26 – 28']]);
  const screws = [...r.tasks.values()].find((t) => t.title === 'Buy screws')!;
  expect(screws).toMatchObject({ topic_id: 'p', status: 'todo', estimate: 15, do_on: '2026-12-25' });
  lastToast()!.undo!();
  flushSync();
  expect(shown()).toEqual([['Related to 1 task', 'Buy screws Dec 25']]);
  // With no estimate or day it asks for them, and is a note until then.
  await add('Hang the door');
  const door = () => [...r.tasks.values()].find((t) => t.title === 'Hang the door')!;
  expect(planning.asked).toMatchObject({ id: door().id, status: 'todo' });
  expect(shown()[0]).toEqual(['Related to 1 task and 1 note', 'Buy screws Dec 25', 'Hang the door']);
  await add('Oil the hinges 5m every month');
  const day = [...r.tasks.values()].find((t) => t.title === 'Oil the hinges')!;
  expect(day).toMatchObject({ status: 'todo', repeats: { every: 'month' }, repeat_day: day.do_on });
});

it('sums them up in the details, on a line that goes to them', async () => {
  const { r, box } = await setup();
  const line = () => document.querySelector<HTMLElement>('[data-row="relations"]');
  const words = () => line()!.textContent!.replace(/\s+/g, ' ').trim();
  for (const l of r.links.values()) r.edit('link', l.id, { deleted: true });
  flushSync();
  expect(line()).toBeNull();
  addLink(r, 'shed', 'drill', 'blocked_by');
  flushSync();
  expect(words()).toBe('Blocked by 1');
  addLink(r, 'shed', 'plan', 'relates');
  addLink(r, 'shed', 'paint', 'relates');
  flushSync();
  expect(words()).toBe('Related to 2 tasks, 1 done Blocked by 1');
  line()!.querySelector('button')!.click();
  expect(box().contains(document.activeElement)).toBe(true);
});
