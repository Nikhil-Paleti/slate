// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import ArchivePage from './ArchivePage.svelte';

async function setup() {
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
  const r = session.replica;
  r.edit('space', 'p', { key: 'PER', name: 'Personal' });
  r.edit('task', 'a', { space_id: 'p', title: 'Tile the kernel', status: 'done', archived_at: 5 });
  r.edit('task', 'b', { space_id: 'p', title: 'Buy tiles', description: 'For the bathroom' });
  r.edit('task', 'c', { space_id: 'p', title: 'Groceries' });
  const ui = new Ui(localStorage);
  ui.space = 'p';
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  return { ui, screen, session, target };
}

const titles = (target: HTMLElement) =>
  [...target.querySelectorAll('.hits .title')].map((e) => e.textContent!.replace(e.querySelector('.key')?.textContent ?? '', '').trim());

describe('archive page', () => {
  it('lists archived work, then searches everything with archived last', async () => {
    const { ui, screen, session, target } = await setup();
    const comp = mount(ArchivePage, { target, props: { screen } });
    flushSync();
    expect(titles(target)).toEqual(['Tile the kernel']);

    const input = target.querySelector<HTMLInputElement>('input')!;
    input.value = 'til';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(titles(target)).toEqual(['Buy tiles', 'Tile the kernel']);
    expect(target.querySelector('mark')?.textContent?.toLowerCase()).toBe('til');

    const unarchive = [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Unarchive')!;
    unarchive.click();
    flushSync();
    expect(session.replica.tasks.get('a')!.archived_at).toBeNull();

    const rows = [...target.querySelectorAll<HTMLElement>('.hits li')];
    rows.find((li) => li.textContent?.includes('Buy tiles'))!.querySelector<HTMLElement>('button, a')!.click();
    flushSync();
    expect(ui.open).toBe('b');
    unmount(comp);
  });
});
