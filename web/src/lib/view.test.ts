import { describe, expect, it } from 'vitest';
import type { AgentEdit } from './persist';
import { blank, type Topic, type Task } from './types';
import {
  spaceNotesIn,
  NONE,
  agentEditText,
  agentMarks,
  ago,
  sinceText,
  firstLine,
  percent,
  boardColumns,
  dayLabel,
  dueLabel,
  planLabel,
  groupTasks,
  taskKey,
  tasksOnly,
  topicProgress,
} from './view';

const NOW = new Date(2026, 11, 6, 12, 0); // Sun Dec 6, 2026, local time

function task(id: string, fields: Partial<Task> = {}): Task {
  return { ...blank('task', id), title: id, status: 'todo', created: 1, ...fields };
}

describe('view', () => {
  it('labels due dates the way people say them', () => {
    const at = (due: string, status: Task['status'] = 'todo') => dueLabel(task('a', { due, status }), NOW);
    expect(at('2026-12-06')).toEqual({ text: 'Today', urgent: true });
    expect(at('2026-12-07')).toEqual({ text: 'Tomorrow', urgent: false });
    expect(at('2026-12-05')).toEqual({ text: 'Yesterday', urgent: true });
    expect(at('2026-12-01', 'done')).toEqual({ text: 'Dec 1', urgent: false });
    expect(at('2026-12-18')?.text).toBe('Dec 18');
    expect(at('2027-01-04')?.text).toBe('Jan 4');
    expect(at('2025-12-20')?.text).toBe('Dec 2025');
    expect(at('2027-09-01')?.text).toBe('Sep 2027');
    expect(dueLabel(task('a'), NOW)).toBeNull();
  });

  it('writes the days a task takes, late once the last is past', () => {
    const at = (from: string, to: string) => planLabel(task('a', { status: 'todo' }), { from, to }, NOW);
    expect(at('2026-12-06', '2026-12-06')).toEqual({ text: 'Today', urgent: false });
    expect(at('2026-12-04', '2026-12-06')).toEqual({ text: 'Dec 4 – 6', urgent: false });
    expect(at('2026-12-30', '2027-01-02')).toEqual({ text: 'Dec 30 – Jan 2', urgent: false });
    expect(at('2026-12-04', '2026-12-05')).toEqual({ text: 'Dec 4 – 5', urgent: true });
    expect(planLabel(task('a'), null, NOW)).toBeNull();
  });

  it('labels a day this year without the year, and before with it', () => {
    expect(dayLabel(new Date(2026, 10, 3).getTime(), NOW)).toBe('Nov 3');
    expect(dayLabel(new Date(2025, 11, 20).getTime(), NOW)).toBe('Dec 20, 2025');
  });

  it('names a task by its old id if it had one, else its short id', () => {
    expect(taskKey(task('a', { old_id: 'WRK-41', short_id: '7k3m9x2q' }))).toBe('WRK-41');
    expect(taskKey(task('a', { short_id: '7k3m9x2q' }))).toBe('7k3m9x2q');
    expect(taskKey(task('a'))).toBe('…');
  });

  it('says how long ago in short form', () => {
    const now = 10_000_000;
    expect(ago(now - 5_000, now)).toBe('now');
    expect(ago(now - 120_000, now)).toBe('2m');
    expect(sinceText(now - 5_000, now)).toBe('just now');
    expect(sinceText(now - 120_000, now)).toBe('2m ago');
    expect(ago(now - 3 * 3_600_000, now)).toBe('3h');
  });

  it('picks the live tasks, and no notes', () => {
    const all = [
      task('a', { status: 'in_progress' }),
      task('b', {}),
      task('c', { due: '2026-12-10' }),
      task('d', { due: '2026-12-30' }),
      task('e', { due: '2026-12-01', status: 'done' }),
      task('f', { deleted: true }),
      task('g', { status: null }),
    ];
    const ids = (xs: Task[]) => xs.map((i) => i.id);
    expect(ids(tasksOnly(all))).toEqual(['a', 'b', 'c', 'd', 'e']);
  });

  it('says once that an agent made a task, and lists what it changed later', () => {
    const edit = (field: string, at: number, created = false): AgentEdit => ({
      key: `task/a/${field}`,
      entity: 'task',
      id: 'a',
      field,
      agent: 'claude',
      value: 1,
      prev: undefined,
      hadPrev: !created,
      created,
      at,
    });
    const marks = agentMarks([edit('made', 5000, true), edit('status', 5001), edit('priority', 5002), edit('due', 90_000)]);
    expect(marks.get('a')!.map((e) => e.field)).toEqual(['due', 'made']);
    // Changes to a task the person made all show.
    expect(agentMarks([edit('status', 5001), edit('priority', 5002)]).get('a')).toHaveLength(2);
  });

  it('says what an agent did in plain words', () => {
    const text = (field: string, value: unknown, prev: unknown = null, created = false) =>
      agentEditText({ key: '', entity: 'task', id: 'a', field, agent: 'claude', value, prev, hadPrev: true, created, at: 1 });
    expect(text('made', true, undefined, true)).toBe('Made');
    expect(text('priority', 1, 3)).toBe('Priority raised');
    expect(text('do_on', '2026-12-24')).toBe('Day changed');
    expect(text('estimate', 60)).toBe('Estimate changed');
    expect(text('archived_at', 5)).toBe('Archived');
    expect(text('archived_at', null, 5)).toBe('Unarchived');
  });

  it('groups by status, urgent first', () => {
    const groups = groupTasks(
      [
        task('low', { priority: 4 }),
        task('urgent', { priority: 1 }),
        task('none', { priority: 0 }),
        task('doing', { status: 'in_progress', priority: 2 }),
        task('later', { status: 'backlog' }),
        task('did', { status: 'done' }),
      ],
      'status',
    );
    expect(groups.map((g) => [g.name, ...g.tasks.map((t) => t.id)])).toEqual([
      ['In progress', 'doing'],
      ['Todo', 'urgent', 'low', 'none'],
      ['Backlog', 'later'],
      ['Done', 'did'],
    ]);
  });

  it('lists notes after the open work, before what is done, and after a topic’s tasks', () => {
    const cards = [
      task('n2', { status: null, topic_id: 'p', created: 2 }),
      task('n1', { status: null, created: 1 }),
      task('t', { priority: 4, topic_id: 'p' }),
      task('d', { status: 'done' }),
    ];
    const rows = (gs: ReturnType<typeof groupTasks>) => gs.map((g) => [g.name, ...g.tasks.map((t) => t.id)]);
    expect(rows(groupTasks(cards, 'status'))).toEqual([['Todo', 't'], ['Notes', 'n1', 'n2'], ['Done', 'd']]);
    expect(rows(groupTasks(cards, 'priority'))).toEqual([['Low', 't'], ['No priority', 'd'], ['Notes', 'n1', 'n2']]);
    const topic = { ...blank('topic', 'p'), name: 'Decoder' };
    expect(rows(groupTasks(cards, 'topic', undefined, [topic]))).toEqual([['Decoder', 't', 'n2'], ['No topic', 'd', 'n1']]);
  });

  it('groups a topic’s list by frame, frames in canvas order and the rest under No frame', () => {
    const tasks = [
      task('loose', { status: 'todo' }),
      task('read', { status: 'todo' }),
      task('ship', { status: 'done' }),
      task('stale', { status: 'todo' }),
    ];
    const at: Record<string, string> = { read: 'f1', ship: 'f2', stale: 'gone' };
    const frames = { frames: [{ id: 'f1', name: 'Reading' }, { id: 'f2', name: '' }, { id: 'f3', name: 'Empty' }], of: (t: Task) => at[t.id] ?? null };
    const groups = groupTasks(tasks, 'frame', frames);
    expect(groups.map((g) => [g.key, g.name, g.frame, g.tasks.length])).toEqual([
      ['f1', 'Reading', 'f1', 1],
      ['f2', 'Untitled frame', 'f2', 1],
      // An empty frame shows too, so a row can be dragged into it.
      ['f3', 'Empty', 'f3', 0],
      ['no-frame', 'No frame', null, 2],
    ]);
    // Off a topic's page there are no frames: by status instead.
    expect(groupTasks(tasks, 'frame').map((g) => g.name)).toEqual(['Todo', 'Done']);
  });

  it('groups by priority', () => {
    const groups = groupTasks([task('a', { priority: 3 }), task('b', { priority: 1 })], 'priority');
    expect(groups.map((g) => g.name)).toEqual(['Urgent', 'Medium']);
  });

  it('counts a topic’s progress, leaving canceled out', () => {
    const all = [
      task('a', { topic_id: 'proj' }),
      task('b', { status: 'done', topic_id: 'proj' }),
      task('c', { status: 'canceled', topic_id: 'proj' }),
      task('d', {}),
    ];
    expect(topicProgress({ ...blank('topic', 'proj') }, all)).toEqual({ done: 1, total: 2 });
  });

  it('lays out board columns, open tasks in their own order', () => {
    const cols = boardColumns(
      [
        task('a', { priority: 2, position: 'm' }),
        task('b', { priority: 2, position: 'c' }),
        task('c', { priority: 2, status: 'done' }),
        task('d', { priority: 1, status: 'in_progress' }),
      ],
      'priority',
    );
    expect(cols.map((c) => c.name)).toEqual(['Notes', 'Urgent', 'High', 'Medium', 'Low', 'No priority']);
    expect(cols[2]!.tasks.map((i) => i.id)).toEqual(['b', 'a']);
    const byStatus = boardColumns([task('d', { status: 'in_progress' })], 'status');
    expect(byStatus.map((c) => [c.name, c.tasks.length])).toEqual([
      ['Notes', 0],
      ['Backlog', 0],
      ['Todo', 0],
      ['In progress', 1],
    ]);
    // A status filter picks the columns, closed ones too.
    const picked = boardColumns([task('e', { status: 'done' })], 'status', ['done', 'todo']);
    expect(picked.map((c) => [c.name, c.tasks.length])).toEqual([
      ['Todo', 0],
      ['Done', 1],
    ]);
  });

  it('gives notes a column of their own, first, in their own order', () => {
    const cards = [task('n2', { status: null, position: 'm' }), task('n1', { status: null, position: 'c', priority: 1 }), task('t', { priority: 1 })];
    const ids = (cols: ReturnType<typeof boardColumns>) => cols.filter((c) => c.tasks.length).map((c) => [c.name, ...c.tasks.map((i) => i.id)]);
    expect(ids(boardColumns(cards, 'status'))).toEqual([['Notes', 'n1', 'n2'], ['Todo', 't']]);
    expect(ids(boardColumns(cards, 'priority'))).toEqual([['Notes', 'n1', 'n2'], ['Urgent', 't']]);
    expect(boardColumns(cards.slice(0, 2), 'status', [NONE]).map((c) => c.name)).toEqual(['Notes']);
  });
});

