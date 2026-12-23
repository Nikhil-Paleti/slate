// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { addArea, topicAreas } from '../lib/areas';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { field } from '../lib/test/field';
import { lastToast } from '../lib/test/toast';
import WithDialogs from '../lib/test/WithDialogs.svelte';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import AreasPage from './AreasPage.svelte';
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

async function setup(page: typeof AreasPage | typeof SortPage = AreasPage) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: Entity, id: string, fields: Record<string, unknown>) => {
    for (const [name, value] of Object.entries(fields)) server.add({ entity, id, field: name, value, hlc: hlc(t++) });
  };
  const now = Date.now();
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('interest', 'home', { name: 'Home', why: 'A calm place', state: 'active', position: 'a' });
  put('interest', 'music', { name: 'Music', state: 'active', position: 'b' });
  put('interest', 'chess', { name: 'Chess', state: 'someday', position: 'c' });
  put('interest', 'old', { name: 'Skating', state: 'archived', position: 'd' });
  put('project', 'paint', { space_id: 'p', name: 'Paint the hall', description: '# Two **coats**', interest_id: 'home', status: 'active', position: 'a' });
  put('project', 'piano', { space_id: 'p', name: 'Piano', interest_id: 'music', status: 'active', position: 'b' });
  put('project', 'loose', { space_id: 'p', name: 'Old boxes', status: 'active', position: 'c' });
  put('task', 'a', { space_id: 'p', project_id: 'paint', title: 'Buy paint', status: 'done', number: 1 });
  put('task', 'b', { space_id: 'p', project_id: 'paint', title: 'Tape the edges', status: 'todo', number: 2 });
  put('task', 'c', { space_id: 'p', project_id: 'paint', title: 'Rent a ladder', status: 'canceled', number: 3 });
  put('task', 'd', { space_id: 'p', interest_id: 'home', title: 'Fix the tap', status: 'todo', number: 4 });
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
  ui.showInterests();
  ui.showSpace('p');
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  comp = mount(WithDialogs, { target, props: { page, screen } });
  flushSync();
  return { session, r: session.replica, ui, target };
}

const words = (el: Element | null | undefined) => el?.textContent?.replace(/\s+/g, ' ').trim() ?? '';
const block = (root: ParentNode, id: string) => root.querySelector<HTMLElement>(`[data-area="${id}"]`)!;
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

/** Ticks or unticks an area in the open dialog. */
function tick(name: string) {
  const row = [...dialog().querySelectorAll<HTMLElement>('.mica-list-row, li')].find((l) => words(l).startsWith(name))!;
  (row.querySelector<HTMLElement>('[role="checkbox"], input[type="checkbox"]') ?? row.querySelector<HTMLElement>('button')!).click();
  flushSync();
}

