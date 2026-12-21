// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { itemsOf } from '../lib/checklist';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import TaskPanel from './TaskPanel.svelte';
import { lastToast } from '../lib/test/toast';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'checkitem', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
    }
  };
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('task', 'i1', { space_id: 'p', title: 'Groceries', priority: 0, number: 2 });
  put('checkitem', 'k1', { task_id: 'i1', text: 'Eggs', done: true, position: 'i' });
  put('checkitem', 'k2', { task_id: 'i1', text: 'Milk', done: false, position: 'r' });
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const screen = new Screen(session, new Ui(localStorage));
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(TaskPanel, { target, props: { screen, task: session.replica.tasks.get('i1')! } });
  flushSync();
  const texts = () => itemsOf(session.replica.checkitems.values(), 'i1').map((k) => k.text);
  // mica's Sheet draws itself at the end of the page, not in the target.
  return { session, screen, target: document.querySelector<HTMLElement>('.task-panel')!, comp, texts };
}

/** The text fields with this label. */
function fields(target: HTMLElement, name: string): HTMLInputElement[] {
  return [...target.querySelectorAll('label')]
    .filter((l) => l.textContent?.trim() === name)
    .map((l) => target.querySelector<HTMLInputElement>(`#${CSS.escape(l.htmlFor)}`)!);
}

const newItem = (target: HTMLElement) => fields(target, 'New checklist item')[0]!;

describe('checklist in the task panel', () => {
  it('shows items and progress', async () => {
    const { target, comp } = await setup();
    const boxes = [...target.querySelectorAll<HTMLElement>('.checklist [role="checkbox"]')];
    expect(boxes.map((b) => [b.getAttribute('aria-label'), b.getAttribute('aria-checked') === 'true'])).toEqual([
      ['Eggs', true],
      ['Milk', false],
    ]);
    expect(target.querySelector('[aria-label="Checklist of PER-2"]')).not.toBeNull();
    expect(target.textContent).toContain('1 of 2 done');
    unmount(comp);
  });

  it('adds, ticks and moves items', async () => {
    const { target, session, comp, texts } = await setup();
    const input = newItem(target);
    input.value = 'Bread';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.closest('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect(texts()).toEqual(['Eggs', 'Milk', 'Bread']);
    expect(input.value).toBe('');

    target.querySelector<HTMLElement>('[role="checkbox"][aria-label="Milk"]')!.click();
    flushSync();
    expect(session.replica.checkitems.get('k2')!.done).toBe(true);
    expect(target.textContent).toContain('2 of 3');

    const handle = target.querySelector<HTMLButtonElement>('[aria-label^="Move Bread"]')!;
    handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    flushSync();
    expect(texts()).toEqual(['Eggs', 'Bread', 'Milk']);
    unmount(comp);
  });

  it('renames in place', async () => {
    const { target, session, comp } = await setup();
    const text = fields(target, 'Item text')[1]!;
    text.value = 'Oat milk';
    text.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.checkitems.get('k2')!.text).toBe('Oat milk');
    unmount(comp);
  });

  it('removes with an undo note', async () => {
    const { target, screen, comp, texts } = await setup();
    target.querySelector<HTMLButtonElement>('[aria-label="Remove Eggs"]')!.click();
    flushSync();
    expect(texts()).toEqual(['Milk']);
    expect(lastToast()?.text).toBe('Removed “Eggs”');
    lastToast()!.undo!();
    flushSync();
    expect(texts()).toEqual(['Eggs', 'Milk']);
    unmount(comp);
  });

  it('adds one item per pasted line', async () => {
    const { target, comp, texts } = await setup();
    const paste = new Event('paste', { bubbles: true, cancelable: true }) as ClipboardEvent;
    Object.defineProperty(paste, 'clipboardData', {
      value: { getData: () => '- [ ] Jam\n* Butter\n\n1. Rice\n' },
    });
    newItem(target).dispatchEvent(paste);
    flushSync();
    expect(paste.defaultPrevented).toBe(true);
    expect(texts()).toEqual(['Eggs', 'Milk', 'Jam', 'Butter', 'Rice']);
    unmount(comp);
  });
});
