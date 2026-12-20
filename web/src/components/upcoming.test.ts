// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import { today } from '../lib/view';
import UpcomingPage from './UpcomingPage.svelte';

async function setup() {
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
  ui.showSpace('all');
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(UpcomingPage, { target, props: { screen } });
  flushSync();
  return { session, ui, target, comp };
}

describe('upcoming page', () => {
  it('lists each day ahead with its tasks, timed ones first with their times', async () => {
    const { session, target, comp } = await setup();
    const r = session.replica;
    r.edit('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
    const t = today();
    r.edit('task', 'a', { space_id: 'w', title: 'Water the plants', do_on: t });
    r.edit('task', 'b', { space_id: 'w', title: 'Standup', do_on: t, do_at: '09:15' });
    r.edit('task', 'c', { space_id: 'w', title: 'File taxes', due: '2099-04-15', priority: 1 });
    flushSync();
    const groups = [...target.querySelectorAll('.mica-list-group')];
    expect(document.querySelector('.mica-page-header')?.classList.contains('lg')).toBe(true);
    expect(groups).toHaveLength(2);
    expect(groups[0]!.textContent).toContain('Today');
    expect(groups[0]!.textContent!.indexOf('Standup')).toBeLessThan(groups[0]!.textContent!.indexOf('Water the plants'));
    expect(groups[0]!.textContent).toContain('9:15 AM');
    expect(groups[1]!.textContent).toContain('April 15');
    // The ring carries the priority's color; there are no separate priority bars.
    expect(groups[1]!.querySelector('.mica-status-icon.p1')).not.toBeNull();
    expect(target.querySelector('.mica-priority-icon')).toBeNull();
    unmount(comp);
  });

  it('says so when nothing is dated ahead', async () => {
    const { target, comp } = await setup();
    expect(target.textContent).toContain('Nothing coming up');
    unmount(comp);
  });
});
