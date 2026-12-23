import { describe, expect, it } from 'vitest';
import { Api } from './api';
import { MemoryStore } from './persist';
import { Screen } from './screen.svelte';
import { Session } from './session.svelte';
import { setExpandSubtasks } from './settings';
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
  put('task', 'i2', { title: 'Run sweep', status: 'done', parent_id: 'i1', topic_id: 'perf', old_id: 'WRK-42' });
  put('task', 'i3', { title: 'Buy milk', old_id: 'PER-1', status: 'todo' });
  const storage = memoryStorage();
  const session = new Session({ storage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
  await session.open();
  const ui = new Ui(storage);
  return { server, session, ui, screen: new Screen(session, ui), put };
}

describe('Screen', () => {
  it('shows every task, grouped, with subtasks under their parent', async () => {
    const { screen } = await setup();
    // The done one is in Done, folded under a copy of its parent.
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress', 'Todo', 'Done']);
    expect(screen.order).toEqual(['i1', 'i3', 'i1:done']);
    expect(screen.key(screen.tasks[0]!)).toBe('WRK-41');
    expect(screen.progressOf(screen.tasks[0]!)).toEqual({ done: 1, total: 1 });
    expect(screen.topicProgress.get('perf')).toEqual({ done: 1, total: 2 });
  });

  it('follows the topic choice', async () => {
    const { screen, ui } = await setup();
    expect(screen.order).toEqual(['i1', 'i3', 'i1:done']);
    ui.showTopic('perf');
    expect(screen.title).toBe('Perf dashboard');
    expect(screen.order).toEqual(['i1', 'i1:done']);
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
    expect(screen.order).toEqual(['i1', 'i1:done']);
    expect(screen.filterKinds('list')).not.toContain('space');
    screen.filter({ priority: ['1'] });
    expect([screen.order, screen.empty]).toEqual([[], 'filtered']);
    screen.filter({});
    expect(screen.order).toEqual(['i1', 'i1:done']);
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

  it('folds subtasks with Left and Right, and lists them separately', async () => {
    const { screen, ui, session } = await setup();
    setExpandSubtasks(session.replica, true);
    // Only a highlighted row, not one that was clicked and closed.
    ui.selected = 'i2';
    expect(screen.foldSelected('ArrowLeft')).toBe(false);
    ui.highlight('i2');
    expect(screen.foldSelected('ArrowRight')).toBe(false);
    expect(screen.foldSelected('ArrowLeft')).toBe(true);
    // Its parent's copy in Done, which folds apart from the parent's own row.
    expect([ui.selected, screen.selectedRow]).toEqual(['i1', 'i1:done']);
    expect(screen.foldSelected('ArrowRight')).toBe(false);
    expect(screen.foldSelected('ArrowLeft')).toBe(true);
    expect(screen.order).toEqual(['i1', 'i3', 'i1:done']);
    expect(screen.foldSelected('ArrowRight')).toBe(true);
    expect(screen.order).toEqual(['i1', 'i3', 'i1:done', 'i2']);

    ui.subtasks = 'separate';
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress', 'Todo', 'Done']);
    expect(screen.parentOf(screen.groups[2]!.rows[0]!.task)?.id).toBe('i1');
  });

  it('starts subtasks folded or not by his setting, and keeps what he opened', async () => {
    const { screen, session, ui } = await setup();
    ui.showTopic('perf');
    expect(screen.order).toEqual(['i1', 'i1:done']);
    screen.fold('i1:done', false);
    expect(screen.order).toEqual(['i1', 'i1:done', 'i2']);
    screen.fold('i1:done', true);
    setExpandSubtasks(session.replica, true);
    expect([screen.isOpen('i1:done'), screen.isOpen('i1')]).toEqual([false, true]);
  });

  it('goes through a task and its copy one at a time', async () => {
    const { screen, ui } = await setup();
    ui.showTopic('perf');
    screen.fold('i1:done', false);
    const at = () => [ui.selected, screen.selectedRow];
    screen.move(1);
    expect(at()).toEqual(['i1', 'i1']);
    screen.move(1);
    expect(at()).toEqual(['i1', 'i1:done']);
    // Following along in the side bar keeps its place.
    ui.step('i1');
    expect(at()).toEqual(['i1', 'i1:done']);
    screen.move(1);
    expect(at()).toEqual(['i2', 'i2']);
    screen.move(-1);
    expect(at()).toEqual(['i1', 'i1:done']);
    // Picked anywhere else, it's the task's own row.
    ui.selected = 'i1';
    expect(at()).toEqual(['i1', 'i1']);
  });

  it('saves the subtask choice', () => {
    const storage = memoryStorage();
    expect(new Ui(storage).subtasks).toBe('nested');
    const ui = new Ui(storage);
    ui.subtasks = 'separate';
    ui.save();
    expect(new Ui(storage).subtasks).toBe('separate');
  });
});
