import { describe, expect, it } from 'vitest';
import {
  addSubtask,
  archiveProject,
  archiveTask,
  unarchiveProject,
  unarchiveTask,
  createProject,
  moveCard,
  dropNote,
  moveNote,
  noteGroupKey,
  moveToSpace,
  rename,
  planFor,
  planAt,
  setDoAt,
  setDoOn,
  setProjectStatus,
  setKind,
  setStatus,
  toggleLabel,
} from './actions';
import { boardColumns, notesIn, visible } from './view';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { runningEntries } from './time';

function replica() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'w', { key: 'WRK' });
  r.edit('space', 'p', { key: 'PER' });
  r.edit('label', 'bug', { space_id: 'w', name: 'bug' });
  r.edit('label', 'any', { space_id: null, name: 'any' });
  r.edit('task', 'i', { space_id: 'w', title: 'Parent', project_id: 'proj', labels: ['bug', 'any'] });
  return r;
}

describe('actions', () => {
  it('plans tasks for a day, keeping their times, and undoes it', () => {
    const r = replica();
    r.edit('task', 'a', { space_id: 'w', title: 'A', do_on: '2026-12-01', do_at: '09:00' });
    r.edit('task', 'b', { space_id: 'w', title: 'B', due: '2026-12-02' });
    const undo = planFor(r, [r.tasks.get('a')!, r.tasks.get('b')!], '2026-12-06');
    expect([r.tasks.get('a')!.do_on, r.tasks.get('a')!.do_at, r.tasks.get('b')!.do_on]).toEqual(['2026-12-06', '09:00', '2026-12-06']);
    undo();
    expect([r.tasks.get('a')!.do_on, r.tasks.get('b')!.do_on]).toEqual(['2026-12-01', null]);
  });

  it('plans a time on its day, today when it has none, and clears both together', () => {
    const r = replica();
    const t = () => r.tasks.get('i')!;
    expect(setDoAt(r, t(), '10:00', '2026-12-21')).toBe(true);
    expect([t().do_on, t().do_at]).toEqual(['2026-12-21', '10:00']);
    setDoOn(r, t(), '2026-12-24');
    expect([t().do_on, t().do_at]).toEqual(['2026-12-24', '10:00']);
    expect(setDoAt(r, t(), '10am', '2026-12-21')).toBe(false);
    setDoOn(r, t(), null);
    expect([t().do_on, t().do_at]).toEqual([null, null]);
  });

  it('plans a task at a day and time from the calendar, and undoes it', () => {
    const r = replica();
    const t = () => r.tasks.get('i')!;
    const undo = planAt(r, t(), '2026-12-22', '14:30');
    expect([t().do_on, t().do_at]).toEqual(['2026-12-22', '14:30']);
    undo();
    expect([t().do_on, t().do_at]).toEqual([null, null]);
  });

  it('moves a task and its subtasks, dropping what belonged to the old space', () => {
    const r = replica();
    const kid = addSubtask(r, r.tasks.get('i')!, 'Kid')!;
    moveToSpace(r, r.tasks.get('i')!, 'p');
    for (const id of ['i', kid]) {
      const x = r.tasks.get(id)!;
      expect(x.space_id).toBe('p');
      expect(x.project_id).toBeNull();
    }
    expect(r.tasks.get('i')!.labels).toEqual(['any']);
    // space_id goes first so the server sees the new space before the rest.
    expect(r.outbox.filter((c) => c.id === 'i').slice(-3).map((c) => c.field)).toEqual([
      'space_id',
      'project_id',
      'labels',
    ]);
  });

  it('makes subtasks only one level deep', () => {
    const r = replica();
    const kid = addSubtask(r, r.tasks.get('i')!, '  Kid  ')!;
    expect(r.tasks.get(kid)).toMatchObject({ title: 'Kid', parent_id: 'i', space_id: 'w', project_id: 'proj' });
    expect(addSubtask(r, r.tasks.get(kid)!, 'Grandkid')).toBeNull();
    expect(addSubtask(r, r.tasks.get('i')!, '   ')).toBeNull();
  });

  it('skips edits that change nothing', () => {
    const r = replica();
    const before = r.outbox.length;
    rename(r, r.tasks.get('i')!, ' Parent ');
    expect(r.outbox.length).toBe(before);
    toggleLabel(r, r.tasks.get('i')!, 'bug');
    expect(r.tasks.get('i')!.labels).toEqual(['any']);
  });

  it('makes a task a note only when it has a home and no subtasks, parent or timer', () => {
    const r = replica();
    const kid = addSubtask(r, r.tasks.get('i')!, 'Kid')!;
    expect(setKind(r, r.tasks.get('i')!, 'note')).toContain('subtasks');
    expect(setKind(r, r.tasks.get(kid)!, 'note')).toContain('subtask');
    r.edit('task', 'b', { space_id: 'w', title: 'Read', status: 'backlog' });
    expect(setKind(r, r.tasks.get('b')!, 'note')).toBe('A note needs a topic or an area: give it one first.');
    expect(r.tasks.get('b')!.kind ?? 'task').toBe('task');
    r.edit('task', 'b', { interest_id: 'k' });
    expect(setKind(r, r.tasks.get('b')!, 'note')).toBeNull();
    expect(r.tasks.get('b')).toMatchObject({ kind: 'note', status: 'todo' });
    expect(addSubtask(r, r.tasks.get('b')!, 'Under a note')).toBeNull();
    expect(setKind(r, r.tasks.get('b')!, 'task')).toBeNull();
    expect(r.tasks.get('b')!.kind).toBe('task');
    setStatus(r, r.tasks.get('b')!, 'in_progress', 5000);
    expect(setKind(r, r.tasks.get('b')!, 'note')).toContain('timer');
    expect(r.tasks.get('b')!.kind).toBe('task');
  });

  it('drops a card into another column and place', () => {
    const r = replica();
    r.edit('task', 'a', { space_id: 'w', title: 'a', priority: 2 });
    r.edit('task', 'b', { space_id: 'w', title: 'b', priority: 2 });
    const all = () => [...r.tasks.values()];
    let high = boardColumns(all(), 'priority')[1]!;
    moveCard(r, high, r.tasks.get('i')!, 1);
    high = boardColumns(all(), 'priority')[1]!;
    expect(high.tasks.map((i) => i.id)).toEqual(['a', 'i', 'b']);
    expect(r.tasks.get('i')!.priority).toBe(2);
  });
});

