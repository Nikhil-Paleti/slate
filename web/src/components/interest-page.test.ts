// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import InterestPage from './InterestPage.svelte';

const HOUR = 60 * 60 * 1000;

async function interestPage(prep?: (put: (entity: Entity, id: string, fields: Record<string, unknown>) => void) => void) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: Entity, id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  const now = Date.now();
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('interest', 'k', { name: 'Kernels', why: 'Write fast GPU code', notes: 'GPU **kernels**', state: 'active', position: 'a', budget: { w: 240 } });
  put('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k', status: 'active', position: 'a' });
  put('task', 't1', { space_id: 'w', project_id: 'flash', title: 'Tile the softmax', status: 'in_progress', number: 7 });
  put('task', 't2', { space_id: 'p', interest_id: 'k', title: 'Read the CUDA book', status: 'todo', number: 3 });
  put('timeentry', 'e1', { task_id: 't1', started_at: now - 3 * HOUR, ended_at: now - HOUR });
  prep?.(put);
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
  ui.showSpace('all');
  ui.showInterest('k');
  const screen = new Screen(session, ui);
  document.body.replaceChildren();
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(InterestPage, {
    target,
    props: {
      screen,
      get interest() {
        return session.replica.interests.get('k')!;
      },
    },
  });
  flushSync();
  return { session, ui, screen, target, comp };
}

describe('interest page', () => {
  it('shows the name, why, state, week against budget and the last 8 weeks', async () => {
    const { target, ui, comp } = await interestPage();
    expect(target.querySelector('h1')?.textContent).toBe('Kernels');
    expect(target.textContent).toContain('Write fast GPU code');
    expect(target.textContent).toContain('Active');
    const meter = target.querySelector('.meter')!;
    expect(meter.textContent).toContain('2h');
    expect(meter.textContent).toContain('4h');
    expect(target.querySelector('.mica-sparkbars [role="table"]')?.getAttribute('aria-label')).toContain('last 8 weeks');

    const back = [...target.querySelectorAll<HTMLButtonElement>('nav button')].find((b) => b.textContent?.trim() === 'Interests')!;
    back.click();
    expect([ui.page, ui.interest]).toEqual(['interests', null]);
    unmount(comp);
  });

  it('shows its description', async () => {
    const { target, comp } = await interestPage();
    expect(target.querySelector('.body strong')?.textContent).toBe('kernels');
    unmount(comp);
  });

  it('stays on the interest after a reload', async () => {
    const { comp } = await interestPage();
    const again = new Ui(localStorage);
    expect([again.page, again.interest]).toEqual(['interest', 'k']);
    unmount(comp);
  });
});
