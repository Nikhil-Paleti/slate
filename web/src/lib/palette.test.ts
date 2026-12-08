import { describe, expect, it } from 'vitest';
import { matches, searchTasks } from './palette';
import { blank, type Task } from './types';

const task = (id: string, title: string, number: number, updated = 0): Task => ({
  ...blank('task', id),
  space_id: 'w',
  title,
  number,
  updated,
});

describe('palette', () => {
  it('matches all words in any order', () => {
    expect(matches('Go to Due soon', 'soon due')).toBe(true);
    expect(matches('Go to Due soon', 'board')).toBe(false);
  });

  it('finds tasks by key or title, exact key first', () => {
    const tasks = [
      task('a', 'Fix WRK-4 import', 7, 5),
      task('b', 'Sweep the logs', 4, 1),
      task('c', 'Sweep again', 9, 9),
      { ...task('d', 'Sweep deleted', 10), deleted: true },
    ];
    const key = (i: Task) => `WRK-${i.number}`;
    expect(searchTasks(tasks, key, 'wrk-4').map((f) => f.key)).toEqual(['WRK-4', 'WRK-7']);
    expect(searchTasks(tasks, key, 'sweep').map((f) => f.task.id)).toEqual(['c', 'b']);
    expect(searchTasks(tasks, key, '  ')).toEqual([]);
  });
});
