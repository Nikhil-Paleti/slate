import { describe, expect, it } from 'vitest';
import { matches, searchTasks, taskText } from './palette';
import { blank, type Task } from './types';

const task = (id: string, title: string, number: number, updated = 0): Task => ({
  ...blank('task', id),
  title,
  old_id: `WRK-${number}`,
  updated,
});

describe('palette', () => {
  it('matches all words in any order', () => {
    expect(matches('Go to Due soon', 'soon due')).toBe(true);
    expect(matches('Go to Due soon', 'board')).toBe(false);
  });

  it('finds tasks by old id or title, a whole id first', () => {
    const tasks = [
      task('a', 'Fix WRK-4 import', 7, 5),
      task('b', 'Sweep the logs', 4, 1),
      task('c', 'Sweep again', 9, 9),
      { ...task('d', 'Sweep deleted', 10), deleted: true },
    ];
    expect(searchTasks(tasks, 'wrk-4').map((f) => f.key)).toEqual(['WRK-4', 'WRK-7']);
    expect(searchTasks(tasks, 'sweep').map((f) => f.task.id)).toEqual(['c', 'b']);
    expect(searchTasks(tasks, '  ')).toEqual([]);
  });

  it('finds a task by its random id, however it is typed, or by its start', () => {
    const tasks = [
      { ...task('a', 'Fix the tap', 7), short_id: '7k3m9x20' },
      { ...task('b', 'Order the timber', 8), short_id: 'q01dt7k3' },
    ];
    expect(searchTasks(tasks, '7K3M9X2O').map((f) => f.task.id)).toEqual(['a']);
    expect(searchTasks(tasks, '7k3').map((f) => [f.task.id, f.key])).toEqual([['a', '7k3m9x20']]);
    // Two characters are in too many ids to mean one.
    expect(searchTasks(tasks, '7k')).toEqual([]);
    // Typed by the old id, it says that one.
    expect(searchTasks(tasks, 'wrk-8').map((f) => f.key)).toEqual(['WRK-8']);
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
    const more = (i: Task) => text.get(i.id) ?? '';
    expect(searchTasks(tasks, 'tiling', 20, more).map((f) => f.task.id)).toEqual(['b', 'a']);
    expect(searchTasks(tasks, 'tiling').map((f) => f.task.id)).toEqual(['b']);
    expect(searchTasks(tasks, 'eggs', 20, more).map((f) => f.task.id)).toEqual(['c']);
    expect(searchTasks(tasks, 'bank kernel', 20, more).map((f) => f.task.id)).toEqual(['a']);
    expect(searchTasks(tasks, 'grout', 20, more)).toEqual([]);
  });
});
