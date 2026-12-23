// @vitest-environment happy-dom
// A new card's page, through the app: how it opens, saves and is left.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../App.svelte';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Session } from '../lib/session.svelte';
import { setOpenIn } from '../lib/settings';
import { fakePast } from '../lib/test/fake-past';
import { fakeServer } from '../lib/test/fake-server';
import { lastToast, toastSettled } from '../lib/test/toast';
import { Ui } from '../lib/ui.svelte';

const view = window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } };
let comp: ReturnType<typeof mount> | null = null;

async function setup(width = 1600) {
  view.happyDOM.setViewport({ width, height: 900 });
  history.replaceState(null, '', '/');
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', fakeServer().fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const r = session.replica;
  r.edit('space', 'house', { name: 'House', state: 'active', position: 'a' });
  r.edit('topic', 'shed', { name: 'Shed', space_id: 'house', status: 'active', position: 'a' });
  r.edit('topic', 'hall', { name: 'Hall', status: 'done', archived_at: 5, position: 'b' });
  r.edit('task', 'a', { title: 'Rehang the door', short_id: '7k3m9x2q', topic_id: 'shed', status: 'todo' });
  const ui = new Ui(localStorage);
  const target = document.createElement('div');
  document.body.append(target);
  const past = fakePast();
  comp = mount(App, { target, props: { session, ui, past } });
  flushSync();
  const made = (title: string) => [...r.tasks.values()].find((t) => t.title === title && !t.deleted);
  return { ui, session, r, past, made };
}

const page = () => document.querySelector<HTMLElement>('.task-page');
const title = () => page()!.querySelector<HTMLTextAreaElement>('.title textarea')!;
const fields = () => [...page()!.querySelectorAll('.props .mica-field-label')].map((l) => l.textContent?.trim());
const button = (text: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === text)!;

/** Presses a key where the focus is. */
function press(key: string, on: Element = document.activeElement ?? document.body, mods: KeyboardEventInit = {}) {
  on.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...mods }));
  flushSync();
}