describe('space notes', () => {
  const space = (id: string) => ({ ...blank('space', id), name: id });
  const topic = (id: string, fields: Partial<Topic> = {}) => ({ ...blank('topic', id), ...fields });
  const note = (id: string, fields: Partial<Task>) => task(id, { status: null, ...fields });
  // Shed is in Home and Garden; Attic, in Home, is archived.
  const shed = topic('shed', { space_id: 'home' });
  const attic = topic('attic', { space_id: 'home', archived_at: 5 });
  const rows = {
    topics: new Map([shed, attic].map((p) => [p.id, p])),
    spaces: new Map(['home', 'garden'].map((id) => [id, space(id)])),
    moreSpaces: new Map([
      ['shed', ['garden']],
      ['both', ['garden']],
    ]),
  };
  const notes = [
    note('in-shed', { topic_id: 'shed' }),
    note('own', { space_id: 'home' }),
    note('both', { space_id: 'home' }),
    note('old', { topic_id: 'attic' }),
    task('work', { topic_id: 'shed' }),
  ];
  const inSpace = (id: string) => spaceNotesIn(notes, id, [shed], rows).map((t) => t.id);

  it("brings a shared topic's notes to each of its spaces, beside the space's own", () => {
    expect(inSpace('home')).toEqual(['in-shed', 'own', 'both']);
    expect(inSpace('garden')).toEqual(['in-shed', 'both']);
  });
});

describe('topic cards', () => {
  it('rounds the percent and reads the first line', () => {
    expect(percent({ done: 1, total: 3 })).toBe(33);
    expect(percent({ done: 0, total: 0 })).toBe(0);
    expect(firstLine('\n## Ship **v1** by [Friday](https://x.test)\nmore')).toBe('Ship v1 by Friday');
  });
});
