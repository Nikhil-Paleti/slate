// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Sidebar from './Sidebar.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'project', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('project', 'home', { space_id: 'w', name: 'Home', position: 'a' });
  put('task', 'i1', { space_id: 'w', title: 'Profile the sweep', number: 1 });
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
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Sidebar, { target, props: { screen } });
  flushSync();
  return { ui, target, comp };
}

const button = (root: ParentNode, name: string) =>
  [...root.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === name)!;

describe('sidebar', () => {
  it('has one New menu that creates a task, a project, a habit or an interest', async () => {
    const { ui, target, comp } = await setup();
    const buttons = [...target.querySelectorAll('button')].map((b) => b.textContent?.trim());
    expect(buttons.filter((b) => b?.startsWith('New'))).toEqual(['New']);

    button(target, 'New').click();
    flushSync();
    const items = [...document.querySelectorAll('[role="menuitem"]')].map((i) => [
      i.querySelector('.label')?.textContent,
      [...i.querySelectorAll('.cap')].map((c) => c.textContent),
    ]);
    expect(items).toEqual([
      ['Task', ['C']],
      ['Project', ['N', 'P']],
      ['Habit', ['N', 'H']],
      ['Interest', ['N', 'I']],
    ]);
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')][1]!.click();
    flushSync();
    expect([ui.page, ui.creating]).toEqual(['projects', 'project']);
    unmount(comp);
  });

  it('switches space and shows no totals, only what waits', async () => {
    const { ui, target, comp } = await setup();
    button(target, 'Personal').click();
    flushSync();
    expect(ui.space).toBe('p');
    button(target, 'Work').click();
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('All tasks');
    expect(target.querySelector('[aria-current="page"] .count')).toBeNull();
    unmount(comp);
  });

  it('shows sync as a status dot that announces changes', async () => {
    const { target, comp } = await setup();
    const status = target.querySelector<HTMLElement>('[role="status"]')!;
    expect(status.dataset.state).toBe('ok');
    expect(status.textContent).toContain('Synced to');
    unmount(comp);
  });
});
