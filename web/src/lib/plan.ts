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

/** The days it's planned for: a subtask without its own takes its parent's. */
export function planDays(t: Task, tasks: ReadonlyMap<string, Task>): Span | null {
  const parent = t.parent_id ? tasks.get(t.parent_id) : undefined;
  return planSpan(t) ?? (parent ? planSpan(parent) : null);
}

/** What's the most days a task shows on: past a year, a last day is a slip of the finger. */
const MOST_DAYS = 366;

/** Every day it's planned for, first to last. */
export function daysOf(span: Span): string[] {
  const days = Math.min(daysBetween(span.from, span.to) + 1, MOST_DAYS);
  return Array.from({ length: days }, (_, n) => addDays(span.from, n));
}

/** One day's even share of a task's estimate, in minutes: all of it for a task of one day. The server's is in core/src/dates.rs. */
export function dayShare(t: Pick<Task, 'do_on' | 'do_until' | 'estimate'>): number {
  const span = planSpan(t);
  return Math.round((t.estimate ?? 0) / (span ? daysBetween(span.from, span.to) + 1 : 1));
}

/** What these tasks add up to in a day, in minutes. A subtask's time is part of its parent's, when that's here too. */
export function minutesOf(tasks: readonly Task[]): number {
  const here = new Set(tasks.map((t) => t.id));
  return tasks.reduce((n, t) => n + (t.parent_id && here.has(t.parent_id) ? 0 : dayShare(t)), 0);
}
