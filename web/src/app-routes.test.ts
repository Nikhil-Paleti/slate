// @vitest-environment happy-dom
// Which page the whole app shows, and the keys and links that move between
// pages: behaviour only, through the app as it's drawn.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from './App.svelte';
import { Api } from './lib/api';
import { MemoryStore } from './lib/persist';
import { Session } from './lib/session.svelte';
import { setOpenIn, setThemeColor } from './lib/settings';
import { fakePast } from './lib/test/fake-past';
import { fakeServer } from './lib/test/fake-server';
import { toastSettled } from './lib/test/toast';
import { Ui } from './lib/ui.svelte';

let comp: ReturnType<typeof mount> | null = null;

const view = window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } };

/** The whole app with two tasks, at `width` px (1600: the panel sits beside the list). */
async function setup(width = 1600, path = '/') {
  view.happyDOM.setViewport({ width, height: 900 });
  history.replaceState(null, '', path);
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
  r.edit('task', 'a', { title: 'Profile the sweep', short_id: '7k3m9x2q', old_id: 'WRK-41', status: 'todo' });
  r.edit('task', 'b', { title: 'Water the plants', short_id: 'c0ffee11', old_id: 'PER-7', status: 'todo' });
  const ui = new Ui(localStorage);
  const target = document.createElement('div');
  document.body.append(target);
  const past = fakePast();
  comp = mount(App, { target, props: { session, ui, past } });
  flushSync();
  return { ui, session, past };
}

function press(key: string, opts: KeyboardEventInit = {}) {
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...opts }));
  flushSync();
}

/** The class of the page drawn in the main area. */
const page = () => document.querySelector('.main > main')?.className.split(' ')[0];

afterEach(() => {
  if (comp) unmount(comp);
  comp = null;
  view.happyDOM.setViewport({ width: 1024, height: 768 });
  document.body.innerHTML = '';
  localStorage.clear();
  history.replaceState(null, '', '/');
});

describe('the theme', () => {
  const shown = () => document.documentElement.dataset.micaAccent;
  const kept = () => localStorage.getItem('slate.themeColor');
  /** Garden, which is red, with the topic Beds in it, and Music, with no color. */
  const spaces = (r: Session['replica']) => {
    r.edit('space', 'garden', { name: 'Garden', state: 'active', position: 'a', color: 'red' });
    r.edit('space', 'music', { name: 'Music', state: 'active', position: 'b' });
    r.edit('topic', 'beds', { name: 'Beds', space_id: 'garden', status: 'active', position: 'a' });
    r.edit('task', 'soil', { title: 'Bring in the soil', topic_id: 'beds', old_id: 'PER-8', status: 'todo' });
  };

  it("is a space's own color while it or a topic in it is open, and the one from Settings everywhere else", async () => {
    const { ui, session } = await setup();
    spaces(session.replica);
    setThemeColor(session.replica, 'green');
    const seen: [string, string | undefined][] = [];
    for (const [name, show] of [
      ['inbox', () => ui.showInbox()],
      ['space', () => ui.showSpace('garden')],
      ['settings over it', () => (ui.settings = 'theme')],
      ['space again', () => (ui.settings = null)],
      ['spaces', () => ui.showSpaces()],
      ['topic', () => ui.showTopic('beds')],
      ['a task in it', () => (ui.open = 'soil')],
      ['inbox again', () => ui.showInbox()],
      ['the same task from there', () => (ui.open = 'soil')],
      ['a space with no color', () => ui.showSpace('music')],
    ] as const) {
      show();
      flushSync();
      seen.push([name, shown()]);
    }
    expect(seen).toEqual([
      ['inbox', 'green'],
      ['space', 'red'],
      ['settings over it', 'green'],
      ['space again', 'red'],
      ['spaces', 'green'],
      ['topic', 'red'],
      ['a task in it', 'red'],
      ['inbox again', 'green'],
      ['the same task from there', 'green'],
      ['a space with no color', 'green'],
    ]);
  });

  it("is a topic's own color over its space's", async () => {
    const { ui, session } = await setup();
    spaces(session.replica);
    session.replica.edit('topic', 'beds', { color: 'teal' });
    ui.showTopic('beds');
    flushSync();
    expect(shown()).toBe('cyan');
    ui.showSpace('garden');
    flushSync();
    expect(shown()).toBe('red');
  });

  it("starts a computer in the open page's color and a phone in the one from Settings", async () => {
    const wide = await setup();
    spaces(wide.session.replica);
    wide.ui.showSpace('garden');
    flushSync();
    expect([shown(), kept()]).toEqual(['red', 'red']);
    unmount(comp!);
    const { ui, session } = await setup(390);
    spaces(session.replica);
    ui.showSpace('garden');
    flushSync();
    expect([shown(), kept()]).toEqual(['red', 'blue']);
    // Today is a tab over the space's page on a phone.
    ui.tab = 'today';
    flushSync();
    expect(shown()).toBe('blue');
  });

  it('is the one color he picked, on every page, and blue before that', async () => {
    const { session, ui } = await setup();
    expect(shown()).toBe('blue');
    setThemeColor(session.replica, 'green');
    flushSync();
    expect(shown()).toBe('green');
    ui.showHabits();
    flushSync();
    expect(shown()).toBe('green');
    expect(kept()).toBe('green');
  });
});

