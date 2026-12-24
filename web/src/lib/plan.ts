// A task's plan: how long it should take and the day he means to do it. A
// new task gets both, and one from before, or from a device that didn't
// ask, says it needs one.

import { addDays } from './habits';
import type { Task } from './types';
import { daysBetween, isClosed } from './view';

/** The first and last day a task is planned for, YYYY-MM-DD: the same one for most. */
export interface Span {
  from: string;
  to: string;
}

/**
 * The days a task is planned for, or null with none. A last day that isn't
 * after the first means nothing: an app from before it can leave one behind.
 */
export function planSpan(t: Pick<Task, 'do_on' | 'do_until'>): Span | null {
  if (t.do_on === null) return null;
  return { from: t.do_on, to: t.do_until !== null && t.do_until > t.do_on ? t.do_until : t.do_on };
}

/** Whether `day` is one of the days it's planned for. */
export function onDay(span: Span | null, day: string): boolean {
  return span !== null && span.from <= day && day <= span.to;
}

/** The fields that start a task on `day` for as many days as it takes now, or that take its days and time away. */
export function startOn(t: Pick<Task, 'do_on' | 'do_until'>, day: string | null): Partial<Task> {
  if (day === null) return { do_on: null, do_until: null, do_at: null };
  const { from, to } = planSpan(t) ?? { from: day, to: day };
  return { do_on: day, do_until: to > from ? addDays(day, daysBetween(from, to)) : null };
}

/** Whether it's open work with no estimate or no day. A subtask is part of its parent's plan. */
export function needsPlan(t: Task): boolean {
  return t.status !== null && !isClosed(t) && t.parent_id === null && (t.estimate === null || t.do_on === null);
}

/** The day it's planned for: a subtask without its own takes its parent's. */
export function planDay(t: Task, tasks: ReadonlyMap<string, Task>): string | null {
  return t.do_on ?? (t.parent_id ? (tasks.get(t.parent_id)?.do_on ?? null) : null);
}

/** What these tasks add up to, in minutes. A subtask's time is part of its parent's, when that's here too. */
export function minutesOf(tasks: readonly Task[]): number {
  const here = new Set(tasks.map((t) => t.id));
  return tasks.reduce((n, t) => n + (t.parent_id && here.has(t.parent_id) ? 0 : (t.estimate ?? 0)), 0);
}
