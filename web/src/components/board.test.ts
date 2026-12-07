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
    const put = (entity: 'space' | 'issue' | 'checkitem', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
    };
    put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
    put('issue', 'i1', { space_id: 'w', title: 'Fix flaky test', priority: 1, number: 45 });
    put('issue', 'i2', { space_id: 'w', title: 'Done thing', priority: 2, status: 'done', number: 46 });
    put('checkitem', 'k1', { issue_id: 'i1', text: 'Repro', done: true, position: 'i' });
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
    card.dispatchEvent(new PointerEvent('pointerdown', { button: 0, pointerType: 'mouse', bubbles: true }));
    window.dispatchEvent(new PointerEvent('pointerup', { button: 0 }));
    expect(ui.open).toBe('i1');
    expect(card.dataset.issue).toBe('i1');

    // Shift and an arrow on the focused card moves it, and keeps it selected.
    ui.selected = null;
    card.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', shiftKey: true, bubbles: true }));
    expect(session.replica.issues.get('i1')!.priority).toBe(2);
    expect(ui.selected).toBe('i1');
    unmount(comp);
  });

  it("adds an issue from a column's + or an empty column", async () => {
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

    target.querySelector<HTMLButtonElement>('button[aria-label="New issue in Todo"]')!.click();
    expect(ui.addTo).toEqual({ status: 'todo' });
    expect(ui.adding).toBe('');

    ui.adding = null;
    const backlog = target.querySelectorAll('section')[0]!;
    const add = [...backlog.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'New issue')!;
    add.click();
    expect(ui.addTo).toEqual({ status: 'backlog' });
    unmount(comp);
  });
});
