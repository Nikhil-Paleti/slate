// A task's plan: how long it should take and the day he means to do it. A
// new task gets both, and one from before, or from a device that didn't
// ask, says it needs one.

import type { Task } from './types';
import { isClosed } from './view';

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
