// What the Calendar shows: the days of a view, and each task on them. A task
// sits on its plan day (do_on), at its time (do_at) as a block as tall as its
// estimate, or in the day's all-day lane when it has no time. One that takes
// several days is on each of them, at its time, for an even share. A task with no
// plan day sits on its due day, all day. Notes, done and canceled tasks drop off.
// Daily habits, and those that ask for set weekdays, sit in the all-day lane on their days.

import { addDays, scheduledOn, weekday } from './habits';
import { dayShare, onDay, planSpan } from './plan';
import type { WeekDay } from './settings';
import { isLive, localParts } from './time';
import { isNote, type Habit, type Task, type TimeEntry } from './types';
import { isClosed } from './view';

export type CalendarView = 'day' | '3day' | 'week' | 'month';

/** Every view, in the order the switch shows them. */
export const CALENDAR_VIEWS: readonly CalendarView[] = ['day', '3day', 'week', 'month'];

/** How many days each view on the hour grid shows. */
export const VIEW_DAYS: Record<Exclude<CalendarView, 'month'>, number> = { day: 1, '3day': 3, week: 7 };

/** A block's length when the task has no estimate. */
export const DEFAULT_MINUTES = 30;

/** The first day of the week holding `date`, for weeks that start on `start` (0 Sunday to 6 Saturday). */
export function weekOf(date: string, start: WeekDay): string {
  return addDays(date, -((weekday(date) - start + 7) % 7));
}

/** The days a view shows around `anchor`: the month or week holding it (weeks from his week start), or `anchor` on. */
export function viewDates(view: CalendarView, anchor: string, start: WeekDay = 1): string[] {
  if (view === 'month') {
    const first = `${anchor.slice(0, 7)}-01`;
    const days = Array.from({ length: 31 }, (_, n) => addDays(first, n));
    return days.filter((d) => d.slice(0, 7) === first.slice(0, 7));
  }
  const first = view === 'week' ? weekOf(anchor, start) : anchor;
  return Array.from({ length: VIEW_DAYS[view] }, (_, n) => addDays(first, n));
}

/** The anchor a step back or ahead lands on: a view's worth of days, or the first of the next or last month. */
export function stepDate(view: CalendarView, anchor: string, by: -1 | 1, start: WeekDay = 1): string {
  if (view === 'month') {
    const y = +anchor.slice(0, 4);
    const m = +anchor.slice(5, 7) - 1 + by;
    return new Date(Date.UTC(y, m, 1)).toISOString().slice(0, 10);
  }
  return addDays(view === 'week' ? weekOf(anchor, start) : anchor, by * VIEW_DAYS[view]);
}

/** The open tasks on each day, for the month view: timed ones first, by time, then the rest by title. */
export function tasksByDay(tasks: Iterable<Task>, dates: readonly string[]): Map<string, Task[]> {
  const days = new Map<string, Task[]>();
  for (const { task, date } of calendarTasks(tasks, dates)) days.set(date, [...(days.get(date) ?? []), task]);
  const at = (t: Task) => slotOf(t)!.start ?? '99:99';
  for (const list of days.values()) list.sort((a, b) => at(a).localeCompare(at(b)) || a.title.localeCompare(b.title));
  return days;
}

/** Where a task sits on the grid: its day, and its start and length when timed. */
export interface Slot {
  date: string;
  start?: string;
  minutes?: number;
}

/** Its slot on `date`, one of the days it's planned for: its first unless said. */
export function slotOf(i: Task, date = i.do_on ?? i.due): Slot | null {
  if (!date) return null;
  if (!i.do_on || !i.do_at) return { date };
  return { date, start: i.do_at, minutes: i.estimate === null ? DEFAULT_MINUTES : Math.max(1, dayShare(i)) };
}

/** The live, open tasks that land on `dates`, once for each of those they're on. */
export function calendarTasks(tasks: Iterable<Task>, dates: readonly string[]): { task: Task; date: string }[] {
  const out: { task: Task; date: string }[] = [];
  for (const task of tasks) {
    if (task.deleted || isNote(task) || isClosed(task)) continue;
    const span = planSpan(task);
    for (const date of dates) if (span ? onDay(span, date) : task.due === date) out.push({ task, date });
  }
  return out;
}

