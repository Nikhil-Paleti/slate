import { describe, expect, it } from 'vitest';
import { Ui } from './ui.svelte';

describe('Ui.create', () => {
  it('opens the projects page under the phone Interests tab and asks it for a new project', () => {
    const ui = new Ui(null);
    ui.create('project');
    expect(ui.page).toBe('projects');
    expect(ui.tab).toBe('interests');
    expect(ui.creating).toBe('project');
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
  it('opens project pages on the canvas and keeps the views’ own layout apart', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    const ui = new Ui(storage);
    expect(ui.layout).toBe('list');
    ui.showProject('p');
    expect(ui.layout).toBe('canvas');
    ui.layout = 'board';
    ui.save();
    ui.showView('all');
    expect(ui.layout).toBe('list');
    const again = new Ui(storage);
    again.showProject('p');
    expect(again.layout).toBe('board');
  });
});

describe('Ui on reopening', () => {
  it('keeps a project only on the tasks page', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    store.set('slate.ui', JSON.stringify({ page: 'projects', project: 'p' }));
    expect(new Ui(storage).project).toBeNull();
    store.set('slate.ui', JSON.stringify({ page: 'tasks', project: 'p' }));
    expect(new Ui(storage).project).toBe('p');
  });

  it('opens All tasks when the saved view no longer exists', () => {
    const storage = { getItem: () => JSON.stringify({ page: 'tasks', view: 'agents' }), setItem: () => {} };
    expect(new Ui(storage).view).toBe('all');
  });
});