describe('areas page', () => {
  it('shows each area with its topics, tasks and week', async () => {
    const { target, ui } = await setup();
    const home = block(target, 'home');
    expect(words(home)).toContain('A calm place');
    expect(words(home.querySelector('.interest-week'))).toContain('1h');
    expect(topicNames(home)).toEqual(['Paint the hall']);
    // Spaced like the rest of the line, not "done· 1h".
    expect(words(home.querySelector('.nums'))).toBe('50% · 1 of 2 done · 1h 00m tracked');
    expect(words(home.querySelector('.desc'))).toBe('Two coats');
    expect(words(home)).toContain('1 task directly in Home');
    // Someday below, archived folded away, and how many have no area on top.
    expect([...target.querySelectorAll<HTMLElement>('[data-area]')].map((e) => e.dataset.area)).toEqual(['home', 'music', 'chess']);
    expect(words(block(target, 'chess'))).toContain('Nothing here yet');
    expect(words(target.querySelector('.unsorted p'))).toBe('1 topic still needs an area.');
    expect(words(target)).not.toContain('Skating');

    home.querySelector<HTMLElement>('.topic button, .topic a')!.click();
    expect([ui.page, ui.project]).toEqual(['tasks', 'paint']);
  });

  it('lists a topic under each of its areas, naming the others', async () => {
    const { target, r } = await setup();
    addArea(r, 'project', 'paint', 'music');
    flushSync();
    expect(topicNames(block(target, 'home'))).toEqual(['Paint the hall']);
    expect(topicNames(block(target, 'music'))).toEqual(['Paint the hall', 'Piano']);
    expect(words(block(target, 'home').querySelector('.topic'))).toContain('Also in Music');
    expect(words(block(target, 'music').querySelector('.topic'))).toContain('Also in Home');
  });

  it('adds a topic only once it has an area', async () => {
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
    const made = [...r.projects.values()].find((p) => p.name === 'Plant herbs')!;
    expect(made.space_id).toBe('p');
    expect(topicAreas(made, r).map((a) => a.id)).toEqual(['music', 'home']);
    expect(ui.project).toBe(made.id);
  });

  it('starts a new topic from an area’s menu in that area', async () => {
    const { target, r } = await setup();
    menu(target, 'Music', 'New topic here');
    type('Topic name', 'Guitar');
    dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect([...r.projects.values()].find((p) => p.name === 'Guitar')!.interest_id).toBe('music');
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
    const piano = () => r.projects.get('piano')!;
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
    expect(r.projects.get('piano')!.color).toBe('');
    dialog().querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect(r.projects.get('piano')!).toMatchObject({ name: 'Piano', color: 'teal' });
  });

  it('deletes a topic, with Undo', async () => {
    const { target, r } = await setup();
    menu(target, 'Piano', 'Delete');
    expect(r.projects.get('piano')!.deleted).toBe(true);
    lastToast()!.undo!();
    expect(r.projects.get('piano')!.deleted).toBe(false);
  });

  it('asks before closing a topic with open tasks, saying where it closes', async () => {
    const { target, r } = await setup();
    addArea(r, 'project', 'paint', 'music');
    flushSync();
    menu(block(target, 'home'), 'Paint the hall', 'Close');
    expect(r.projects.get('paint')!.archived_at ?? null).toBeNull();
    expect(words(dialog())).toContain('Its open task leaves your lists with it. It closes in Home and Music.');
    button(dialog(), 'Close topic')!.click();
    flushSync();
    expect(r.projects.get('paint')!.archived_at).not.toBeNull();
    expect(topicNames(block(target, 'home'))).toEqual([]);
    expect(topicNames(block(target, 'music'))).toEqual(['Piano']);
    // The task itself is as it was.
    expect([...r.tasks.values()].filter((t) => t.project_id === 'paint' && t.status === 'todo')).toHaveLength(1);
  });

  it('closes an area, saying what goes along and what stays, and reopens it', async () => {
    const { target, r } = await setup();
    addArea(r, 'project', 'piano', 'home');
    flushSync();
    menu(target, 'Home', 'Close');
    expect(words(dialog())).toContain('Closes with it');
    expect(words(dialog())).toContain('Paint the hall');
    expect(words(dialog())).toContain('Stays open in another area');
    expect(words(dialog())).toContain('Piano, in Music');
    button(dialog(), 'Close area')!.click();
    flushSync();
    expect(r.interests.get('home')!.state).toBe('archived');
    expect(target.querySelector('[data-area="home"]')).toBeNull();
    expect(topicNames(block(target, 'music'))).toEqual(['Piano']);
    unfoldClosed(target);
    menu(target, 'Home', 'Reopen');
    expect(r.interests.get('home')!.state).toBe('active');
    expect(topicNames(block(target, 'home'))).toEqual(['Paint the hall', 'Piano']);
    lastToast()!.undo!();
    expect(r.interests.get('home')!.state).toBe('archived');
  });

  it('lists closed areas and topics together, folded, each with Reopen', async () => {
    const { target, r, ui } = await setup();
    // However each came to be closed: by itself, with its area, done or archived.
    r.edit('project', 'piano', { status: 'done' });
    r.edit('project', 'paint', { archived_at: new Date(2026, 11, 3, 12).getTime() });
    r.edit('project', 'glide', { space_id: 'p', name: 'Glide', interest_id: 'old', status: 'active', position: 'x' });
    flushSync();
    const rows = () => [...unfoldClosed(target).querySelectorAll<HTMLElement>('.mica-list-row, li')].filter((l) => l.querySelector('.name'));
    expect(rows().map((l) => words(l.querySelector('.name')))).toEqual(['Skating', 'Piano', 'Paint the hall', 'Glide']);
    expect(words(rows()[2])).toContain('Closed Dec 3');
    expect(words(rows()[2])).toContain('In Home');
    expect(words(rows()[3])).toContain('Closed with Skating');
    expect(button(rows()[3]!, 'Reopen')).toBeUndefined();
    button(rows()[1]!, 'Reopen')!.click();
    flushSync();
    expect(r.projects.get('piano')!.status).toBe('active');
    expect(topicNames(block(target, 'music'))).toEqual(['Piano']);
    // An area brings what closed with it.
    button(rows()[0]!, 'Reopen')!.click();
    flushSync();
    expect(topicNames(block(target, 'old'))).toEqual(['Glide']);
    rows()[0]!.querySelector<HTMLElement>('button, a')!.click();
    expect(ui.project).toBe('paint');
  });

  it('starts a Someday area, saying what that does to the week', async () => {
    const { target, r } = await setup();
    r.edit('interest', 'chess', { budget: { p: 120 } });
    flushSync();
    target.querySelector<HTMLButtonElement>('button[aria-label="More for Chess"]')!.click();
    flushSync();
    const start = () => [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => words(m).startsWith('Start now'))!;
    expect(words(start().querySelector('.mica-menu-hint'))).toBe('+2h a week');
    start().click();
    flushSync();
    expect(r.interests.get('chess')!.state).toBe('active');
  });

  it('marks an area’s budget on its week', async () => {
    const { target, r } = await setup();
    r.edit('interest', 'home', { budget: { p: 30 } });
    flushSync();
    expect(words(block(target, 'home').querySelector('.week'))).toContain('30m over');
  });

  it('deletes an area, moving what only it holds', async () => {
    const { target, r } = await setup();
    menu(target, 'Home', 'Delete');
    expect(words(dialog())).toContain('Paint the hall');
    expect(words(dialog())).toContain('1 task or note directly in it');
    button(dialog(), 'Delete area')!.click();
    flushSync();
    expect(r.interests.get('home')!.deleted).toBe(true);
    expect(r.projects.get('paint')!.interest_id).toBe('music');
    expect(r.tasks.get('d')!.interest_id).toBe('music');
    lastToast()!.undo!();
    expect(r.projects.get('paint')!.interest_id).toBe('home');
    expect(r.interests.get('home')!.deleted).toBe(false);
  });

  it('makes a topic an area', async () => {
    const { target, r, ui } = await setup();
    menu(target, 'Piano', 'Make it an area');
    button(dialog(), 'Make it an area')!.click();
    flushSync();
    const made = [...r.interests.values()].find((i) => i.name === 'Piano')!;
    expect([ui.page, ui.interest]).toEqual(['interest', made.id]);
    expect(r.projects.get('piano')!.deleted).toBe(true);
  });

  it('adds an area, now or for someday', async () => {
    const { target, r, ui } = await setup();
    button(target, 'New area')!.click();
    flushSync();
    type('Area name', 'Garden');
    button(dialog(), 'Add to Someday')!.click();
    flushSync();
    const made = [...r.interests.values()].find((i) => i.name === 'Garden')!;
    expect(made.state).toBe('someday');
    expect(ui.interest).toBe(made.id);
  });

  it('offers a first area when there is none', async () => {
    const { target, r } = await setup();
    for (const id of ['home', 'music', 'chess', 'old']) r.edit('interest', id, { deleted: true });
    flushSync();
    expect(words(target.querySelector('.mica-empty-state'))).toContain('New area');
  });
});

