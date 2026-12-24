import { describe, expect, it } from 'vitest';
import { Api } from './api';
import { MemoryStore } from './persist';
import { Screen } from './screen.svelte';
import { Session } from './session.svelte';
import { fakeServer, hlc } from './test/fake-server';
import { Ui } from './ui.svelte';

function memoryStorage() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
  };
}

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'topic', id: string, fields: Record<string, unknown>, agent?: string) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil', agent);
  };
  put('topic', 'perf', { name: 'Perf dashboard' });
  put('task', 'i1', { title: 'Profile the sweep', status: 'in_progress', topic_id: 'perf', old_id: 'WRK-41' });
  put('task', 'i2', { title: 'Run sweep', status: 'done', topic_id: 'perf', old_id: 'WRK-42' });
  put('task', 'i3', { title: 'Buy milk', old_id: 'PER-1', status: 'todo' });
  const storage = memoryStorage();
  const session = new Session({ storage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
  await session.open();
  const ui = new Ui(storage);
  return { server, session, ui, screen: new Screen(session, ui), put };
}

describe('Screen', () => {
  it('shows every task, grouped', async () => {
    const { screen } = await setup();
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress', 'Todo', 'Done']);
    expect(screen.order).toEqual(['i1', 'i3', 'i2']);
    expect(screen.key(screen.tasks[0]!)).toBe('WRK-41');
    expect(screen.topicProgress.get('perf')).toEqual({ done: 1, total: 2 });
  });

  it('follows the topic choice', async () => {
    const { screen, ui } = await setup();
    expect(screen.order).toEqual(['i1', 'i3', 'i2']);
    ui.showTopic('perf');
    expect(screen.title).toBe('Perf dashboard');
    expect(screen.order).toEqual(['i1', 'i2']);
  });

  it('narrows each page by its own filters', async () => {
    const { screen, ui } = await setup();
    screen.filter({ status: ['in_progress'] });
    expect(screen.order).toEqual(['i1']);
    expect(screen.filterOptions('status').filter((o) => o.count).map((o) => [o.name, o.count, o.picked])).toEqual([
      ['In progress', 1, true],
      ['Todo', 1, false],
      ['Done', 1, false],
    ]);
    // A topic's page has its own.
    ui.showTopic('perf');
    expect(screen.order).toEqual(['i1', 'i2']);
    expect(screen.filterKinds('list')).not.toContain('space');
    screen.filter({ priority: ['1'] });
    expect([screen.order, screen.empty]).toEqual([[], 'filtered']);
    screen.filter({});
    expect(screen.order).toEqual(['i1', 'i2']);
  });

  it('lets go of a selected row its filters hide', async () => {
    const { screen, ui } = await setup();
    ui.selected = 'i2';
    screen.filter({ status: ['done'] });
    expect(ui.selected).toBe('i2');
    screen.filter({ status: ['in_progress'] });
    expect(ui.selected).toBeNull();
  });

  it('knows which agent changed a task', async () => {
    const { screen, session, put } = await setup();
    put('task', 'i1', { priority: 1 }, 'claude');
    await session.sync.cycle();
    expect(screen.markOf(screen.tasks[0]!)?.agent).toBe('claude');
  });

  it('says why the list is empty', async () => {
    const { screen, ui, session } = await setup();
    expect(screen.empty).toBeNull();
    screen.filter({ due: ['week'] });
    expect(screen.empty).toBe('filtered');
    for (const id of ['i1', 'i3']) session.replica.edit('task', id, { status: 'done' });
    expect(screen.empty).toBe('done');
    session.replica.edit('topic', 'bare', { name: 'Bare' });
    ui.showTopic('bare');
    expect(screen.empty).toBe('none');
  });

  it('goes through the list one task at a time', async () => {
    const { screen, ui } = await setup();
    ui.showTopic('perf');
    screen.move(1);
    expect(ui.selected).toBe('i1');
    screen.move(1);
    expect(ui.selected).toBe('i2');
    screen.move(-1);
    expect(ui.selected).toBe('i1');
  });
});
