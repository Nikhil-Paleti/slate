import { describe, expect, it } from 'vitest';
import { blank, type Issue, type Space } from './types';
import {
  ago,
  firstLine,
  percent,
  boardColumns,
  dueLabel,
  groupIssues,
  issueKey,
  deletedSpaces,
  issuesIn,
  projectProgress,
  subProgress,
} from './view';

const NOW = new Date(2026, 11, 6, 12, 0); // Sun Dec 6, 2026, local time

function issue(id: string, fields: Partial<Issue> = {}): Issue {
  return { ...blank('issue', id), space_id: 'w', title: id, created: 1, ...fields };
}

describe('view', () => {
  it('labels due dates the way people say them', () => {
    const at = (due: string, status: Issue['status'] = 'todo') => dueLabel(issue('a', { due, status }), NOW);
    expect(at('2026-12-06')).toEqual({ text: 'Today', urgent: true });
    expect(at('2026-12-07')).toEqual({ text: 'Tomorrow', urgent: false });
    expect(at('2026-12-05')).toEqual({ text: 'Yesterday', urgent: true });
    expect(at('2026-12-01', 'done')).toEqual({ text: 'Dec 1', urgent: false });
    expect(at('2026-12-18')?.text).toBe('Dec 18');
    expect(at('2027-01-04')?.text).toBe('Jan 4, 2027');
    expect(dueLabel(issue('a'), NOW)).toBeNull();
  });

  it('names issues by space key and number', () => {
    const spaces = new Map<string, Space>([['w', { ...blank('space', 'w'), key: 'WRK' }]]);
    expect(issueKey(issue('a', { number: 41 }), spaces)).toBe('WRK-41');
    expect(issueKey(issue('a'), spaces)).toBe('WRK-…');
  });

  it('says how long ago in short form', () => {
    const now = 10_000_000;
    expect(ago(now - 5_000, now)).toBe('now');
    expect(ago(now - 120_000, now)).toBe('2m');
    expect(ago(now - 3 * 3_600_000, now)).toBe('3h');
  });

  it('picks issues for a space and view', () => {
    const all = [
      issue('a', { status: 'in_progress' }),
      issue('b', { space_id: 'p' }),
      issue('c', { due: '2026-12-10' }),
      issue('d', { due: '2026-12-30' }),
      issue('e', { due: '2026-12-01', status: 'done' }),
      issue('f', { deleted: true }),
    ];
    const ids = (xs: Issue[]) => xs.map((i) => i.id);
    expect(ids(issuesIn(all, 'w', 'all', new Map(), NOW))).toEqual(['a', 'c', 'd', 'e']);
    expect(ids(issuesIn(all, 'all', 'all', new Map(), NOW))).toEqual(['a', 'b', 'c', 'd', 'e']);
    expect(ids(issuesIn(all, 'w', 'in_progress', new Map(), NOW))).toEqual(['a']);
    expect(ids(issuesIn(all, 'w', 'due_soon', new Map(), NOW))).toEqual(['c']);
    expect(ids(issuesIn(all, 'w', 'agents', new Map([['d', 1]]), NOW))).toEqual(['d']);
  });

  it("leaves a deleted space's issues out of the All view", () => {
    const all = [issue('a'), issue('b', { space_id: 'old' })];
    const spaces: Space[] = [blank('space', 'w'), { ...blank('space', 'old'), deleted: true }];
    const gone = deletedSpaces(spaces);
    expect(issuesIn(all, 'all', 'all', new Map(), NOW, gone).map((i) => i.id)).toEqual(['a']);
  });

  it('groups by status, urgent first, sub-issues under their parent', () => {
    const groups = groupIssues(
      [
        issue('low', { priority: 4 }),
        issue('urgent', { priority: 1 }),
        issue('none', { priority: 0 }),
        issue('parent', { status: 'in_progress', priority: 2 }),
        issue('kid2', { parent_id: 'parent', status: 'todo', created: 3 }),
        issue('kid1', { parent_id: 'parent', status: 'done', created: 2 }),
        issue('orphan', { parent_id: 'gone', status: 'backlog' }),
      ],
      'status',
    );
    expect(groups.map((g) => [g.name, g.count])).toEqual([
      ['In progress', 1],
      ['Todo', 3],
      ['Backlog', 1],
    ]);
    expect(groups[0]!.rows.map((r) => [r.issue.id, r.child, r.kids, r.away])).toEqual([
      ['parent', false, 2, false],
      ['kid1', true, 0, false],
      ['kid2', true, 0, false],
    ]);
    expect(groups[1]!.rows.map((r) => r.issue.id)).toEqual(['urgent', 'low', 'none']);
    // A sub-issue whose parent isn't listed stands alone and names its parent.
    expect(groups[2]!.rows.map((r) => [r.issue.id, r.child, r.away])).toEqual([['orphan', false, true]]);
  });

  it('shows each sub-issue once, and folds them away under their parent', () => {
    const issues = [
      issue('parent', { status: 'in_progress' }),
      issue('kid1', { parent_id: 'parent', status: 'done', created: 2 }),
      issue('kid2', { parent_id: 'parent', status: 'in_progress', created: 3 }),
      issue('other', { status: 'todo' }),
    ];
    const ids = (groups: ReturnType<typeof groupIssues>) => groups.flatMap((g) => g.rows.map((r) => r.issue.id));
    const nested = groupIssues(issues, 'status');
    expect(ids(nested)).toEqual(['parent', 'kid1', 'kid2', 'other']);
    expect(nested.map((g) => [g.name, g.count])).toEqual([
      ['In progress', 1],
      ['Todo', 1],
    ]);

    const folded = groupIssues(issues, 'status', 'nested', new Set(['parent']));
    expect(ids(folded)).toEqual(['parent', 'other']);
    expect(folded[0]!.rows[0]!.kids).toBe(2);

    const separate = groupIssues(issues, 'status', 'separate');
    expect(separate.map((g) => [g.name, g.rows.map((r) => [r.issue.id, r.child, r.away])])).toEqual([
      [
        'In progress',
        [
          ['parent', false, false],
          ['kid2', false, true],
        ],
      ],
      ['Todo', [['other', false, false]]],
      ['Done', [['kid1', false, true]]],
    ]);
    expect(separate[0]!.count).toBe(2);
  });

  it('groups by priority', () => {
    const groups = groupIssues([issue('a', { priority: 3 }), issue('b', { priority: 1 })], 'priority');
    expect(groups.map((g) => g.name)).toEqual(['Urgent', 'Medium']);
  });

  it('counts progress, leaving canceled out', () => {
    const parent = issue('p', { project_id: 'proj' });
    const all = [
      parent,
      issue('a', { parent_id: 'p', status: 'done', project_id: 'proj' }),
      issue('b', { parent_id: 'p' }),
      issue('c', { parent_id: 'p', status: 'canceled' }),
    ];
    expect(subProgress(parent, all)).toEqual({ done: 1, total: 2 });
    expect(subProgress(all[1]!, all)).toBeNull();
    expect(projectProgress({ ...blank('project', 'proj') }, all)).toEqual({ done: 1, total: 2 });
  });

  it('lays out board columns, open issues in their own order', () => {
    const cols = boardColumns(
      [
        issue('a', { priority: 2, position: 'm' }),
        issue('b', { priority: 2, position: 'c' }),
        issue('c', { priority: 2, status: 'done' }),
        issue('d', { priority: 1, status: 'in_progress' }),
      ],
      'priority',
    );
    expect(cols.map((c) => c.name)).toEqual(['Urgent', 'High', 'Medium', 'Low', 'No priority']);
    expect(cols[1]!.issues.map((i) => i.id)).toEqual(['b', 'a']);
    const byStatus = boardColumns([issue('d', { status: 'in_progress' })], 'status');
    expect(byStatus.map((c) => [c.name, c.issues.length])).toEqual([
      ['Backlog', 0],
      ['Todo', 0],
      ['In progress', 1],
    ]);
  });

  it('puts sub-issues inside their parent card unless the parent has none', () => {
    const issues = [
      issue('parent', { status: 'todo' }),
      issue('kid', { parent_id: 'parent', status: 'in_progress' }),
      issue('done', { status: 'done' }),
      issue('stray', { parent_id: 'done', status: 'todo' }),
    ];
    const ids = (cols: ReturnType<typeof boardColumns>) => cols.map((c) => c.issues.map((i) => i.id));
    expect(ids(boardColumns(issues, 'status'))).toEqual([[], ['parent', 'stray'], []]);
    expect(ids(boardColumns(issues, 'status', 'separate'))).toEqual([[], ['parent', 'stray'], ['kid']]);
  });
});

describe('project cards', () => {
  it('rounds the percent and reads the first line', () => {
    expect(percent({ done: 1, total: 3 })).toBe(33);
    expect(percent({ done: 0, total: 0 })).toBe(0);
    expect(firstLine('\n## Ship **v1** by [Friday](https://x.test)\nmore')).toBe('Ship v1 by Friday');
  });
});
