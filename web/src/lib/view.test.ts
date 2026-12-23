import { describe, expect, it } from 'vitest';
import type { AgentEdit } from './persist';
import { blank, type Project, type Space, type Task } from './types';
import {
  agentEditText,
  agentMarks,
  interestNotesIn,
  notesIn,
  ago,
  sinceText,
  firstLine,
  percent,
  boardColumns,
  dayLabel,
  dueLabel,
  groupTasks,
  taskKey,
  deletedSpaces,
  tasksIn,
  projectProgress,
  subProgress,
} from './view';

const NOW = new Date(2026, 11, 6, 12, 0); // Sun Dec 6, 2026, local time

function task(id: string, fields: Partial<Task> = {}): Task {
  return { ...blank('task', id), space_id: 'w', title: id, created: 1, ...fields };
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

  it('labels a day this year without the year, and before with it', () => {
    expect(dayLabel(new Date(2026, 10, 3).getTime(), NOW)).toBe('Nov 3');
    expect(dayLabel(new Date(2025, 11, 20).getTime(), NOW)).toBe('Dec 20, 2025');
  });

  it('names tasks by space key and number', () => {
    const spaces = new Map<string, Space>([['w', { ...blank('space', 'w'), key: 'WRK' }]]);
    expect(taskKey(task('a', { number: 41 }), spaces)).toBe('WRK-41');
    expect(taskKey(task('a'), spaces)).toBe('WRK-…');
  });

  it('says how long ago in short form', () => {
    const now = 10_000_000;
    expect(ago(now - 5_000, now)).toBe('now');
    expect(ago(now - 120_000, now)).toBe('2m');
    expect(sinceText(now - 5_000, now)).toBe('just now');
    expect(sinceText(now - 120_000, now)).toBe('2m ago');
    expect(ago(now - 3 * 3_600_000, now)).toBe('3h');
  });

  it('picks the live tasks of a space', () => {
    const all = [
      task('a', { status: 'in_progress' }),
      task('b', { space_id: 'p' }),
      task('c', { due: '2026-12-10' }),
      task('d', { due: '2026-12-30' }),
      task('e', { due: '2026-12-01', status: 'done' }),
      task('f', { deleted: true }),
      task('g', { kind: 'note' }),
    ];
    const ids = (xs: Task[]) => xs.map((i) => i.id);
    expect(ids(tasksIn(all, 'w'))).toEqual(['a', 'c', 'd', 'e']);
    expect(ids(tasksIn(all, 'all'))).toEqual(['a', 'b', 'c', 'd', 'e']);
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
    expect(text('do_on', '2026-12-24')).toBe('Do on changed');
    expect(text('estimate', 60)).toBe('Estimate changed');
    expect(text('archived_at', 5)).toBe('Archived');
    expect(text('archived_at', null, 5)).toBe('Unarchived');
  });

  it("leaves a deleted space's tasks out of the All view", () => {
    const all = [task('a'), task('b', { space_id: 'old' })];
    const spaces: Space[] = [blank('space', 'w'), { ...blank('space', 'old'), deleted: true }];
    const gone = deletedSpaces(spaces);
    expect(tasksIn(all, 'all', gone).map((i) => i.id)).toEqual(['a']);
  });

  it('groups by status, urgent first, subtasks under their parent', () => {
    const groups = groupTasks(
      [
        task('low', { priority: 4 }),
        task('urgent', { priority: 1 }),
        task('none', { priority: 0 }),
        task('parent', { status: 'in_progress', priority: 2 }),
        task('kid2', { parent_id: 'parent', status: 'todo', created: 3 }),
        task('kid1', { parent_id: 'parent', status: 'done', created: 2 }),
        task('orphan', { parent_id: 'gone', status: 'backlog' }),
      ],
      'status',
    );
    expect(groups.map((g) => [g.name, g.count])).toEqual([
      ['In progress', 1],
      ['Todo', 3],
      ['Backlog', 1],
      ['Done', 1],
    ]);
    expect(groups[0]!.rows.map((r) => [r.task.id, r.child, r.kids, r.away])).toEqual([
      ['parent', false, 1, false],
      ['kid2', true, 0, false],
    ]);
    expect(groups[1]!.rows.map((r) => r.task.id)).toEqual(['urgent', 'low', 'none']);
    // A subtask whose parent isn't listed stands alone and names its parent.
    expect(groups[2]!.rows.map((r) => [r.task.id, r.child, r.away])).toEqual([['orphan', false, true]]);
  });

  it('groups a topic’s list by frame, frames in canvas order and the rest under No frame', () => {
    const tasks = [
      task('loose', { status: 'todo' }),
      task('read', { status: 'todo' }),
      task('kid', { parent_id: 'read', status: 'todo' }),
      task('ship', { status: 'done' }),
      task('stale', { status: 'todo' }),
    ];
    const at: Record<string, string> = { read: 'f1', kid: 'f2', ship: 'f2', stale: 'gone' };
    const frames = { frames: [{ id: 'f1', name: 'Reading' }, { id: 'f2', name: '' }, { id: 'f3', name: 'Empty' }], of: (t: Task) => at[t.id] ?? null };
    const groups = groupTasks(tasks, 'frame', 'nested', undefined, frames);
    expect(groups.map((g) => [g.key, g.name, g.frame, g.count])).toEqual([
      ['f1', 'Reading', 'f1', 1],
      ['f2', 'Untitled frame', 'f2', 1],
      // An empty frame shows too, so a row can be dragged into it.
      ['f3', 'Empty', 'f3', 0],
      ['no-frame', 'No frame', null, 2],
    ]);
    // A subtask stays under its parent, whichever frame its own card is in.
    expect(groups[0]!.rows.map((r) => r.task.id)).toEqual(['read', 'kid']);
    // Off a project's page there are no frames: by status instead.
    expect(groupTasks(tasks, 'frame').map((g) => g.name)).toEqual(['Todo', 'Done']);
  });

  it('moves a closed subtask to its own group, under a copy of its parent', () => {
    const tasks = [
      task('parent', { status: 'in_progress', priority: 3 }),
      task('open', { parent_id: 'parent', status: 'todo' }),
      task('done1', { parent_id: 'parent', status: 'done', created: 1 }),
      task('done2', { parent_id: 'parent', status: 'done', created: 2 }),
      task('dropped', { parent_id: 'parent', status: 'canceled' }),
      task('shipped', { status: 'done', priority: 1 }),
      task('step', { parent_id: 'shipped', status: 'done' }),
    ];
    const groups = groupTasks(tasks, 'status');
    // The copy sorts with the rest there, and only the closed work counts.
    expect(groups.map((g) => [g.name, g.count, g.rows.map((r) => [r.key, r.task.id, r.copy, r.under ?? null, r.kids])])).toEqual([
      ['In progress', 1, [['parent', 'parent', false, null, 1], ['open', 'open', false, 'parent', 0]]],
      [
        'Done',
        3,
        [
          ['shipped', 'shipped', false, null, 1],
          ['step', 'step', false, 'shipped', 0],
          ['parent:done', 'parent', true, null, 2],
          ['done1', 'done1', false, 'parent:done', 0],
          ['done2', 'done2', false, 'parent:done', 0],
        ],
      ],
      ['Canceled', 1, [['parent:canceled', 'parent', true, null, 1], ['dropped', 'dropped', false, 'parent:canceled', 0]]],
    ]);
    // The parent and its copy fold on their own.
    const folded = groupTasks(tasks, 'status', 'nested', (key) => key !== 'parent:done');
    expect(folded[0]!.rows).toHaveLength(2);
    expect(folded[1]!.rows.map((r) => r.key)).toEqual(['shipped', 'step', 'parent:done']);
    expect(folded[1]!.count).toBe(3);
    // Grouped by anything else there's no group to move to, so they stay with their parent.
    const medium = groupTasks(tasks, 'priority').find((g) => g.name === 'Medium')!;
    expect(medium.rows.map((r) => r.task.id)).toEqual(['parent', 'done1', 'dropped', 'open', 'done2']);
    expect(medium.count).toBe(1);
  });

  it('shows each subtask once, and folds them away under their parent', () => {
    const tasks = [
      task('parent', { status: 'in_progress' }),
      task('kid1', { parent_id: 'parent', status: 'todo', created: 2 }),
      task('kid2', { parent_id: 'parent', status: 'in_progress', created: 3 }),
      task('other', { status: 'todo' }),
    ];
    const ids = (groups: ReturnType<typeof groupTasks>) => groups.flatMap((g) => g.rows.map((r) => r.task.id));
    const nested = groupTasks(tasks, 'status');
    expect(ids(nested)).toEqual(['parent', 'kid1', 'kid2', 'other']);
    expect(nested.map((g) => [g.name, g.count])).toEqual([
      ['In progress', 1],
      ['Todo', 1],
    ]);

    const folded = groupTasks(tasks, 'status', 'nested', (key) => key !== 'parent');
    expect(ids(folded)).toEqual(['parent', 'other']);
    expect(folded[0]!.rows[0]!.kids).toBe(2);

    const separate = groupTasks(tasks, 'status', 'separate');
    expect(separate.map((g) => [g.name, g.rows.map((r) => [r.task.id, r.child, r.away])])).toEqual([
      [
        'In progress',
        [
          ['parent', false, false],
          ['kid2', false, true],
        ],
      ],
      [
        'Todo',
        [
          ['other', false, false],
          ['kid1', false, true],
        ],
      ],
    ]);
    expect(separate[0]!.count).toBe(2);
  });

  it('groups by priority', () => {
    const groups = groupTasks([task('a', { priority: 3 }), task('b', { priority: 1 })], 'priority');
    expect(groups.map((g) => g.name)).toEqual(['Urgent', 'Medium']);
  });

  it('counts progress, leaving canceled out', () => {
    const parent = task('p', { project_id: 'proj' });
    const all = [
      parent,
      task('a', { parent_id: 'p', status: 'done', project_id: 'proj' }),
      task('b', { parent_id: 'p' }),
      task('c', { parent_id: 'p', status: 'canceled' }),
    ];
    expect(subProgress(parent, all)).toEqual({ done: 1, total: 2 });
    expect(subProgress(all[1]!, all)).toBeNull();
    expect(projectProgress({ ...blank('project', 'proj') }, all)).toEqual({ done: 1, total: 2 });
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
    expect(cols.map((c) => c.name)).toEqual(['Urgent', 'High', 'Medium', 'Low', 'No priority']);
    expect(cols[1]!.tasks.map((i) => i.id)).toEqual(['b', 'a']);
    const byStatus = boardColumns([task('d', { status: 'in_progress' })], 'status');
    expect(byStatus.map((c) => [c.name, c.tasks.length])).toEqual([
      ['Backlog', 0],
      ['Todo', 0],
      ['In progress', 1],
    ]);
    // A status filter picks the columns, closed ones too.
    const picked = boardColumns([task('e', { status: 'done' })], 'status', 'nested', ['done', 'todo']);
    expect(picked.map((c) => [c.name, c.tasks.length])).toEqual([
      ['Todo', 0],
      ['Done', 1],
    ]);
  });

  it('puts subtasks inside their parent card unless the parent has none', () => {
    const tasks = [
      task('parent', { status: 'todo' }),
      task('kid', { parent_id: 'parent', status: 'in_progress' }),
      task('done', { status: 'done' }),
      task('stray', { parent_id: 'done', status: 'todo' }),
    ];
    const ids = (cols: ReturnType<typeof boardColumns>) => cols.map((c) => c.tasks.map((i) => i.id));
    expect(ids(boardColumns(tasks, 'status'))).toEqual([[], ['parent', 'stray'], []]);
    expect(ids(boardColumns(tasks, 'status', 'separate'))).toEqual([[], ['parent', 'stray'], ['kid']]);
    // With a Done column, a done subtask goes there and not in its parent's card.
    const more = [...tasks, task('ticked', { parent_id: 'parent', status: 'done' }), task('step', { parent_id: 'done', status: 'done' })];
    expect(ids(boardColumns(more, 'status'))).toEqual([[], ['parent', 'stray'], []]);
    expect(ids(boardColumns(more, 'status', 'nested', ['todo', 'done']))).toEqual([['parent'], ['done', 'ticked']]);
    expect(boardColumns(more, 'priority', 'nested', ['todo', 'done']).flatMap((c) => c.tasks.map((i) => i.id))).toEqual(['done', 'parent']);
  });
});

