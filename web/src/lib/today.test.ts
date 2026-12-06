import { describe, expect, it } from 'vitest';
import { longDate, todaySections } from './today';
import { blank, type Issue } from './types';

const NOW = new Date(2026, 11, 6, 9);
const issue = (id: string, f: Partial<Issue>): Issue => ({ ...blank('issue', id), space_id: 'p', ...f });

describe('today', () => {
  it('puts each open issue in its first section', () => {
    const issues = [
      issue('late', { due: '2026-12-04', status: 'in_progress' }),
      issue('due', { due: '2026-12-06', priority: 1 }),
      issue('doing', { status: 'in_progress' }),
      issue('hi', { priority: 2 }),
      issue('low', { priority: 4 }),
      issue('later', { due: '2026-12-09', priority: 1 }),
      issue('shipped', { due: '2026-12-06', status: 'done' }),
      issue('gone', { due: '2026-12-06', deleted: true }),
    ];
    expect(todaySections(issues, NOW).map((s) => [s.key, s.issues.map((i) => i.id)])).toEqual([
      ['overdue', ['late']],
      ['today', ['due']],
      ['progress', ['doing']],
      ['next', ['later', 'hi']],
    ]);
  });

  it('leaves out empty sections and names the day', () => {
    expect(todaySections([], NOW)).toEqual([]);
    expect(longDate(NOW)).toBe('Sunday, December 6');
  });
});
