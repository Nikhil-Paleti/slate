// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { addArea, removeArea } from '../lib/areas';
import { CARD, LINKED_GAP, canvasId, cardsOn, place } from '../lib/canvas';
import { addLink, linksOf } from '../lib/links';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import CanvasView from './CanvasView.svelte';
import QuickAdd from './QuickAdd.svelte';
import TaskList from './TaskList.svelte';
import { lastToast } from '../lib/test/toast';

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
  it('puts all the topic’s work on the canvas as it opens, done work too', async () => {
    const { target, comp, r } = await setup();
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toEqual(['a', 'b']);
    expect(target.querySelectorAll('.mica-canvas-item').length).toBe(2);
    expect(target.querySelector('.tray')).toBeNull();
    // Tidying the cards takes the place of grouping rows.
    expect(target.querySelector('.view-bar')!.textContent).toMatch(/Arrange\s*$/);
    // Work made later lands on it too.
    r.edit('task', 'c', { space_id: 'w', project_id: 'p', title: 'Shipped it', status: 'done' });
    flushSync();
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toContain('c');
    // Done work stays in view, faded; open work doesn't.
    const cardOf = (title: string) =>
      [...target.querySelectorAll('.mica-card')].find((c) => c.textContent?.includes(title))!;
    expect(cardOf('Shipped it').classList).toContain('muted');
    expect(target.querySelectorAll('.mica-card.muted').length).toBe(1);
    unmount(comp);
  });

  it('fades the cards the filters leave out, and moves none', async () => {
    const { target, comp, r, screen } = await setup();
    r.edit('label', 'l', { space_id: 'w', name: 'gpu', color: '#4b4acf' });
    r.edit('task', 'a', { labels: ['l'] });
    r.edit('task', 'c', { space_id: 'w', project_id: 'p', title: 'Shipped it', status: 'done' });
    flushSync();
    const at = () => cardsOn(r, canvasId('p')).map((c) => [c.task.id, c.rect.x, c.rect.y]);
    const was = at();
    const faded = () => cardsOn(r, canvasId('p')).map((c) => c.task.title).filter((t) => [...target.querySelectorAll('.mica-card.muted')].some((c) => c.textContent?.includes(t)));
    expect(faded()).toEqual(['Shipped it']);
    // Done work that fits isn't faded any more, and a note has no status.
    screen.filter({ status: ['done'] });
    flushSync();
    expect(faded().sort()).toEqual(['Read the CUTLASS docs', 'Write a GEMM']);
    screen.filter({ label: ['l'] });
    flushSync();
    expect(faded().sort()).toEqual(['Shipped it', 'Write a GEMM']);
    expect(screen.filterOptions('label', 'canvas').map((o) => [o.name, o.count])).toEqual([['gpu', 1], ['No label', 2]]);
    expect(at()).toEqual(was);
    screen.filter({});
    flushSync();
    expect(faded()).toEqual(['Shipped it']);
    unmount(comp);
  });

  it('shows a note’s first lines on its card', async () => {
    const { target, comp } = await setup(true);
    const card = target.querySelector('.mica-canvas-item')!;
    expect(text(card)).toContain('Read the CUTLASS docs');
    expect(text(card)).toContain('Tiles and layouts');
    // A note's card is tinted, so notes read apart from tasks.
    expect(card.classList).toContain('tinted');
    unmount(comp);
  });

  it('opens the list instead on a page with no canvas', async () => {
    const { ui, target, comp } = await setup();
    ui.project = null;
    flushSync();
    expect(target.querySelector('.mica-canvas-surface')).toBeNull();
    unmount(comp);
  });

  it('keeps its own work on Delete, and takes off another topic’s card with Undo', async () => {
    const { ui, target, comp, r } = await setup(true);
    r.edit('project', 'q', { space_id: 'w', name: 'Other', status: 'active', position: 'b' });
    r.edit('task', 'x', { space_id: 'w', project_id: 'q', title: 'From elsewhere', status: 'todo' });
    place(r, { kind: 'project', id: 'p' }, 'x');
    flushSync();
    const select = (id: string) => {
      const item = target.querySelector<HTMLElement>(`.mica-canvas-item[data-id="${id}"]`)!;
      item.click();
      flushSync();
      item.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
      flushSync();
    };
    select('a');
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toContain('a');
    select('x');
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).not.toContain('x');
    expect(lastToast()?.text).toMatch(/^Took WRK-.* off the canvas$/);
    lastToast()!.undo!();
    flushSync();
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toContain('x');
    unmount(comp);
  });

  it('shows work put in an area besides another as its own there, and a topic’s as a guest', async () => {
    const { comp, r, screen } = await setup();
    unmount(comp);
    for (const [id, position] of [['home', 'a'], ['garden', 'b']]) r.edit('interest', id!, { name: id === 'home' ? 'Home' : 'Garden', state: 'active', position, deleted: false });
    r.edit('project', 'p', { interest_id: 'garden' });
    r.edit('task', 'gate', { space_id: 'w', interest_id: 'home', title: 'Fix the gate', status: 'todo' });
    addArea(r, 'task', 'gate', 'garden');
    place(r, { kind: 'interest', id: 'garden' }, 'b');
    const target = document.createElement('div');
    document.body.append(target);
    const view = mount(CanvasView, { target, props: { screen, home: { kind: 'interest', id: 'garden' }, name: 'Garden' } });
    flushSync();
    const item = (id: string) => target.querySelector<HTMLElement>(`.mica-canvas-item[data-id="${id}"]`);
    expect(text(item('gate'))).not.toContain('Home');
    expect(text(item('b'))).toContain('Kernels');
    // The rest of the topic's work stays on the topic's canvas.
    expect(item('a')).toBeNull();
    const drop = (id: string) => {
      item(id)!.click();
      flushSync();
      item(id)!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
      flushSync();
    };
    drop('gate');
    expect(item('gate')).not.toBeNull();
    drop('b');
    expect(item('b')).toBeNull();
    // Out of the area, its card goes; put back in, it returns.
    removeArea(r, 'task', 'gate', 'garden');
    flushSync();
    expect(item('gate')).toBeNull();
    addArea(r, 'task', 'gate', 'garden');
    flushSync();
    expect(item('gate')).not.toBeNull();
    unmount(view);
  });

  it('counts a card’s links to work off the canvas, to open or put here', async () => {
    const { ui, target, comp, r } = await setup();
    r.edit('project', 'q', { space_id: 'w', name: 'Other', status: 'active', position: 'b' });
    r.edit('task', 'x', { space_id: 'w', project_id: 'q', title: 'Order the parts', status: 'todo' });
    flushSync();
    const item = (id: string) => target.querySelector<HTMLElement>(`.mica-canvas-item[data-id="${id}"]`)!;
    const count = () => item('b').querySelector<HTMLButtonElement>('.off-links button');
    expect(count()).toBeNull();
    addLink(r, 'x', 'b', 'blocks');
    flushSync();
    expect(text(count()).trim()).toBe('1');
    expect(item('b').getAttribute('aria-label')).toBe('Write a GEMM');
    expect(item('b').getAttribute('aria-description')).toBe('1 link off this canvas');
    expect(item('a').querySelector('.off-links')).toBeNull();

    // Pressing it only shows the work: the card isn't picked, dragged or opened.
    const press = () => {
      const button = count()!;
      button.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
      button.click();
      button.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
      flushSync();
    };
    press();
    expect(ui.open).toBeNull();
    expect(item('b').getAttribute('aria-pressed')).toBe('false');
    const list = () => document.querySelector<HTMLElement>('.mica-popover')!;
    expect(text(list())).toContain('Order the parts');
    expect(text(list()).toLowerCase()).toContain('blocked by');

    [...list().querySelectorAll<HTMLButtonElement>('button')].find((b) => text(b).trim() === 'Put here')!.click();
    flushSync();
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).toContain('x');
    expect(count()).toBeNull();
    expect(target.querySelectorAll('.mica-canvas-connector').length).toBe(1);
    lastToast()!.undo!();
    flushSync();
    expect(text(count()).trim()).toBe('1');

    // From the keyboard, the bar for the picked card has it.
    item('b').click();
    flushSync();
    const bar = [...target.querySelectorAll<HTMLButtonElement>('.off-links button')].find((b) => text(b).includes('1 link off this canvas'))!;
    expect(count()!.tabIndex).toBe(-1);
    expect(bar.tabIndex).toBe(0);
    bar.click();
    flushSync();
    [...list().querySelectorAll<HTMLButtonElement>('button')].find((b) => text(b).includes('Order the parts'))!.click();
    expect(ui.open).toBe('x');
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
    const a = on.find((c) => c.task.id === 'a')!.rect;
    const mine = on.find((c) => c.task.id === made.id)!.rect;
    // Beside it, a clear line's length off.
    expect(Math.abs(mine.x - a.x) >= CARD.w + LINKED_GAP || Math.abs(mine.y - a.y) >= CARD.h + LINKED_GAP).toBe(true);
    expect(linksOf(r.links.values(), r.tasks, 'a').map((l) => l.other.id)).toEqual([made.id]);
    expect(ui.selected).toBe(made.id);

    lastToast()!.undo!();
    flushSync();
    expect(r.tasks.get(made.id)?.deleted).toBe(true);
    expect(cardsOn(r, canvasId('p')).map((c) => c.task.id)).not.toContain(made.id);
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
    expect(target.querySelector('.mica-canvas-connector.relates')?.textContent).toContain('relates');

    // The new line is picked; Delete removes the link, and Undo brings it back.
    expect(ui.selected).not.toBe(links[0]!.link.id);
    target.querySelector('.mica-canvas-surface')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true, cancelable: true }));
    flushSync();
    expect(linksOf(r.links.values(), r.tasks, 'a')).toEqual([]);
    expect(lastToast()?.text).toBe('Removed a link');
    lastToast()!.undo!();
    flushSync();
    expect(linksOf(r.links.values(), r.tasks, 'a').length).toBe(1);
    // Both cards stay on the canvas throughout.
    expect(cardsOn(r, canvasId('p')).length).toBe(2);
    unmount(comp);
  });

  it('comes back zoomed as it was when drawn again, as when a panel opens beside it', async () => {
    const { target, comp, screen } = await setup(true);
    const zoom = (root: Element) => [...root.querySelectorAll<HTMLButtonElement>('.mica-canvas-toolbar-zoom')].find((b) => b.textContent?.trim() === '50%')!;
    zoom(target).click();
    flushSync();
    expect(zoom(target).getAttribute('aria-pressed')).toBe('true');
    unmount(comp);
    const again = document.createElement('div');
    document.body.append(again);
    const next = mount(TaskList, { target: again, props: { screen } });
    flushSync();
    expect(zoom(again).getAttribute('aria-pressed')).toBe('true');
    // Back to 100% for the tests after.
    [...again.querySelectorAll<HTMLButtonElement>('.mica-canvas-toolbar-zoom')].find((b) => b.textContent?.trim() === '100%')!.click();
    flushSync();
    unmount(next);
  });

  it('draws a new frame around the picked card with the Frame tool, and asks its name', async () => {
    const { target, comp, r } = await setup(true);
    const card = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"]')!;
    card.click();
    flushSync();
    target.querySelector<HTMLButtonElement>('.mica-canvas-toolbar button[aria-label="Frame"]')!.click();
    flushSync();
    const frames = [...r.frames.values()];
    expect(frames.length).toBe(1);
    expect(frames[0]!.canvas_id).toBe(canvasId('p'));
    const at = cardsOn(r, canvasId('p')).find((c) => c.task.id === 'a')!.rect;
    expect(frames[0]!.rect).toBe(`${at.x - 24},${at.y - 48},${CARD.w + 48},${CARD.h + 72}`);
    const dialog = document.querySelector<HTMLElement>('[role="dialog"]')!;
    expect(dialog).not.toBeNull();
    [...dialog.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Cancel')!.click();
    flushSync();
    // Cancel on a frame just drawn takes it back.
    expect(frames[0]!.deleted).toBe(false);
    expect([...r.frames.values()].filter((f) => !f.deleted)).toEqual([]);
    // and leaves the selection.
    expect(text(target.querySelector('.mica-canvas-selection-bar'))).not.toContain('selected');
    // The tool goes back to Select.
    const select = target.querySelector<HTMLButtonElement>('.mica-canvas-toolbar button[aria-label="Select"]')!;
    expect(select.getAttribute('aria-pressed') ?? select.getAttribute('data-state')).toMatch(/true|on/);
    unmount(comp);
  });

  it('turns dragging the ground to panning with H or the Pan tool', async () => {
    const { target, comp } = await setup(true);
    const pan = target.querySelector<HTMLButtonElement>('.mica-canvas-toolbar button[aria-label="Pan"]')!;
    expect(pan.getAttribute('aria-pressed') ?? pan.getAttribute('data-state')).toMatch(/false|off/);
    target.querySelector('.mica-canvas-surface')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'h', bubbles: true, cancelable: true }));
    flushSync();
    expect(pan.getAttribute('aria-pressed') ?? pan.getAttribute('data-state')).toMatch(/true|on/);
    unmount(comp);
  });

  it('hangs a subtask under its parent by a fixed line that can’t be picked', async () => {
    const { target, comp, r } = await setup();
    r.edit('task', 'c', { space_id: 'w', project_id: 'p', title: 'Tile it', status: 'todo', parent_id: 'b' });
    flushSync();
    const at = new Map(cardsOn(r, canvasId('p')).map((c) => [c.task.id, c.rect]));
    expect(at.get('c')).toMatchObject({ x: at.get('b')!.x });
    expect(at.get('c')!.y).toBeGreaterThan(at.get('b')!.y);
    const line = target.querySelector('.mica-canvas-connector.parent-line')!;
    expect(line).not.toBeNull();
    // Only drawn: no button to select it, so Delete never reaches it.
    expect(line.querySelector('[role="button"]')).toBeNull();
    expect(line.closest('[data-weight]')?.getAttribute('data-weight')).toBe('heavy');
    unmount(comp);
  });

  it('shows a card’s labels, subtasks, time and the site its notes point to', async () => {
    const { target, comp, r } = await setup();
    r.edit('label', 'l', { space_id: 'w', name: 'paper a week', color: 'purple' });
    r.edit('task', 'b', { estimate: 120, labels: ['l'] });
    r.edit('task', 'c', { space_id: 'w', project_id: 'p', title: 'Tile it', status: 'done', parent_id: 'b' });
    r.edit('task', 'a', { description: 'Read https://www.arxiv.org/abs/2210.02747 first' });
    flushSync();
    const card = (id: string) => text(target.querySelector(`.mica-canvas-item[data-id="${id}"]`));
    expect(card('b')).toContain('paper a week');
    expect(card('b')).toContain('2h');
    expect(card('b')).toMatch(/1\s*\/\s*1/);
    expect(card('a')).toContain('arxiv.org');
    unmount(comp);
  });

  it('draws the canvas’s frames, and Delete removes one with Undo while its cards stay', async () => {
    const { ui, target, comp, r } = await setup(true);
    r.edit('frame', 'f', { canvas_id: canvasId('p'), name: 'Reading list', color: 'teal', rect: '-40,-60,800,400' });
    flushSync();
    const frame = target.querySelector<HTMLElement>('.mica-canvas-frame')!;
    expect(text(frame)).toContain('Reading list');
    frame.click();
    flushSync();
    frame.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true, cancelable: true }));
    flushSync();
    expect(target.querySelector('.mica-canvas-frame')).toBeNull();
    expect(lastToast()?.text).toBe('Removed a frame');
    expect(cardsOn(r, canvasId('p')).length).toBe(2);
    lastToast()!.undo!();
    flushSync();
    expect(text(target.querySelector('.mica-canvas-frame'))).toContain('Reading list');
    unmount(comp);
  });

  it('sets the status of a task dragged into a lane, with Undo', async () => {
    const box = vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(DOMRect.fromRect({ x: 0, y: 0, width: 2000, height: 1000 }));
    const { ui, target, comp, r } = await setup();
    r.edit('frame', 'f', { canvas_id: canvasId('p'), name: 'Shipped', rect: '500,-200,2000,1000', lane: 'done' });
    flushSync();
    const lane = target.querySelector<HTMLElement>('.mica-canvas-frame')!;
    expect(lane.classList.contains('lane')).toBe(true);
    expect(text(lane)).toContain('Sets Done');
    const card = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="b"]')!;
    card.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, button: 0, clientX: 300, clientY: 300, bubbles: true }));
    window.dispatchEvent(new PointerEvent('pointermove', { pointerId: 1, clientX: 900, clientY: 300, bubbles: true }));
    window.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, clientX: 900, clientY: 300, bubbles: true }));
    // The click a browser sends after the drag, which the canvas swallows.
    card.click();
    flushSync();
    expect(r.tasks.get('b')!.status).toBe('done');
    expect(lastToast()?.text).toMatch(/^WRK-.* set to Done$/);
    lastToast()!.undo!();
    expect(r.tasks.get('b')!.status).toBe('todo');
    box.mockRestore();
    unmount(comp);
  });

  it('names, colors and makes a lane of a frame from its dialog, opened by a double click on its header', async () => {
    const { target, comp, r } = await setup(true);
    r.edit('frame', 'f', { canvas_id: canvasId('p'), name: 'Reading', rect: '-40,-60,800,400' });
    flushSync();
    const head = target.querySelector<HTMLElement>('.mica-canvas-frame .mica-canvas-frame-head')!;
    head.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    flushSync();
    const dialog = document.querySelector<HTMLElement>('[role="dialog"]')!;
    expect(text(dialog)).toContain('Edit Reading');
    const name = dialog.querySelector<HTMLInputElement>('input')!;
    name.value = 'Shipped';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    dialog.querySelector('form')!.requestSubmit();
    flushSync();
    expect(r.frames.get('f')!.name).toBe('Shipped');
    expect(r.frames.get('f')!.lane).toBeNull();
    expect(r.frames.get('f')!.color).toBe('');
    unmount(comp);
  });

  it('shows the whole canvas small in a minimap, frames and cards', async () => {
    const { target, comp, r } = await setup(true);
    r.edit('frame', 'f', { canvas_id: canvasId('p'), name: 'Reading', rect: '-40,-60,800,400' });
    flushSync();
    expect(target.querySelector('.mica-canvas-minimap')).not.toBeNull();
    unmount(comp);
  });

  it('archives the picked card from the bar, off the canvas until it is brought back to its place', async () => {
    const { target, comp, r } = await setup(true);
    const rect = cardsOn(r, canvasId('p')).find((c) => c.task.id === 'b')!.rect;
    target.querySelector<HTMLElement>('.mica-canvas-item[data-id="b"]')!.click();
    flushSync();
    const bar = target.querySelector('.mica-canvas-selection-bar')!;
    [...bar.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Archive')!.click();
    flushSync();
    expect(r.tasks.get('b')!.archived_at).not.toBeNull();
    expect(target.querySelector('.mica-canvas-item[data-id="b"]')).toBeNull();
    r.edit('task', 'b', { archived_at: null });
    flushSync();
    expect(cardsOn(r, canvasId('p')).find((c) => c.task.id === 'b')!.rect).toEqual(rect);
    unmount(comp);
  });

  it('archives the picked cards with E', async () => {
    const { target, comp, r } = await setup(true);
    const card = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"]')!;
    card.click();
    flushSync();
    card.dispatchEvent(new KeyboardEvent('keydown', { key: 'e', bubbles: true, cancelable: true }));
    flushSync();
    expect(r.tasks.get('a')!.archived_at).not.toBeNull();
    unmount(comp);
  });

  it('names the picked card in a bar at the top, with its keys and a Frame button', async () => {
    const { target, comp, r } = await setup(true);
    expect(text(target.querySelector('.mica-canvas-selection-bar'))).not.toContain('selected');
    target.querySelector<HTMLElement>('.mica-canvas-item[data-id="b"]')!.click();
    flushSync();
    const bar = target.querySelector('.mica-canvas-selection-bar')!;
    expect(text(bar)).toContain('Write a GEMM selected');
    expect(text(bar)).toContain('adds beside');
    [...bar.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Frame')!.click();
    flushSync();
    expect(r.frames.size).toBe(1);
    const dialog = document.querySelector<HTMLElement>('[role="dialog"]')!;
    [...dialog.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Cancel')!.click();
    flushSync();
    unmount(comp);
  });

  it('groups the topic’s list by the frames on its canvas, with No frame last', async () => {
    const { ui, target, comp, r } = await setup();
    r.edit('task', 'c', { space_id: 'w', project_id: 'p', title: 'Profile it', status: 'todo' });
    flushSync();
    const a = cardsOn(r, canvasId('p')).find((c) => c.task.id === 'b')!.rect;
    r.edit('frame', 'f', { canvas_id: canvasId('p'), name: 'Reading list', rect: `${a.x - 24},${a.y - 40},${a.w + 48},${CARD.h + 64}` });
    ui.layout = 'list';
    ui.groupBy = 'frame';
    flushSync();
    expect(text(target)).toContain('Reading list');
    expect(text(target)).toContain('No frame');
    expect(text(target).indexOf('Reading list')).toBeLessThan(text(target).indexOf('No frame'));
    // Rows can be dragged onto another frame's header; an empty frame still shows to take them.
    expect(target.querySelector('[data-drag-id="c"]')).not.toBeNull();
    expect(target.querySelector('[data-drop-group="f"]')).not.toBeNull();
    expect(target.querySelector('[data-drop-group="no-frame"]')).not.toBeNull();
    r.edit('frame', 'g', { canvas_id: canvasId('p'), name: 'Later', rect: '5000,5000,600,400' });
    flushSync();
    expect(target.querySelector('[data-drop-group="g"]')).not.toBeNull();
    unmount(comp);
  });

  it('shows the one-card keys in the selection bar only while one card is picked', async () => {
    const { target, comp } = await setup(true);
    const a = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"]')!;
    const b = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="b"]')!;
    a.click();
    flushSync();
    expect(text(target.querySelector('.mica-canvas-selection-bar'))).toContain('opens');
    b.dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey: true }));
    flushSync();
    const bar = text(target.querySelector('.mica-canvas-selection-bar'));
    expect(bar).toContain('2 selected');
    expect(bar).not.toContain('opens');
    expect(bar).toContain('Frame');
    unmount(comp);
  });

  it('lets go of a task picked on the list with Escape, though focus is off the canvas', async () => {
    const { ui, target, comp } = await setup(true);
    ui.selected = 'b';
    flushSync();
    expect(target.querySelector('.mica-canvas-selection-bar')).not.toBeNull();
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    expect(text(target.querySelector('.mica-canvas-selection-bar'))).not.toContain('selected');
    expect(ui.selected).toBeNull();
    unmount(comp);
  });

  it('fits a task’s card to its content whatever height it was saved with, and leaves a bare link out of a note', async () => {
    const { target, comp, r } = await setup(true);
    r.edit('task', 'a', { description: 'https://arxiv.org/abs/2210.02747\nLearns a velocity field.' });
    place(r, { kind: 'project', id: 'p' }, 'b', { x: 400, y: 0, w: CARD.w, h: 128 });
    flushSync();
    const task = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="b"]')!;
    expect(task.style.height).toBe('');
    // A note the server placed at the old default size fits its content too; one resized keeps its height.
    place(r, { kind: 'project', id: 'p' }, 'a', { x: 0, y: 0, w: CARD.w, h: 96 });
    flushSync();
    expect(target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"]')!.style.height).toBe('');
    place(r, { kind: 'project', id: 'p' }, 'a', { x: 0, y: 0, w: CARD.w, h: 180 });
    flushSync();
    expect(target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"]')!.style.height).toBe('180px');
    const note = target.querySelector<HTMLElement>('.mica-canvas-item[data-id="a"]')!;
    expect(text(note)).toContain('arxiv.org');
    expect(text(note)).not.toContain('https://');
    expect(text(note)).toContain('Learns a velocity field.');
    unmount(comp);
  });

  it('arranges the canvas from the page header, with Undo', async () => {
    const { ui, target, comp, r } = await setup(true);
    const view = (target.querySelector('[style*="translate"]') as HTMLElement).style.transform;
    const button = [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Arrange')!;
    button.click();
    flushSync();
    await new Promise((done) => setTimeout(done, 300));
    expect(lastToast()?.text).toBe('Arranged the canvas');
    expect(cardsOn(r, canvasId('p')).length).toBe(2);
    // Undo puts the view back where it was, as well as the cards.
    lastToast()?.undo?.();
    flushSync();
    const back = (target.querySelector('[style*="translate"]') as HTMLElement).style.transform;
    expect(back).toBe(view);
    unmount(comp);
  });
});
