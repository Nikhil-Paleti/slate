// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { isApple } from 'mica';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import CommandPalette from './CommandPalette.svelte';

async function setup(prep: (ui: Ui) => void) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'label' | 'topic', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('label', 'errand', { name: 'errand', color: '#0b7f8f' });
  put('topic', 'home', { name: 'Home', position: 'a' });
  put('task', 'i1', { title: 'Profile the sweep', old_id: 'WRK-41', status: 'todo' });
  put('task', 'i2', { title: 'Renew passport', old_id: 'PER-3', status: 'todo' });
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  prep(ui);
  const screen = new Screen(session, ui);
  // Dialogs render at the end of the body: start each test with an empty one.
  document.body.replaceChildren();
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(CommandPalette, { target, props: { screen } });
  flushSync();
  return { session, screen, ui, target, comp };
}

function type(el: HTMLInputElement | HTMLTextAreaElement, value: string) {
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

function key(el: Element, key: string, mods: KeyboardEventInit = {}) {
  el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...mods }));
  flushSync();
}

describe('command palette', () => {
  it('finds a task and opens it', async () => {
    const { target, ui, comp } = await setup((ui) => (ui.palette = true));
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'sweep');
    const first = document.querySelector('[role="option"]')!;
    expect(first.textContent).toContain('WRK-41');
    expect(first.querySelector('mark')?.textContent?.trim()).toBe('sweep');
    key(input, 'Enter');
    await Promise.resolve();
    expect(ui.open).toBe('i1');
    expect(ui.palette).toBe(false);
    unmount(comp);
  });

  it('shows a note as a note, with nothing to mark done', async () => {
    const { session, comp } = await setup((ui) => (ui.palette = true));
    const n1 = session.replica.create('task', { title: 'Passport office hours', status: null, topic_id: 'home', position: 'z' });
    flushSync();
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'office hours');
    const row = [...document.querySelectorAll('[role="option"]')].find((o) => o.textContent?.includes('Passport office hours'))!;
    expect(row.querySelector('.mica-status-icon')).toBeNull();
    expect(row.querySelector('.mica-icon')).not.toBeNull();
    expect(document.body.textContent).not.toContain('Mark done');
    key(input, 'Enter', { metaKey: !!isApple(), ctrlKey: !isApple() });
    await Promise.resolve();
    expect(session.replica.tasks.get(n1)!.status).not.toBe('done');
    unmount(comp);
  });

  it('marks done with ⌘↵, runs commands, and hands text to a new card with ⌥↵', async () => {
    const { target, session, ui, comp } = await setup((ui) => (ui.palette = true));
    const input = () => document.querySelector<HTMLInputElement>('input')!;
    type(input(), 'PER-3');
    key(input(), 'Enter', isApple() ? { metaKey: true } : { ctrlKey: true });
    await Promise.resolve();
    expect(session.replica.tasks.get('i2')!.status).toBe('done');
    expect(ui.palette).toBe(false);

    ui.palette = true;
    flushSync();
    type(input(), 'board');
    key(input(), 'Enter');
    await Promise.resolve();
    expect(ui.layout).toBe('board');

    ui.palette = true;
    flushSync();
    type(input(), 'Buy stamps');
    key(input(), 'Enter', { altKey: true });
    expect(ui.adding).toBe('Buy stamps');
    unmount(comp);
  });

  it('creates a topic, habit or space with the New menu shortcuts', async () => {
    const { target, ui, comp } = await setup((ui) => (ui.palette = true));
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'create');
    const rows = [...document.querySelectorAll('[role="option"]')].map((o) => o.textContent?.replace(/\s+/g, ' ').trim());
    expect(rows).toEqual([
      'Create card C',
      'Create topic NT',
      'Create space NS',
      'Create habit NH',
      'New space “create” Starts active',
    ]);
    type(input, 'create topic');
    key(input, 'Enter');
    await Promise.resolve();
    expect(ui.ask).toEqual({ kind: 'new-topic', space: null });
    unmount(comp);
  });

  it('moves the highlighted task to a topic', async () => {
    const { ui, comp } = await setup((ui) => {
      ui.palette = true;
      ui.highlight('i2');
    });
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'move');
    const rows = [...document.querySelectorAll('[role="option"]')].map((o) => o.textContent?.replace(/\s+/g, ' ').trim());
    expect(rows[0]).toBe('Move “Renew passport” to topic… M');
    type(input, 'copy id');
    expect(document.querySelector('[role="option"]')?.textContent).toContain('PER-3');
    type(input, 'to topic');
    key(input, 'Enter');
    await Promise.resolve();
    expect(ui.moving).toBe(true);
    unmount(comp);
  });
});
