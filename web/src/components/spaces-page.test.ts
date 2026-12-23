// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { addSpace, topicSpaces } from '../lib/space-items';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { field } from '../lib/test/field';
import { lastToast } from '../lib/test/toast';
import WithDialogs from '../lib/test/WithDialogs.svelte';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import SpacesPage from './SpacesPage.svelte';
import SortPage from './SortPage.svelte';

const HOUR = 60 * 60 * 1000;
let comp: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  // A dialog on its way out finishes before its page goes.
  await new Promise((r) => setTimeout(r, 250));
  if (comp) await unmount(comp);
  comp = undefined;
  document.body.replaceChildren();
});

async function setup(page: typeof SpacesPage | typeof SortPage = SpacesPage) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: Entity, id: string, fields: Record<string, unknown>) => {
    for (const [name, value] of Object.entries(fields)) server.add({ entity, id, field: name, value, hlc: hlc(t++) });
  };
  const now = Date.now();
  put('space', 'home', { name: 'Home', why: 'A calm place', state: 'active', position: 'a' });
  put('space', 'music', { name: 'Music', state: 'active', position: 'b' });
  put('space', 'chess', { name: 'Chess', state: 'someday', position: 'c' });
  put('space', 'old', { name: 'Skating', state: 'archived', position: 'd' });
  put('topic', 'paint', { name: 'Paint the hall', description: '# Two **coats**', space_id: 'home', status: 'active', position: 'a' });
  put('topic', 'piano', { name: 'Piano', space_id: 'music', status: 'active', position: 'b' });
  put('topic', 'loose', { name: 'Old boxes', status: 'active', position: 'c' });
  put('task', 'a', { topic_id: 'paint', title: 'Buy paint', status: 'done', old_id: 'PER-1' });
  put('task', 'b', { topic_id: 'paint', title: 'Tape the edges', status: 'todo', old_id: 'PER-2' });
  put('task', 'c', { topic_id: 'paint', title: 'Rent a ladder', status: 'canceled', old_id: 'PER-3' });
  put('task', 'd', { space_id: 'home', title: 'Fix the tap', status: 'todo', old_id: 'PER-4' });
  put('timeentry', 'e1', { task_id: 'b', started_at: now - 2 * HOUR, ended_at: now - HOUR });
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
  ui.showSpaces();
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  comp = mount(WithDialogs, { target, props: { page, screen } });
  flushSync();
  return { session, r: session.replica, ui, target };
}

const words = (el: Element | null | undefined) => el?.textContent?.replace(/\s+/g, ' ').trim() ?? '';
const block = (root: ParentNode, id: string) => root.querySelector<HTMLElement>(`[data-space="${id}"]`)!;
const topicNames = (root: ParentNode) => [...root.querySelectorAll('.topic .name')].map(words);
const button = (root: ParentNode, name: string) => [...root.querySelectorAll<HTMLButtonElement>('button')].find((b) => words(b) === name || words(b.querySelector('.mica-button-text')) === name);
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"], [role="alertdialog"]')!;

/** Opens a row's menu and picks an item. */
function menu(root: ParentNode, of: string, item: string) {
  root.querySelector<HTMLButtonElement>(`button[aria-label="More for ${of}"]`)!.click();
  flushSync();
  [...document.querySelectorAll<HTMLElement>('[role="menuitem"], [role="menuitemradio"]')].find((m) => words(m).startsWith(item))!.click();
  flushSync();
}

/** The Closed group at the foot, unfolded. */
function unfoldClosed(root: ParentNode): HTMLElement {
  const group = [...root.querySelectorAll<HTMLElement>('.mica-list-group')].find((g) => words(g.querySelector('.mica-list-group-title')) === 'Closed')!;
  const toggle = group.querySelector<HTMLButtonElement>('[aria-expanded="false"]');
  if (toggle && !group.querySelector('.name')) toggle.click();
  flushSync();
  return group;
}

