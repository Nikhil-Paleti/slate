import { describe, expect, it } from 'vitest';
import {
  addSubtask,
  archiveTask,
  unarchiveTask,
  newTopic,
  moveCard,
  makeNote,
  rename,
  planFor,
  planAt,
  setDoAt,
  setDoOn,
  setDoUntil,
  setTopicStatus,
  setStatus,
  toggleLabel,
} from './actions';
import { NOTES, boardColumns, visible } from './view';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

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

  it('moves all the days of a task that takes several', () => {
    const r = replica();
    const days = () => {
      const { do_on, do_until } = r.tasks.get('i')!;
      return [do_on, do_until];
    };
    const t = () => r.tasks.get('i')!;
    r.edit('task', 'i', { do_on: '2026-12-23' });
    setDoUntil(r, t(), '2026-12-25');
    expect(days()).toEqual(['2026-12-23', '2026-12-25']);
    setDoOn(r, t(), '2026-12-30');
    expect(days()).toEqual(['2026-12-30', '2027-01-01']);
    // A last day that isn't after the first is no last day.
    setDoUntil(r, t(), '2026-12-30');
    expect(days()).toEqual(['2026-12-30', null]);
    setDoUntil(r, t(), '2026-12-31');
    setDoOn(r, t(), null);
    expect(days()).toEqual([null, null]);
    setDoUntil(r, t(), '2026-12-31');
    expect(days()).toEqual([null, null]);
  });

  it('gives a task that takes several days one more, unless it has that day', () => {
    const r = replica();
    const days = { do_on: '2026-12-21', do_until: '2026-12-23' };
    r.edit('task', 'late', days);
    r.edit('task', 'on', { do_on: '2026-12-23', do_until: '2026-12-26' });
    r.edit('task', 'later', { do_on: '2026-12-28', do_until: '2026-12-29' });
    const get = (id: string) => [r.tasks.get(id)!.do_on, r.tasks.get(id)!.do_until];
    const undo = planFor(r, ['late', 'on', 'later'].map((id) => r.tasks.get(id)!), '2026-12-24');
    expect(get('late')).toEqual(['2026-12-21', '2026-12-24']);
    expect(get('on')).toEqual(['2026-12-23', '2026-12-26']);
    expect(get('later')).toEqual(['2026-12-24', '2026-12-25']);
    undo();
    expect(get('late')).toEqual(['2026-12-21', '2026-12-23']);
    expect(get('later')).toEqual(['2026-12-28', '2026-12-29']);
    // Dragged by one of its days, it moves by as many.
    planAt(r, r.tasks.get('late')!, '2026-12-23', '10:00', '2026-12-22');
    expect(get('late')).toEqual(['2026-12-22', '2026-12-24']);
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

describe('time', () => {
  it('is never started or stopped by a status', () => {
    const r = replica();
    setStatus(r, r.tasks.get('i')!, 'in_progress');
    const col = (key: string) => boardColumns([...r.tasks.values()], 'status', 'nested', ['todo', 'done']).find((c) => c.key === key)!;
    moveCard(r, col('done'), r.tasks.get('i')!, 0);
    expect(r.tasks.get('i')!.status).toBe('done');
    expect(r.timeentries.size).toBe(0);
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
    setStatus(r, r.tasks.get('i')!, 'done');
    archiveTask(r, r.tasks.get('i')!, 2000);
    setStatus(r, r.tasks.get('i')!, 'canceled');
    expect(r.tasks.get('i')!.archived_at).toBe(2000);
    setStatus(r, r.tasks.get('i')!, 'backlog');
    expect(r.tasks.get('i')!.archived_at).toBeNull();

    archiveTask(r, r.tasks.get('i')!, 5000);
    setStatus(r, r.tasks.get('i')!, 'todo');
    expect(r.tasks.get('i')!.archived_at).toBe(5000);

    r.edit('topic', 'proj', { name: 'Launch', status: 'done', archived_at: 7000 });
    setTopicStatus(r, r.topics.get('proj')!, 'active');
    expect(r.topics.get('proj')!.archived_at).toBeNull();
  });
});

describe('notes', () => {
  it('reorder among the others in the Notes column', () => {
    const r = replica();
    for (const [id, position] of [['a', 'g'], ['b', 'n'], ['c', 'u']] as const) r.edit('task', id, { status: null, title: id, position });
    const notes = () => boardColumns([...r.tasks.values()], 'status')[0]!;
    const move = (id: string, index: number) => {
      expect(moveCard(r, notes(), r.tasks.get(id)!, index)).toBeNull();
      return notes().tasks.map((t) => t.id);
    };
    expect(move('c', 0)).toEqual(['c', 'a', 'b']);
    expect(move('c', 2)).toEqual(['a', 'b', 'c']);
    expect(r.tasks.get('c')!.status).toBeNull();
  });
});