describe('pages', () => {
  it('draws the page the ui names', async () => {
    const { ui } = await setup();
    const seen: [string, string | undefined][] = [];
    for (const [name, show] of [
      ['tasks', () => ui.showInbox()],
      ['today', () => ui.showToday()],
      ['upcoming', () => ui.showUpcoming()],
      ['calendar', () => ui.showCalendar()],
      ['habits', () => ui.showHabits()],
      ['spaces', () => ui.showSpaces()],
      ['sort', () => ui.showSort()],
      ['archive', () => ui.showArchive()],
    ] as const) {
      show();
      flushSync();
      seen.push([name, page()]);
    }
    expect(seen).toEqual([
      ['tasks', 'list'],
      ['today', 'today'],
      ['upcoming', 'upcoming'],
      ['calendar', 'calendar'],
      ['habits', 'habits'],
      ['spaces', 'spaces'],
      ['sort', 'sort'],
      ['archive', 'archive'],
    ]);
  });

  it('shows the spaces page for a space that is gone', async () => {
    const { ui } = await setup();
    ui.showSpace('missing');
    flushSync();
    expect(page()).toBe('spaces');
  });
});

describe('the open task', () => {
  it('covers the page until he picks the side bar, and Back closes it', async () => {
    const { ui } = await setup();
    ui.open = 'a';
    flushSync();
    const open = () => document.querySelector<HTMLElement>('.task-page');
    expect(open()?.getAttribute('aria-label')).toBe('Task: Profile the sweep');
    expect(document.querySelector('.task-panel')).toBeNull();
    // The list is still there under it, out of reach.
    expect(document.querySelector('.main')!.hasAttribute('inert')).toBe(true);
    expect(document.querySelector('.main [data-task="a"]')).not.toBeNull();
    expect(open()!.querySelector('[aria-label="Details"] #p-status')).not.toBeNull();
    open()!.querySelector<HTMLButtonElement>('[aria-label="Back"]')!.click();
    flushSync();
    expect(ui.open).toBeNull();
    expect(open()).toBeNull();
    expect(document.querySelector('.main')!.hasAttribute('inert')).toBe(false);
  });

  it('Esc goes back a task at a time, and focus returns to the row', async () => {
    const { ui, session } = await setup();
    session.replica.edit('topic', 'shut', { name: 'Shut', archived_at: 5 });
    session.replica.edit('task', 'k', { title: 'Read the trace', old_id: 'WRK-42', topic_id: 'shut', status: 'todo' });
    flushSync();
    const row = document.querySelector<HTMLElement>('.main [data-task="a"] .open')!;
    row.focus();
    row.click();
    flushSync();
    expect(ui.open).toBe('a');
    ui.open = 'k';
    flushSync();
    expect(document.querySelector('.task-page')!.getAttribute('aria-label')).toBe('Task: Read the trace');
    // Each one takes focus on its text, so the keys scroll it.
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Read the trace');
    press('Escape');
    expect(ui.open).toBe('a');
    press('Escape');
    expect(ui.open).toBeNull();
    expect(document.activeElement).toBe(row);
  });

  it('J and K step through the tasks on the page behind, and focus returns to the last one', async () => {
    const { ui, session, past } = await setup();
    ui.showInbox();
    flushSync();
    const ids = [...document.querySelectorAll<HTMLElement>('.main [data-task]')].map((r) => r.dataset.task!);
    expect(ids).toHaveLength(2);
    const [first, second] = ids as [string, string];
    document.querySelector<HTMLElement>(`.main [data-task="${first}"] .open`)!.click();
    flushSync();
    const bar = () => document.querySelector('.task-page .bar')!;
    const button = (name: string) => bar().querySelector<HTMLButtonElement>(`[aria-label="${name}"]`)!;
    expect(bar().textContent).toContain('1 of 2');
    expect([button('Previous').disabled, button('Next').disabled]).toEqual([true, false]);
    press('k');
    expect(ui.open).toBe(first);
    press('j');
    expect(ui.open).toBe(second);
    expect(bar().textContent).toContain('2 of 2');
    // One Back, however many he stepped through.
    expect(past.entries).toHaveLength(2);
    press('Escape');
    expect(ui.open).toBeNull();
    expect(document.activeElement?.closest<HTMLElement>('[data-task]')?.dataset.task).toBe(second);
  });

  it('slides a row in and out, and its neighbor sideways, and leaves the side bar alone', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    flushSync();
    const kinds: (string | undefined)[] = [];
    const doc = document as unknown as { startViewTransition?: (change: () => Promise<void>) => object };
    doc.startViewTransition = (change) => {
      kinds.push(document.documentElement.dataset.micaTransition);
      const done = Promise.resolve().then(change);
      return { ready: done, updateCallbackDone: done, finished: done };
    };
    try {
      const settled = () => new Promise((r) => setTimeout(r, 20));
      document.querySelector<HTMLElement>('.main [data-task] .open')!.click();
      await settled();
      expect(document.querySelector('.task-page')).not.toBeNull();
      press('j');
      await settled();
      press('Escape');
      await settled();
      expect(document.querySelector('.task-page')).toBeNull();
      expect(kinds).toEqual(['forward', 'next', 'backward']);
      setOpenIn(session.replica, 'side');
      ui.open = 'a';
      expect(ui.open).toBe('a');
      expect(kinds).toHaveLength(3);
    } finally {
      delete doc.startViewTransition;
    }
  });

  it('archives from the button at the top, goes back to the list, and Undo brings it back', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    flushSync();
    const rows = () => [...document.querySelectorAll<HTMLElement>('.main [data-task]')].map((r) => r.dataset.task!);
    const [first, second] = rows() as [string, string];
    document.querySelector<HTMLElement>(`.main [data-task="${first}"] .open`)!.click();
    flushSync();
    [...document.querySelectorAll<HTMLButtonElement>('.task-page .bar button')].find((b) => b.textContent?.trim() === 'Archive')!.click();
    flushSync();
    expect(session.replica.tasks.get(first)!.archived_at).not.toBeNull();
    expect(ui.open).toBeNull();
    expect(rows()).toEqual([second]);
    // The row he came from is gone, so focus lands on the next one.
    expect(document.activeElement?.closest<HTMLElement>('[data-task]')?.dataset.task).toBe(second);
    await toastSettled();
    [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Undo')!.click();
    flushSync();
    expect(session.replica.tasks.get(first)!.archived_at).toBeNull();
    await toastSettled();
  });

  it('opens a note with a note mark in place of a status, as a page and in the side bar', async () => {
    const { ui, session } = await setup();
    session.replica.edit('task', 'a', { status: null });
    const status = (where: string) => document.querySelector(where)!.querySelector('.mica-status-icon');
    ui.open = 'b';
    flushSync();
    expect(status('.task-page .bar')).not.toBeNull();
    ui.step('a');
    flushSync();
    expect(status('.task-page .bar')).toBeNull();
    ui.open = null;
    setOpenIn(session.replica, 'side');
    ui.open = 'a';
    flushSync();
    expect(document.querySelector('.task-panel')).not.toBeNull();
    expect(status('.task-panel')).toBeNull();
  });

  it('offers Unarchive on one archived itself, and nothing on one archived with its topic', async () => {
    const { ui, session } = await setup();
    session.replica.edit('topic', 'shut', { name: 'Shut', archived_at: 5 });
    session.replica.edit('task', 'k', { title: 'Read the trace', old_id: 'WRK-42', topic_id: 'shut', status: 'todo' });
    session.replica.edit('task', 'a', { archived_at: 5 });
    ui.open = 'a';
    flushSync();
    const bar = () => document.querySelector('.task-page .bar')!;
    const button = (name: string) => [...bar().querySelectorAll('button')].find((b) => b.textContent?.trim() === name);
    const unarchive = () => button('Unarchive');
    ui.open = 'k';
    flushSync();
    expect(unarchive()).toBeUndefined();
    expect(button('Archive')).toBeUndefined();
    ui.back();
    flushSync();
    unarchive()!.click();
    flushSync();
    expect(session.replica.tasks.get('a')!.archived_at).toBeNull();
    expect(ui.open).toBe('a');
    await toastSettled();
  });

  it("the browser's Back closes the page, a task at a time, and Forward opens it again", async () => {
    const { ui, session, past } = await setup();
    session.replica.edit('topic', 'shut', { name: 'Shut', archived_at: 5 });
    session.replica.edit('task', 'k', { title: 'Read the trace', old_id: 'WRK-42', topic_id: 'shut', status: 'todo' });
    ui.open = 'a';
    flushSync();
    ui.open = 'k';
    flushSync();
    expect(document.querySelector('.task-page [aria-label="Next"]')).toBeNull();
    past.go(-1);
    flushSync();
    expect([ui.open, location.pathname]).toEqual(['a', '/t/7k3m9x2q']);
    past.go(-1);
    flushSync();
    expect([ui.open, location.pathname]).toEqual([null, '/']);
    past.go(1);
    flushSync();
    expect([ui.open, location.pathname]).toEqual(['a', '/t/7k3m9x2q']);
    press('Escape');
    expect([ui.open, location.pathname, past.at]).toEqual([null, '/', 0]);
  });

  it('gives way to the page he goes to', async () => {
    const { ui } = await setup();
    ui.open = 'a';
    flushSync();
    ui.showToday();
    flushSync();
    expect(ui.open).toBeNull();
    expect(page()).toBe('today');
  });

  it('Esc closes the panel beside the list', async () => {
    const { ui, session } = await setup();
    setOpenIn(session.replica, 'side');
    ui.open = 'a';
    flushSync();
    expect(document.querySelector('.task-panel')).not.toBeNull();
    press('Escape');
    expect(ui.open).toBeNull();
    expect(document.querySelector('.task-panel')).toBeNull();
  });

  it('puts its key in the address bar and takes it out on close', async () => {
    const { ui } = await setup();
    ui.open = 'a';
    flushSync();
    expect(location.pathname).toBe('/t/7k3m9x2q');
    ui.open = null;
    flushSync();
    expect(location.pathname).toBe('/');
  });

  it('opens from a link with the short id, however it was typed', async () => {
    const { ui } = await setup(1600, '/t/C0FFEE1I');
    flushSync();
    expect(ui.open).toBe('b');
  });

  it('opens from a /t/ link with an old id', async () => {
    const { ui } = await setup(1600, '/t/PER-7');
    flushSync();
    expect(ui.open).toBe('b');
    expect(ui.selected).toBe('b');
  });

  it('closes when the task is deleted', async () => {
    const { ui, session } = await setup();
    ui.open = 'a';
    flushSync();
    session.replica.edit('task', 'a', { deleted: true });
    flushSync();
    expect(ui.open).toBeNull();
  });
});

