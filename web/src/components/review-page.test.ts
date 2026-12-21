// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import ReviewPage from './ReviewPage.svelte';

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
  r.edit('interest', 'k', { name: 'Kernels', state: 'active' });
  r.edit('project', 'mm', { space_id: 'p', name: 'Matmul', interest_id: 'k' });
  r.edit('task', 'a', { space_id: 'p', project_id: 'mm', title: 'Tile it', status: 'done', archived_at: 5 });
  r.edit('task', 'b', { space_id: 'p', title: 'Taxes', status: 'done' });
  const ui = new Ui(localStorage);
  ui.space = 'p';
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  return { ui, screen, target };
}

const button = (target: HTMLElement, text: string) =>
  [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;

describe('review page', () => {
  it('shows this year by interest and project, archived work included', async () => {
    const { ui, screen, target } = await setup();
    const comp = mount(ReviewPage, { target, props: { screen } });
    flushSync();
    expect(target.textContent).toContain('Tasks done');
    expect(target.textContent).toContain('Kernels');
    expect(target.textContent).toContain('Matmul');
    expect(target.textContent).toContain('No interest');
    expect(target.textContent).not.toContain('Tile it');

    button(target, 'Show tasks').click();
    flushSync();
    expect(target.textContent).toContain('Tile it');
    expect(target.textContent).toContain('Taxes');

    button(target, 'Last year').click();
    flushSync();
    expect(target.textContent).toContain('Nothing finished in this period');

    button(target, 'This year').click();
    flushSync();
    [...target.querySelectorAll<HTMLElement>('li')].find((li) => li.textContent?.includes('Matmul'))!.querySelector<HTMLElement>('button, a')!.click();
    flushSync();
    expect(ui.project).toBe('mm');
    unmount(comp);
  });
});
