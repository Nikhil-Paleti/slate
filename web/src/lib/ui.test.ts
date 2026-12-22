import { describe, expect, it } from 'vitest';
import { Ui } from './ui.svelte';

describe('Ui.create', () => {
  it('asks for a new topic over the page showing, in the area it shows', () => {
    const ui = new Ui(null);
    ui.create('project');
    expect([ui.page, ui.ask]).toEqual(['tasks', { kind: 'new-topic', area: null }]);
    ui.showInterest('home');
    ui.create('project');
    expect([ui.page, ui.ask]).toEqual(['interest', { kind: 'new-topic', area: 'home' }]);
  });

  it('opens the habits page and asks it for a new habit', () => {
    const ui = new Ui(null);
    ui.create('habit');
    expect(ui.page).toBe('habits');
    expect(ui.creating).toBe('habit');
  });
});

describe('Ui.say', () => {
  it('shows a mica toast, with Undo for eight seconds when it can be undone', async () => {
    const { toasts, dismiss } = await import('mica');
    const ui = new Ui(null);
    let undone = false;
    ui.say('Deleted WRK-41', () => (undone = true));
    const shown = toasts.at(-1)!;
    expect([shown.text, shown.duration, shown.action?.label]).toEqual(['Deleted WRK-41', 8000, 'Undo']);
    shown.action!.run();
    expect(undone).toBe(true);
    dismiss(shown.id);
  });
});

describe('Ui.layout', () => {
  it('opens topic pages on the canvas and keeps the views’ own layout apart', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    const ui = new Ui(storage);
    expect(ui.layout).toBe('list');
    ui.showProject('p');
    expect(ui.layout).toBe('canvas');
    ui.layout = 'board';
    ui.save();
    ui.showView('inbox');
    expect(ui.layout).toBe('list');
    const again = new Ui(storage);
    again.showProject('p');
    expect(again.layout).toBe('board');
  });
});

describe('Ui.open', () => {
  it('goes back through the tasks it was opened from, then closes', () => {
    const ui = new Ui(null);
    ui.open = 'parent';
    ui.open = 'child';
    ui.open = 'linked';
    ui.back();
    expect(ui.open).toBe('child');
    ui.back();
    expect(ui.open).toBe('parent');
    ui.back();
    expect(ui.open).toBeNull();
  });

  it('steps to a neighbour without adding to the way back', () => {
    const ui = new Ui(null);
    ui.open = 'a';
    ui.step('b');
    expect([ui.open, ui.selected, ui.depth]).toEqual(['b', 'b', 1]);
    ui.back();
    expect(ui.open).toBeNull();
  });

  it('goes back several tasks at once, with what closed it', () => {
    const ui = new Ui(null);
    ui.open = 'a';
    ui.open = 'b';
    ui.open = 'c';
    const moves: string[] = [];
    ui.move = (how, task, change) => (moves.push(`${how} ${task}`), change());
    let gone = false;
    ui.back(() => (gone = true), 2);
    expect([ui.open, ui.depth, gone]).toEqual(['a', 1, true]);
    ui.step('b', -1);
    ui.show(null);
    expect(moves).toEqual(['out c', 'previous b']);
  });

  it('forgets the way back once closed', () => {
    const ui = new Ui(null);
    ui.open = 'parent';
    ui.open = 'child';
    ui.open = null;
    ui.open = 'other';
    ui.back();
    expect(ui.open).toBeNull();
  });

  it('closes on the way to any page only while it covers the page', () => {
    const ui = new Ui(null);
    ui.open = 'a';
    ui.showToday();
    expect(ui.open).toBe('a');
    ui.covered = true;
    ui.showToday();
    expect(ui.open).toBeNull();
  });
});

describe('Ui on reopening', () => {
  it('keeps a topic only on the tasks page', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    store.set('slate.ui', JSON.stringify({ page: 'projects', project: 'p' }));
    expect(new Ui(storage).project).toBeNull();
    store.set('slate.ui', JSON.stringify({ page: 'tasks', project: 'p' }));
    expect(new Ui(storage).project).toBe('p');
  });

  it('opens the Inbox when the saved view no longer exists', () => {
    const storage = { getItem: () => JSON.stringify({ page: 'tasks', view: 'all' }), setItem: () => {} };
    expect(new Ui(storage).view).toBe('inbox');
  });
});