describe('settings', () => {
  const gear = () => document.querySelector<HTMLButtonElement>('button[aria-label="Settings"]')!;
  const shown = () => document.querySelector<HTMLElement>('main.settings');
  const marked = () => [...document.querySelectorAll('.mica-sidebar [aria-current="page"]')].map((b) => b.getAttribute('aria-label') ?? b.textContent?.trim());

  it('covers the page it opens from, and Esc goes back to it as it was', async () => {
    const { ui } = await setup();
    ui.showCalendar();
    flushSync();
    const calendar = document.querySelector('.main > main');
    gear().focus();
    gear().click();
    flushSync();
    expect(shown()).not.toBeNull();
    expect(document.activeElement).toBe(shown());
    expect(document.querySelector('.main')!.hasAttribute('inert')).toBe(true);
    expect(marked()).toEqual(['Settings']);
    press('Escape');
    await tick();
    expect(shown()).toBeNull();
    // The same page, not a new one: its scroll place and filters are still there.
    expect(document.querySelector('.main > main')).toBe(calendar);
    expect(marked()).toEqual(['Calendar']);
    expect(document.activeElement).toBe(gear());
  });

  it('goes back to the task it was opened over', async () => {
    const { ui } = await setup();
    ui.open = 'a';
    flushSync();
    const task = document.querySelector('.task-page');
    gear().click();
    flushSync();
    expect(document.querySelector('.stage > .task')!.hasAttribute('inert')).toBe(true);
    shown()!.querySelector<HTMLButtonElement>('[aria-label="Back"]')!.click();
    flushSync();
    expect(ui.open).toBe('a');
    expect(document.querySelector('.task-page')).toBe(task);
    expect(document.querySelector('.stage > .task')!.hasAttribute('inert')).toBe(false);
  });

  it('puts the side bar away until he goes back', async () => {
    const { ui, session } = await setup();
    setOpenIn(session.replica, 'side');
    ui.open = 'a';
    flushSync();
    expect(document.querySelector('.task-panel')).not.toBeNull();
    ui.settings = 'day';
    flushSync();
    expect(document.querySelector('.task-panel')).toBeNull();
    press('Escape');
    expect(document.querySelector('.task-panel')).not.toBeNull();
  });

  it("closes on the browser's Back, to the task or the page under it", async () => {
    const { ui, past } = await setup();
    ui.open = 'a';
    flushSync();
    ui.settings = 'day';
    flushSync();
    expect([location.pathname, past.at]).toEqual(['/', 2]);
    past.go(-1);
    flushSync();
    expect([ui.settings, ui.open, location.pathname]).toEqual([null, 'a', '/t/7k3m9x2q']);
    past.go(-1);
    flushSync();
    expect([ui.open, location.pathname]).toEqual([null, '/']);
    // Closed from its header or for another page, it leaves nothing to go back through.
    ui.settings = 'day';
    flushSync();
    press('Escape');
    expect(past.at).toBe(0);
    ui.settings = 'day';
    flushSync();
    ui.showToday();
    flushSync();
    expect(past.at).toBe(0);
    // Two back at once, out of both.
    ui.open = 'a';
    flushSync();
    ui.settings = 'day';
    flushSync();
    past.go(-2);
    flushSync();
    expect([ui.settings, ui.open]).toEqual([null, null]);
  });

  it('gives way to any page or task he opens', async () => {
    const { ui } = await setup();
    ui.settings = 'day';
    flushSync();
    ui.showToday();
    flushSync();
    expect([shown(), page()]).toEqual([null, 'today']);
    ui.settings = 'day';
    flushSync();
    ui.open = 'a';
    flushSync();
    expect(shown()).toBeNull();
    expect(document.querySelector('.task-page')).not.toBeNull();
    // The task behind it, too.
    ui.settings = 'day';
    flushSync();
    ui.open = 'a';
    flushSync();
    expect(shown()).toBeNull();
  });

  it('keeps the keys off the page behind it, and C still adds a card', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    flushSync();
    press('j');
    const row = ui.selected;
    expect(row).not.toBeNull();
    ui.settings = 'day';
    flushSync();
    for (const key of ['j', 'e', 's', 'Enter', 'b', '2']) press(key);
    expect([ui.selected, ui.open, ui.viewLayout, ui.settings]).toEqual([row, null, 'list', 'day']);
    expect(session.replica.tasks.get(row!)!.archived_at ?? null).toBeNull();
    expect(document.querySelector('.mica-dialog')).toBeNull();
    press('c');
    expect([ui.settings, document.querySelector('.task-page')?.getAttribute('aria-label')]).toEqual([null, 'New note']);
  });
});

describe('new-item keys', () => {
  it('N then T, S or H opens what makes one; C opens a new card', async () => {
    const { ui } = await setup();
    ui.showInbox();
    flushSync();
    press('n');
    press('h');
    expect(ui.page).toBe('habits');
    press('n');
    press('s');
    expect(ui.ask?.kind).toBe('new-space');
    ui.ask = null;
    flushSync();
    press('n');
    press('t');
    expect((ui.ask as { kind: string } | null)?.kind).toBe('new-topic');
    ui.ask = null;
    flushSync();
    press('c');
    expect(document.querySelector('.task-page')?.getAttribute('aria-label')).toBe('New note');
  });
});
