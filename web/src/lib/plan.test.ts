import { describe, expect, it } from 'vitest';
import { needsPlan, planDay } from './plan';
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

  it("give a subtask its parent's day until it has its own", () => {
    const tasks = new Map([['p', task({ id: 'p', do_on: '2026-12-06' })]]);
    expect(planDay(task({ parent_id: 'p' }), tasks)).toBe('2026-12-06');
    expect(planDay(task({ parent_id: 'p', do_on: '2026-12-08' }), tasks)).toBe('2026-12-08');
    expect(planDay(task({ parent_id: 'gone' }), tasks)).toBeNull();
    expect(planDay(task({}), tasks)).toBeNull();
  });
});
