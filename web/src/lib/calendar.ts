// What the Calendar shows: the days of a view, and each task on them. A task
// sits on its plan day (do_on), at its time (do_at) as a block as tall as its
// estimate, or in the day's all-day lane when it has no time. A task with no
// plan day sits on its due day, all day. Notes, done and canceled tasks drop off.

import { addDays, weekStart } from './habits';
import type { Task } from './types';
import { isClosed } from './view';

export type CalendarView = 'day' | '3day' | 'week';

/** How many days each view shows. */
export const VIEW_DAYS: Record<CalendarView, number> = { day: 1, '3day': 3, week: 7 };

/** A block's length when the task has no estimate. */
export const DEFAULT_MINUTES = 30;

/** The days a view shows around `anchor`: the week holding it (Monday first), or `anchor` on. */
export function viewDates(view: CalendarView, anchor: string): string[] {
  const first = view === 'week' ? weekStart(anchor) : anchor;
  return Array.from({ length: VIEW_DAYS[view] }, (_, n) => addDays(first, n));
}

/** The anchor a step back or ahead lands on: a view's worth of days. */
export function stepDate(view: CalendarView, anchor: string, by: -1 | 1): string {
  return addDays(view === 'week' ? weekStart(anchor) : anchor, by * VIEW_DAYS[view]);
}

/** Where a task sits on the grid: its day, and its start and length when timed. */
export interface Slot {
  date: string;
  start?: string;
  minutes?: number;
}

export function slotOf(i: Task): Slot | null {
  if (i.do_on) return i.do_at ? { date: i.do_on, start: i.do_at, minutes: i.estimate ?? DEFAULT_MINUTES } : { date: i.do_on };
  if (i.due) return { date: i.due };
  return null;
}

/** The live, open tasks that land on one of `dates`. */
export function calendarTasks(tasks: Iterable<Task>, dates: readonly string[]): Task[] {
  const shown = new Set(dates);
  const out: Task[] = [];
  for (const i of tasks) {
    if (i.deleted || i.kind === 'note' || isClosed(i)) continue;
    const slot = slotOf(i);
    if (slot && shown.has(slot.date)) out.push(i);
  }
  return out;
}

/** The view's days as a header line: "Dec 21" or "Dec 21 – 27, 2026". */
export function rangeLabel(dates: readonly string[]): string {
  const day = (d: string, opts: Intl.DateTimeFormatOptions) =>
    new Date(`${d}T12:00:00`).toLocaleDateString('en-US', opts);
  const first = dates[0]!;
  const last = dates[dates.length - 1]!;
  if (first === last) return day(first, { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' });
  const sameMonth = first.slice(0, 7) === last.slice(0, 7);
  return `${day(first, { month: 'short', day: 'numeric' })} – ${day(last, sameMonth ? { day: 'numeric' } : { month: 'short', day: 'numeric' })}, ${last.slice(0, 4)}`;
}
