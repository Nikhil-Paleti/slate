// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import TaskBody from './TaskBody.svelte';

function stored() {
  const store = new Map<string, string>();
  return { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
}

describe('hiding the side bars', () => {
  it('remembers on this device that the menu and the details are hidden', () => {
    const storage = stored();
    const ui = new Ui(storage);
    expect([ui.menuCollapsed, ui.detailsHidden]).toEqual([false, false]);
    ui.toggleMenu();
    ui.toggleDetails();
    expect([new Ui(storage).menuCollapsed, new Ui(storage).detailsHidden]).toEqual([true, true]);
    ui.toggleMenu();
    expect(new Ui(storage).menuCollapsed).toBe(false);
  });

  it('leaves a task page’s text alone when its details are hidden', async () => {
    const server = fakeServer();
    localStorage.clear();
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', server.fetch),
      openStream: null,
      navigate: () => {},
    });
    await session.open();
    session.sync.stop();
    session.replica.edit('task', 't', { title: 'Fix the gate', status: 'todo' });
    const ui = new Ui(null);
    const screen = new Screen(session, ui);
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(TaskBody, { target, props: { screen, task: session.replica.tasks.get('t')!, page: true } });
    flushSync();
    const details = () => target.querySelector('[role="complementary"][aria-label="Details"]');
    expect(details()).not.toBeNull();
    ui.toggleDetails();
    flushSync();
    expect(details()).toBeNull();
    expect(target.querySelector('.body')!.classList.contains('alone')).toBe(true);
    unmount(comp);
    target.remove();
  });
});
