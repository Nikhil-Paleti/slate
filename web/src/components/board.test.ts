// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { addLink } from '../lib/links';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Board from './Board.svelte';

describe('board', () => {
  it('draws a column per priority and opens a card on click', async () => {
    const server = fakeServer();
    let t = 1000;
    const put = (entity: 'task' | 'checkitem', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('task', 'i1', { title: 'Fix flaky test', priority: 1, old_id: 'WRK-45', status: 'todo' });
    put('task', 'n1', { title: 'Which tap fits', status: null, description: '## Half inch\n\nThe old one was too wide.', due: '2020-01-01' });
    put('task', 'i2', { title: 'Done thing', priority: 2, status: 'done', old_id: 'WRK-46' });
    put('checkitem', 'k1', { task_id: 'i1', text: 'Repro', done: true, position: 'i' });
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', server.fetch),
      openStream: null,
      navigate: () => {},
    });
    await session.open();
    const ui = new Ui(localStorage);
    ui.layout = 'board';
    ui.groupBy = 'priority';
    const screen = new Screen(session, ui);
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(Board, { target, props: { screen } });
    flushSync();

    expect([...target.querySelectorAll('section h3')].map((h) => h.textContent?.replace(/[\d!]/g, '').trim())).toEqual([
      'Notes',
      'Urgent',
      'High',
      'Medium',
      'Low',
      'No priority',
    ]);
    expect(target.textContent).toContain('Fix flaky test');
    expect(target.textContent).not.toContain('Done thing');
    expect(screen.order).toEqual(['n1', 'i1']);
    // A note shows how it starts, and nothing a task has.
    const note = target.querySelector<HTMLElement>('[data-card="n1"]')!;
    expect(note.querySelector('.about')?.textContent).toBe('Half inch');
    expect(note.querySelector('.due, .mica-status-icon')).toBeNull();

    const card = target.querySelector<HTMLElement>('[data-card="i1"]')!;
    expect(card.querySelector('[aria-label="Checklist 1 of 1 done"]')?.parentElement?.textContent?.trim()).toBe('1/1');
    expect(card.classList.contains('mica-reveal-scope')).toBe(true);
    // The column is its priority, so the card shows its status.
    expect(card.querySelector('.top .mica-status-icon')).not.toBeNull();
    expect(card.querySelector('.top .mica-priority-icon')).toBeNull();
    expect(card.querySelector('[aria-label^="Timer"]')).toBeNull();
    card.click();
    expect(ui.open).toBe('i1');
    expect(card.dataset.task).toBe('i1');

    // Shift and an arrow on the focused card moves it, and keeps it selected.
    ui.selected = null;
    card.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', shiftKey: true, bubbles: true }));
    expect(session.replica.tasks.get('i1')!.priority).toBe(2);
    expect(ui.selected).toBe('i1');
    unmount(comp);
  });

  it("adds a task from a column's + or an empty column", async () => {
    const server = fakeServer();
    let t = 1000;
    const put = (entity: 'topic', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('topic', 'wm', { name: 'WM', position: 'a' });
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', server.fetch),
      openStream: null,
      navigate: () => {},
    });
    await session.open();
    const ui = new Ui(localStorage);
    ui.layout = 'board';
    ui.groupBy = 'status';
    ui.showTopic('wm');
    const screen = new Screen(session, ui);
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(Board, { target, props: { screen } });
    flushSync();

    target.querySelector<HTMLButtonElement>('button[aria-label="New card in Todo"]')!.click();
    expect(ui.addTo).toEqual({ status: 'todo' });
    expect(ui.adding).toBe('');

    ui.adding = null;
    const backlog = target.querySelectorAll('section')[1]!;
    const add = [...backlog.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'New card')!;
    add.click();
    expect(ui.addTo).toEqual({ status: 'backlog' });
    unmount(comp);
  });

  it('says on a card what blocks it, and how many of its related tasks are done', async () => {
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', fakeServer().fetch),
      openStream: null,
      navigate: () => {},
    });
    await session.open();
    const r = session.replica;
    for (const [id, status] of [['a', 'todo'], ['b', 'todo'], ['c', 'done'], ['d', 'in_progress']] as const) r.edit('task', id, { title: id, status });
    addLink(r, 'a', 'b', 'relates');
    addLink(r, 'a', 'c', 'relates');
    addLink(r, 'd', 'a', 'blocks');
    const ui = new Ui(localStorage);
    ui.layout = 'board';
    ui.groupBy = 'status';
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(Board, { target, props: { screen: new Screen(session, ui) } });
    flushSync();

    const card = target.querySelector<HTMLElement>('[data-card="a"]')!;
    expect(card.querySelector('[aria-label="Related tasks: 1 of 2 done"]')).not.toBeNull();
    const line = card.querySelector<HTMLElement>('.mica-parent-line')!;
    expect(line.textContent?.trim()).toBe('Blocked by d');
    line.click();
    expect(ui.open).toBe('d');
    unmount(comp);
    target.remove();
  });

  it('carries subtasks inside the parent card, to tick there', async () => {
    const server = fakeServer();
    let t = 1000;
    const put = (entity: 'task', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('task', 'p', { title: 'Profile the decoder', status: 'todo', old_id: 'WRK-4' });
    put('task', 'k1', { title: 'Capture a trace', status: 'in_progress', parent_id: 'p', old_id: 'WRK-5' });
    put('task', 'k2', { title: 'Write it up', status: 'done', parent_id: 'p', old_id: 'WRK-6' });
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', server.fetch),
      openStream: null,
      navigate: () => {},
    });
    await session.open();
    const ui = new Ui(localStorage);
    ui.layout = 'board';
    ui.groupBy = 'status';
    const screen = new Screen(session, ui);
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(Board, { target, props: { screen } });
    flushSync();

    expect(target.querySelector('[data-card="k1"]')).toBeNull();
    const card = target.querySelector<HTMLElement>('[data-card="p"]')!;
    const bar = card.querySelector<HTMLButtonElement>('[aria-expanded]')!;
    // By status, it shows its priority.
    expect(card.querySelector('.top .mica-priority-icon')).not.toBeNull();
    expect(card.querySelector('.top .mica-status-icon')).toBeNull();
    expect(bar.getAttribute('aria-label')).toBe('Subtasks of Profile the decoder: 1 of 2 done');
    bar.click();
    flushSync();
    const tick = card.querySelector<HTMLButtonElement>('[role="checkbox"][aria-label="Done: Capture a trace"]')!;
    tick.click();
    flushSync();
    expect(session.replica.tasks.get('k1')!.status).toBe('done');
    expect(ui.open).toBeNull();
    // Still in the card, to untick. With a Done column on the board it goes there, naming its parent.
    expect(card.querySelectorAll('[role="checkbox"]')).toHaveLength(2);
    screen.filter({ status: ['todo', 'done'] });
    flushSync();
    expect(card.querySelectorAll('[role="checkbox"]')).toHaveLength(0);
    expect(target.querySelector('[data-card="k1"] .mica-parent-line')!.textContent).toContain('Profile the decoder');
    screen.filter({});

    ui.subtasks = 'separate';
    session.replica.edit('task', 'k1', { status: 'todo' });
    flushSync();
    const line = target.querySelector<HTMLButtonElement>('[data-card="k1"] .mica-parent-line')!;
    expect(line.textContent).toContain('Profile the decoder');
    line.click();
    expect(ui.open).toBe('p');
    unmount(comp);
  });
});
