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

describe('the highlight', () => {
  const lit = () => [...document.querySelectorAll('.main [data-task] [aria-current]')].map((b) => b.closest<HTMLElement>('[data-task]')!.dataset.task);
  const click = (id: string) => {
    document.querySelector<HTMLElement>(`.main [data-task="${id}"] .open`)!.click();
    flushSync();
  };

  /** The Inbox, with its second task clicked and closed again. */
  async function closed(openIn: 'page' | 'side') {
    const it = await setup();
    setOpenIn(it.session.replica, openIn);
    it.ui.showInbox();
    flushSync();
    click('b');
    expect(it.ui.open).toBe('b');
    return it;
  }

  for (const openIn of ['page', 'side'] as const) {
    it(`is off a task clicked and closed, opened in the ${openIn}, and J goes on from there`, async () => {
      const { ui, session } = await closed(openIn);
      if (openIn === 'side') expect(lit()).toEqual(['b']);
      press('Escape');
      await vi.waitFor(() => expect(ui.open).toBeNull());
      flushSync();
      expect(lit()).toEqual([]);
      // Nothing shows as picked, so no key acts on it.
      for (const key of ['e', 's', 'p', 'm', 'Enter', 'ArrowLeft', 'ArrowRight']) press(key);
      expect(session.replica.tasks.get('b')!.archived_at ?? null).toBeNull();
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect([ui.open, ui.moving]).toEqual([null, false]);
      press('j');
      expect(lit()).toEqual(['c']);
      press('e');
      expect(session.replica.tasks.get('c')!.archived_at).not.toBeNull();
      expect(lit()).toEqual(['b']);
      await toastSettled();
    });
  }

  it('stays on a task opened and closed with the keyboard, until another is clicked', async () => {
    const { ui } = await closed('side');
    press('Escape');
    press('k');
    press('Enter');
    expect(ui.open).toBe('a');
    press('Escape');
    expect(lit()).toEqual(['a']);
    click('c');
    press('Escape');
    expect(lit()).toEqual([]);
  });

  it('is on the task J went to inside an open one, not one the Next button did', async () => {
    const { ui } = await closed('page');
    press('j');
    await vi.waitFor(() => expect(ui.open).toBe('c'));
    ui.show(null);
    flushSync();
    expect(lit()).toEqual(['c']);
    click('a');
    await vi.waitFor(() => expect(document.querySelector('button[aria-label="Next"]')).not.toBeNull());
    document.querySelector<HTMLElement>('button[aria-label="Next"]')!.click();
    await vi.waitFor(() => expect(ui.open).toBe('b'));
    ui.show(null);
    flushSync();
    expect(lit()).toEqual([]);
  });

  it('is off on another page, where keys leave the task alone', async () => {
    const { ui } = await setup();
    ui.showInbox();
    flushSync();
    press('j');
    expect(lit()).toHaveLength(1);
    ui.showTopic('p');
    ui.showAs('list');
    flushSync();
    expect(document.querySelectorAll('.main [data-task]')).toHaveLength(3);
    expect(lit()).toEqual([]);
  });

  it('is off a clicked card on the board, which Shift and the arrows then leave where it is', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    ui.showAs('board');
    ui.selected = 'a';
    flushSync();
    expect(document.querySelector('.mica-board-card.selected')).toBeNull();
    const place = () => session.replica.tasks.get('a')!.position;
    const was = place();
    press('ArrowDown', { shiftKey: true });
    expect(place()).toBe(was);
    ui.highlight('a');
    flushSync();
    expect(document.querySelector('.mica-board-card.selected')).not.toBeNull();
    press('ArrowDown', { shiftKey: true });
    expect(place()).not.toBe(was);
  });

  it('is not needed on a canvas, which marks its own card: keys act on the one clicked', async () => {
    const { ui } = await setup();
    ui.showTopic('p');
    ui.showAs('canvas');
    ui.selected = 'a';
    flushSync();
    press('m');
    expect(ui.moving).toBe(true);
    ui.moving = false;
    // Off the canvas, nothing marks it.
    press('l');
    expect(lit()).toEqual([]);
    press('m');
    expect(ui.moving).toBe(false);
  });
});

