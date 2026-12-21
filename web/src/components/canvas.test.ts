// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { canvasId, cardsOn, place } from '../lib/canvas';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import TaskList from './TaskList.svelte';

async function setup(withCards = false) {
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', fakeServer().fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  const screen = new Screen(session, ui);
  const r = session.replica;
  r.edit('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  r.edit('project', 'p', { space_id: 'w', name: 'Kernels', status: 'active', position: 'a' });
  r.edit('task', 'a', { space_id: 'w', project_id: 'p', title: 'Read the CUTLASS docs', kind: 'note', description: 'Tiles **and** layouts' });
  r.edit('task', 'b', { space_id: 'w', project_id: 'p', title: 'Write a GEMM', status: 'todo' });
  ui.showSpace('w');
  ui.project = 'p';
  ui.page = 'tasks';
  ui.layout = 'canvas';
  if (withCards) place(r, { kind: 'project', id: 'p' }, 'a');
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(TaskList, { target, props: { screen } });
  flushSync();
  return { ui, target, comp, r };
}

const text = (el: Element | null) => el?.textContent ?? '';

describe('canvas layout', () => {
  it('starts empty with the project’s work at the side, and places it', async () => {
    const { target, comp, r } = await setup();
    expect(text(target)).toContain('Nothing on the canvas yet');
    const tray = target.querySelector('.tray')!;
    expect(text(tray)).toContain('Read the CUTLASS docs');
    expect(text(tray)).toContain('Write a GEMM');
    // The Tasks and Notes switch goes: a canvas holds both.
    expect(target.querySelector('[aria-label="Show"]')).toBeNull();

    const place = [...target.querySelectorAll('button')].find((b) => text(b).trim() === 'Place all')!;
    place.click();
    flushSync();
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toEqual(['a', 'b']);
    expect(target.querySelector('.tray')).toBeNull();
    expect(target.querySelectorAll('.mica-canvas-item').length).toBe(2);
    unmount(comp);
  });

  it('shows a note’s first lines on its card', async () => {
    const { target, comp } = await setup(true);
    const card = target.querySelector('.mica-canvas-item')!;
    expect(text(card)).toContain('Read the CUTLASS docs');
    expect(text(card)).toContain('Tiles and layouts');
    unmount(comp);
  });

  it('opens the list instead on a page with no canvas', async () => {
    const { ui, target, comp } = await setup();
    ui.project = null;
    flushSync();
    expect(target.querySelector('.mica-canvas-surface')).toBeNull();
    unmount(comp);
  });

  it('takes the selected cards off with Delete, and puts them back on Undo', async () => {
    const { ui, target, comp, r } = await setup(true);
    const item = target.querySelector<HTMLElement>('.mica-canvas-item')!;
    item.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
    item.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0 }));
    item.click();
    flushSync();
    expect(ui.selected).toBe('a');
    item.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    flushSync();
    expect(cardsOn(r, canvasId('p'))).toEqual([]);
    expect(ui.toast?.text).toMatch(/^Took WRK-.* off the canvas$/);
    ui.toast!.undo!();
    flushSync();
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toEqual(['a']);
    unmount(comp);
  });
});
