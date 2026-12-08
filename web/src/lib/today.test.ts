import { describe, expect, it } from 'vitest';
import { longDate, todaySections } from './today';
import { blank, type Task } from './types';

const NOW = new Date(2026, 11, 6, 9);
const task = (id: string, f: Partial<Task>): Task => ({ ...blank('task', id), space_id: 'p', ...f });

describe('today', () => {
  it('puts each open task in its first section', () => {
    const tasks = [
      task('late', { due: '2026-12-04', status: 'in_progress' }),
      task('due', { due: '2026-12-06', priority: 1 }),
      task('doing', { status: 'in_progress' }),
      task('hi', { priority: 2 }),
      task('low', { priority: 4 }),
      task('later', { due: '2026-12-09', priority: 1 }),
      task('shipped', { due: '2026-12-06', status: 'done' }),
      task('gone', { due: '2026-12-06', deleted: true }),
    ];
    expect(todaySections(tasks, NOW).map((s) => [s.key, s.tasks.map((i) => i.id)])).toEqual([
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
