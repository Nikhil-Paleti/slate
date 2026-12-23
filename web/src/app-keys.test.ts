// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from './App.svelte';
import { Api } from './lib/api';
import { MemoryStore } from './lib/persist';
import { planning } from './lib/planning.svelte';
import { Session } from './lib/session.svelte';
import { setOpenIn } from './lib/settings';
import { fakePast } from './lib/test/fake-past';
import { fakeServer } from './lib/test/fake-server';
import { toastSettled } from './lib/test/toast';
import { Ui } from './lib/ui.svelte';

let comp: ReturnType<typeof mount> | null = null;

const view = window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } };

/** The whole app on a 1600px screen (the panel sits beside the list), with three tasks. */
async function setup() {
  view.happyDOM.setViewport({ width: 1600, height: 900 });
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
  r.edit('topic', 'p', { name: 'Sweep', position: 'a' });
  r.edit('task', 'a', { title: 'First', old_id: 'WRK-1', topic_id: 'p', position: 'a', status: 'todo' });
  r.edit('task', 'b', { title: 'Second', old_id: 'WRK-2', topic_id: 'p', position: 'b', status: 'todo' });
  r.edit('task', 'c', { title: 'Third', old_id: 'WRK-3', topic_id: 'p', position: 'c', status: 'todo' });
  const ui = new Ui(localStorage);
  const target = document.createElement('div');
  document.body.append(target);
  comp = mount(App, { target, props: { session, ui, past: fakePast() } });
  flushSync();
  return { ui, session };
}

/** A key pressed on the page, outside any panel or field. */
function press(key: string, opts: KeyboardEventInit = {}) {
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...opts }));
  flushSync();
}

afterEach(() => {
  // Unmounted here, so a failed test leaves no app running into the next.
  if (comp) unmount(comp);
  comp = null;
  view.happyDOM.setViewport({ width: 1024, height: 768 });
  document.body.innerHTML = '';
  localStorage.clear();
  // An open task puts itself in the address bar; the next app would open it.
  history.replaceState(null, '', '/');
});

describe('list keys', () => {
  it('J, K and Enter move through and open the tasks on the list', async () => {
    const { ui } = await setup();
    ui.showInbox();
    flushSync();
    press('j');
    expect(ui.selected).not.toBeNull();
    const first = ui.selected;
    press('j');
    expect(ui.selected).not.toBe(first);
    press('k');
    expect(ui.selected).toBe(first);
    press('Enter');
    expect(ui.open).toBe(first);
  });

  for (const [page, show] of [
    ['Calendar', (ui: Ui) => ui.showCalendar()],
    ['Today', (ui: Ui) => ui.showToday()],
    ['Upcoming', (ui: Ui) => ui.showUpcoming()],
    ['Habits', (ui: Ui) => ui.showHabits()],
    ['Spaces', (ui: Ui) => ui.showSpaces()],
    ['Archive', (ui: Ui) => ui.showArchive()],
  ] as const) {
    it(`leaves J, K, Enter, L and B alone on ${page}, where no task list shows`, async () => {
      const { ui } = await setup();
      ui.selected = 'a';
      show(ui);
      flushSync();
      for (const key of ['j', 'ArrowDown', 'k', 'ArrowUp']) press(key);
      expect(ui.selected).toBe('a');
      press('Enter');
      expect(ui.open).toBeNull();
      press('b');
      press('l');
      expect(ui.viewLayout).toBe('list');
    });
  }

  it('keeps an open panel on its task when J is pressed on the Calendar', async () => {
    const { ui, session } = await setup();
    setOpenIn(session.replica, 'side');
    ui.showCalendar();
    ui.selected = 'a';
    ui.open = 'a';
    flushSync();
    press('j');
    expect(ui.open).toBe('a');
    expect(ui.selected).toBe('a');
  });

  it('switch a topic between its views with L, B and V', async () => {
    const { ui } = await setup();
    ui.showTopic('p');
    for (const [key, layout] of [['b', 'board'], ['v', 'canvas'], ['l', 'list']] as const) {
      press(key);
      expect(ui.view).toBe(layout);
    }
  });

  it('work on a space’s page too', async () => {
    const { ui, session } = await setup();
    const space = session.replica.create('space', { name: 'Home', state: 'active', deleted: false, position: 'a' });
    session.replica.edit('task', 'a', { space_id: space, topic_id: null });
    ui.showSpace(space);
    ui.pageTab = 'board';
    flushSync();
    press('l');
    expect(ui.view).toBe('list');
    press('j');
    expect(ui.selected).toBe('a');
    press('v');
    expect(ui.view).toBe('canvas');
  });
});

