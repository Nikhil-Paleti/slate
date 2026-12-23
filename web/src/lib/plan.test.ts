import { describe, expect, it } from 'vitest';
import { needsPlan, onDay, planDay, planSpan } from './plan';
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

  it("give a subtask its parent's day until it has its own", () => {
    const tasks = new Map([['p', task({ id: 'p', do_on: '2026-12-06' })]]);
    expect(planDay(task({ parent_id: 'p' }), tasks)).toBe('2026-12-06');
    expect(planDay(task({ parent_id: 'p', do_on: '2026-12-08' }), tasks)).toBe('2026-12-08');
    expect(planDay(task({ parent_id: 'gone' }), tasks)).toBeNull();
    expect(planDay(task({}), tasks)).toBeNull();
  });
});