describe('the timer follows status', () => {
  const T = Date.UTC(2026, 11, 10, 17, 0);
  const running = (r: Replica) => runningEntries(r.timeentries.values())[0] ?? null;

  it('starts on In progress and stops on Done or Canceled', () => {
    const r = replica();
    setStatus(r, r.tasks.get('i')!, 'in_progress', T);
    expect(running(r)).toMatchObject({ task_id: 'i', started_at: T });
    setStatus(r, r.tasks.get('i')!, 'done', T + 60_000);
    expect(running(r)).toBeNull();
    expect([...r.timeentries.values()][0]!.ended_at).toBe(T + 60_000);

    setStatus(r, r.tasks.get('i')!, 'in_progress', T + 120_000);
    setStatus(r, r.tasks.get('i')!, 'canceled', T + 180_000);
    expect(running(r)).toBeNull();
  });

  it("stamps the timer by the server-corrected clock, not the device's", () => {
    const r = replica();
    r.clock.offset = 3_600_000; // this device is an hour behind
    const before = Date.now();
    const board = boardColumns([...r.tasks.values()], 'status');
    moveCard(r, board.find((c) => c.status === 'in_progress')!, r.tasks.get('i')!, 0);
    expect(running(r)!.started_at).toBeGreaterThanOrEqual(before + 3_600_000);
    setStatus(r, r.tasks.get('i')!, 'done');
    expect([...r.timeentries.values()][0]!.ended_at).toBeGreaterThanOrEqual(before + 3_600_000);
  });

  it('starting another task runs beside the first, and Done stops only its own', () => {
    const r = replica();
    r.edit('task', 'b', { space_id: 'w', title: 'b' });
    r.edit('task', 'c', { space_id: 'w', title: 'c' });
    setStatus(r, r.tasks.get('i')!, 'in_progress', T);
    setStatus(r, r.tasks.get('b')!, 'in_progress', T + 60_000);
    expect(runningEntries(r.timeentries.values()).map((e) => e.task_id)).toEqual(['b', 'i']);
    setStatus(r, r.tasks.get('i')!, 'done', T + 120_000);
    expect(runningEntries(r.timeentries.values()).map((e) => e.task_id)).toEqual(['b']);
    setStatus(r, r.tasks.get('c')!, 'done', T + 180_000);
    expect(running(r)?.task_id).toBe('b');
  });

  it('leaves the timer alone for other moves', () => {
    const r = replica();
    setStatus(r, r.tasks.get('i')!, 'in_progress', T);
    setStatus(r, r.tasks.get('i')!, 'todo', T + 60_000);
    expect(running(r)?.task_id).toBe('i');
  });

  it('follows a card dropped into a status column', () => {
    const r = replica();
    const doing = boardColumns([...r.tasks.values()], 'status').find((c) => c.status === 'in_progress')!;
    moveCard(r, doing, r.tasks.get('i')!, 0, T);
    expect(running(r)?.task_id).toBe('i');
    const todo = boardColumns([...r.tasks.values()], 'status').find((c) => c.status === 'todo')!;
    moveCard(r, todo, r.tasks.get('i')!, 0, T + 60_000);
    expect(running(r)?.task_id).toBe('i');
  });
});

describe('projects', () => {
  it('adds a topic at the end of its space and sets its status', () => {
    const r = replica();
    const a = createProject(r, 'w', ' Launch ', [])!;
    const b = createProject(r, 'w', 'Hiring', visible(r.projects.values(), 'w'))!;
    expect(createProject(r, 'w', '  ', [])).toBeNull();
    expect(visible(r.projects.values(), 'w').map((p) => p.name)).toEqual(['Launch', 'Hiring']);
    expect(r.projects.get(a)!.status).toBe('active');
    setProjectStatus(r, r.projects.get(b)!, 'paused');
    expect(r.projects.get(b)!.status).toBe('paused');
  });
});

