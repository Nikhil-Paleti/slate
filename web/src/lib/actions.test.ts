import { describe, expect, it } from 'vitest';
import {
  addSubtask,
  archiveTask,
  unarchiveTask,
  newTopic,
  moveCard,
  dropNote,
  makeNote,
  moveNote,
  noteGroupKey,
  rename,
  planFor,
  planAt,
  setDoAt,
  setDoOn,
  setTopicStatus,
  setStatus,
  toggleLabel,
} from './actions';
import { NOTES, boardColumns, notesIn, visible } from './view';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { runningEntries } from './time';

function replica() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('label', 'bug', { name: 'bug' });
  r.edit('label', 'any', { name: 'any' });
  r.edit('task', 'i', { title: 'Parent', topic_id: 'proj', labels: ['bug', 'any'], status: 'todo' });
  return r;
}

describe('actions', () => {
  it('plans tasks for a day, keeping their times, and undoes it', () => {
    const r = replica();
    r.edit('task', 'a', { title: 'A', do_on: '2026-12-01', do_at: '09:00', status: 'todo' });
    r.edit('task', 'b', { title: 'B', due: '2026-12-02', status: 'todo' });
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

  it('makes subtasks only one level deep', () => {
    const r = replica();
    const kid = addSubtask(r, r.tasks.get('i')!, '  Kid  ')!;
    expect(r.tasks.get(kid)).toMatchObject({ title: 'Kid', parent_id: 'i', topic_id: 'proj' });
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

  it('makes a task a note by taking its status, but not with subtasks or under a task', () => {
    const r = replica();
    const kid = addSubtask(r, r.tasks.get('i')!, 'Kid')!;
    expect(makeNote(r, r.tasks.get('i')!)).toContain('subtasks');
    expect(makeNote(r, r.tasks.get(kid)!)).toContain('subtask');
    r.edit('task', 'b', { title: 'Read', status: 'backlog', estimate: 30, do_on: '2026-12-20' });
    expect(makeNote(r, r.tasks.get('b')!)).toBeNull();
    expect(r.tasks.get('b')).toMatchObject({ status: null, estimate: 30, do_on: '2026-12-20' });
    expect(addSubtask(r, r.tasks.get('b')!, 'Under a note')).toBeNull();
    const before = r.outbox.length;
    expect(makeNote(r, r.tasks.get('b')!)).toBeNull();
    expect(r.outbox.length).toBe(before);
    setStatus(r, r.tasks.get('b')!, 'todo');
    expect(r.tasks.get('b')!.status).toBe('todo');
  });

  it('drops a card into another column and place', () => {
    const r = replica();
    r.edit('task', 'a', { title: 'a', priority: 2, status: 'todo' });
    r.edit('task', 'b', { title: 'b', priority: 2, status: 'todo' });
    const all = () => [...r.tasks.values()];
    let high = boardColumns(all(), 'priority')[2]!;
    moveCard(r, high, r.tasks.get('i')!, 1);
    high = boardColumns(all(), 'priority')[2]!;
    expect(high.tasks.map((i) => i.id)).toEqual(['a', 'i', 'b']);
    expect(r.tasks.get('i')!.priority).toBe(2);
  });

  it('takes a card in and out of the notes by dragging it', () => {
    const r = replica();
    const col = (by: 'status' | 'priority', key: string) => boardColumns([...r.tasks.values()], by).find((c) => c.key === key)!;
    expect(moveCard(r, col('status', NOTES), r.tasks.get('i')!, 0)).toBeNull();
    expect(r.tasks.get('i')!.status).toBeNull();
    moveCard(r, col('status', 'backlog'), r.tasks.get('i')!, 0);
    expect(r.tasks.get('i')!.status).toBe('backlog');
    // By priority the column names no status, so it's to do.
    moveCard(r, col('priority', NOTES), r.tasks.get('i')!, 0);
    moveCard(r, col('priority', '1'), r.tasks.get('i')!, 0);
    expect(r.tasks.get('i')).toMatchObject({ status: 'todo', priority: 1 });
    // One with subtasks stays where it was, and says why.
    r.edit('task', 'kid', { title: 'kid', parent_id: 'i', status: 'todo' });
    expect(moveCard(r, col('status', NOTES), r.tasks.get('i')!, 0)).toMatch(/subtask/);
    expect(r.tasks.get('i')!.status).toBe('todo');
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
    r.edit('task', 'b', { title: 'b', status: 'todo' });
    r.edit('task', 'c', { title: 'c', status: 'todo' });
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

describe('topics', () => {
  it('adds a topic at the end and sets its status', () => {
    const r = replica();
    const a = newTopic(r, ' Launch ', [])!;
    const b = newTopic(r, 'Hiring', visible(r.topics.values()))!;
    expect(newTopic(r, '  ', [])).toBeNull();
    expect(visible(r.topics.values()).map((p) => p.name)).toEqual(['Launch', 'Hiring']);
    expect(r.topics.get(a)!.status).toBe('active');
    setTopicStatus(r, r.topics.get(b)!, 'paused');
    expect(r.topics.get(b)!.status).toBe('paused');
  });
});

describe('archive', () => {
  it('archives and brings back a task', () => {
    const r = replica();
    archiveTask(r, r.tasks.get('i')!, 5000);
    expect(r.tasks.get('i')!.archived_at).toBe(5000);
    unarchiveTask(r, r.tasks.get('i')!);
    expect(r.tasks.get('i')!.archived_at).toBeNull();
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

    r.edit('topic', 'proj', { name: 'Launch', status: 'done', archived_at: 7000 });
    setTopicStatus(r, r.topics.get('proj')!, 'active');
    expect(r.topics.get('proj')!.archived_at).toBeNull();
  });
});

describe('notes', () => {
  function withNotes() {
    const r = replica();
    for (const [id, position] of [['a', 'g'], ['b', 'n'], ['c', 'u']] as const) {
      r.edit('task', id, { topic_id: 'proj', status: null, title: id.toUpperCase(), position });
    }
    const notes = () => notesIn(r.tasks.values(), 'proj');
    const order = () => notes().map((t) => t.id);
    return { r, notes, order };
  }

  it('reorders a note among the others', () => {
    const { r, notes, order } = withNotes();
    moveNote(r, notes(), r.tasks.get('c')!, 0);
    expect(order()).toEqual(['c', 'a', 'b']);
    moveNote(r, notes(), r.tasks.get('c')!, 2);
    expect(order()).toEqual(['a', 'b', 'c']);
    // Dropped on the group's header, it goes to the end.
    moveNote(r, notes(), r.tasks.get('a')!);
    expect(order()).toEqual(['b', 'c', 'a']);
  });

  it("drops a note in its own topic's group, and in no other topic's", () => {
    const { r, notes, order } = withNotes();
    r.edit('topic', 'proj', { name: 'Launch' });
    r.edit('task', 'own', { space_id: 'home', status: null, title: 'Own', position: 'b' });
    const groups = () => [
      { topic: r.topics.get('proj')!, notes: notes() },
      { topic: null, notes: [r.tasks.get('own')!] },
    ];
    const drop = (id: string, to: string, index?: number) => dropNote(r, groups(), r.tasks.get(id)!, to, index);
    expect(drop('c', noteGroupKey('proj'), 0)).toBe(true);
    expect(order()).toEqual(['c', 'a', 'b']);
    expect(drop('c', noteGroupKey(null), 0)).toBe(false);
    expect(drop('own', noteGroupKey('proj'), 0)).toBe(false);
    expect(order()).toEqual(['c', 'a', 'b']);
  });
});
