import { describe, expect, it } from 'vitest';
import { dayShare, daysOf, needsPlan, onDay, planDays, planSpan } from './plan';
import { blank, type Task } from './types';

const task = (f: Partial<Task>): Task => ({ ...blank('task', 't'), status: 'todo', ...f });

describe('plans', () => {
  it('are missing on open work with no estimate or no day, and on nothing else', () => {
    const day = '2026-12-06';
    expect(needsPlan(task({}))).toBe(true);
    expect(needsPlan(task({ estimate: 30 }))).toBe(true);
    expect(needsPlan(task({ do_on: day }))).toBe(true);
    expect(needsPlan(task({ estimate: 30, do_on: day }))).toBe(false);
    expect(needsPlan(task({ status: 'backlog' }))).toBe(true);
    for (const f of [{ status: null }, { status: 'done' }, { status: 'canceled' }, { parent_id: 'p' }] as const) {
      expect(needsPlan(task(f))).toBe(false);
    }
  });

  it('run from the first day to the last, and only the first when the last is no later', () => {
    const [on, until] = ['2026-12-23', '2026-12-25'];
    expect(planSpan(task({ do_on: on, do_until: until }))).toEqual({ from: on, to: until });
    for (const do_until of [null, on, '2026-12-01']) expect(planSpan(task({ do_on: on, do_until }))).toEqual({ from: on, to: on });
    expect(planSpan(task({ do_until: until }))).toBeNull();
    const span = planSpan(task({ do_on: on, do_until: until }));
    expect(['2026-12-22', on, '2026-12-24', until, '2026-12-26'].map((d) => onDay(span, d))).toEqual([false, true, true, true, false]);
  });

  it('share an estimate evenly over their days', () => {
    const over = (estimate: number, do_until: string | null) => dayShare(task({ estimate, do_on: '2026-12-23', do_until }));
    // The same cases as core/src/dates.rs.
    expect([over(360, '2026-12-25'), over(100, '2026-12-25'), over(45, '2026-12-24'), over(360, null)]).toEqual([120, 33, 23, 360]);
    expect(dayShare(task({ estimate: 30 }))).toBe(30);
    expect(daysOf({ from: '2026-12-30', to: '2027-01-01' })).toEqual(['2026-12-30', '2026-12-31', '2027-01-01']);
    expect(daysOf({ from: '2026-12-30', to: '9999-12-31' })).toHaveLength(366);
  });

  it("give a subtask its parent's day until it has its own", () => {
    const tasks = new Map([['p', task({ id: 'p', do_on: '2026-12-06' })]]);
    expect(planDays(task({ parent_id: 'p' }), tasks)).toEqual({ from: '2026-12-06', to: '2026-12-06' });
    expect(planDays(task({ parent_id: 'p', do_on: '2026-12-08' }), tasks)).toEqual({ from: '2026-12-08', to: '2026-12-08' });
    expect(planDays(task({ parent_id: 'gone' }), tasks)).toBeNull();
    expect(planDays(task({}), tasks)).toBeNull();
  });
});