describe('archive', () => {
  it('archives and brings back tasks and topics', () => {
    const r = replica();
    archiveTask(r, r.tasks.get('i')!, 5000);
    expect(r.tasks.get('i')!.archived_at).toBe(5000);
    unarchiveTask(r, r.tasks.get('i')!);
    expect(r.tasks.get('i')!.archived_at).toBeNull();
    r.edit('project', 'proj', { space_id: 'w', name: 'Launch' });
    archiveProject(r, r.projects.get('proj')!, 6000);
    expect(r.projects.get('proj')!.archived_at).toBe(6000);
    unarchiveProject(r, r.projects.get('proj')!);
    expect(r.projects.get('proj')!.archived_at).toBeNull();
  });

  it('brings work back when it reopens, not when it moves along', () => {
    const r = replica();
    setStatus(r, r.tasks.get('i')!, 'done', 1000);
    archiveTask(r, r.tasks.get('i')!, 2000);
    setStatus(r, r.tasks.get('i')!, 'canceled', 3000);
    expect(r.tasks.get('i')!.archived_at).toBe(2000);
    setStatus(r, r.tasks.get('i')!, 'backlog', 4000);
    expect(r.tasks.get('i')!.archived_at).toBeNull();

    archiveTask(r, r.tasks.get('i')!, 5000);
    setStatus(r, r.tasks.get('i')!, 'todo', 6000);
    expect(r.tasks.get('i')!.archived_at).toBe(5000);

    r.edit('project', 'proj', { space_id: 'w', name: 'Launch', status: 'done' });
    archiveProject(r, r.projects.get('proj')!, 7000);
    setProjectStatus(r, r.projects.get('proj')!, 'active');
    expect(r.projects.get('proj')!.archived_at).toBeNull();
  });
});

describe('notes', () => {
  function withNotes() {
    const r = replica();
    for (const [id, position, status] of [
      ['a', 'g', 'todo'],
      ['b', 'n', 'todo'],
      ['c', 'u', 'todo'],
      ['d', 'n', 'done'],
    ] as const) {
      r.edit('task', id, { space_id: 'w', project_id: 'proj', kind: 'note', title: id.toUpperCase(), position, status });
    }
    const notes = () => notesIn(r.tasks.values(), 'proj');
    const order = () => ({ open: notes().open.map((t) => t.id), done: notes().done.map((t) => t.id) });
    return { r, notes, order };
  }

  it('reorders a note among the others', () => {
    const { r, notes, order } = withNotes();
    moveNote(r, notes(), r.tasks.get('c')!, 'open', 0);
    expect(order().open).toEqual(['c', 'a', 'b']);
    moveNote(r, notes(), r.tasks.get('c')!, 'open', 2);
    expect(order().open).toEqual(['a', 'b', 'c']);
  });

  it('puts a note away in Done and brings one back', () => {
    const { r, notes, order } = withNotes();
    moveNote(r, notes(), r.tasks.get('a')!, 'done', 0);
    expect(order()).toEqual({ open: ['b', 'c'], done: ['a', 'd'] });
    expect(r.tasks.get('a')!.status).toBe('done');
    // Dropped on Notes' header, it goes to the end.
    moveNote(r, notes(), r.tasks.get('d')!, 'open');
    expect(order()).toEqual({ open: ['b', 'c', 'd'], done: ['a'] });
    expect(r.tasks.get('d')!.status).toBe('todo');
  });

  it("drops a note in its own topic's group or in Done, and in no other topic's", () => {
    const { r, notes, order } = withNotes();
    r.edit('project', 'proj', { space_id: 'w', name: 'Launch' });
    r.edit('task', 'own', { space_id: 'w', interest_id: 'home', kind: 'note', title: 'Own', position: 'b', status: 'todo' });
    const groups = () => [
      { project: r.projects.get('proj')!, notes: notes().open },
      { project: null, notes: [r.tasks.get('own')!] },
    ];
    const drop = (id: string, to: string, index?: number) => dropNote(r, groups(), notes().done, r.tasks.get(id)!, to, index);
    expect(drop('c', noteGroupKey('proj'), 0)).toBe(true);
    expect(order().open).toEqual(['c', 'a', 'b']);
    expect(drop('c', noteGroupKey(null), 0)).toBe(false);
    expect(drop('own', noteGroupKey('proj'), 0)).toBe(false);
    expect(order().open).toEqual(['c', 'a', 'b']);
    expect(drop('b', 'done')).toBe(true);
    expect(order()).toEqual({ open: ['c', 'a'], done: ['d', 'b'] });
    expect(drop('d', noteGroupKey('proj'))).toBe(true);
    expect(order()).toEqual({ open: ['c', 'a', 'd'], done: ['b'] });
  });
});
