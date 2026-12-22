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
  const put = (entity: 'space' | 'task' | 'project', id: string, fields: Record<string, unknown>, agent?: string) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil', agent);
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('project', 'perf', { space_id: 'w', name: 'Perf dashboard' });
  put('task', 'i1', { space_id: 'w', title: 'Profile the sweep', status: 'in_progress', project_id: 'perf', number: 41 });
  put('task', 'i2', { space_id: 'w', title: 'Run sweep', status: 'done', parent_id: 'i1', project_id: 'perf', number: 42 });
  put('task', 'i3', { space_id: 'p', title: 'Buy milk', number: 1 });
  const storage = memoryStorage();
  const session = new Session({ storage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
  await session.open();
  const ui = new Ui(storage);
  return { server, session, ui, screen: new Screen(session, ui), put };
}

describe('Screen', () => {
  it('shows the first space, grouped, with subtasks under their parent', async () => {
    const { screen } = await setup();
    expect(screen.space).toBe('w');
    expect(screen.spaceName).toBe('Work');
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress']);
    expect(screen.order).toEqual(['i1', 'i2']);
    expect(screen.key(screen.tasks[0]!)).toBe('WRK-41');
    expect(screen.progressOf(screen.tasks[0]!)).toEqual({ done: 1, total: 1 });
    expect(screen.projectProgress.get('perf')).toEqual({ done: 1, total: 2 });
  });

  it('follows the space, view and topic choices', async () => {
    const { screen, ui } = await setup();
    ui.showSpace('all');
    expect(screen.order).toEqual(['i1', 'i2', 'i3']);
    ui.showView('in_progress');
    expect(screen.order).toEqual(['i1']);
    ui.showSpace('w');
    ui.showProject('perf');
    expect(screen.title).toBe('Perf dashboard');
    expect(screen.order).toEqual(['i1', 'i2']);
  });

  it('narrows each page by its own filters', async () => {
    const { screen, ui } = await setup();
    screen.filter({ status: ['in_progress'] });
    expect(screen.order).toEqual(['i1']);
    expect(screen.filterOptions('status').filter((o) => o.count).map((o) => [o.name, o.count, o.picked])).toEqual([
      ['In progress', 1, true],
      ['Done', 1, false],
    ]);
    // Another space's Inbox and a topic's page have theirs.
    ui.showSpace('p');
    expect(screen.order).toEqual(['i3']);
    ui.showSpace('w');
    expect(screen.order).toEqual(['i1']);
    ui.showProject('perf');
    expect(screen.order).toEqual(['i1', 'i2']);
    expect(screen.filterKinds).not.toContain('area');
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
    ui.showView('due_soon');
    expect(screen.empty).toBe('filtered');
    ui.showSpace('p');
    session.replica.edit('task', 'i3', { status: 'done' });
    ui.showView('in_progress');
    expect(screen.empty).toBe('done');
    session.replica.edit('project', 'perf', { space_id: 'p' });
    ui.showProject('perf');
    expect(screen.empty).toBe('none');
  });

  it('folds subtasks with Left and Right, and lists them separately', async () => {
    const { screen, ui } = await setup();
    ui.selected = 'i2';
    expect(screen.foldSelected('ArrowRight')).toBe(false);
    expect(screen.foldSelected('ArrowLeft')).toBe(true);
    expect(ui.selected).toBe('i1');
    expect(screen.foldSelected('ArrowRight')).toBe(false);
    expect(screen.foldSelected('ArrowLeft')).toBe(true);
    expect(screen.order).toEqual(['i1']);
    expect(screen.foldSelected('ArrowRight')).toBe(true);
    expect(screen.order).toEqual(['i1', 'i2']);

    ui.subtasks = 'separate';
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress', 'Done']);
    expect(screen.parentOf(screen.groups[1]!.rows[0]!.task)?.id).toBe('i1');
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
