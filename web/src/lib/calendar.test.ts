import { describe, expect, it } from 'vitest';
import { calendarTasks, rangeLabel, slotOf, stepDate, viewDates } from './calendar';
import { blank, type Task } from './types';

const task = (id: string, f: Partial<Task>): Task => ({ ...blank('task', id), space_id: 'p', ...f });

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

  it('keeps the open tasks that land on the days shown', () => {
    const shown = calendarTasks(
      [
        task('in', { do_on: '2026-12-21', do_at: '10:00' }),
        task('due', { due: '2026-12-22' }),
        task('out', { do_on: '2026-12-28' }),
        task('done', { do_on: '2026-12-21', status: 'done' }),
        task('gone', { do_on: '2026-12-21', deleted: true }),
        task('note', { do_on: '2026-12-21', kind: 'note' }),
      ],
      viewDates('week', '2026-12-23'),
    );
    expect(shown.map((i) => i.id)).toEqual(['in', 'due']);
  });

  it('names the range in the header', () => {
    expect(rangeLabel(['2026-12-23'])).toBe('Wednesday, December 23, 2026');
    expect(rangeLabel(viewDates('week', '2026-12-23'))).toBe('Dec 21 – 27, 2026');
    expect(rangeLabel(viewDates('week', '2026-12-30'))).toBe('Dec 28 – Jan 3, 2027');
  });
});