function type(text: string, into: HTMLTextAreaElement = title()) {
  into.focus();
  into.value = text;
  into.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

/** Writes in the description, by pasting. */
function write(into: HTMLElement, words: string) {
  const e = new Event('paste', { bubbles: true, cancelable: true });
  Object.assign(e, { clipboardData: { files: [], types: ['text/plain'], getData: (t: string) => (t === 'text/plain' ? words : '') } });
  into.dispatchEvent(e);
  flushSync();
}

afterEach(async () => {
  await toastSettled();
  if (comp) unmount(comp);
  comp = null;
  view.happyDOM.setViewport({ width: 1024, height: 768 });
  document.body.innerHTML = '';
  localStorage.clear();
  history.replaceState(null, '', '/');
});

describe('a new card', () => {
  it('opens as an empty page with the cursor in its title, and leaves nothing when it stays empty', async () => {
    const { ui, r } = await setup();
    ui.showTopic('shed');
    flushSync();
    const was = r.tasks.size;
    press('c');
    await tick();
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(page()!.querySelector('h1, .mica-page-header')?.textContent).toContain('New note · Shed');
    expect(document.activeElement).toBe(title());
    expect([title().value, title().placeholder]).toEqual(['', 'What is it?']);
    // What makes it a task is there to pick from the start.
    expect(fields()).toEqual(['Status', 'Day', 'Estimate', 'Topic', 'Spaces', 'Labels']);
    // Nothing to archive or delete yet.
    expect(page()!.querySelector('[aria-label="More"]')).toBeNull();
    expect(location.pathname).toBe('/');
    press('Escape');
    expect([page(), ui.open]).toEqual([null, null]);
    expect(r.tasks.size).toBe(was);
  });

  it('is a task once its title has an estimate and a day, and is there on the way back', async () => {
    const { ui, made, past } = await setup();
    ui.showTopic('shed');
    flushSync();
    press('c');
    type('Order the timber 45m fri');
    expect([...page()!.querySelectorAll<HTMLElement>('.mica-text-field-mark')].map((m) => m.dataset.kind)).toEqual(['estimate', 'day']);
    press('Enter');
    expect(title().value).toBe('Order the timber');
    const task = made('Order the timber')!;
    expect(task).toMatchObject({ status: 'todo', estimate: 45, topic_id: 'shed' });
    expect(fields()).toContain('Priority');
    expect(page()!.querySelector<HTMLInputElement>('[aria-label="Estimate"]')!.value).toBe('45m');
    expect(page()!.textContent).toContain('New task · Shed');
    expect([location.pathname, past.at]).toEqual([`/t/${task.short_id}`, 1]);
    press('Escape', document.body);
    expect(page()).toBeNull();
    expect([location.pathname, past.at]).toEqual(['/', 0]);
    expect(ui.selected).toBe(task.id);
    expect(lastToast()?.text).toBe('Added “Order the timber”');
    // Opened again, it's a card like any other.
    ui.open = task.id;
    flushSync();
    expect(page()!.getAttribute('aria-label')).toBe('Task: Order the timber');
  });

  it('is saved however it is left: the back button, the browser, the sidebar or another card', async () => {
    const { ui, made, past } = await setup();
    const ways: [string, () => void][] = [
      ['back', () => page()!.querySelector<HTMLButtonElement>('.mica-page-header button')!.click()],
      ['browser', () => past.go(-1)],
      ['sidebar', () => ui.showToday()],
      ['another', () => (ui.adding = '')],
    ];
    for (const [name, leave] of ways) {
      press('c', document.body);
      type(name);
      leave();
      flushSync();
      expect(made(name)?.status, name).toBeNull();
    }
    expect([title().value, ui.depth]).toEqual(['', 1]);
  });

  it("keeps a description that's typed first, with no title, however it's left", async () => {
    const { r, ui, past } = await setup();
    ui.showTopic('shed');
    flushSync();
    const ways: [string, () => void][] = [
      ['escape', () => { page()!.querySelector('.description [contenteditable="true"]')!.dispatchEvent(new FocusEvent('blur')); flushSync(); (document.activeElement as HTMLElement).blur(); press('Escape', document.body); }],
      ['browser', () => past.go(-1)],
      ['sidebar', () => ui.showToday()],
    ];
    for (const [name, leave] of ways) {
      ui.showTopic('shed');
      flushSync();
      press('c', document.body);
      const box = page()!.querySelector<HTMLElement>('.description [contenteditable="true"]')!;
      box.focus();
      write(box, name);
      leave();
      flushSync();
      await tick();
      expect([...r.tasks.values()].filter((t) => t.description === name && !t.deleted), name).toMatchObject([{ title: '', topic_id: 'shed', status: null }]);
    }
  });

  it("starts in a board column's status, and opens over the page even with the side bar picked", async () => {
    const { ui, r, made } = await setup();
    setOpenIn(r, 'side');
    ui.showTopic('shed');
    ui.showAs('board');
    flushSync();
    document.querySelector<HTMLButtonElement>('[aria-label="New card in In progress"]')!.click();
    flushSync();
    expect(page()).not.toBeNull();
    type('Sand the frame 1h today');
    press('Enter');
    press('Escape', document.body);
    expect(made('Sand the frame')).toMatchObject({ status: 'in_progress' });
    expect(page()).toBeNull();
  });

  it('asks for a plan when a status is picked first', async () => {
    const { made } = await setup();
    press('c');
    type('Felt or metal');
    press('Enter');
    press('s', document.body);
    [...document.querySelectorAll<HTMLElement>('[role="dialog"] button')].find((o) => o.textContent?.includes('Todo'))!.click();
    flushSync();
    expect(document.body.textContent).toContain('Make it a task');
    expect(made('Felt or metal')!.status).toBeNull();
  });

  it('lets the keys alone while there is nothing in it', async () => {
    const { ui } = await setup();
    ui.showInbox();
    ui.selected = 'a';
    flushSync();
    press('c');
    title().blur();
    for (const key of ['e', 's', 'p', 'm']) press(key, document.body);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(page()).not.toBeNull();
  });

  it('makes a habit from a title that repeats, on Enter', async () => {
    const { r } = await setup();
    press('c');
    type('Stretch every mon wed');
    expect(page()!.getAttribute('aria-label')).toBe('New habit');
    expect(page()!.querySelector('.props')).toBeNull();
    expect(page()!.textContent).toContain('It repeats, so it’s a habit: Mon Wed.');
    press('Enter');
    expect(page()).toBeNull();
    expect([...r.habits.values()]).toMatchObject([{ name: 'Stretch', schedule: { days: [1, 3] } }]);
    expect(lastToast()?.text).toBe('Added habit “Stretch”');
  });

  it("takes the palette's words as its title", async () => {
    const { ui, made } = await setup();
    ui.palette = true;
    flushSync();
    const box = document.querySelector<HTMLInputElement>('[role="dialog"] input')!;
    box.value = 'Buy stamps 15m today';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    press('Enter', box, { altKey: true });
    expect(title().value).toBe('Buy stamps 15m today');
    title().focus();
    title().blur();
    flushSync();
    expect(made('Buy stamps')?.estimate).toBe(15);
  });

  it('opens on a phone, from the New menu', async () => {
    const { made } = await setup(390);
    document.querySelector<HTMLButtonElement>('button[aria-label="New"]')!.click();
    flushSync();
    document.querySelector<HTMLElement>('[role="menuitem"]')!.click();
    flushSync();
    type('Buy paint 30m today');
    press('Enter');
    press('Escape', document.body);
    expect(page()).toBeNull();
    expect(made('Buy paint')).toMatchObject({ status: 'todo', estimate: 30 });
  });
});