describe('topic notes', () => {
  it("lists a topic's notes, open then done, in the person's order", () => {
    const all = [
      task('b', { kind: 'note', project_id: 'p', position: 'b' }),
      task('a', { kind: 'note', project_id: 'p', position: 'a' }),
      task('d', { kind: 'note', project_id: 'p', status: 'done' }),
      task('t', { project_id: 'p' }),
      task('x', { kind: 'note', project_id: 'other' }),
      task('gone', { kind: 'note', project_id: 'p', deleted: true }),
    ];
    const notes = notesIn(all, 'p');
    expect(notes.open.map((t) => t.id)).toEqual(['a', 'b']);
    expect(notes.done.map((t) => t.id)).toEqual(['d']);
  });
});

describe('area notes', () => {
  const area = (id: string) => ({ ...blank('interest', id), name: id });
  const topic = (id: string, fields: Partial<Project> = {}) => ({ ...blank('project', id), space_id: 'w', ...fields });
  const note = (id: string, fields: Partial<Task>) => task(id, { kind: 'note', space_id: 'w', ...fields });
  // Shed is in Home and Garden; Attic, in Home, is archived.
  const shed = topic('shed', { interest_id: 'home' });
  const attic = topic('attic', { interest_id: 'home', archived_at: 5 });
  const rows = {
    projects: new Map([shed, attic].map((p) => [p.id, p])),
    interests: new Map(['home', 'garden'].map((id) => [id, area(id)])),
    moreAreas: new Map([
      ['shed', ['garden']],
      ['both', ['garden']],
    ]),
  };
  const notes = [
    note('in-shed', { project_id: 'shed' }),
    note('done-shed', { project_id: 'shed', status: 'done' }),
    note('own', { interest_id: 'home' }),
    note('both', { interest_id: 'home' }),
    note('old', { project_id: 'attic' }),
    note('elsewhere', { interest_id: 'home', space_id: 'other' }),
    task('work', { project_id: 'shed', space_id: 'w' }),
  ];
  const inArea = (id: string, space = 'w') => {
    const { groups, done } = interestNotesIn(notes, id, [shed], space, new Set(), rows);
    return { groups: groups.map((g) => [g.project?.id ?? null, g.notes.map((t) => t.id)]), done: done.map((t) => t.id) };
  };

  it("brings a shared topic's notes to each of its areas, beside the area's own", () => {
    expect(inArea('home')).toEqual({ groups: [['shed', ['in-shed']], [null, ['both', 'own']]], done: ['done-shed'] });
    expect(inArea('garden')).toEqual({ groups: [['shed', ['in-shed']], [null, ['both']]], done: ['done-shed'] });
  });

  it('keeps to the space showing, and leaves out a deleted one', () => {
    expect(inArea('home', 'all').groups[1]).toEqual([null, ['both', 'elsewhere', 'own']]);
    const { groups } = interestNotesIn(notes, 'home', [shed], 'all', new Set(['other']), rows);
    expect(groups.flatMap((g) => g.notes.map((t) => t.id))).not.toContain('elsewhere');
  });
});

describe('topic cards', () => {
  it('rounds the percent and reads the first line', () => {
    expect(percent({ done: 1, total: 3 })).toBe(33);
    expect(percent({ done: 0, total: 0 })).toBe(0);
    expect(firstLine('\n## Ship **v1** by [Friday](https://x.test)\nmore')).toBe('Ship v1 by Friday');
  });
});
