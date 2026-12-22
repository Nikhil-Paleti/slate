import { describe, expect, it } from 'vitest';
import { matches, searchTasks, taskText } from './palette';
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

  it('finds tasks by their description, checklist and time notes, after title matches', () => {
    const tasks = [
      { ...task('a', 'Kernel study', 1, 1), description: 'shared memory tiling' },
      task('b', 'Tiling notes', 2, 0),
      task('c', 'Groceries', 3, 9),
    ];
    const text = taskText(
      tasks,
      [{ task_id: 'c', text: 'eggs', deleted: false }, { task_id: 'c', text: 'tiling grout', deleted: true }],
      [{ task_id: 'a', note: 'bank conflicts', deleted: false }],
    );
    const key = (i: Task) => `PER-${i.number}`;
    const more = (i: Task) => text.get(i.id) ?? '';
    expect(searchTasks(tasks, key, 'tiling', 20, more).map((f) => f.task.id)).toEqual(['b', 'a']);
    expect(searchTasks(tasks, key, 'tiling').map((f) => f.task.id)).toEqual(['b']);
    expect(searchTasks(tasks, key, 'eggs', 20, more).map((f) => f.task.id)).toEqual(['c']);
    expect(searchTasks(tasks, key, 'bank kernel', 20, more).map((f) => f.task.id)).toEqual(['a']);
    expect(searchTasks(tasks, key, 'grout', 20, more)).toEqual([]);
  });
});
