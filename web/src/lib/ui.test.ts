import { describe, expect, it } from 'vitest';
import { Ui } from './ui.svelte';

describe('Ui.create', () => {
  it('opens the projects page and asks it for a new project', () => {
    const ui = new Ui(null);
    ui.create('project');
    expect(ui.page).toBe('projects');
    expect(ui.tab).toBe('projects');
    expect(ui.creating).toBe('project');
  });

  it('opens the habits page and asks it for a new habit', () => {
    const ui = new Ui(null);
    ui.create('habit');
    expect(ui.page).toBe('habits');
    expect(ui.creating).toBe('habit');
  });
});
