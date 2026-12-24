import { describe, expect, it } from 'vitest';
import { dayMarks, dayPlan, isEvening, longDate, nextDay, plannedMinutes } from './today';
import { blank, type Task } from './types';

const NOW = new Date(2026, 11, 6, 9);
const task = (id: string, f: Partial<Task>): Task => ({ ...blank('task', id), status: 'todo', ...f });
const shape = (tasks: Task[], day = '2026-12-06') =>
  dayPlan(tasks, day, NOW).map((s) => [s.key, s.tasks.map((i) => i.id)]);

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
    expect(shape(tasks)).toEqual([
      ['due', ['due', 'late']],
      ['progress', ['doing']],
      ['next', ['later', 'hi']],
    ]);
  });

  it('holds what was planned for today, timed tasks first in time order', () => {
    const tasks = [
      task('any', { do_on: '2026-12-06', priority: 1 }),
      task('late', { do_on: '2026-12-06', do_at: '16:00' }),
      task('early', { do_on: '2026-12-06', do_at: '09:30' }),
      task('due', { due: '2026-12-06' }),
      // Due today but planned for later.
      task('moved', { due: '2026-12-06', do_on: '2026-12-08' }),
    ];
    expect(shape(tasks)).toEqual([
      ['today', ['early', 'late', 'any']],
      ['due', ['due', 'moved']],
    ]);
  });

  it('calls what was planned for an earlier day late, oldest first, whenever it is due', () => {
    const tasks = [
      task('left', { do_on: '2026-12-04' }),
      task('replanned', { due: '2026-12-01', do_on: '2026-12-06' }),
      task('both', { due: '2026-12-01', do_on: '2026-12-03' }),
    ];
    expect(shape(tasks)).toEqual([
      ['late', ['both', 'left']],
      ['today', ['replanned']],
    ]);
  });

  it('adds up what is late and what is planned, a subtask only without its parent', () => {
    const tasks = [
      task('late', { do_on: '2026-12-04', estimate: 30 }),
      task('main', { do_on: '2026-12-06', estimate: 60 }),
      task('part', { do_on: '2026-12-06', estimate: 45, parent_id: 'main' }),
      task('alone', { do_on: '2026-12-06', estimate: 5, parent_id: 'other' }),
      task('bare', { do_on: '2026-12-06' }),
      task('due', { due: '2026-12-06', estimate: 90 }),
      task('doing', { status: 'in_progress', estimate: 90 }),
    ];
    expect(plannedMinutes(dayPlan(tasks, '2026-12-06', NOW))).toBe(95);
    expect(plannedMinutes(dayPlan(tasks, '2026-12-04', new Date(2026, 11, 3, 9)))).toBe(30);
  });

  it('shows only what is planned or due on another day', () => {
    const tasks = [
      task('planned', { do_on: '2026-12-09', do_at: '08:00' }),
      task('due', { due: '2026-12-09' }),
      task('elsewhere', { due: '2026-12-09', do_on: '2026-12-10' }),
      task('hi', { priority: 1 }),
    ];
    expect(shape(tasks, '2026-12-09')).toEqual([
      ['day', ['planned']],
      ['due', ['due', 'elsewhere']],
    ]);
    expect(shape(tasks, '2026-12-11')).toEqual([]);
  });

  it('marks each day with its planned tasks, done or not', () => {
    const marks = dayMarks([
      task('a', { do_on: '2026-12-07' }),
      task('b', { do_on: '2026-12-07', status: 'done' }),
      task('c', { due: '2026-12-07', do_on: '2026-12-09' }),
      task('d', { due: '2026-12-08' }),
      task('x', { do_on: '2026-12-07', status: 'canceled' }),
      task('y', { do_on: '2026-12-07', deleted: true }),
    ]);
    expect(Object.fromEntries(marks)).toEqual({
      '2026-12-07': [{ done: false }, { done: true }],
      '2026-12-08': [{ done: false }],
      '2026-12-09': [{ done: false }],
    });
  });

  it('holds a task that takes several days on each of them, and calls it late only after the last', () => {
    const shed = task('shed', { do_on: '2026-12-05', do_until: '2026-12-07', do_at: '09:00', estimate: 360 });
    const on = (now: number, day = `2026-12-0${now}`) => dayPlan([shed, task('any', { do_on: '2026-12-06' })], day, new Date(2026, 11, now, 9));
    const held = (now: number, day?: string) => on(now, day).find((s) => s.tasks.includes(shed))?.key;
    expect([4, 5, 6, 7, 8].map((d) => held(d))).toEqual([undefined, 'today', 'today', 'today', 'late']);
    expect([held(4, '2026-12-06'), held(4, '2026-12-08')]).toEqual(['day', undefined]);
    // Timed first, though it started earlier. Each day counts a third of it.
    expect(on(6)[0]!.tasks.map((t) => t.id)).toEqual(['shed', 'any']);
    expect([6, 8].map((d) => plannedMinutes(on(d)))).toEqual([120, 120]);
    expect([...dayMarks([shed]).keys()]).toEqual(['2026-12-05', '2026-12-06', '2026-12-07']);
  });

  it('knows his evening only once he has set it', () => {
    expect(isEvening(new Date(2026, 11, 6, 22, 0), null)).toBe(false);
    expect(isEvening(new Date(2026, 11, 6, 20, 59), '21:00')).toBe(false);
    expect(isEvening(new Date(2026, 11, 6, 21, 0), '21:00')).toBe(true);
    expect(nextDay('2026-12-31')).toBe('2027-01-01');
  });

  it('leaves out empty sections and names the day', () => {
    expect(dayPlan([], '2026-12-06', NOW)).toEqual([]);
    expect(longDate(NOW)).toBe('Sunday, December 6');
  });
});
