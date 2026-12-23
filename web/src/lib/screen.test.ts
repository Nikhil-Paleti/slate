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
    // The done one is in Done, folded under a copy of its parent.
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress', 'Done']);
    expect(screen.order).toEqual(['i1', 'i1:done']);
    expect(screen.key(screen.tasks[0]!)).toBe('WRK-41');
    expect(screen.progressOf(screen.tasks[0]!)).toEqual({ done: 1, total: 1 });
    expect(screen.projectProgress.get('perf')).toEqual({ done: 1, total: 2 });
  });

  it('follows the space and topic choices', async () => {
    const { screen, ui } = await setup();
    ui.showSpace('all');
    expect(screen.order).toEqual(['i1', 'i3', 'i1:done']);
    ui.showSpace('w');
    ui.showProject('perf');
    expect(screen.title).toBe('Perf dashboard');
    expect(screen.order).toEqual(['i1', 'i1:done']);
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
    expect(screen.order).toEqual(['i1', 'i1:done']);
    expect(screen.filterKinds('list')).not.toContain('area');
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
    ui.showSpace('p');
    session.replica.edit('task', 'i3', { status: 'done' });
    screen.filter({ status: ['in_progress'] });
    expect(screen.empty).toBe('done');
    session.replica.edit('project', 'perf', { space_id: 'p' });
    ui.showProject('perf');
    expect(screen.empty).toBe('none');
  });

  it('folds subtasks with Left and Right, and lists them separately', async () => {
    const { screen, ui, session } = await setup();
    setExpandSubtasks(session.replica, true);
    ui.selected = 'i2';
    expect(screen.foldSelected('ArrowRight')).toBe(false);
    expect(screen.foldSelected('ArrowLeft')).toBe(true);
    // Its parent's copy in Done, which folds apart from the parent's own row.
    expect([ui.selected, screen.selectedRow]).toEqual(['i1', 'i1:done']);
    expect(screen.foldSelected('ArrowRight')).toBe(false);
    expect(screen.foldSelected('ArrowLeft')).toBe(true);
    expect(screen.order).toEqual(['i1', 'i1:done']);
    expect(screen.foldSelected('ArrowRight')).toBe(true);
    expect(screen.order).toEqual(['i1', 'i1:done', 'i2']);

    ui.subtasks = 'separate';
    expect(screen.groups.map((g) => g.name)).toEqual(['In progress', 'Done']);
    expect(screen.parentOf(screen.groups[1]!.rows[0]!.task)?.id).toBe('i1');
  });

  it('starts subtasks folded or not by his setting, and keeps what he opened', async () => {
    const { screen, session } = await setup();
    expect(screen.order).toEqual(['i1', 'i1:done']);
    screen.fold('i1:done', false);
    expect(screen.order).toEqual(['i1', 'i1:done', 'i2']);
    screen.fold('i1:done', true);
    setExpandSubtasks(session.replica, true);
    expect([screen.isOpen('i1:done'), screen.isOpen('i1')]).toEqual([false, true]);
  });

  it('goes through a task and its copy one at a time', async () => {
    const { screen, ui } = await setup();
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
