// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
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
    const put = (entity: 'space' | 'task' | 'checkitem', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
    put('task', 'i1', { space_id: 'w', title: 'Fix flaky test', priority: 1, number: 45 });
    put('task', 'i2', { space_id: 'w', title: 'Done thing', priority: 2, status: 'done', number: 46 });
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
      'Urgent',
      'High',
      'Medium',
      'Low',
      'No priority',
    ]);
    expect(target.textContent).toContain('Fix flaky test');
    expect(target.textContent).not.toContain('Done thing');
    expect(screen.order).toEqual(['i1']);

    const card = target.querySelector<HTMLElement>('[data-card="i1"]')!;
    expect(card.querySelector('[aria-label="Checklist 1 of 1 done"]')?.parentElement?.textContent?.trim()).toBe('1/1');
    expect(card.classList.contains('mica-reveal-scope')).toBe(true);
    card.querySelector<HTMLButtonElement>('[aria-label="Timer for WRK-45"]')!.click();
    flushSync();
    expect(screen.running?.task_id).toBe('i1');
    expect(ui.open).toBeNull();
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
    const put = (entity: 'space' | 'project', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
    put('project', 'wm', { space_id: 'w', name: 'WM', position: 'a' });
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
    ui.showProject('wm');
    const screen = new Screen(session, ui);
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(Board, { target, props: { screen } });
    flushSync();

    target.querySelector<HTMLButtonElement>('button[aria-label="New task in Todo"]')!.click();
    expect(ui.addTo).toEqual({ status: 'todo' });
    expect(ui.adding).toBe('');

    ui.adding = null;
    const backlog = target.querySelectorAll('section')[0]!;
    const add = [...backlog.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'New task')!;
    add.click();
    expect(ui.addTo).toEqual({ status: 'backlog' });
    unmount(comp);
  });

  it('carries subtasks inside the parent card, to tick there', async () => {
    const server = fakeServer();
    let t = 1000;
    const put = (entity: 'space' | 'task', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
    put('task', 'p', { space_id: 'w', title: 'Profile the decoder', status: 'todo', number: 4 });
    put('task', 'k1', { space_id: 'w', title: 'Capture a trace', status: 'in_progress', parent_id: 'p', number: 5 });
    put('task', 'k2', { space_id: 'w', title: 'Write it up', status: 'done', parent_id: 'p', number: 6 });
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
    expect(bar.getAttribute('aria-label')).toBe('Subtasks of WRK-4: 1 of 2 done');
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
    expect(target.querySelector('[data-card="k1"] .mica-parent-line')!.textContent).toContain('WRK-4');
    screen.filter({});

    ui.subtasks = 'separate';
    session.replica.edit('task', 'k1', { status: 'todo' });
    flushSync();
    const line = target.querySelector<HTMLButtonElement>('[data-card="k1"] .mica-parent-line')!;
    expect(line.textContent).toContain('WRK-4');
    line.click();
    expect(ui.open).toBe('p');
    unmount(comp);
  });
});
