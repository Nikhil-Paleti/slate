// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { commands } from '../lib/palette';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { choose } from '../lib/test/pick';
import { lastToast } from '../lib/test/toast';
import WithDialogs from '../lib/test/WithDialogs.svelte';
import { Ui } from '../lib/ui.svelte';
import Details from './Details.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'label', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
  };
  put('label', 'er', { name: 'errand', color: '#4b4acf' });
  put('label', 'mo', { name: 'money', color: '#30a46c' });
  put('task', 'a', { title: 'Pay the plumber', status: 'todo', labels: ['er', 'mo'] });
  put('task', 'b', { title: 'Buy screws', status: 'todo', labels: ['er'] });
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
  const comp = mount(WithDialogs, { target, props: { page: Details, screen, task: session.replica.tasks.get('a')!, marks: [] } });
  flushSync();
  const on = (id: string) => screen.labelsOf(session.replica.tasks.get(id)!).map((l) => l.name);
  return { session, screen, target, on, done: () => void unmount(comp) };
}

const dialog = () => document.querySelector<HTMLElement>('.mica-dialog');
const nameOf = (label: string) => [...dialog()!.querySelectorAll<HTMLInputElement>('li input')].find((i) => i.labels?.[0]?.textContent?.trim() === `Name of ${label}`);
const press = (name: string) => {
  [...dialog()!.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name)!.click();
  flushSync();
};
function rename(from: string, to: string) {
  const box = nameOf(from)!;
  box.focus();
  box.value = to;
  box.dispatchEvent(new Event('input', { bubbles: true }));
  box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  flushSync();
}

describe('Edit labels', () => {
  it('opens from the labels on a card, and renames one everywhere', async () => {
    const { target, on, done } = await setup();
    target.querySelector<HTMLInputElement>('input[aria-label="Add label"]')!.click();
    flushSync();
    choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].at(-1)!);
    expect(dialog()!.textContent).toContain('Edit labels');
    rename('errand', ' Errands ');
    expect([on('a'), on('b')]).toEqual([['Errands', 'money'], ['Errands']]);
    // Another label's name isn't taken, nor is none, and what he typed stays.
    rename('Errands', 'Money');
    expect(dialog()!.textContent).toContain('There’s already a label called money');
    expect(nameOf('Errands')!.value).toBe('Money');
    rename('Errands', ' ');
    expect(dialog()!.textContent).toContain('A label needs a name');
    expect(on('b')).toEqual(['Errands']);
    // Only its letters' case is a change too.
    rename('Errands', 'errands');
    expect(on('b')).toEqual(['errands']);
    done();
  });

  it('deletes one off its cards, and brings it back', async () => {
    const { session, screen, on, done } = await setup();
    screen.filter({ label: ['er'] });
    commands(screen, () => {}).find((c) => c.id === 'edit-labels')!.run();
    flushSync();
    press('Delete errand');
    expect([on('a'), on('b')]).toEqual([['money'], []]);
    expect(session.replica.tasks.get('b')!.deleted).toBe(false);
    // What was narrowed to it isn't any more.
    expect(screen.filters).toEqual({});
    // The keys stay on its row, also after the dialog has looked for lost focus.
    await new Promise((later) => setTimeout(later, 50));
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Undo deleting errand');
    press('Undo deleting errand');
    expect(on('b')).toEqual(['errand']);
    expect(screen.filters).toEqual({ label: ['er'] });

    // Closed, a toast still brings it back.
    press('Delete errand');
    press('Done');
    await vi.waitFor(() => expect(screen.ui.ask).toBeNull());
    expect(lastToast()!.text).toBe('Deleted the label errand');
    lastToast()!.undo!();
    expect(on('b')).toEqual(['errand']);
    done();
  });
});