describe('sort page', () => {
  const rows = (root: ParentNode) => topicNames(root.querySelector('[aria-label="Topics to sort"]')!);
  const box = (root: ParentNode, name: string) => root.querySelector<HTMLElement>(`[aria-label="Topics to sort"] [role="checkbox"][aria-label="${name}"], [aria-label="Topics to sort"] input[aria-label="${name}"]`)!;
  const place = (root: ParentNode, area: string) => root.querySelector<HTMLButtonElement>(`button[aria-label="Put in ${area}"]`)!;

  it('is counted on the Areas page, which opens it', async () => {
    const { target, ui } = await setup();
    button(target, 'Sort them')!.click();
    expect([ui.page, ui.tab]).toEqual(['sort', 'interests']);
    expect(new Ui(localStorage).page).toBe('sort');
  });

  it('puts the ticked topics in an area, with Undo', async () => {
    const { target, r, ui } = await setup(SortPage);
    r.edit('project', 'shed', { space_id: 'p', name: 'Shed', status: 'active', position: 'd' });
    r.edit('project', 'bike', { space_id: 'p', name: 'Bike', status: 'active', position: 'e' });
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
    expect([r.projects.get('loose')!.interest_id, r.projects.get('shed')!.interest_id]).toEqual(['home', 'home']);
    expect(lastToast()!.text).toBe('2 topics put in Home');
    lastToast()!.undo!();
    flushSync();
    expect(rows(target)).toEqual(['Old boxes', 'Shed', 'Bike']);
    button(target, 'Finish later')!.click();
    expect(ui.page).toBe('interests');
  });

  it('puts them in a new area, and says when all are sorted', async () => {
    const { target, r } = await setup(SortPage);
    box(target, 'Old boxes').click();
    flushSync();
    type('Or name a new area', 'Garage');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const made = [...r.interests.values()].find((i) => i.name === 'Garage')!;
    expect(r.projects.get('loose')!.interest_id).toBe(made.id);
    expect(words(target)).toContain('Every topic has an area');
  });
});

describe('the page a device had open', () => {
  it('opens Areas where the old Topics page was', () => {
    localStorage.clear();
    const ui = new Ui(localStorage);
    ui.showInterests();
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i)!;
      localStorage.setItem(key, localStorage.getItem(key)!.replaceAll('interests', 'projects'));
    }
    expect(new Ui(localStorage).page).toBe('interests');
  });
});