describe('on a canvas, once a card is let go', () => {
  const card = (id: string) => document.querySelector<HTMLElement>(`.mica-canvas-item[data-id="${id}"]`)!;
  const click = (id: string, shiftKey = false) => {
    card(id).dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey }));
    flushSync();
  };
  const marked = () => [...document.querySelectorAll<HTMLElement>('.mica-canvas-item.selected')].map((el) => el.dataset.id);
  const key = (on: Element, name: string) => {
    on.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
    flushSync();
  };
  const clickGround = () => {
    const ground = document.querySelector('.mica-canvas-surface')!;
    for (const type of ['pointerdown', 'pointerup']) {
      ground.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: 5, clientY: 5 }));
    }
    flushSync();
  };
  const onCanvas = async () => {
    const app = await setup();
    app.ui.showTopic('p');
    app.ui.showAs('canvas');
    flushSync();
    return app;
  };

  it.each<[string, () => void]>([
    ['a click on the ground', clickGround],
    ['Shift and a click on the card', () => click('a', true)],
    ['Escape on the card', () => key(card('a'), 'Escape')],
    ['Escape elsewhere', () => press('Escape')],
    ['picking more cards, then none', () => (click('b', true), click('c', true), clickGround())],
    ['picking more cards, then letting go of each', () => (click('b', true), click('a', true), click('b', true))],
  ])('no key acts on it: %s', async (_how, letGo) => {
    const { ui, session } = await onCanvas();
    click('a');
    expect(marked()).toEqual(['a']);
    letGo();
    expect(marked()).toEqual([]);
    // Wherever the keyboard is: on the card still, or off the canvas.
    for (const on of [card('a'), document.body]) {
      for (const name of ['s', 'p', 'm', 'e']) key(on, name);
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect(ui.moving).toBe(false);
    }
    for (const id of ['a', 'b', 'c']) expect(session.replica.tasks.get(id)!.archived_at ?? null).toBeNull();
  });

  it('keys leave it alone while others are still picked', async () => {
    const { ui } = await onCanvas();
    click('a');
    click('b', true);
    click('c', true);
    click('a', true);
    expect(marked()).toEqual(['b', 'c']);
    expect(ui.highlighted).not.toBe('a');
  });

  it('keys act on the next card picked', async () => {
    const { session } = await onCanvas();
    click('a');
    clickGround();
    click('b');
    press('e');
    expect(session.replica.tasks.get('b')!.archived_at).not.toBeNull();
    expect(session.replica.tasks.get('a')!.archived_at ?? null).toBeNull();
    await toastSettled();
  });

  it('a card picked elsewhere, like one just made beside it, takes its place', async () => {
    const { ui } = await onCanvas();
    click('a');
    ui.selected = 'b';
    flushSync();
    expect(marked()).toEqual(['b']);
    press('m');
    expect(ui.moving).toBe(true);
  });

  it('J on the list goes on from a card still picked', async () => {
    const { ui } = await onCanvas();
    click('a');
    press('l');
    press('j');
    expect(ui.selected).toBe('b');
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
    ui.highlight('a');
    ui.showHabits();
    flushSync();
    press('e');
    expect(session.replica.tasks.get('a')!.archived_at ?? null).toBeNull();
  });
});

describe('S, P and M', () => {
  const picker = (title: string) =>
    [...document.querySelectorAll('[role="dialog"]')].some((d) => d.textContent?.includes(title));

  it('act on the row the keyboard is on', async () => {
    const { ui } = await setup();
    ui.showInbox();
    ui.highlight('a');
    flushSync();
    press('s');
    expect(picker('Status')).toBe(true);
  });

  it('S asks for an estimate and a day where the status needs them, and P leaves a note alone', async () => {
    const { ui, session } = await setup();
    ui.showInbox();
    ui.highlight('a');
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
      ui.highlight('a');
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
