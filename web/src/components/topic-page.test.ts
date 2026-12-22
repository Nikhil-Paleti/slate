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

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'project' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('project', 'q1', { space_id: 'w', name: 'Q1 planning', description: '# Set the **goals**', status: 'active', position: 'h' });
  put('task', 'a', { space_id: 'w', project_id: 'q1', title: 'One', status: 'done' });
  put('task', 'b', { space_id: 'w', project_id: 'q1', title: 'Two', status: 'todo' });
  put('task', 'c', { space_id: 'w', project_id: 'q1', title: 'Three', status: 'canceled' });
  put('timeentry', 'e1', { task_id: 'b', ended_at: 1_800_000_000_000, started_at: 1_800_000_000_000 - 45 * 60_000 });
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
  return { ui, screen };
}

describe('topic page', () => {
  it('shows the description in full, on desktop and phone', async () => {
    for (const phone of [false, true]) {
      const { ui, screen } = await setup();
      ui.showProject('q1');
      // A project page opens on its canvas; the description heads its list.
      ui.layout = 'list';
      const target = document.createElement('div');
      document.body.append(target);
      const list = mount(TaskList, { target, props: { screen, phone } });
      flushSync();
      const about = target.querySelector('.project-header')!;
      expect(about.querySelector('.mica-prose h1')?.textContent).toBe('Set the goals');
      // The old notes list and pinned links are gone; notes are tasks now.
      expect(about.querySelector('.note, .pinned')).toBeNull();
      unmount(list);
      target.remove();
    }
  });
});
