// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { CARD, LINKED_GAP, canvasId, cardsOn, place } from '../lib/canvas';
import { linksOf } from '../lib/links';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import QuickAdd from './QuickAdd.svelte';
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
  return { ui, target, comp, r, screen };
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

  it('makes a linked note beside a note with Tab, and Undo takes it all back', async () => {
    const { ui, target, comp, r, screen } = await setup(true);
    const item = target.querySelector<HTMLElement>('.mica-canvas-item')!;
    item.click();
    flushSync();
    item.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }));
    flushSync();
    expect(ui.adding).toBe('');
    expect(ui.addTo?.beside).toEqual({ home: { kind: 'project', id: 'p' }, id: 'a' });
    expect(ui.addingNote).toBe(true);

    const box = document.createElement('div');
    document.body.append(box);
    const add = mount(QuickAdd, { target: box, props: { screen } });
    flushSync();
    expect(box.ownerDocument.body.textContent).toContain('linked to Read the CUTLASS docs');
    const label = [...document.querySelectorAll('label')].find((l) => l.textContent?.trim() === 'Title')!;
    const title = document.getElementById(label.htmlFor) as HTMLInputElement;
    title.value = 'Swizzles';
    title.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    title.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    flushSync();

    const made = [...r.tasks.values()].find((t) => t.title === 'Swizzles')!;
    expect(made).toMatchObject({ kind: 'note', project_id: 'p' });
    const on = cardsOn(r, canvasId('p'));
    expect(on.find((c) => c.task.id === made.id)?.rect).toMatchObject({ x: CARD.w + LINKED_GAP, y: 0 });
    expect(linksOf(r.links.values(), r.tasks, 'a').map((l) => l.other.id)).toEqual([made.id]);
    expect(ui.selected).toBe(made.id);

    ui.toast!.undo!();
    flushSync();
    expect(r.tasks.get(made.id)?.deleted).toBe(true);
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toEqual(['a']);
    expect(linksOf(r.links.values(), r.tasks, 'a')).toEqual([]);
    unmount(add);
    unmount(comp);
  });

  it('draws a line between linked cards, links two with L, and removes a line with Delete', async () => {
    const { ui, target, comp, r } = await setup(true);
    place(r, { kind: 'project', id: 'p' }, 'b');
    flushSync();
    expect(target.querySelectorAll('.mica-canvas-connector').length).toBe(0);

    // L on a card, the arrow to the other, Enter: a link that relates them.
    const item = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"], .mica-canvas-item')!;
    item.click();
    flushSync();
    const keydown = (key: string) => {
      item.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
      flushSync();
    };
    keydown('l');
    keydown('ArrowRight');
    keydown('Enter');
    const links = linksOf(r.links.values(), r.tasks, 'a');
    expect(links.map((l) => [l.role, l.other.id])).toEqual([['relates', 'b']]);
    expect(target.querySelectorAll('.mica-canvas-connector').length).toBe(1);

    // The new line is picked; Delete removes the link, and Undo brings it back.
    expect(ui.selected).not.toBe(links[0]!.link.id);
    target.querySelector('.mica-canvas-surface')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true, cancelable: true }));
    flushSync();
    expect(linksOf(r.links.values(), r.tasks, 'a')).toEqual([]);
    expect(ui.toast?.text).toBe('Removed a link');
    ui.toast!.undo!();
    flushSync();
    expect(linksOf(r.links.values(), r.tasks, 'a').length).toBe(1);
    // Both cards stay on the canvas throughout.
    expect(cardsOn(r, canvasId('p')).length).toBe(2);
    unmount(comp);
  });

  it('comes back zoomed as it was when drawn again, as when a panel opens beside it', async () => {
    const { target, comp, screen } = await setup(true);
    const zoomIn = target.querySelector<HTMLButtonElement>('button[aria-label="Zoom in"]')!;
    zoomIn.click();
    flushSync();
    const shown = [...target.querySelectorAll('button')].find((b) => /%$/.test(b.textContent?.trim() ?? ''))!.textContent!.trim();
    expect(shown).toBe('125%');
    unmount(comp);
    const again = document.createElement('div');
    document.body.append(again);
    const next = mount(TaskList, { target: again, props: { screen } });
    flushSync();
    expect([...again.querySelectorAll('button')].some((b) => b.textContent?.trim() === shown)).toBe(true);
    unmount(next);
  });
});
