// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import TaskList from './TaskList.svelte';
import Sidebar from './Sidebar.svelte';

const HOUR = 3_600_000;

async function screen() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('task', 'i1', { title: 'Fix flaky test', old_id: 'WRK-45', position: 'a', status: 'todo' });
  put('task', 'i2', { title: 'Write docs', old_id: 'WRK-46', position: 'b', status: 'todo' });
  const end = Date.now() - HOUR;
  put('timeentry', 'e1', { task_id: 'i1', ended_at: end, started_at: end - 90 * 60_000 });
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  return new Screen(session, new Ui(localStorage));
}

describe('time on a list', () => {
  it('shows what was added by hand on its row, with nothing to start or stop', async () => {
    const s = await screen();
    const target = document.createElement('div');
    document.body.append(target);
    const side = mount(Sidebar, { target, props: { screen: s } });
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();
    expect(target.querySelector('[data-task="i1"] [aria-label="1h 30m tracked"]')?.textContent?.trim()).toBe('1h 30m');
    expect(target.querySelector('[data-task="i2"] [aria-label$="tracked"]')).toBeNull();
    expect(target.querySelector('[aria-label*="imer"]')).toBeNull();
    unmount(list);
    unmount(side);
  });
});