/** The view's days as a header line: "Dec 21" or "Dec 21 – 27, 2026". */
export function rangeLabel(dates: readonly string[], view?: CalendarView, short = false): string {
  if (view === 'month') return new Date(`${dates[0]}T12:00:00`).toLocaleDateString('en-US', { month: 'long', year: 'numeric' });
  const day = (d: string, opts: Intl.DateTimeFormatOptions) =>
    new Date(`${d}T12:00:00`).toLocaleDateString('en-US', opts);
  const first = dates[0]!;
  const last = dates[dates.length - 1]!;
  if (first === last)
    return day(first, short ? { weekday: 'short', month: 'short', day: 'numeric' } : { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' });
  const sameMonth = first.slice(0, 7) === last.slice(0, 7);
  return `${day(first, { month: 'short', day: 'numeric' })} – ${day(last, sameMonth ? { day: 'numeric' } : { month: 'short', day: 'numeric' })}, ${last.slice(0, 4)}`;
}

/** One thing on the grid: a task or a habit on one of its days, or the part of a tracked span on one day. */
export type CalendarItem =
  | { kind: 'task'; task: Task; date: string }
  | { kind: 'habit'; habit: Habit; date: string }
  | { kind: 'time'; entry: TimeEntry; task: Task; date: string; start: string; minutes: number };

/**
 * Tracked time on the grid: each entry from its start to its end, cut at
 * midnight so each day gets its own part, on the days shown. Entries of deleted tasks drop off.
 */
export function calendarTimes(
  entries: Iterable<TimeEntry>,
  tasks: ReadonlyMap<string, Task>,
  dates: readonly string[],
): CalendarItem[] {
  const shown = new Set(dates);
  const out: CalendarItem[] = [];
  for (const entry of entries) {
    if (!isLive(entry)) continue;
    const task = tasks.get(entry.task_id!);
    if (!task || task.deleted) continue;
    const end = entry.ended_at!;
    let at = entry.started_at!;
    while (at < end) {
      const [date, start] = localParts(at);
      const midnight = new Date(at);
      midnight.setHours(24, 0, 0, 0);
      const stop = Math.min(end, midnight.getTime());
      const minutes = Math.max(1, Math.round((stop - at) / 60_000));
      if (shown.has(date)) out.push({ kind: 'time', entry, task, date, start, minutes });
      at = stop;
    }
  }
  return out;
}

/** Daily habits and those that ask for set weekdays, on each of `dates` they ask for. A few times a week has no day. */
export function calendarHabits(habits: Iterable<Habit>, dates: readonly string[]): CalendarItem[] {
  const out: CalendarItem[] = [];
  for (const habit of habits) {
    if ('per_week' in habit.schedule) continue;
    for (const date of dates) if (scheduledOn(habit.schedule, date)) out.push({ kind: 'habit', habit, date });
  }
  return out;
}

/** An item's id. A task's is the same on each of its days, so all of them show when it's open. */
export function itemId(item: CalendarItem): string {
  if (item.kind === 'task') return item.task.id;
  if (item.kind === 'time') return `${item.entry.id}@${item.date}`;
  return `${item.habit.id}@${item.date}`;
}

export function itemSlot(item: CalendarItem): Slot {
  if (item.kind === 'task') return slotOf(item.task, item.date)!;
  if (item.kind === 'time') return { date: item.date, start: item.start, minutes: item.minutes };
  return { date: item.date };
}

/** "HH:MM" plus `minutes`, kept within the day. */
export function endOf(start: string, minutes: number): string {
  const end = Math.min(24 * 60, +start.slice(0, 2) * 60 + +start.slice(3, 5) + minutes);
  return `${String(Math.floor(end / 60)).padStart(2, '0')}:${String(end % 60).padStart(2, '0')}`;
}

/** Where the grid opens: an hour before the earliest timed item, or mica's own pick with none. */
export function firstHour(items: readonly CalendarItem[]): string | undefined {
  const starts = items.map((i) => itemSlot(i).start).filter((s): s is string => !!s).sort();
  if (!starts.length) return undefined;
  const hour = Math.max(0, +starts[0]!.slice(0, 2) - 1);
  return `${String(hour).padStart(2, '0')}:00`;
}
