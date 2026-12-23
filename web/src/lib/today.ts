// What a day holds, for the Today screens: on today, what's late (planned
// for an earlier day and still open), what's planned for today (a task that
// takes several days is on each of them, and late after the last), what's due
// by today with no day until then, what's under way, and the few urgent or
// high things that come next; on any other day, what's planned and what's
// due then. Each task shows once, in the first section that holds it. A
// day's planned tasks come in time order, those with a time first.

import { daysOf, minutesOf, onDay, planSpan } from './plan';
import type { Task } from './types';
import { compareTasks, daysBetween, isClosed, today } from './view';

export interface Section {
  key: 'late' | 'today' | 'day' | 'due' | 'progress' | 'next';
  name: string;
  tasks: Task[];
}

/** How many urgent or high tasks "Up next" shows. */
export const UP_NEXT = 5;

/** Timed tasks first, by time; the rest keep their order. */
export function byTime(a: Task, b: Task): number {
  const at = a.do_on !== null ? a.do_at : null;
  const bt = b.do_on !== null ? b.do_at : null;
  if (at !== bt) {
    if (at === null) return 1;
    if (bt === null) return -1;
    return at < bt ? -1 : 1;
  }
  return compareTasks(a, b);
}

/** The sections for `day` (YYYY-MM-DD), empty ones left out. */
export function dayPlan(tasks: Iterable<Task>, day: string, now = new Date()): Section[] {
  const t = today(now);
  const open = [...tasks].filter((i) => !i.deleted && !isClosed(i)).sort(compareTasks);
  const taken = new Set<string>();
  const take = (key: Section['key'], name: string, test: (i: Task) => boolean, limit = Infinity): Section => {
    const picked = open.filter((i) => !taken.has(i.id) && test(i)).slice(0, limit);
    for (const i of picked) taken.add(i.id);
    return { key, name, tasks: picked };
  };
  const timed = (s: Section): Section => ({ ...s, tasks: [...s.tasks].sort(byTime) });
  /** Its day comes only after it's due, or never. */
  const unplannedBy = (i: Task, by: string) => i.do_on === null || i.do_on > by;
  const planned = (i: Task) => onDay(planSpan(i), day);
  if (day !== t) {
    return [
      timed(take('day', 'Planned', planned)),
      take('due', 'Due', (i) => i.due === day && unplannedBy(i, day)),
    ].filter((s) => s.tasks.length);
  }
  const last = (i: Task) => planSpan(i)!.to;
  const late = take('late', 'Late', (i) => i.do_on !== null && last(i) < t);
  return [
    { ...late, tasks: late.tasks.sort((a, b) => daysBetween(last(b), last(a)) || byTime(a, b)) },
    timed(take('today', 'Today', planned)),
    take('due', 'Due', (i) => i.due !== null && i.due <= t && unplannedBy(i, t)),
    take('progress', 'In progress', (i) => i.status === 'in_progress'),
    take('next', 'Up next', (i) => i.priority === 1 || i.priority === 2, UP_NEXT),
  ].filter((s) => s.tasks.length);
}

/** The minutes a day's plan adds up to: what's late, and what's planned for the day. */
export function plannedMinutes(plan: readonly Section[]): number {
  return minutesOf(plan.filter((s) => s.key === 'late' || s.key === 'today' || s.key === 'day').flatMap((s) => s.tasks));
}

/**
 * Whether it's his evening: past the time he set in Settings. Never, while
 * he hasn't set one.
 */
export function isEvening(now: Date, eveningAt: string | null): boolean {
  if (!eveningAt) return false;
  const hhmm = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  return hhmm >= eveningAt;
}

/** The day after `day` (YYYY-MM-DD). */
export function nextDay(day: string): string {
  const d = new Date(`${day}T12:00:00`);
  d.setDate(d.getDate() + 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Each day's planned tasks as marks for mica's DayStrip: done or not. */
export function dayMarks(tasks: Iterable<Task>): Map<string, { done: boolean }[]> {
  const out = new Map<string, { done: boolean }[]>();
  for (const i of tasks) {
    if (i.deleted || i.status === 'canceled') continue;
    const span = planSpan(i);
    for (const day of span ? daysOf(span) : i.due ? [i.due] : []) {
      const marks = out.get(day) ?? [];
      marks.push({ done: i.status === 'done' });
      out.set(day, marks);
    }
  }
  return out;
}

/** "Sunday, December 6". */
export function longDate(now: Date): string {
  return now.toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' });
}