describe('E', () => {
  it('archives the selected row and moves on to the next one', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    flushSync();
    press('j');
    const first = ui.selected!;
    press('j');
    const second = ui.selected!;
    press('k');
    press('e');
    expect(session.replica.tasks.get(first)!.archived_at).not.toBeNull();
    expect(ui.selected).toBe(second);
    expect(document.querySelector(`.main [data-task="${first}"]`)).toBeNull();
    await toastSettled();
  });

  it('archives the open task and closes it', async () => {
    const { ui, session } = await setup();
    ui.open = 'a';
    flushSync();
    press('e');
    expect(session.replica.tasks.get('a')!.archived_at).not.toBeNull();
    expect(ui.open).toBeNull();
    await toastSettled();
  });

  it('leaves a row picked on another page alone', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    ui.selected = 'a';
    ui.showHabits();
    flushSync();
    press('e');
    expect(session.replica.tasks.get('a')!.archived_at ?? null).toBeNull();
  });
});

describe('S, P and M', () => {
  const picker = (title: string) =>
    [...document.querySelectorAll('[role="dialog"]')].some((d) => d.textContent?.includes(title));

  it('act on the row selected on the page showing', async () => {
    const { ui } = await setup();
    ui.showInbox();
    ui.selected = 'a';
    flushSync();
    press('s');
    expect(picker('Status')).toBe(true);
  });

  it('S asks for an estimate and a day where the status needs them, and P leaves a note alone', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    ui.selected = 'a';
    flushSync();
    const pick = (label: string) => {
      press('s');
      const rows = [...document.querySelectorAll<HTMLElement>('[role="dialog"] button')];
      rows.find((b) => b.textContent?.includes(label))!.click();
      flushSync();
    };
    pick('In progress');
    expect(picker('Plan it')).toBe(true);
    expect(session.replica.tasks.get('a')!.status).toBe('todo');
    [...document.querySelectorAll<HTMLElement>('[role="dialog"] button')].find((b) => b.textContent?.trim() === 'Cancel')!.click();
    await vi.waitFor(() => expect(planning.asked).toBeNull());

    // Done on an unplanned task asks for nothing.
    pick('Done');
    expect(session.replica.tasks.get('a')!.status).toBe('done');
    press('s');
    expect(picker('No status')).toBe(true);
    document.querySelector('[role="dialog"]')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());

    session.replica.edit('task', 'a', { status: null });
    flushSync();
    press('p');
    expect(picker('Priority')).toBe(false);
  });

  for (const [page, show] of [
    ['Habits', (ui: Ui) => ui.showHabits()],
    ['Spaces', (ui: Ui) => ui.showSpaces()],
    ['Calendar', (ui: Ui) => ui.showCalendar()],
  ] as const) {
    it(`leave a row selected on another page alone on ${page}`, async () => {
      const { ui } = await setup();
      ui.showInbox();
      ui.selected = 'a';
      show(ui);
      flushSync();
      for (const key of ['s', 'p', 'm']) press(key);
      expect(picker('Status') || picker('Priority') || picker('Move')).toBe(false);
      expect(ui.moving).toBe(false);
    });
  }

  it('T starts no timer: slate has none', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    ui.selected = 'a';
    flushSync();
    press('t');
    expect(session.replica.timeentries.size).toBe(0);
  });

  it('act on the open task on any page', async () => {
    const { ui } = await setup();
    ui.showHabits();
    ui.open = 'a';
    flushSync();
    press('p');
    expect(picker('Priority')).toBe(true);
  });
});
