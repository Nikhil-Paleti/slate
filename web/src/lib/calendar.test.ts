import { describe, expect, it } from 'vitest';
import { calendarHabits, calendarTasks, calendarTimes, endOf, firstHour, itemId, itemSlot, rangeLabel, slotOf, stepDate, tasksByDay, viewDates } from './calendar';
import { fromLocalParts } from './time';
import { blank, type Habit, type Task, type TimeEntry } from './types';

const task = (id: string, f: Partial<Task>): Task => ({ ...blank('task', id), status: 'todo', ...f });

describe('calendar', () => {
  it('shows a day, three days from the anchor, or the Monday-first week holding it', () => {
    // Wednesday, December 23, 2026.
    expect(viewDates('day', '2026-12-23')).toEqual(['2026-12-23']);
    expect(viewDates('3day', '2026-12-23')).toEqual(['2026-12-23', '2026-12-24', '2026-12-25']);
    expect(viewDates('week', '2026-12-23')).toEqual([
      '2026-12-21', '2026-12-22', '2026-12-23', '2026-12-24', '2026-12-25', '2026-12-26', '2026-12-27',
    ]);
  });

  it('steps back and ahead by a whole view, across months', () => {
    expect(stepDate('day', '2026-12-31', 1)).toBe('2027-01-01');
    expect(stepDate('3day', '2026-12-23', -1)).toBe('2026-12-20');
    expect(stepDate('week', '2026-12-23', 1)).toBe('2026-12-28');
    // A month: every day of it, and steps land on the first of the next or last.
    expect(viewDates('month', '2027-02-14')).toHaveLength(28);
    expect(viewDates('month', '2026-12-23').at(-1)).toBe('2026-12-31');
    expect(stepDate('month', '2026-12-23', 1)).toBe('2027-01-01');
    expect(stepDate('month', '2026-01-31', -1)).toBe('2025-12-01');
    expect(rangeLabel(viewDates('month', '2026-12-23'), 'month')).toBe('December 2026');
    // Weeks that start on Sunday: Dec 23 2026 is a Wednesday.
    expect(viewDates('week', '2026-12-23', 0)[0]).toBe('2026-12-20');
    expect(viewDates('week', '2026-12-20', 0)[0]).toBe('2026-12-20');
    expect(viewDates('week', '2026-12-26', 6)[0]).toBe('2026-12-26');
    expect(stepDate('week', '2026-12-23', 1, 0)).toBe('2026-12-27');
  });

  it('places a task at its time for its estimate, all day without a time, or on its due day', () => {
    expect(slotOf(task('a', { do_on: '2026-12-21', do_at: '09:15', estimate: 90 }))).toEqual({
      date: '2026-12-21', start: '09:15', minutes: 90,
    });
    expect(slotOf(task('b', { do_on: '2026-12-21', do_at: '09:15' }))).toEqual({ date: '2026-12-21', start: '09:15', minutes: 30 });
    expect(slotOf(task('c', { do_on: '2026-12-21', due: '2026-12-30' }))).toEqual({ date: '2026-12-21' });
    expect(slotOf(task('d', { due: '2026-12-30' }))).toEqual({ date: '2026-12-30' });
    expect(slotOf(task('e', {}))).toBeNull();
  });

  it('has a task that takes several days on each one shown, for an even share', () => {
    const shed = task('shed', { do_on: '2026-12-19', do_until: '2026-12-22', do_at: '10:00', estimate: 360 });
    const shown = calendarTasks([shed], viewDates('week', '2026-12-23'));
    expect(shown.map((i) => i.date)).toEqual(['2026-12-21', '2026-12-22']);
    expect(itemSlot({ kind: 'task', ...shown[0]! })).toEqual({ date: '2026-12-21', start: '10:00', minutes: 90 });
    expect([...tasksByDay([shed], viewDates('month', '2026-12-15')).keys()]).toEqual(['2026-12-19', '2026-12-20', '2026-12-21', '2026-12-22']);
  });

  it('keeps the open tasks that land on the days shown', () => {
    const shown = calendarTasks(
      [
        task('in', { do_on: '2026-12-21', do_at: '10:00' }),
        task('due', { due: '2026-12-22' }),
        task('out', { do_on: '2026-12-28' }),
        task('done', { do_on: '2026-12-21', status: 'done' }),
        task('gone', { do_on: '2026-12-21', deleted: true }),
        task('note', { do_on: '2026-12-21', status: null }),
      ],
      viewDates('week', '2026-12-23'),
    );
    expect(shown.map((i) => i.task.id)).toEqual(['in', 'due']);
  });

  it('lists the open tasks on each day of a month, timed ones first', () => {
    const tasks = [
      task('b', { do_on: '2026-12-02' }),
      task('a', { do_on: '2026-12-02', do_at: '09:00' }),
      task('c', { due: '2026-12-09' }),
      task('d', { do_on: '2027-01-02' }),
      task('e', { do_on: '2026-12-02', status: 'done' }),
    ];
    const days = tasksByDay(tasks, viewDates('month', '2026-12-15'));
    expect([...days].map(([d, list]) => [d, list.map((t) => t.id)])).toEqual([
      ['2026-12-02', ['a', 'b']],
      ['2026-12-09', ['c']],
    ]);
  });

  it('lays tracked time on its days, cut at midnight', () => {
    const at = (day: string, clock: string) => fromLocalParts(day, clock);
    const entry = (id: string, task: string, start: number, end: number | null): TimeEntry => ({
      ...blank('timeentry', id),
      task_id: task,
      started_at: start,
      ended_at: end,
    });
    const tasks = new Map([
      ['a', task('a', { title: 'Write' })],
      ['b', task('b', { title: 'Gone', deleted: true })],
    ]);
    const items = calendarTimes(
      [
        entry('e1', 'a', at('2026-12-21', '09:00'), at('2026-12-21', '10:30')),
        entry('e2', 'a', at('2026-12-21', '23:30'), at('2026-12-22', '00:45')),
        entry('e3', 'b', at('2026-12-21', '12:00'), at('2026-12-21', '13:00')),
        entry('e4', 'a', at('2026-12-22', '14:00'), null),
        entry('e5', 'a', at('2026-12-28', '09:00'), at('2026-12-28', '10:00')),
      ],
      tasks,
      viewDates('week', '2026-12-23'),
    );
    expect(items.map((i) => (i.kind === 'time' ? [itemId(i), i.start, i.minutes] : null))).toEqual([
      ['e1@2026-12-21', '09:00', 90],
      ['e2@2026-12-21', '23:30', 30],
      ['e2@2026-12-22', '00:00', 45],
    ]);
  });

  it('names the range in the header', () => {
    expect(rangeLabel(['2026-12-23'])).toBe('Wednesday, December 23, 2026');
    expect(rangeLabel(viewDates('week', '2026-12-23'))).toBe('Dec 21 – 27, 2026');
    expect(rangeLabel(['2026-12-23'], 'day', true)).toBe('Wed, Dec 23');
    expect(rangeLabel(viewDates('week', '2026-12-30'))).toBe('Dec 28 – Jan 3, 2027');
  });

  it('puts a habit on each day it asks for, and leaves a few-times-a-week habit off', () => {
    const habit = (id: string, schedule: Habit['schedule']): Habit => ({ ...blank('habit', id), name: id, schedule });
    const week = viewDates('week', '2026-12-23');
    const items = calendarHabits(
      [habit('stretch', { days: [1, 3] }), habit('gym', { per_week: 3 }), habit('read', { every: 'day' })],
      week.slice(0, 3),
    );
    expect(items.map(itemId)).toEqual([
      'stretch@2026-12-21', 'stretch@2026-12-23', 'read@2026-12-21', 'read@2026-12-22', 'read@2026-12-23',
    ]);
  });

  it('adds minutes to a start, within the day', () => {
    expect(endOf('09:15', 30)).toBe('09:45');
    expect(endOf('23:30', 90)).toBe('24:00');
  });

  it('opens the grid an hour before the earliest timed block', () => {
    const items = [
      { kind: 'task' as const, date: '2026-12-21', task: task('a', { do_on: '2026-12-21', do_at: '13:00' }) },
      { kind: 'task' as const, date: '2026-12-22', task: task('b', { do_on: '2026-12-22', do_at: '09:15' }) },
      { kind: 'task' as const, date: '2026-12-22', task: task('c', { do_on: '2026-12-22' }) },
    ];
    expect(firstHour(items)).toBe('08:00');
    expect(firstHour([items[2]!])).toBeUndefined();
    expect(firstHour([{ kind: 'task', date: '2026-12-22', task: task('d', { do_on: '2026-12-22', do_at: '00:30' }) }])).toBe('00:00');
  });
});
