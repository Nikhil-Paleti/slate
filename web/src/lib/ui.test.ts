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