function type(label: string, value: string) {
  const input = field(document, label);
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

/** Writes the description of a new space or topic. */
function describeIt(text: string) {
  const e = new Event('paste', { bubbles: true, cancelable: true });
  Object.assign(e, { clipboardData: { files: [], types: ['text/plain'], getData: (t: string) => (t === 'text/plain' ? text : '') } });
  dialog().querySelector('[contenteditable="true"]')!.dispatchEvent(e);
  flushSync();
}

/** Ticks or unticks a space in the open dialog. */
function tick(name: string) {
  const row = [...dialog().querySelectorAll<HTMLElement>('.mica-list-row, li')].find((l) => words(l).startsWith(name))!;
  (row.querySelector<HTMLElement>('[role="checkbox"], input[type="checkbox"]') ?? row.querySelector<HTMLElement>('button')!).click();
  flushSync();
}

describe('spaces page', () => {
  it('shows each space with its topics, tasks and week', async () => {
    const { target, ui } = await setup();
    const home = block(target, 'home');
    expect(words(home)).toContain('A calm place');
    expect(words(home.querySelector('.week'))).toBe('1h logged this week');
    expect(topicNames(home)).toEqual(['Paint the hall']);
    // Spaced like the rest of the line, not "done· 1h".
    expect(words(home.querySelector('.nums'))).toBe('50% · 1 of 2 done · 1h 00m logged');
    expect(words(home.querySelector('.desc'))).toBe('Two coats');
    expect(words(home)).toContain('1 task directly in Home');
    // Someday below, archived folded away, and how many have no space on top.
    expect([...target.querySelectorAll<HTMLElement>('[data-space]')].map((e) => e.dataset.space)).toEqual(['home', 'music', 'chess']);
    expect(words(block(target, 'chess'))).toContain('Nothing here yet');
    expect(words(target.querySelector('.unsorted p'))).toBe('1 topic still needs a space.');
    expect(words(target)).not.toContain('Skating');

    home.querySelector<HTMLElement>('.topic button, .topic a')!.click();
    expect([ui.page, ui.topic]).toEqual(['tasks', 'paint']);
  });

  it('lists a topic under each of its spaces, naming the others', async () => {
    const { target, r } = await setup();
    addSpace(r, 'topic', 'paint', 'music');
    flushSync();
    expect(topicNames(block(target, 'home'))).toEqual(['Paint the hall']);
    expect(topicNames(block(target, 'music'))).toEqual(['Paint the hall', 'Piano']);
    expect(words(block(target, 'home').querySelector('.topic'))).toContain('Also in Music');
    expect(words(block(target, 'music').querySelector('.topic'))).toContain('Also in Home');
  });

  it('adds a topic only once it has a space', async () => {
    const { target, r, ui } = await setup();
    button(target, 'New topic')!.click();
    flushSync();
    type('Topic name', 'Plant herbs');
    expect(button(dialog(), 'Create topic')!.disabled).toBe(true);
    tick('Music');
    tick('Home');
    expect(button(dialog(), 'Create topic')!.disabled).toBe(false);
    dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const made = [...r.topics.values()].find((p) => p.name === 'Plant herbs')!;
    expect(topicSpaces(made, r).map((a) => a.id)).toEqual(['music', 'home']);
    expect(ui.topic).toBe(made.id);
  });

  it('starts a new topic from a space’s menu in that space', async () => {
    const { target, r } = await setup();
    menu(target, 'Music', 'New topic here');
    type('Topic name', 'Guitar');
    describeIt('Three chords first');
    dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect([...r.topics.values()].find((p) => p.name === 'Guitar')).toMatchObject({ space_id: 'music', description: 'Three chords first' });
  });

  it('renames a topic, changes its status, closes it and reopens it', async () => {
    const { target, r } = await setup();
    menu(target, 'Piano', 'Edit');
    type('Topic name', 'Piano scales');
    dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect(topicNames(block(target, 'music'))).toEqual(['Piano scales']);
    menu(target, 'Piano scales', 'Paused');
    expect(words(block(target, 'music').querySelector('.status'))).toBe('Paused');
    // Nothing open in this one, so it goes at once.
    menu(target, 'Piano scales', 'Close');
    expect(topicNames(block(target, 'music'))).toEqual([]);
    const piano = () => r.topics.get('piano')!;
    expect(piano().status).toBe('done');
    expect(piano().archived_at).not.toBeNull();
    lastToast()!.undo!();
    flushSync();
    expect([piano().status, piano().archived_at]).toEqual(['paused', null]);
    expect(topicNames(block(target, 'music'))).toEqual(['Piano scales']);
  });

  it('gives a topic a color of its own when it’s saved', async () => {
    const { target, r } = await setup();
    menu(target, 'Piano', 'Edit');
    expect(dialog().querySelector('.own-color [aria-checked="true"]')).toBeNull();
    dialog().querySelector<HTMLElement>('.own-color [role="radio"][aria-label="Cyan"]')!.click();
    flushSync();
    expect(r.topics.get('piano')!.color).toBe('');
    dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect(r.topics.get('piano')!).toMatchObject({ name: 'Piano', color: 'teal' });
  });

  it('deletes a topic, with Undo', async () => {
    const { target, r } = await setup();
    menu(target, 'Piano', 'Delete');
    expect(r.topics.get('piano')!.deleted).toBe(true);
    lastToast()!.undo!();
    expect(r.topics.get('piano')!.deleted).toBe(false);
  });

  it('asks before closing a topic with open tasks, saying where it closes', async () => {
    const { target, r } = await setup();
    addSpace(r, 'topic', 'paint', 'music');
    flushSync();
    menu(block(target, 'home'), 'Paint the hall', 'Close');
    expect(r.topics.get('paint')!.archived_at ?? null).toBeNull();
    expect(words(dialog())).toContain('Its open task leaves your lists with it. It closes in Home and Music.');
    button(dialog(), 'Close topic')!.click();
    flushSync();
    expect(r.topics.get('paint')!.archived_at).not.toBeNull();
    expect(topicNames(block(target, 'home'))).toEqual([]);
    expect(topicNames(block(target, 'music'))).toEqual(['Piano']);
    // The task itself is as it was.
    expect([...r.tasks.values()].filter((t) => t.topic_id === 'paint' && t.status === 'todo')).toHaveLength(1);
  });

  it('closes a space, saying what goes along and what stays, and reopens it', async () => {
    const { target, r } = await setup();
    addSpace(r, 'topic', 'piano', 'home');
    flushSync();
    menu(target, 'Home', 'Close');
    expect(words(dialog())).toContain('Closes with it');
    expect(words(dialog())).toContain('Paint the hall');
    expect(words(dialog())).toContain('Stays open in another space');
    expect(words(dialog())).toContain('Piano, in Music');
    button(dialog(), 'Close space')!.click();
    flushSync();
    expect(r.spaces.get('home')!.state).toBe('archived');
    expect(target.querySelector('[data-space="home"]')).toBeNull();
    expect(topicNames(block(target, 'music'))).toEqual(['Piano']);
    unfoldClosed(target);
    menu(target, 'Home', 'Reopen');
    expect(r.spaces.get('home')!.state).toBe('active');
    expect(topicNames(block(target, 'home'))).toEqual(['Paint the hall', 'Piano']);
    lastToast()!.undo!();
    expect(r.spaces.get('home')!.state).toBe('archived');
  });

  it('lists closed spaces and topics together, folded, each with Reopen', async () => {
    const { target, r, ui } = await setup();
    // However each came to be closed: by itself, with its space, done or archived.
    r.edit('topic', 'piano', { status: 'done' });
    r.edit('topic', 'paint', { archived_at: new Date(2026, 11, 3, 12).getTime() });
    r.edit('topic', 'glide', { name: 'Glide', space_id: 'old', status: 'active', position: 'x' });
    flushSync();
    const rows = () => [...unfoldClosed(target).querySelectorAll<HTMLElement>('.mica-list-row, li')].filter((l) => l.querySelector('.name'));
    expect(rows().map((l) => words(l.querySelector('.name')))).toEqual(['Skating', 'Piano', 'Paint the hall', 'Glide']);
    expect(words(rows()[2])).toContain('Closed Dec 3');
    expect(words(rows()[2])).toContain('In Home');
    expect(words(rows()[3])).toContain('Closed with Skating');
    expect(button(rows()[3]!, 'Reopen')).toBeUndefined();
    button(rows()[1]!, 'Reopen')!.click();
    flushSync();
    expect(r.topics.get('piano')!.status).toBe('active');
    expect(topicNames(block(target, 'music'))).toEqual(['Piano']);
    // A space brings what closed with it.
    button(rows()[0]!, 'Reopen')!.click();
    flushSync();
    expect(topicNames(block(target, 'old'))).toEqual(['Glide']);
    rows()[0]!.querySelector<HTMLElement>('button, a')!.click();
    expect(ui.topic).toBe('paint');
  });

  it('starts a Someday space', async () => {
    const { target, r } = await setup();
    target.querySelector<HTMLButtonElement>('button[aria-label="More for Chess"]')!.click();
    flushSync();
    const start = () => [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => words(m).startsWith('Start now'))!;
    start().click();
    flushSync();
    expect(r.spaces.get('chess')!.state).toBe('active');
  });

  it('deletes a space, moving what only it holds', async () => {
    const { target, r } = await setup();
    menu(target, 'Home', 'Delete');
    expect(words(dialog())).toContain('Paint the hall');
    expect(words(dialog())).toContain('1 task or note directly in it');
    button(dialog(), 'Delete space')!.click();
    flushSync();
    expect(r.spaces.get('home')!.deleted).toBe(true);
    expect(r.topics.get('paint')!.space_id).toBe('music');
    expect(r.tasks.get('d')!.space_id).toBe('music');
    lastToast()!.undo!();
    expect(r.topics.get('paint')!.space_id).toBe('home');
    expect(r.spaces.get('home')!.deleted).toBe(false);
  });

  it('makes a topic a space', async () => {
    const { target, r, ui } = await setup();
    menu(target, 'Piano', 'Make it a space');
    button(dialog(), 'Make it a space')!.click();
    flushSync();
    const made = [...r.spaces.values()].find((i) => i.name === 'Piano')!;
    expect([ui.page, ui.space]).toEqual(['space', made.id]);
    expect(r.topics.get('piano')!.deleted).toBe(true);
  });

  it('adds a space, now or for someday', async () => {
    const { target, r, ui } = await setup();
    button(target, 'New space')!.click();
    flushSync();
    type('Space name', 'Garden');
    describeIt('- [Seeds](https://example.com/seeds)');
    button(dialog(), 'Add to Someday')!.click();
    flushSync();
    const made = [...r.spaces.values()].find((i) => i.name === 'Garden')!;
    expect([made.state, made.notes]).toEqual(['someday', '- [Seeds](https://example.com/seeds)']);
    expect(ui.space).toBe(made.id);
  });

  it('offers a first space when there is none', async () => {
    const { target, r } = await setup();
    for (const id of ['home', 'music', 'chess', 'old']) r.edit('space', id, { deleted: true });
    flushSync();
    expect(words(target.querySelector('.mica-empty-state'))).toContain('New space');
  });
});

describe('sort page', () => {
  const rows = (root: ParentNode) => topicNames(root.querySelector('[aria-label="Topics to sort"]')!);
  const box = (root: ParentNode, name: string) => root.querySelector<HTMLElement>(`[aria-label="Topics to sort"] [role="checkbox"][aria-label="${name}"], [aria-label="Topics to sort"] input[aria-label="${name}"]`)!;
  const place = (root: ParentNode, space: string) => root.querySelector<HTMLButtonElement>(`button[aria-label="Put in ${space}"]`)!;

  it('is counted on the Spaces page, which opens it', async () => {
    const { target, ui } = await setup();
    button(target, 'Sort them')!.click();
    expect([ui.page, ui.tab]).toEqual(['sort', 'spaces']);
    expect(new Ui(localStorage).page).toBe('sort');
  });

  it('puts the ticked topics in a space, with Undo', async () => {
    const { target, r, ui } = await setup(SortPage);
    r.edit('topic', 'shed', { name: 'Shed', status: 'active', position: 'd' });
    r.edit('topic', 'bike', { name: 'Bike', status: 'active', position: 'e' });
    flushSync();
    expect(rows(target)).toEqual(['Old boxes', 'Shed', 'Bike']);
    expect(place(target, 'Home').disabled).toBe(true);
    box(target, 'Old boxes').click();
    flushSync();
    // Anywhere on the row ticks it too.
    [...target.querySelectorAll<HTMLElement>('.topic')].find((t) => words(t.querySelector('.name')) === 'Shed')!.querySelector<HTMLElement>('.mica-row-open, button:not([aria-label]), a')!.click();
    flushSync();
    expect(words(target)).toContain('2 of 3 ticked');
    place(target, 'Home').click();
    flushSync();
    expect(rows(target)).toEqual(['Bike']);
    expect([r.topics.get('loose')!.space_id, r.topics.get('shed')!.space_id]).toEqual(['home', 'home']);
    expect(lastToast()!.text).toBe('2 topics put in Home');
    lastToast()!.undo!();
    flushSync();
    expect(rows(target)).toEqual(['Old boxes', 'Shed', 'Bike']);
    button(target, 'Finish later')!.click();
    expect(ui.page).toBe('spaces');
  });

  it('puts them in a new space, and says when all are sorted', async () => {
    const { target, r } = await setup(SortPage);
    box(target, 'Old boxes').click();
    flushSync();
    type('Or name a new space', 'Garage');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const made = [...r.spaces.values()].find((i) => i.name === 'Garage')!;
    expect(r.topics.get('loose')!.space_id).toBe(made.id);
    expect(words(target)).toContain('Every topic has a space');
  });
});
